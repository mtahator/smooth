//! Live glass: a thread of its own keeps a small blurred picture of what lies under each screen's
//! bar and panels. Reading waits for the next frame, so it must not happen where things move.
use crate::jobs::{Link, Msg};
use smooth_platform::backdrop::Grab;
use smooth_platform::image::Pixels;
use smooth_platform::util::thread;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A screen as id, x, y, width, height.
pub type Screen = (isize, i32, i32, i32, i32);
/// A place on a screen, in its own pixels: left, top, right, bottom.
pub type Part = (i32, i32, i32, i32);

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    /// Where each screen has glass: reading a whole large screen is far too much work.
    under: Mutex<HashMap<isize, Vec<Part>>>,
    /// 0–100.
    strength: AtomicU32,
}

/// The thread ends when this is dropped.
pub struct Live {
    pub screens: Vec<Screen>,
    shared: Arc<Shared>,
}

impl Live {
    pub fn start(link: &Link, screens: Vec<Screen>, strength: f32) -> Live {
        let shared = Arc::new(Shared::default());
        let live = Live { screens: screens.clone(), shared: shared.clone() };
        live.strength(strength);
        let link = link.clone();
        thread("glass", move || run(&link, &screens, &shared));
        live
    }
    pub fn strength(&self, v: f32) {
        self.shared.strength.store((v.clamp(0.0, 1.0) * 100.0).round() as u32, Relaxed);
    }
    /// Where a screen's glass is now. Nowhere means there is nothing to look under.
    pub fn look(&self, screen: isize, parts: Vec<Part>) {
        if let Ok(mut u) = self.shared.under.lock() {
            u.insert(screen, parts);
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.shared.stop.store(true, Relaxed);
    }
}

/// How many times smaller the picture is, and how far it is then smeared.
fn recipe(strength: f32) -> (i32, usize) {
    let shrink = if strength < 0.3 {
        4
    } else if strength < 0.75 {
        8
    } else {
        12
    };
    (shrink, (strength * 6.0).round() as usize)
}

/// Blur washes colours out; this puts some life back.
fn enrich(p: &mut Pixels) {
    for c in p.bgra.as_chunks_mut::<4>().0 {
        let grey = (c[0] as i32 * 18 + c[1] as i32 * 183 + c[2] as i32 * 55) >> 8;
        for v in &mut c[..3] {
            *v = (grey + (*v as i32 - grey) * 13 / 10).clamp(0, 255) as u8;
        }
    }
}

/// The place in the small picture, and the place on the screen it is read from, for one part that has
/// `reach` pixels of blur around it.
fn around(part: Part, reach: i32, shrink: i32, (w, h): (i32, i32)) -> Option<(Part, Part)> {
    let (l, t) = (((part.0 - reach) / shrink).clamp(0, w), ((part.1 - reach) / shrink).clamp(0, h));
    let (r, b) = (((part.2 + reach + shrink - 1) / shrink).clamp(0, w), ((part.3 + reach + shrink - 1) / shrink).clamp(0, h));
    (r > l && b > t).then(|| ((l, t, r - l, b - t), (l * shrink, t * shrink, (r - l) * shrink, (b - t) * shrink)))
}

struct Watched {
    screen: Screen,
    shrink: i32,
    radius: usize,
    grab: Option<Grab>,
    parts: Vec<Part>,
    last: Option<Pixels>,
}

impl Watched {
    /// A new picture, if what is under the glass has changed.
    fn look(&mut self) -> Option<Pixels> {
        let (_, x, y, width, height) = self.screen;
        let size = ((width / self.shrink).max(1), (height / self.shrink).max(1));
        // The first look takes everything, so that no corner of the picture is ever black.
        let whole = self.grab.is_none() || self.last.is_none();
        if self.grab.is_none() {
            self.grab = Grab::new(size.0 as u32, size.1 as u32);
        }
        let grab = self.grab.as_mut()?;
        if whole {
            if !grab.copy((x, y, width, height), (0, 0, size.0, size.1)) {
                return None;
            }
        } else {
            let reach = (self.radius as i32 * 3 + 1) * self.shrink;
            for part in &self.parts {
                let Some((to, from)) = around(*part, reach, self.shrink, size) else { continue };
                grab.copy((x + from.0, y + from.1, from.2, from.3), to);
            }
        }
        let now = grab.picture();
        if self.last.as_ref() == Some(&now) {
            return None;
        }
        let mut soft = now.clone();
        soft.blur(self.radius);
        enrich(&mut soft);
        self.last = Some(now);
        Some(soft)
    }
}

fn run(link: &Link, screens: &[Screen], shared: &Shared) {
    let mut watched: Vec<Watched> = screens.iter().map(|s| Watched { screen: *s, shrink: 0, radius: 0, grab: None, parts: vec![], last: None }).collect();
    let (mut still, mut tick) = (0u32, 0u32);
    while !shared.stop.load(Relaxed) {
        std::thread::sleep(Duration::from_millis(80));
        tick = tick.wrapping_add(1);
        let (shrink, radius) = recipe(shared.strength.load(Relaxed) as f32 / 100.0);
        let mut moved = false;
        for w in &mut watched {
            let parts = shared.under.lock().ok().and_then(|u| u.get(&w.screen.0).cloned()).unwrap_or_default();
            moved |= parts != w.parts;
            w.parts = parts;
            if (w.shrink, w.radius) != (shrink, radius) {
                (w.shrink, w.radius, w.grab, w.last) = (shrink, radius, None, None);
                moved = true;
            }
        }
        // Quick while something moves underneath, rarer when all is still.
        if !moved && still >= 8 && !tick.is_multiple_of(3) {
            continue;
        }
        let mut changed = false;
        for w in watched.iter_mut().filter(|w| !w.parts.is_empty()) {
            if let Some(p) = w.look() {
                changed = true;
                link.send(Msg::Backdrop(w.screen.0, p));
            }
        }
        still = if changed { 0 } else { still.saturating_add(1) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stronger_means_smaller_and_wider() {
        assert_eq!(recipe(0.0), (4, 0));
        assert_eq!(recipe(0.5), (8, 3));
        assert_eq!(recipe(1.0), (12, 6));
    }
    #[test]
    fn a_part_is_read_with_room_for_the_blur() {
        assert_eq!(around((100, 90, 200, 110), 20, 10, (50, 12)), Some(((8, 7, 14, 5), (80, 70, 140, 50))));
        assert_eq!(around((900, 0, 950, 10), 0, 10, (50, 12)), None);
    }
    #[test]
    fn grey_stays_grey() {
        let mut p = Pixels { w: 1, h: 1, bgra: vec![90, 90, 90, 255] };
        enrich(&mut p);
        assert_eq!(p.bgra, [90, 90, 90, 255]);
    }
}
