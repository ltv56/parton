//! Draws every kind of thing the first apps draw twice: through Parton, and with Direct2D set up by
//! hand the way those apps do it. All pixels must match. No picture is stored, so the fonts of the
//! machine don't matter.

use windows::Foundation::Numerics::{Matrix3x2, Vector2};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE, D2D1_ALPHA_MODE_IGNORE, D2D1_ALPHA_MODE_PREMULTIPLIED,
    D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES,
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_DRAW_TEXT_OPTIONS_NONE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE,
    D2D1_TEXT_ANTIALIAS_MODE_DEFAULT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory,
    ID2D1Bitmap, ID2D1DCRenderTarget, ID2D1Factory, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER,
    DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
    IDWriteTextLayout,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::{PCWSTR, Result, w};
use windows_text::{
    FontWeight, ParagraphAlignment, TextAlignment, TextFormat, TextLayout, Trimming, WordWrapping,
};

use crate::layered::Canvas;
use crate::{LayeredSurface, Surface};

/// The size of every drawing, in units of 1/96 inch.
const WIDTH: f32 = 200.0;
const HEIGHT: f32 = 100.0;

type Paint = fn(&Pen) -> Result<()>;

struct Pen<'a> {
    target: &'a ID2D1DCRenderTarget,
    dwrite: IDWriteFactory,
}

#[test]
fn an_ordinary_window_looks_as_drawn_by_hand() {
    compare::<Paint, _>(
        &[
            ("boxes", boxes),
            ("wrapped text", wrapped_text),
            ("cut text", cut_text),
            ("emoji", emoji),
            ("button", button),
            ("soft clip", soft_clip),
        ],
        Surface::new,
        on_surface,
        |dpi, paint| {
            Ok(opaque(by_hand(
                D2D1_ALPHA_MODE_IGNORE,
                D2D1_TEXT_ANTIALIAS_MODE_DEFAULT,
                dpi,
                paint,
            )?))
        },
    );
}

/// The app that draws pictures sets up an ordinary window for transparency. That only changes its
/// text, from ClearType to grayscale, so on a `Surface` it has to ask for grayscale itself.
#[test]
fn a_window_with_pictures_looks_as_drawn_by_hand() {
    compare::<Paint, _>(
        &[
            ("blurred backdrop", blurred_backdrop),
            ("cropped picture", cropped_picture),
            ("clipped text", clipped_text),
        ],
        Surface::new,
        |surface, dpi, paint| {
            surface.set_dpi(dpi)?;
            let canvas = canvas(dpi);
            let (width, height) = pixel_size(dpi);
            surface.draw(canvas.dc.0, width, height, |frame| {
                let target: &ID2D1DCRenderTarget = frame.as_interface();
                unsafe { target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE) };
                paint(&Pen::new(target)?)
            })?;
            Ok(opaque(canvas.pixels()))
        },
        |dpi, paint| {
            Ok(opaque(by_hand(
                D2D1_ALPHA_MODE_PREMULTIPLIED,
                D2D1_TEXT_ANTIALIAS_MODE_DEFAULT,
                dpi,
                paint,
            )?))
        },
    );
}

/// The apps ask for grayscale text here. `LayeredSurface` has it without asking.
#[test]
fn a_layered_window_looks_as_drawn_by_hand() {
    compare::<Paint, _>(
        &[
            ("card", card),
            ("coloured syllables", coloured_syllables),
            ("icon button", icon_button),
            ("italic text", italic_text),
            ("scrolled text", scrolled_text),
            ("shaded card", shaded_card),
        ],
        LayeredSurface::new,
        |surface, dpi, paint| {
            surface.set_dpi(dpi)?;
            let canvas = canvas(dpi);
            surface.paint(&canvas, |frame| paint(&Pen::new(frame.as_interface())?))?;
            Ok(canvas.pixels())
        },
        |dpi, paint| {
            by_hand(
                D2D1_ALPHA_MODE_PREMULTIPLIED,
                D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
                dpi,
                paint,
            )
        },
    );
}

