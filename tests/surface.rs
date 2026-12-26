//! Draws into a memory bitmap and reads the pixels back, so no window or GPU is needed.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::null_mut;

use parton::{Frame, Surface};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, E_FAIL, E_INVALIDARG};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_TEXT_ANTIALIAS_MODE_DEFAULT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, ID2D1DCRenderTarget,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::core::{Error, IUnknown, Interface, Result, w};

mod bitmap;
use bitmap::Bitmap;

const RED: u32 = 0xFF0000;
const BLUE: u32 = 0x0000FF;

fn color(rgb: u32) -> D2D1_COLOR_F {
    let part = |shift: u32| ((rgb >> shift) & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F {
        r: part(16),
        g: part(8),
        b: part(0),
        a: 1.0,
    }
}

fn clear(frame: &Frame, rgb: u32) {
    let target: &ID2D1DCRenderTarget = frame.as_interface();
    unsafe { target.Clear(Some(&color(rgb))) };
}

fn fill(frame: &Frame, [left, top, right, bottom]: [f32; 4], rgb: u32) -> Result<()> {
    let target: &ID2D1DCRenderTarget = frame.as_interface();
    let area = D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    };
    unsafe {
        let brush = target.CreateSolidColorBrush(&color(rgb), None)?;
        target.FillRectangle(&area, &brush);
    }
    Ok(())
}

#[test]
fn a_frame_lands_on_the_bitmap() {
    let (surface, bitmap) = (Surface::new(96.0).unwrap(), Bitmap::new(40, 30));
    let drawn = bitmap.draw(&surface, |frame| {
        clear(frame, RED);
        fill(frame, [10.0, 5.0, 20.0, 15.0], BLUE)?;
        Ok("drawn")
    });

    assert_eq!(drawn, Ok("drawn"));
    assert_eq!(bitmap.pixel(0, 0), RED);
    assert_eq!(bitmap.pixel(39, 29), RED);
    assert_eq!((bitmap.pixel(9, 5), bitmap.pixel(10, 5)), (RED, BLUE));
    assert_eq!((bitmap.pixel(19, 14), bitmap.pixel(20, 14)), (BLUE, RED));
    assert_eq!((bitmap.pixel(10, 4), bitmap.pixel(10, 15)), (RED, RED));
}

#[test]
fn sizes_are_scaled_by_the_dpi() {
    let (surface, bitmap) = (Surface::new(144.0).unwrap(), Bitmap::new(40, 40));
    bitmap
        .draw(&surface, |frame| {
            clear(frame, RED);
            fill(frame, [10.0, 10.0, 20.0, 20.0], BLUE)
        })
        .unwrap();

    assert_eq!((bitmap.pixel(14, 15), bitmap.pixel(15, 15)), (RED, BLUE));
    assert_eq!((bitmap.pixel(29, 29), bitmap.pixel(30, 29)), (BLUE, RED));
}

#[test]
fn the_dpi_can_change_between_frames() {
    let (surface, bitmap) = (Surface::new(96.0).unwrap(), Bitmap::new(40, 40));
    let paint = |frame: &Frame| {
        clear(frame, RED);
        fill(frame, [10.0, 10.0, 20.0, 20.0], BLUE)
    };
    bitmap.draw(&surface, paint).unwrap();
    assert_eq!((bitmap.pixel(10, 10), bitmap.pixel(29, 29)), (BLUE, RED));

    surface.set_dpi(144.0).unwrap();
    bitmap.draw(&surface, paint).unwrap();
    assert_eq!((bitmap.pixel(14, 15), bitmap.pixel(15, 15)), (RED, BLUE));
    assert_eq!((bitmap.pixel(29, 29), bitmap.pixel(30, 29)), (BLUE, RED));
}

#[test]
fn a_dpi_set_while_painting_waits_for_the_next_frame() {
    let (surface, bitmap) = (Surface::new(96.0).unwrap(), Bitmap::new(40, 40));
    let paint = |frame: &Frame| {
        clear(frame, RED);
        surface.set_dpi(144.0)?;
        fill(frame, [10.0, 10.0, 20.0, 20.0], BLUE)
    };
    bitmap.draw(&surface, paint).unwrap();
    assert_eq!((bitmap.pixel(10, 10), bitmap.pixel(25, 25)), (BLUE, RED));

    bitmap.draw(&surface, paint).unwrap();
    assert_eq!((bitmap.pixel(10, 10), bitmap.pixel(25, 25)), (RED, BLUE));
}

