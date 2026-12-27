//! A bitmap in memory to draw on, for the tests of all crates here.

use std::ffi::c_void;
use std::ptr::null_mut;

use parton::{Frame, Surface};
use windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GdiFlush, HBITMAP, HDC, SelectObject,
};
use windows::core::Result;

pub struct Bitmap {
    pub dc: HDC,
    handle: HBITMAP,
    bits: *const u32,
    width: u32,
    height: u32,
}

impl Bitmap {
    pub fn new(width: u32, height: u32) -> Self {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                // negative: the first row is the top one
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = null_mut();
        unsafe {
            let dc = CreateCompatibleDC(None);
            let handle =
                CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            SelectObject(dc, handle.into());
            Self {
                dc,
                handle,
                bits: bits.cast(),
                width,
                height,
            }
        }
    }

    #[allow(dead_code, reason = "not every test needs it")]
    pub fn draw<R>(&self, surface: &Surface, paint: impl FnMut(&Frame) -> Result<R>) -> Result<R> {
        surface.draw(self.dc.0, self.width, self.height, paint)
    }

    #[allow(dead_code, reason = "not every test needs it")]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// All colours, row by row. Much faster than one by one.
    #[allow(dead_code, reason = "not every test needs it")]
    pub fn pixels(&self) -> Vec<u32> {
        let count = (self.width * self.height) as usize;
        unsafe {
            let _ = GdiFlush();
            let all = std::slice::from_raw_parts(self.bits, count).iter();
            all.map(|pixel| pixel & 0xFFFFFF).collect()
        }
    }

    /// The colour as 0xRRGGBB.
    #[allow(dead_code, reason = "not every test needs it")]
    pub fn pixel(&self, x: u32, y: u32) -> u32 {
        assert!(x < self.width && y < self.height);
        unsafe {
            let _ = GdiFlush();
            self.bits.add((y * self.width + x) as usize).read() & 0xFFFFFF
        }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.handle.into());
        }
    }
}