/// The apps make their own text formats and layouts. The `windows-text` crate can take that over: the
/// second painter of every pair draws the same text with it.
#[test]
fn text_from_windows_text_looks_as_made_by_hand() {
    compare::<(Paint, Paint), _>(
        &[
            ("wrapped text", (wrapped_text, wrapped_text_crate)),
            ("cut text", (cut_text, cut_text_crate)),
            ("button", (button, button_crate)),
            ("marked word", (marked_word, marked_word_crate)),
        ],
        Surface::new,
        |surface, dpi, (_, with_crate)| on_surface(surface, dpi, with_crate),
        |dpi, (by_hand_paint, _)| {
            Ok(opaque(by_hand(
                D2D1_ALPHA_MODE_IGNORE,
                D2D1_TEXT_ANTIALIAS_MODE_DEFAULT,
                dpi,
                by_hand_paint,
            )?))
        },
    );
}

#[test]
fn windows_text_measures_as_done_by_hand() {
    let surface = Surface::new(96.0).unwrap();
    on_surface(&surface, 96.0, |pen| {
        let by_hand = pen.format(w!("Segoe UI"), 14.5)?;
        let with_crate = format("Segoe UI", 14.5);
        for text in ["", "ok  ", "Tiếng Việt, 学习 và 📚", &"dài ".repeat(40)] {
            let mut want = DWRITE_TEXT_METRICS::default();
            unsafe { pen.layout(text, &by_hand, 180.0)?.GetMetrics(&mut want)? };
            let seen = TextLayout::new(text, &with_crate, 180.0, 1000.0).metrics();
            assert_eq!(
                (seen.width_including_trailing_whitespace, seen.height),
                (want.widthIncludingTrailingWhitespace, want.height),
                "{text:?}",
            );
        }
        Ok(())
    })
    .unwrap();
}

/// Parton has to use one surface for all drawings at all DPIs, so anything a frame leaves behind
/// shows up in the next one.
///
/// A Windows that has just started can change a few pixels of a letter after drawing it some times.
/// A surface that lives on keeps the old letter, and one made by hand would too. So draw everything
/// by hand before and after Parton, and start over with a new surface only when those two differ.
fn compare<T: Copy, S>(
    drawings: &[(&str, T)],
    new_surface: impl Fn(f32) -> Result<S>,
    parton: impl Fn(&S, f32, T) -> Result<Vec<u32>>,
    by_hand: impl Fn(f32, T) -> Result<Vec<u32>>,
) {
    let cases: Vec<(f32, &str, T)> = [96.0, 120.0, 144.0, 192.0]
        .into_iter()
        .flat_map(|dpi| {
            drawings
                .iter()
                .map(move |&(name, paint)| (dpi, name, paint))
        })
        .collect();
    let all_by_hand = || -> Vec<Vec<u32>> {
        let draw = |&(dpi, _, paint): &(f32, &str, T)| by_hand(dpi, paint).unwrap();
        cases.iter().map(draw).collect()
    };
    let (all_seen, all_wanted) = (0..5)
        .find_map(|_| {
            let wanted = all_by_hand();
            let surface = new_surface(96.0).unwrap();
            let draw = |&(dpi, _, paint): &(f32, &str, T)| parton(&surface, dpi, paint).unwrap();
            let seen: Vec<Vec<u32>> = cases.iter().map(draw).collect();
            (all_by_hand() == wanted).then_some((seen, wanted))
        })
        .expect("drawn by hand it never looks the same twice");

    for (&(dpi, name, _), (seen, want)) in cases.iter().zip(all_seen.iter().zip(&all_wanted)) {
        assert_eq!(seen.len(), want.len());
        assert!(want.iter().any(|&p| p != want[0]), "{name}: nothing drawn");

        let wrong: Vec<usize> = (0..want.len()).filter(|&i| seen[i] != want[i]).collect();
        if let Some(&first) = wrong.first() {
            let width = pixel_size(dpi).0 as usize;
            panic!(
                "{name} at {dpi} DPI: {} pixels differ, first at ({}, {}): {:08x}, want {:08x}",
                wrong.len(),
                first % width,
                first / width,
                seen[first],
                want[first],
            );
        }
    }
}

fn on_surface(surface: &Surface, dpi: f32, paint: Paint) -> Result<Vec<u32>> {
    surface.set_dpi(dpi)?;
    let canvas = canvas(dpi);
    let (width, height) = pixel_size(dpi);
    surface.draw(canvas.dc.0, width, height, |frame| {
        paint(&Pen::new(frame.as_interface())?)
    })?;
    Ok(opaque(canvas.pixels()))
}

