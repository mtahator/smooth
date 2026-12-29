//! A screen that looks switched off while the computer goes on working. The screen is not really
//! turned off: on a computer with Modern Standby that would pause the programs that are running.
//! It closes like the iris of a camera onto the pointer, and opens again from where the pointer is.
use crate::{power, util};
use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::*;

/// How long after it is asked for before a key or the mouse ends it, so that the click or the
/// Enter that asked, and the hand leaving the mouse, do not.
const GRACE: u32 = 1500;

/// The width of the soft edge of the iris, in pixels, and how long it takes to close and to open.
const SOFT: f32 = 220.0;
const CLOSING: f32 = 750.0;
const OPENING: f32 = 600.0;

static SHOWN: AtomicBool = AtomicBool::new(false);

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_SETCURSOR {
        SetCursor(None);
        return LRESULT(1);
    }
    DefWindowProcW(h, m, w, l)
}

/// When a key or the mouse was last touched.
fn touched() -> u32 {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe { _ = GetLastInputInfo(&mut i) };
    i.dwTime
}

/// Is the black screen up?
pub fn shown() -> bool {
    SHOWN.load(Ordering::SeqCst)
}

/// Cover every screen with black, turned down as far as it goes, until a key or the mouse.
pub fn show() {
    if SHOWN.swap(true, Ordering::SeqCst) {
        return;
    }
    util::thread("blackout", || unsafe {
        cover();
        SHOWN.store(false, Ordering::SeqCst);
    });
}

/// Fill one row of black: clear within `radius` of the centre, opaque beyond the soft edge.
/// `dy` is how far the row is from the centre, `cx` the column of the centre.
fn row(line: &mut [u32], cx: f32, dy: f32, radius: f32) {
    let w = line.len();
    let outer = radius + SOFT;
    line.fill(0xFF00_0000);
    if radius <= -SOFT || dy.abs() >= outer {
        return;
    }
    // Only the columns under the circle differ from black.
    let half = (outer * outer - dy * dy).sqrt();
    let from = ((cx - half).floor().max(0.0) as usize).min(w);
    let to = ((cx + half).ceil().max(0.0) as usize).min(w);
    for (x, p) in line[from..to].iter_mut().enumerate() {
        let dx = (from + x) as f32 - cx;
        let t = (((dx * dx + dy * dy).sqrt() - radius) / SOFT).clamp(0.0, 1.0);
        // Black, premultiplied: only its strength is written.
        *p = ((t * t * (3.0 - 2.0 * t) * 255.0) as u32) << 24;
    }
}

/// One screen's cover, and the picture it is drawn from.
struct Cover {
    hwnd: HWND,
    at: POINT,
    size: SIZE,
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u32,
}

impl Cover {
    unsafe fn new(class: windows::core::PCWSTR, module: windows::Win32::Foundation::HMODULE, m: &util::Monitor) -> Option<Cover> {
        let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: m.w, biHeight: -m.h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &BITMAPINFO { bmiHeader: head, ..Default::default() }, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let dc = CreateCompatibleDC(None);
        SelectObject(dc, bitmap.into());
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED;
        let Ok(hwnd) = CreateWindowExW(style, class, w!(""), WS_POPUP, m.x, m.y, m.w, m.h, None, None, Some(module.into()), None) else {
            _ = DeleteDC(dc);
            _ = DeleteObject(bitmap.into());
            return None;
        };
        Some(Cover { hwnd, at: POINT { x: m.x, y: m.y }, size: SIZE { cx: m.w, cy: m.h }, dc, bitmap, bits: bits.cast() })
    }