#[test]
fn a_failed_frame_does_not_break_the_next_one() {
    let (surface, bitmap) = (Surface::new(96.0).unwrap(), Bitmap::new(8, 8));
    let failed: Result<()> = bitmap.draw(&surface, |frame| {
        clear(frame, RED);
        Err(Error::from(E_FAIL))
    });
    assert_eq!(failed.unwrap_err().code(), E_FAIL);

    bitmap
        .draw(&surface, |frame| {
            clear(frame, BLUE);
            Ok(())
        })
        .unwrap();
    assert_eq!(bitmap.pixel(4, 4), BLUE);
}

#[test]
fn one_surface_draws_bitmaps_of_different_sizes() {
    let surface = Surface::new(96.0).unwrap();
    for side in [4, 50, 7] {
        let bitmap = Bitmap::new(side, side);
        bitmap
            .draw(&surface, |frame| {
                clear(frame, BLUE);
                Ok(())
            })
            .unwrap();
        assert_eq!(bitmap.pixel(side - 1, side - 1), BLUE);
    }
}

#[test]
fn a_dpi_that_makes_no_sense_is_refused() {
    for dpi in [0.0, -96.0, f32::NAN, f32::INFINITY] {
        let refused = Surface::new(dpi).err().map(|e| e.code());
        assert_eq!(refused, Some(E_INVALIDARG), "{dpi}");
    }

    let (surface, bitmap) = (Surface::new(144.0).unwrap(), Bitmap::new(40, 40));
    for dpi in [0.0, -96.0, f32::NAN, f32::INFINITY] {
        let refused = surface.set_dpi(dpi).err().map(|e| e.code());
        assert_eq!(refused, Some(E_INVALIDARG), "{dpi}");
    }
    let still_144 = |frame: &Frame| {
        clear(frame, RED);
        fill(frame, [10.0, 10.0, 20.0, 20.0], BLUE)
    };
    bitmap.draw(&surface, still_144).unwrap();
    assert_eq!((bitmap.pixel(14, 15), bitmap.pixel(15, 15)), (RED, BLUE));
}

#[test]
fn a_size_windows_cannot_hold_is_refused() {
    let (surface, bitmap) = (Surface::new(96.0).unwrap(), Bitmap::new(4, 4));
    for (width, height) in [(u32::MAX, 4), (4, u32::MAX)] {
        let refused = surface.draw(bitmap.dc.0, width, height, |_| -> Result<()> {
            panic!("must not paint")
        });
        assert_eq!(refused.unwrap_err().code(), E_INVALIDARG);
    }
}

#[test]
fn a_minimized_window_has_nothing_to_draw_but_is_no_error() {
    let (surface, bitmap) = (Surface::new(96.0).unwrap(), Bitmap::new(4, 4));
    let paint = |rgb| {
        move |frame: &Frame| {
            clear(frame, rgb);
            Ok(())
        }
    };
    bitmap.draw(&surface, paint(BLUE)).unwrap();
    let drawn = surface.draw(bitmap.dc.0, 0, 0, paint(RED));
    assert_eq!(drawn, Ok(()));
    assert_eq!(bitmap.pixel(0, 0), BLUE);
}

#[test]
fn a_bad_dc_is_an_error() {
    let surface = Surface::new(96.0).unwrap();
    let refused = surface.draw(null_mut(), 4, 4, |_| -> Result<()> {
        panic!("must not paint")
    });
    assert_eq!(refused.unwrap_err().code(), E_INVALIDARG);
}

#[test]
fn frames_are_drawn_on_the_cpu() {
    let (surface, bitmap) = (Surface::new(96.0).unwrap(), Bitmap::new(4, 4));
    bitmap.draw(&surface, |_| Ok(())).unwrap();
    // The CPU rasterizer. With a GPU, the default mode loads the graphics driver instead; without
    // one it falls back to this too, so only a machine with a GPU can catch a mistake here.
    let warp = unsafe { GetModuleHandleW(w!("d3d10warp.dll")) };
    assert!(warp.is_ok());
}