/// One frame the way the apps draw it, on a target of its own.
fn by_hand(
    alpha: D2D1_ALPHA_MODE,
    text: D2D1_TEXT_ANTIALIAS_MODE,
    dpi: f32,
    paint: Paint,
) -> Result<Vec<u32>> {
    let canvas = canvas(dpi);
    let (width, height) = pixel_size(dpi);
    let area = RECT {
        left: 0,
        top: 0,
        right: width as i32,
        bottom: height as i32,
    };
    unsafe {
        let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: alpha,
            },
            dpiX: dpi,
            dpiY: dpi,
            ..Default::default()
        })?;
        target.SetTextAntialiasMode(text);
        target.BindDC(canvas.dc, &area)?;
        target.BeginDraw();
        // GDI does not promise that a new bitmap is empty
        target.Clear(None);
        paint(&Pen::new(&target)?)?;
        target.EndDraw(None, None)?;
    }
    Ok(canvas.pixels())
}

fn canvas(dpi: f32) -> Canvas {
    Canvas::new(pixel_size(dpi)).unwrap()
}

fn pixel_size(dpi: f32) -> (u32, u32) {
    let pixels = |side: f32| (side * dpi / 96.0).ceil() as u32;
    (pixels(WIDTH), pixels(HEIGHT))
}

/// Drops the alpha, which means nothing in an opaque frame.
fn opaque(pixels: Vec<u32>) -> Vec<u32> {
    pixels.into_iter().map(|p| p & 0xFFFFFF).collect()
}

fn boxes(pen: &Pen) -> Result<()> {
    pen.clear(0xFF16171A);
    pen.round([10.0, 10.0, 150.0, 60.0], 9.0, 0xFF24262B)?;
    pen.outline([10.0, 10.0, 150.0, 60.0], 9.0, 0xFF3A3D44)?;
    // off the pixel grid at every DPI, over the other box
    pen.round([100.3, 40.7, 180.2, 90.1], 6.0, 0xFF8FB996)?;
    pen.fill([190.0, 12.5, 193.0, 70.0], 0x40FFFFFF)
}

const SENTENCE: &str = "Nghĩa của từ: học tập, 学习 (xuéxí), được ngắt thành nhiều dòng.";
const LABEL: &str = "A label that is too long for its row";
const BUTTON: [f32; 4] = [30.0, 30.0, 170.0, 64.0];

fn wrapped_text(pen: &Pen) -> Result<()> {
    pen.clear(0xFF16171A);
    let format = pen.format(w!("Segoe UI"), 14.5)?;
    let layout = pen.layout(SENTENCE, &format, WIDTH - 20.0)?;
    pen.text(&layout, 10.0, 6.5, 0xFFE6E4DE)
}

fn cut_text(pen: &Pen) -> Result<()> {
    pen.clear(0xFF16171A);
    let format = pen.one_line(w!("Segoe UI"), 13.0)?;
    let layout = pen.layout(LABEL, &format, 120.0)?;
    pen.text(&layout, 10.0, 20.0, 0xFFE6E4DE)
}

fn emoji(pen: &Pen) -> Result<()> {
    pen.clear(0xFF16171A);
    let format = pen.format(w!("Segoe UI"), 24.0)?;
    let layout = pen.layout("📚 🎵 ok", &format, WIDTH)?;
    pen.text(&layout, 10.0, 20.0, 0xFFE6E4DE)
}

fn button(pen: &Pen) -> Result<()> {
    pen.clear(0xFF16171A);
    let [left, top, right, bottom] = BUTTON;
    pen.round(BUTTON, 9.0, 0xFF8FB996)?;
    let format = pen.format(w!("Segoe UI"), 13.5)?;
    unsafe {
        format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        let layout = pen.layout("Bắt đầu", &format, right - left)?;
        layout.SetMaxHeight(bottom - top)?;
        pen.text(&layout, left, top, 0xFF16171A)
    }
}

/// One word of a sentence, bold and in a colour of its own.
fn marked_word(pen: &Pen) -> Result<()> {
    pen.clear(0xFF16171A);
    let layout = pen.layout(&MARKED.concat(), &pen.format(w!("Segoe UI"), 14.0)?, 180.0)?;
    unsafe { layout.SetFontWeight(DWRITE_FONT_WEIGHT_SEMI_BOLD, marked_range())? };
    unsafe { layout.SetDrawingEffect(&pen.brush(0xFF8FB996)?, marked_range())? };
    pen.text(&layout, 10.0, 20.0, 0xFFE6E4DE)
}

/// The word in the middle is the marked one. The emoji is there because it has another length in
/// UTF-8 than in UTF-16.
const MARKED: [&str; 3] = ["📚 Tôi đang ", "học tập", " mỗi ngày."];