    /// Draw the iris around `eye`, a point of the desktop.
    unsafe fn paint(&self, eye: POINT, radius: f32) {
        let (w, h) = (self.size.cx as usize, self.size.cy as usize);
        let all = std::slice::from_raw_parts_mut(self.bits, w * h);
        let (cx, cy) = ((eye.x - self.at.x) as f32, (eye.y - self.at.y) as f32);
        for (y, line) in all.chunks_exact_mut(w).enumerate() {
            row(line, cx, y as f32 - cy, radius);
        }
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        _ = UpdateLayeredWindow(self.hwnd, None, Some(&self.at), Some(&self.size), Some(self.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
    }

    /// How far from `eye` the farthest corner of this screen is.
    fn reach(&self, eye: POINT) -> f32 {
        let far = |e: i32, from: i32, len: i32| (e - from).abs().max((e - from - len).abs()) as f32;
        far(eye.x, self.at.x, self.size.cx).hypot(far(eye.y, self.at.y, self.size.cy))
    }

    unsafe fn gone(self) {
        _ = DestroyWindow(self.hwnd);
        _ = DeleteDC(self.dc);
        _ = DeleteObject(self.bitmap.into());
    }
}

unsafe fn pump() {
    let mut msg = MSG::default();
    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
        DispatchMessageW(&msg);
    }
}

/// Run the iris for so long, a frame with every one the desktop shows. `at` gives, for how far
/// along it is (0–1), how much of the way from closed to open the iris is.
unsafe fn animate(covers: &[Cover], eye: POINT, ms: f32, open: impl Fn(f32) -> f32) {
    let far = covers.iter().map(|c| c.reach(eye)).fold(0.0, f32::max);
    let started = std::time::Instant::now();
    loop {
        let t = (started.elapsed().as_secs_f32() * 1000.0 / ms).min(1.0);
        // From just shut, soft edge and all, to past the farthest corner.
        let radius = -SOFT + (far + SOFT) * open(t);
        for c in covers {
            c.paint(eye, radius);
        }
        pump();
        if t >= 1.0 {
            break;
        }
        _ = DwmFlush();
    }
}

fn pointer() -> POINT {
    let mut p = POINT::default();
    unsafe { _ = GetCursorPos(&mut p) };
    p
}

unsafe fn cover() {
    let Ok(module) = GetModuleHandleW(None) else { return };
    let class = w!("SmoothBlackout");
    // Fails the second time, when the class is there already.
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: module.into(), lpszClassName: class, ..Default::default() });
    let monitors = util::monitors();
    let covers: Vec<Cover> = monitors.iter().filter_map(|m| Cover::new(class, module, m)).collect();
    let Some(first) = covers.first() else { return };
    for c in &covers {
        _ = ShowWindow(c.hwnd, SW_SHOWNOACTIVATE);
    }
    // With the keys here, the one that ends it is not typed into a program behind.
    _ = SetForegroundWindow(first.hwnd);
    util::stay_awake(Some(true));
    // Slow to start and to settle, quick in between.
    animate(&covers, pointer(), CLOSING, |t| 1.0 - t * t * (3.0 - 2.0 * t));
    let ids: Vec<isize> = monitors.iter().map(|m| m.id).collect();
    let before = power::levels(&ids);
    for (m, _) in &before {
        power::set_level(*m, 0.0);
    }
    // A key or the mouse from now on, but not the hand just leaving it.
    let start = GetTickCount();
    let mut earliest = start.wrapping_add(GRACE.saturating_sub(CLOSING as u32));
    if (touched().wrapping_sub(earliest) as i32) > 0 {
        earliest = touched();
    }
    while (touched().wrapping_sub(earliest) as i32) <= 0 {
        pump();
        // Above whatever has come up since.
        for c in &covers {
            _ = SetWindowPos(c.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        _ = MsgWaitForMultipleObjects(None, false, 50, QS_ALLINPUT);
    }
    for (m, level) in before {
        power::set_level(m, level);
    }
    // Quick to answer, slow to finish.
    animate(&covers, pointer(), OPENING, |t| 1.0 - (1.0 - t).powi(3));
    for c in covers {
        c.gone();
    }
    util::stay_awake(None);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_iris_is_clear_inside_and_black_outside() {
        let mut line = vec![0u32; 1000];
        row(&mut line, 500.0, 0.0, 100.0);
        assert_eq!(line[500], 0);
        assert_eq!(line[0], 0xFF00_0000);
        let edge = line[500 + 100 + SOFT as usize / 2] >> 24;
        assert!((100..155).contains(&edge), "{edge}");
        row(&mut line, 500.0, 0.0, -SOFT);
        assert!(line.iter().all(|p| *p == 0xFF00_0000));
        // A centre off this screen.
        row(&mut line, -5000.0, 40.0, 100.0);
        assert!(line.iter().all(|p| *p == 0xFF00_0000));
    }
}