#[test]
fn a_lost_target_is_rebuilt_and_the_frame_painted_again() {
    let (surface, bitmap) = (Surface::new(96.0).unwrap(), Bitmap::new(40, 40));
    surface.set_dpi(144.0).unwrap();
    // kept alive, so a new target can't get the same address
    let mut targets: Vec<ID2D1DCRenderTarget> = Vec::new();
    let drawn = bitmap.draw(&surface, |frame| {
        targets.push(frame.as_interface::<ID2D1DCRenderTarget>().clone());
        clear(frame, RED);
        if targets.len() == 1 {
            return Err(Error::from(D2DERR_RECREATE_TARGET));
        }
        fill(frame, [10.0, 10.0, 20.0, 20.0], BLUE)
    });

    assert_eq!(drawn, Ok(()));
    assert_eq!(targets.len(), 2);
    assert_ne!(targets[0], targets[1]);
    // the new target has the DPI of the old one
    assert_eq!((bitmap.pixel(14, 15), bitmap.pixel(15, 15)), (RED, BLUE));

    bitmap
        .draw(&surface, |frame| {
            targets.push(frame.as_interface::<ID2D1DCRenderTarget>().clone());
            Ok(())
        })
        .unwrap();
    assert_eq!(targets[1], targets[2]);
}

#[test]
fn a_target_lost_twice_in_a_row_is_an_error() {
    let (surface, bitmap) = (Surface::new(96.0).unwrap(), Bitmap::new(4, 4));
    let mut runs = 0;
    let lost: Result<()> = bitmap.draw(&surface, |_| {
        runs += 1;
        Err(Error::from(D2DERR_RECREATE_TARGET))
    });
    assert_eq!(lost.unwrap_err().code(), D2DERR_RECREATE_TARGET);
    assert_eq!(runs, 2);
}

#[test]
fn any_other_error_is_not_painted_again() {
    let (surface, bitmap) = (Surface::new(96.0).unwrap(), Bitmap::new(4, 4));
    let mut runs = 0;
    let failed: Result<()> = bitmap.draw(&surface, |_| {
        runs += 1;
        Err(Error::from(E_FAIL))
    });
    assert_eq!(failed.unwrap_err().code(), E_FAIL);
    assert_eq!(runs, 1);
}

#[test]
fn a_dropped_surface_frees_its_target() {
    let surface = Surface::new(96.0).unwrap();
    let target = Bitmap::new(10, 10)
        .draw(&surface, |frame| {
            Ok(frame.as_interface::<ID2D1DCRenderTarget>().clone())
        })
        .unwrap();
    drop(surface);

    let target: IUnknown = target.into();
    let owners = unsafe {
        (target.vtable().AddRef)(target.as_raw());
        (target.vtable().Release)(target.as_raw())
    };
    assert_eq!(owners, 1, "only this test should still hold it");
}

#[test]
fn drawing_inside_a_frame_is_an_error_but_not_a_panic() {
    let (surface, bitmap) = (Surface::new(96.0).unwrap(), Bitmap::new(4, 4));
    let outer = bitmap.draw(&surface, |frame| {
        clear(frame, BLUE);
        surface.set_dpi(120.0)?;
        let inner = bitmap.draw(&surface, |_| Ok(()));
        assert!(inner.is_err());
        Ok(())
    });
    assert_eq!(outer, Ok(()));
    assert_eq!(bitmap.pixel(2, 2), BLUE);
}