fn marked_range() -> DWRITE_TEXT_RANGE {
    let length = |text: &str| text.encode_utf16().count() as u32;
    DWRITE_TEXT_RANGE {
        startPosition: length(MARKED[0]),
        length: length(MARKED[1]),
    }
}

/// The apps leave the language empty. The crate takes the one of the user, and on a Chinese Windows
/// that picks other glyphs.
fn format(font: &str, size: f32) -> TextFormat {
    TextFormat::new(font, size).with_locale("")
}

fn wrapped_text_crate(pen: &Pen) -> Result<()> {
    pen.clear(0xFF16171A);
    let layout = TextLayout::new(SENTENCE, &format("Segoe UI", 14.5), WIDTH - 20.0, 1000.0);
    pen.text(layout.as_interface(), 10.0, 6.5, 0xFFE6E4DE)
}

fn cut_text_crate(pen: &Pen) -> Result<()> {
    pen.clear(0xFF16171A);
    let format = format("Segoe UI", 13.0)
        .with_word_wrapping(WordWrapping::NoWrap)
        .with_trimming(Trimming::Character);
    let layout = TextLayout::new(LABEL, &format, 120.0, 1000.0);
    pen.text(layout.as_interface(), 10.0, 20.0, 0xFFE6E4DE)
}

fn button_crate(pen: &Pen) -> Result<()> {
    pen.clear(0xFF16171A);
    let [left, top, right, bottom] = BUTTON;
    pen.round(BUTTON, 9.0, 0xFF8FB996)?;
    let format = format("Segoe UI", 13.5)
        .with_alignment(TextAlignment::Center)
        .with_paragraph_alignment(ParagraphAlignment::Center);
    let layout = TextLayout::new("Bắt đầu", &format, right - left, bottom - top);
    pen.text(layout.as_interface(), left, top, 0xFF16171A)
}

fn marked_word_crate(pen: &Pen) -> Result<()> {
    pen.clear(0xFF16171A);
    let mut layout = TextLayout::new(&MARKED.concat(), &format("Segoe UI", 14.0), 180.0, 1000.0);
    let start = MARKED[0].len();
    layout.set_font_weight(start..start + MARKED[1].len(), FontWeight::SEMI_BOLD);
    let raw: &IDWriteTextLayout = layout.as_interface();
    unsafe { raw.SetDrawingEffect(&pen.brush(0xFF8FB996)?, marked_range())? };
    pen.text(raw, 10.0, 20.0, 0xFFE6E4DE)
}

/// A scrolled list, cut in the middle of a pixel.
fn soft_clip(pen: &Pen) -> Result<()> {
    pen.clear(0xFF16171A);
    let format = pen.format(w!("Segoe UI"), 13.0)?;
    let area = rect([10.0, 20.3, 150.0, 70.6]);
    unsafe {
        pen.target
            .PushAxisAlignedClip(&area, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE)
    };
    for row in 0..5 {
        let top = 8.0 + row as f32 * 18.0;
        pen.round([10.0, top, 180.0, top + 16.0], 4.0, 0xFF24262B)?;
        let layout = pen.layout("Hàng trong danh sách", &format, WIDTH)?;
        pen.text(&layout, 16.0, top, 0xFFE6E4DE)?;
    }
    unsafe { pen.target.PopAxisAlignedClip() };
    Ok(())
}

/// A few pixels stretched over the window, under a dark shade.
fn blurred_backdrop(pen: &Pen) -> Result<()> {
    pen.clear(0xFF16171A);
    let patches = pen.picture(3, 3)?;
    unsafe {
        pen.target.DrawBitmap(
            &patches,
            Some(&rect([0.0, 0.0, WIDTH, HEIGHT])),
            1.0,
            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            // from the middle of the outer pixels, so the edges do not fade out
            Some(&rect([0.5, 0.5, 2.5, 2.5])),
        )
    };
    pen.fill([0.0, 0.0, WIDTH, HEIGHT], 0x99101114)
}

/// The middle of a wide picture, with round corners.
fn cropped_picture(pen: &Pen) -> Result<()> {
    pen.clear(0xFF16171A);
    let picture = pen.picture(24, 16)?;
    let scale = 56.0 / 16.0;
    unsafe {
        let brush = pen.target.CreateBitmapBrush(&picture, None, None)?;
        brush.SetTransform(&Matrix3x2 {
            m11: scale,
            m12: 0.0,
            m21: 0.0,
            m22: scale,
            m31: 20.0 - 4.0 * scale,
            m32: 20.0,
        });
        pen.target
            .FillRoundedRectangle(&rounded([20.0, 20.0, 76.0, 76.0], 6.0), &brush);
    }
    Ok(())
}

