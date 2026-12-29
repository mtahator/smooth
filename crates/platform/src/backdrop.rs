//! What lies under our own windows, read small so it can be blurred. Used where Windows itself
//! blurs nothing behind a window.
use crate::image::Pixels;
use crate::util::hwnd;
use std::ffi::c_void;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE};

/// Leave a window of ours out of every picture of the screen, our own reads included. Without this
/// the glass would blur itself. Screenshots and screen sharing do not see it either.
pub fn hide_from_capture(window: isize, on: bool) -> bool {
    unsafe { SetWindowDisplayAffinity(hwnd(window), if on { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }).is_ok() }
}

/// One rectangle of the screen, shrunk into a picture of a fixed size. Belongs to the thread that made it.
pub struct Grab {
    screen: HDC,
    memory: HDC,
    bitmap: HBITMAP,
    bits: *mut u8,
    w: u32,
    h: u32,
}

impl Grab {
    pub fn new(w: u32, h: u32) -> Option<Grab> {
        unsafe {
            let screen = GetDC(None);
            let memory = CreateCompatibleDC(Some(screen));
            let info = BITMAPINFO {
                // A negative height: the first row is the top one.
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(h as i32), biPlanes: 1, biBitCount: 32, ..Default::default() },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(memory);
                ReleaseDC(None, screen);
                return None;
            };
            SelectObject(memory, bitmap.into());
            SetStretchBltMode(memory, HALFTONE);
            let _ = SetBrushOrgEx(memory, 0, 0, None);
            Some(Grab { screen, memory, bitmap, bits: bits.cast(), w, h })
        }
    }
    /// Shrink one rectangle of the screen into one place of the picture; the rest of it stays as it was.
    /// False while the screen cannot be read: it is locked, or a secure prompt is up.
    pub fn copy(&mut self, from: (i32, i32, i32, i32), to: (i32, i32, i32, i32)) -> bool {
        unsafe { StretchBlt(self.memory, to.0, to.1, to.2, to.3, Some(self.screen), from.0, from.1, from.2, from.3, SRCCOPY).as_bool() }
    }
    pub fn picture(&self) -> Pixels {
        unsafe {
            let _ = GdiFlush();
            let mut bgra = std::slice::from_raw_parts(self.bits, (self.w * self.h * 4) as usize).to_vec();
            bgra.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
            Pixels { w: self.w, h: self.h, bgra }
        }
    }
}

impl Drop for Grab {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.memory);
            let _ = DeleteObject(self.bitmap.into());
            ReleaseDC(None, self.screen);
        }
    }
}