#[test]
fn a_frame_starts_with_a_clean_drawing_state() {
    let (surface, bitmap) = (Surface::new(96.0).unwrap(), Bitmap::new(40, 40));
    let failed: Result<()> = bitmap.draw(&surface, |frame| {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        unsafe {
            target.SetTransform(&Matrix3x2::translation(20.0, 20.0));
            target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_ALIASED);
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }
        Err(Error::from(E_FAIL))
    });
    assert_eq!(failed.unwrap_err().code(), E_FAIL);

    bitmap
        .draw(&surface, |frame| {
            let target: &ID2D1DCRenderTarget = frame.as_interface();
            unsafe {
                assert_eq!(target.GetAntialiasMode(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                assert_eq!(
                    target.GetTextAntialiasMode(),
                    D2D1_TEXT_ANTIALIAS_MODE_DEFAULT
                );
            }
            clear(frame, RED);
            fill(frame, [0.0, 0.0, 10.0, 10.0], BLUE)
        })
        .unwrap();
    assert_eq!((bitmap.pixel(0, 0), bitmap.pixel(25, 25)), (BLUE, RED));
}

#[test]
fn a_clip_left_open_does_not_reach_the_next_frame() {
    let (surface, bitmap) = (Surface::new(96.0).unwrap(), Bitmap::new(40, 40));
    let clipped = bitmap.draw(&surface, |frame| {
        let target: &ID2D1DCRenderTarget = frame.as_interface();
        let corner = D2D_RECT_F {
            left: 0.0,
            top: 0.0,
            right: 5.0,
            bottom: 5.0,
        };
        unsafe { target.PushAxisAlignedClip(&corner, D2D1_ANTIALIAS_MODE_ALIASED) };
        Ok(())
    });
    assert!(clipped.is_err());

    bitmap
        .draw(&surface, |frame| {
            clear(frame, BLUE);
            Ok(())
        })
        .unwrap();
    assert_eq!(bitmap.pixel(30, 30), BLUE);
}

#[test]
fn a_panic_while_painting_does_not_break_the_next_frame() {
    let (surface, bitmap) = (Surface::new(96.0).unwrap(), Bitmap::new(8, 8));
    let panicked = catch_unwind(AssertUnwindSafe(|| {
        bitmap.draw(&surface, |_| -> Result<()> { panic!("on purpose") })
    }));
    assert!(panicked.is_err());

    bitmap
        .draw(&surface, |frame| {
            clear(frame, BLUE);
            Ok(())
        })
        .unwrap();
    assert_eq!(bitmap.pixel(4, 4), BLUE);
}

#[test]
fn a_part_looks_like_the_same_part_of_a_whole_frame() {
    for dpi in [96.0, 120.0, 144.0, 192.0] {
        let surface = Surface::new(dpi).unwrap();
        let (whole, parts) = (Bitmap::new(120, 90), Bitmap::new(120, 90));
        let paint = |frame: &Frame| {
            clear(frame, RED);
            fill(frame, [10.3, 5.0, 40.7, 33.4], BLUE)
        };
        whole.draw(&surface, paint).unwrap();
        let black = |frame: &Frame| fill(frame, [0.0, 0.0, 120.0, 90.0], 0);
        parts.draw(&surface, black).unwrap();
        let [left, top, right, bottom] = [7, 13, 51, 48];
        surface
            .draw_part(parts.dc.0, [left, top, right, bottom], |frame| {
                assert_eq!(frame.part(), Some([left, top, right, bottom]));
                paint(frame)
            })
            .unwrap();
        for (at, (whole, part)) in whole.pixels().iter().zip(parts.pixels()).enumerate() {
            let (x, y) = (at as i32 % 120, at as i32 / 120);
            let is_in = (left..right).contains(&x) && (top..bottom).contains(&y);
            assert_eq!(part, if is_in { *whole } else { 0 }, "{x} {y} at {dpi}");
        }
        // the next whole frame has no trace of it
        parts
            .draw(&surface, |frame| {
                assert_eq!(frame.part(), None);
                paint(frame)
            })
            .unwrap();
        assert!(parts.pixels() == whole.pixels());
    }
}

#[test]
fn an_empty_part_is_refused() {
    let (surface, bitmap) = (Surface::new(96.0).unwrap(), Bitmap::new(20, 20));
    for part in [[5, 5, 5, 9], [5, 9, 9, 9], [9, 5, 5, 9]] {
        let drawn = surface.draw_part(bitmap.dc.0, part, |_| Ok(()));
        assert_eq!(drawn.unwrap_err().code(), E_INVALIDARG, "{part:?}");
    }
}