fn clipped_text(pen: &Pen) -> Result<()> {
    pen.clear(0xFF16171A);
    let format = pen.one_line(w!("Segoe UI"), 16.0)?;
    let brush = pen.brush(0xCCE6E4DE)?;
    let text: Vec<u16> = "Một câu hát dài hơn cửa sổ".encode_utf16().collect();
    // lower than the text, which must be cut
    let area = rect([10.3, 20.0, 130.0, 34.5]);
    unsafe {
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        pen.target
            .PushAxisAlignedClip(&area, D2D1_ANTIALIAS_MODE_ALIASED);
        pen.target.DrawText(
            &text,
            &format,
            &area,
            &brush,
            D2D1_DRAW_TEXT_OPTIONS_NONE,
            DWRITE_MEASURING_MODE_NATURAL,
        );
        pen.target.PopAxisAlignedClip();
    }
    Ok(())
}

const CARD: [f32; 4] = [0.5, 0.5, WIDTH - 0.5, HEIGHT - 0.5];

fn card(pen: &Pen) -> Result<()> {
    pen.round(CARD, 12.0, 0xF0121316)?;
    pen.outline(CARD, 12.0, 0x1FFFFFFF)?;
    let brush = pen.brush(0x14FFFFFF)?;
    let end = |x| Vector2 { x, y: 40.0 };
    unsafe {
        pen.target
            .DrawLine(end(14.0), end(WIDTH - 14.0), &brush, 1.0, None)
    };
    Ok(())
}

/// One text in which some parts have a brush of their own.
fn coloured_syllables(pen: &Pen) -> Result<()> {
    pen.round(CARD, 12.0, 0x8C292929)?;
    let layout = pen.layout("xué xí 学习", &pen.format(w!("Consolas"), 18.0)?, WIDTH)?;
    for (start, length, argb) in [(0, 3, 0xFF6FA8DC), (4, 2, 0xD9E06666)] {
        let range = DWRITE_TEXT_RANGE {
            startPosition: start,
            length,
        };
        unsafe { layout.SetDrawingEffect(&pen.brush(argb)?, range)? };
    }
    pen.text(&layout, 14.0, 30.0, 0xFF8B8A86)
}

fn icon_button(pen: &Pen) -> Result<()> {
    pen.round([20.0, 20.0, 60.0, 44.0], 6.0, 0x0DFFFFFF)?;
    let speaker = pen.layout(
        "\u{e767}",
        &pen.format(w!("Segoe MDL2 Assets"), 12.0)?,
        40.0,
    )?;
    pen.text(&speaker, 34.0, 26.0, 0xFFC4C2BC)
}

fn italic_text(pen: &Pen) -> Result<()> {
    pen.round(CARD, 12.0, 0xF0121316)?;
    let text = "đang tra nghĩa…";
    let layout = pen.layout(text, &pen.format(w!("Georgia"), 16.0)?, WIDTH)?;
    let all = DWRITE_TEXT_RANGE {
        startPosition: 0,
        length: text.encode_utf16().count() as u32,
    };
    unsafe { layout.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, all)? };
    pen.text(&layout, 14.0, 30.0, 0xFFD4A66A)
}

/// Long text moved up behind a hard edge, with a scroll bar.
fn scrolled_text(pen: &Pen) -> Result<()> {
    pen.round(CARD, 12.0, 0xF0121316)?;
    let text = "Một định nghĩa dài phải cuộn mới đọc hết. ".repeat(4);
    let layout = pen.layout(&text, &pen.format(w!("Segoe UI"), 13.5)?, WIDTH - 28.0)?;
    unsafe {
        pen.target
            .PushAxisAlignedClip(&rect([0.0, 20.3, WIDTH, 80.6]), D2D1_ANTIALIAS_MODE_ALIASED);
        pen.text(&layout, 14.0, 20.3 - 11.7, 0xFFE6E4DE)?;
        pen.target.PopAxisAlignedClip();
    }
    pen.fill([WIDTH - 7.0, 30.0, WIDTH - 4.0, 50.2], 0x40FFFFFF)
}

/// A card that waits for a click: a shade over everything, a hint over the shade.
fn shaded_card(pen: &Pen) -> Result<()> {
    pen.round(CARD, 12.0, 0xF0121316)?;
    let format = pen.format(w!("Segoe UI"), 14.0)?;
    pen.text(
        &pen.layout("Từ vựng", &format, WIDTH)?,
        14.0,
        12.0,
        0xFFE6E4DE,
    )?;
    pen.round(CARD, 12.0, 0x61121316)?;
    pen.text(
        &pen.layout("Bấm để tiếp tục", &format, WIDTH)?,
        14.0,
        60.0,
        0xFFE6E4DE,
    )?;
    pen.outline(CARD, 12.0, 0x1FFFFFFF)
}

impl<'a> Pen<'a> {
    fn new(target: &'a ID2D1DCRenderTarget) -> Result<Self> {
        let dwrite = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        Ok(Self { target, dwrite })
    }

    fn clear(&self, argb: u32) {
        unsafe { self.target.Clear(Some(&color(argb))) };
    }

    fn brush(&self, argb: u32) -> Result<ID2D1SolidColorBrush> {
        unsafe { self.target.CreateSolidColorBrush(&color(argb), None) }
    }

    fn fill(&self, area: [f32; 4], argb: u32) -> Result<()> {
        let brush = self.brush(argb)?;
        unsafe { self.target.FillRectangle(&rect(area), &brush) };
        Ok(())
    }

    fn round(&self, area: [f32; 4], radius: f32, argb: u32) -> Result<()> {
        let brush = self.brush(argb)?;
        unsafe {
            self.target
                .FillRoundedRectangle(&rounded(area, radius), &brush)
        };
        Ok(())
    }

    fn outline(&self, area: [f32; 4], radius: f32, argb: u32) -> Result<()> {
        let brush = self.brush(argb)?;
        unsafe {
            self.target
                .DrawRoundedRectangle(&rounded(area, radius), &brush, 1.0, None)
        };
        Ok(())
    }

    /// A made-up picture in which no two pixels have the same colour.
    fn picture(&self, width: u32, height: u32) -> Result<ID2D1Bitmap> {
        let pixels: Vec<u32> = (0..width * height)
            .map(|i| {
                let (x, y) = (i % width, i / width);
                let (red, green) = (x * 255 / (width - 1), y * 255 / (height - 1));
                0xFF000000 | red << 16 | green << 8 | (255 - red)
            })
            .collect();
        let properties = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        unsafe {
            self.target.CreateBitmap(
                D2D_SIZE_U { width, height },
                Some(pixels.as_ptr().cast()),
                width * 4,
                &properties,
            )
        }
    }

    fn format(&self, font: PCWSTR, size: f32) -> Result<IDWriteTextFormat> {
        unsafe {
            self.dwrite.CreateTextFormat(
                font,
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!(""),
            )
        }
    }

    /// Text that ends with "…" when it is too long.
    fn one_line(&self, font: PCWSTR, size: f32) -> Result<IDWriteTextFormat> {
        let format = self.format(font, size)?;
        let trimming = DWRITE_TRIMMING {
            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
            ..Default::default()
        };
        unsafe {
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let ellipsis = self.dwrite.CreateEllipsisTrimmingSign(&format)?;
            format.SetTrimming(&trimming, &ellipsis)?;
        }
        Ok(format)
    }

    fn layout(
        &self,
        text: &str,
        format: &IDWriteTextFormat,
        width: f32,
    ) -> Result<IDWriteTextLayout> {
        let text: Vec<u16> = text.encode_utf16().collect();
        unsafe { self.dwrite.CreateTextLayout(&text, format, width, 1000.0) }
    }

    fn text(&self, layout: &IDWriteTextLayout, x: f32, y: f32, argb: u32) -> Result<()> {
        let brush = self.brush(argb)?;
        unsafe {
            self.target.DrawTextLayout(
                Vector2 { x, y },
                layout,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            )
        };
        Ok(())
    }
}

/// From 0xAARRGGBB.
fn color(argb: u32) -> D2D1_COLOR_F {
    let part = |shift: u32| ((argb >> shift) & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F {
        r: part(16),
        g: part(8),
        b: part(0),
        a: part(24),
    }
}

fn rect([left, top, right, bottom]: [f32; 4]) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}

fn rounded(area: [f32; 4], radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: rect(area),
        radiusX: radius,
        radiusY: radius,
    }
}
