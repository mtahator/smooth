//! The mouse and the keyboard.
use crate::acts::At;
use crate::app::{App, Tick};
use crate::overlay::{Cargo, Panel, Side, Slot, DIALOG};
use crate::state::*;
use crate::surface::{Place, Poke};
use crate::ui::Role;
use crate::uia::Ask;
use crate::views::topic;
use crate::win::{self, Button, Ev};
use smooth_core::config::{Bar, Chord, Island, Run};
use smooth_core::edit::{Move, TextBox};
use smooth_core::i18n::tr;
use smooth_core::layout::{drop_index, move_item};
use smooth_core::{rect, Rect};
use smooth_platform::{audio, clipboard, keys, util, wins};
use std::sync::atomic::Ordering::Relaxed;
use smooth_core::config::{Edge, Zone};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// What the held mouse button is doing. Screens are given by their input window.
pub enum Grab {
    None,
    /// A bar of the Gantt chart.
    Bar(crate::views::gantt::Held),
    /// Pressed on a place; it counts when released on the same one.
    Press {
        win: isize,
        slot: Slot,
        place: Place,
        label: String,
        button: Button,
        x: f32,
        y: f32,
        drag: Option<String>,
        take: Option<u64>,
    },
    /// The slider and its box, and whether it is one of the thick ones.
    Slide(Slide, Rect, bool),
    Text(Field, Slot),
    /// An app being moved along the bar.
    App(String, isize),
    /// A drop of the island at the top, held with Ctrl: which, and where it was taken.
    Drop(usize, f32, f32),
    /// A part of the status island on the pointer.
    /// The island on the pointer, the member of it that was taken hold of, and how high that was.
    Island(Island, Island, f32),
    /// A window hanging on the pointer by its picture.
    Window,
}

/// Pointer travel that turns a click into a drag.
const APP_DRAG: f32 = 5.0;
const ISLAND_DRAG: f32 = 9.0;
/// How far the island at the top is pulled for it to count.
const PULL_GESTURE: f32 = 22.0;
/// How far up a member is pulled before it comes off.
const TEAR: f32 = 30.0;
const TAKE_DRAG: f32 = 6.0;
/// A click on a preview may be a hurried one.
const WINDOW_DRAG: f32 = 14.0;
/// How far one notch of the wheel scrolls.
const NOTCH: f32 = 92.0;

impl App {
    pub(crate) fn index(&self, win: isize) -> Option<usize> {
        self.screens.iter().position(|s| s.input == win)
    }

    pub fn input(&mut self, e: Ev) {
        match e {
            Ev::Move(h, x, y) => self.moved(h, x, y),
            Ev::Leave(h) => {
                // Automatic checks only pretend to have a pointer, so Windows says it is not here.
                if matches!(self.grab, Grab::None) && !self.run.hands_off {
                    if let Some(n) = self.index(h) {
                        self.point(n, None);
                    }
                }
            }
            Ev::Press(h, b, x, y) => self.press(h, b, x, y),
            Ev::Release(h, b, x, y) => self.release(h, b, x, y),
            // Letting go ourselves also reports this, perhaps after the next press.
            Ev::Lost if !win::captured() => self.let_go(),
            Ev::Wheel(h, d, x, y) => self.wheel(h, d, x, y),
            Ev::Brightness(percent) => {
                let v = f32::from(percent.min(100)) / 100.0;
                // What is told first is only how things are; the black screen turns it down itself.
                if self.st.brightness.replace(v).is_some_and(|was| was != v) && !smooth_platform::blackout::shown() {
                    self.st.brightness_until = Some(Instant::now() + Duration::from_millis(1500));
                    self.dirty |= topic::SOUND | topic::PILL;
                }
            }
            Ev::Key(k) => self.key_down(k),
            Ev::Char(c) => self.typed(c),
            _ => {}
        }
    }

    // The mouse.

    /// The pointer moved on screen `n`; if the bar is away, see whether it is being called.
    fn at_the_edge(&mut self, n: usize) {
        // What is full screen has the edge to itself: a video has buttons there, and in a game the
        // pointer goes anywhere without being seen.
        if self.screens[n].dialog {
            return;
        }
        if self.screens[n].side == Side::Here && self.screens[n].only.is_none() && !self.screens[n].tucked || self.waiting(Tick::Reveal) || self.covered.contains(&self.screens[n].m.id) {
            return;
        }
        let x = self.screens[n].point(self.last.0 - self.screens[n].m.x, 0).0;
        let Some(edge) = self.at_edge(&self.screens[n]) else { return };
        if self.screens[n].only == Some(edge) {
            return;
        }
        self.screens[n].touched(self.motion, x, edge);
        self.after(Tick::Reveal, 30);
    }
    fn moved(&mut self, h: isize, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        self.drag_y = self.screens[n].point(x, y).1;
        self.drag_screen = n;
        let pos = (self.screens[n].m.x + x, self.screens[n].m.y + y);
        self.last = pos;
        if self.switch_cursor.is_some() && pointer_moved(&mut self.switch_cursor, pos) && matches!(self.hover, Some((_, Slot::Sheet, _))) {
            // Re-evaluate hover if a synthetic move already cached the spot under the still cursor.
            self.hover = None;
        }
        if matches!(self.grab, Grab::Window) {
            return self.haul();
        }
        self.at_the_edge(n);
        let (x, y) = self.screens[n].point(x, y);
        match &self.grab {
            Grab::None => {
                self.point(n, Some((x, y)));
                self.point_clip();
            }
            Grab::Press { slot, place, x: px, y: py, take: Some(id), button: Button::Left, .. } => {
                if (x - px).hypot(y - py) > TAKE_DRAG {
                    let (id, slot, place, scale) = (*id, *slot, *place, self.screens[n].scale);
                    self.grab = Grab::None;
                    self.squeeze(n, slot, false);
                    self.feel(n, slot, place, None);
                    self.point(n, None);
                    self.take_out(id, scale);
                }
            }
            Grab::Press { slot, place, x: px, y: py, drag, button, .. } => {
                let far = (x - px).hypot(y - py);
                if *button != Button::Left {
                    return;
                }
                match (slot, drag.clone()) {
                    (Slot::Bar(Island::Apps), Some(key)) if far > APP_DRAG => {
                        let place = *place;
                        self.hide_tip();
                        self.feel(n, Slot::Bar(Island::Apps), place, None);
                        self.grab = Grab::App(key, h);
                        self.drag_app(n, x);
                    }
                    (Slot::Bar(Island::Pill), None) if far > 3.0 && win::held(VK_CONTROL) && crate::views::drops::on(&self.st) => {
                        let (place, px, py) = (*place, *px, *py);
                        let Place::Chrome(from) = place else { return };
                        self.hide_tip();
                        self.squeeze(n, Slot::Bar(Island::Pill), false);
                        self.feel(n, Slot::Bar(Island::Pill), place, None);
                        self.grab = Grab::Drop(from, px, py);
                        self.pull_drop(from, x - px, y - py);
                    }
                    // Taken hold of and pulled, without Ctrl, which moves the drops.
                    (Slot::Bar(Island::Pill), None) if (y - py).abs() > PULL_GESTURE && (y - py).abs() > (x - px).abs() && !win::held(VK_CONTROL) && !self.st.arrange && self.st.cfg.bar.side(Island::Pill) == Edge::Top => {
                        let (place, down) = (*place, y > *py);
                        self.hide_tip();
                        self.grab = Grab::None;
                        win::capture(None);
                        self.squeeze(n, Slot::Bar(Island::Pill), false);
                        self.feel(n, Slot::Bar(Island::Pill), place, None);
                        self.gesture(n, Slot::Bar(Island::Pill), down, x, y);
                    }
                    (Slot::Bar(i), None) if far > ISLAND_DRAG && *i != Island::Pill && self.shown.panel.is_none() => {
                        let (i, place, px, py) = (*i, *place, *px, *py);
                        self.hide_tip();
                        self.squeeze(n, Slot::Bar(i), false);
                        self.feel(n, Slot::Bar(i), place, None);
                        let left = self.screens[n].surface(Slot::Bar(i)).map_or(x, |s| s.rect.x);
                        let member = self.member(n, i, px - left);
                        (self.shown.merged, self.shown.torn) = (None, None);
                        let group = self.st.cfg.bar.group_of(i);
                        // While arranging, what is taken hold of comes alone.
                        let i = if self.st.arrange && group.len() > 1 {
                            self.shown.torn = group.into_iter().find(|m| *m != member).map(|stays| (member, stays));
                            self.set(|c| {
                                c.bar.tear(member);
                            });
                            member
                        } else {
                            i
                        };
                        self.grab = Grab::Island(i, member, py);
                        self.drag_island(n, i, x);
                    }
                    (Slot::Pop, None) if far > WINDOW_DRAG && matches!(self.panel(), Some(What::Windows(_))) => {
                        let (place, px, py) = (*place, *px, *py);
                        let Some((Act::Window(win), r)) = self.screens[n].spot(Slot::Pop, place).map(|(s, r)| (s.act.clone(), r)) else { return };
                        let home = self.screens[n].nest(&self.st).unwrap_or_default();
                        self.feel(n, Slot::Pop, place, None);
                        self.close(false);
                        self.point(n, None);
                        // An earlier press does not count.
                        util::pressed(VK_ESCAPE);
                        self.grab = Grab::Window;
                        self.shown.cargo = Some(Cargo { win, at: self.last, grip: (px - r.x, py - r.y), home, to: None });
                        self.haul();
                    }
                    _ => {}
                }
            }
            Grab::Slide(s, r, thick) => {
                let (s, r, thick) = (s.clone(), *r, *thick);
                self.slide(&s, r, thick, x);
            }
            Grab::Text(f, slot) => {
                let (f, slot) = (*f, *slot);
                self.place_caret(n, slot, f, (x, y), true);
            }
            Grab::Bar(_) => {
                if let Grab::Bar(h) = &mut self.grab {
                    if h.to(&mut self.st, x) {
                        self.dirty |= topic::VIEW;
                    }
                }
            }
            Grab::App(..) => self.drag_app(n, x),
            &Grab::Drop(from, px, py) => self.pull_drop(from, x - px, y - py),
            Grab::Island(i, member, from) => {
                let (i, member, from) = (*i, *member, *from);
                // Pulled upwards, one of several comes off.
                let group = self.st.cfg.bar.group_of(i);
                if group.len() > 1 && (y - from).abs() > TEAR {
                    let stays = group.into_iter().find(|m| *m != member).unwrap_or(i);
                    self.shown.torn = Some((member, stays));
                    self.set(|c| {
                        c.bar.tear(member);
                    });
                    self.grab = Grab::Island(member, member, y);
                    self.drag_island(n, member, x);
                } else {
                    self.drag_island(n, i, x);
                }
            }
            Grab::Window => {}
        }
    }

    /// The window on the pointer follows it, and where it would go is marked.
    pub fn haul(&mut self) {
        let Some(mut c) = self.shown.cargo else { return };
        // The keyboard belongs to another program, so nobody tells us about its keys.
        self.later(Tick::Haul, 60);
        if util::pressed(VK_ESCAPE) || !wins::exists(c.win) {
            win::capture(None);
            return self.let_go();
        }
        c.at = self.last;
        let (x, y) = c.at;
        let glass = |s: &crate::overlay::Overlay| {
            let (x, y) = s.point(x - s.m.x, y - s.m.y);
            s.hit(&self.st, x, y).is_some()
        };
        let back = c.home.contains(x as f32, y as f32) || self.screens.iter().any(glass);
        c.to = if back { None } else { wins::landing(c.win, x, y) };
        self.shown.cargo = Some(c);
        if self.dirty == 0 {
            // Nothing else has changed, so there is no need to look at everything.
            self.aside();
            for s in &mut self.screens {
                if s.haul(&self.st, self.motion, Some(&c), 0).is_err() {
                    self.dirty |= topic::VIEW;
                }
            }
        }
    }
    fn drop_window(&mut self) {
        self.dirty |= topic::VIEW;
        let Some((win, to)) = self.shown.cargo.take().and_then(|c| Some((c.win, c.to?))) else { return };
        if wins::move_to(win, &to) {
            if !self.run.hands_off {
                wins::front(win);
            }
            self.after(Tick::Windows, 200);
        } else {
            self.say(tr("This window stays where it is"), tr("It runs as administrator, so Windows does not let others move it."));
        }
    }

    /// The pointer is at a point of screen `n`, or has left it.
    /// A small island opens under the pointer and closes a little after it has gone.
    fn peek(&mut self, slot: Option<Slot>) {
        match slot {
            Some(Slot::Bar(i)) if matches!(self.grab, Grab::None) && !self.st.arrange && (self.st.cfg.bar.group_of(i).iter().any(|m| self.st.cfg.bar.view(*m) == smooth_core::config::View::Auto) || i == Island::Pill && self.st.cfg.bar.side(i) == Edge::Top) => {
                self.cancel(Tick::Peek);
                if self.st.peek != Some(i) {
                    self.st.peek = Some(i);
                    self.dirty |= topic::VIEW;
                }
            }
            // An open card is given time to be come back to.
            _ if self.st.peek.is_some() => self.after(Tick::Peek, if self.st.island.is_some() { 1600 } else { 500 }),
            _ => {}
        }
    }
    pub fn point(&mut self, n: usize, at: Option<(f32, f32)>) {
        let win = self.screens[n].input;
        let hit = at.and_then(|(x, y)| self.screens[n].hit(&self.st, x, y)).map(|(s, p)| (win, s, p));
        self.pointer = at.map(|(x, y)| (win, x, y));
        let over_apps = matches!(hit, Some((_, Slot::Bar(Island::Apps), _)));
        if hit == self.hover {
            if let (true, Some((x, _))) = (over_apps, at) {
                self.screens[n].lens_to(x);
            }
            return;
        }
        let was = std::mem::replace(&mut self.hover, hit);
        self.peek(hit.map(|h| h.1));
        // Another surface than before: that one loses its highlight.
        if let Some((w, slot, _)) = was.filter(|w| hit.is_none_or(|h| (h.0, h.1) != (w.0, w.1))) {
            if let Some(k) = self.index(w) {
                let _ = self.screens[k].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, None));
                if let Slot::Bar(i) = slot {
                    self.screens[k].lift(&self.st, i, false, self.motion);
                }
                if slot == Slot::Bar(Island::Apps) {
                    self.screens[k].magnify(None, self.motion);
                }
            }
        }
        if let Some((_, slot, place)) = hit {
            let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
                // Nothing is boxed on the island at the top: it is one black shape, and stays one.
                let plain = matches!(s.what, What::Island(Island::Pill)) && cx.st.cfg.bar.side(Island::Pill) == Edge::Top;
                s.page.hover(cx, place.filter(|_| !plain))
            });
            if let (Slot::Bar(i), true) = (slot, was.is_none_or(|w| (w.0, w.1) != (win, slot))) {
                self.screens[n].lift(&self.st, i, true, self.motion);
            }
            if over_apps && !matches!(was, Some((w, Slot::Bar(Island::Apps), _)) if w == win) {
                self.screens[n].magnify(at.map(|a| a.0), self.motion);
            }
        }
        let spot = hit.and_then(|(_, s, p)| self.screens[n].spot(s, p?)).map(|(s, _)| s.clone());
        win::text_cursor(spot.as_ref().is_some_and(|s| s.role == Role::Field));
        // Something going on shows its card when the pointer rests on it.
        if matches!(hit, Some((_, Slot::Bar(Island::Pill), _))) && self.st.island.is_none() && matches!(spot.as_ref().map(|s| &s.act), Some(Act::Island(c)) if *c != Card::Welcome) {
            self.after(Tick::Open, 450);
        } else {
            self.cancel(Tick::Open);
        }
        // Pointing chooses in the switcher only after the cursor has moved.
        if let (Some(What::Switcher), Some(Act::Window(w))) = (self.panel(), spot.as_ref().map(|s| &s.act)) {
            if self.switch_cursor.is_none() {
                if let Some(i) = self.st.switch.iter().position(|x| x == w).filter(|i| *i != self.st.selected) {
                    self.st.selected = i;
                    self.dirty |= topic::VIEW;
                }
            }
        }
        self.previews(hit, spot.map(|s| (s.act, s.tip)));
    }

    /// Tooltips, and pictures of an app's windows when pointing at it.
    fn previews(&mut self, hit: Option<(isize, Slot, Option<Place>)>, spot: Option<(Act, Option<String>)>) {
        self.hide_tip();
        // Whoever has just called the bar is still looking for something, not pointing at it.
        let calling = self.revealed.is_some() && self.screens.iter().any(|s| !s.dialog && self.at_edge(s).is_some());
        let rest = if calling { 1000 } else { 450 };
        let windows = match &spot {
            Some((Act::App(id), _)) if matches!(hit, Some((_, Slot::Bar(_), _))) => self.st.tasks.iter().find(|t| t.id == *id).filter(|t| !t.windows.is_empty()).map(|t| t.id.clone()),
            _ => None,
        };
        if self.soft {
            let over_it = matches!(hit, Some((_, s, _)) if s == Slot::Pop || matches!(s, Slot::Bar(i) if self.panel().and_then(crate::overlay::panel_owner) == Some(i)));
            match (&windows, self.panel()) {
                (Some(a), Some(What::Windows(b))) if a == b => self.cancel(Tick::Unhover),
                // From one app to the next without waiting.
                (Some(_), Some(What::Windows(_))) => {
                    self.cancel(Tick::Unhover);
                    self.after(Tick::Tip, 60);
                }
                _ if over_it => self.cancel(Tick::Unhover),
                _ => self.after(Tick::Unhover, 260),
            }
            if windows.is_none() && spot.as_ref().is_some_and(|s| s.1.is_some()) {
                self.after(Tick::Tip, rest);
            }
        } else if self.shown.panel.is_none() && matches!(spot, Some((Act::Open(What::Shot), _))) {
            // Long enough for a pointer that only passes by.
            self.after(Tick::Tip, 140);
        } else if windows.is_some() && self.shown.panel.is_none() || windows.is_none() && spot.is_some_and(|s| s.1.is_some()) {
            self.after(Tick::Tip, rest);
        }
    }
    fn hide_tip(&mut self) {
        self.cancel(Tick::Tip);
        if self.shown.tip.take().is_some() {
            self.dirty |= topic::VIEW;
        }
    }
    /// The pointer has rested on something long enough.
    pub fn show_tip(&mut self) {
        let Some((win, slot, Some(place))) = self.hover else { return };
        let Some(n) = self.index(win) else { return };
        if !matches!(self.grab, Grab::None) || self.shown.menu.is_some() {
            return;
        }
        let Some((s, r)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
        let mon = self.screens[n].m.id;
        if let (Act::App(id), Slot::Bar(_)) = (&s.act, slot) {
            if self.st.tasks.iter().any(|t| t.id == *id && !t.windows.is_empty()) {
                if self.soft || self.shown.panel.is_none() {
                    self.open_soft(What::Windows(id.clone()), mon, r);
                }
                return;
            }
        }
        if matches!(s.act, Act::Open(What::Shot)) && self.shown.panel.is_none() {
            return self.open_soft(What::Shot, mon, r);
        }
        if let Some(t) = s.tip.filter(|t| !t.is_empty()) {
            if self.soft {
                self.close(false);
            }
            self.shown.tip = Some(Panel { what: What::Tip(t), monitor: mon, from: r });
            self.dirty |= topic::VIEW;
        }
    }

    fn press(&mut self, h: isize, button: Button, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        if matches!(self.grab, Grab::Window) {
            // Any other button means "never mind".
            win::capture(None);
            return self.let_go();
        }
        let (x, y) = self.screens[n].point(x, y);
        self.point(n, Some((x, y)));
        self.hide_tip();
        self.show_focus(None);
        let hit = self.screens[n].hit(&self.st, x, y);
        if self.shown.menu.is_some() && !matches!(hit, Some((Slot::Menu, _))) {
            self.close_menu();
            // The menu was in the way of whatever is under it: this click only closed it.
            return;
        }
        let Some((slot, place)) = hit else { return };
        let Some((spot, r)) = place.and_then(|p| self.screens[n].spot(slot, p)).map(|(s, r)| (s.clone(), r)) else {
            // On an empty part of the bar the right button still means the bar's menu.
            if self.is_island(n, slot) && button == Button::Right {
                self.open_menu(What::Menu(Menu::Bar), self.screens[n].m.id, x, y);
            } else {
                self.set_field(self.home_field());
            }
            return;
        };
        let place = place.unwrap();
        // A tray right-click hands focus over on release, after the click is confirmed.
        if button != Button::Right || !matches!(spot.alt, Act::TrayMenu(_)) {
            self.resume_tray_input(h);
        }
        // Using a panel that opened by itself makes it stay, and gives it the keyboard.
        if self.soft && button == Button::Left && matches!(spot.act, Act::Field(_)) {
            self.keep_open(h);
        }
        win::capture(Some(h));
        self.grab = match (&spot.act, button) {
            (Act::Slide(s), Button::Left) => {
                let thick = spot.r.h > 26.0;
                self.slide(s, r, thick, x);
                Grab::Slide(s.clone(), r, thick)
            }
            (Act::PlanBar(task, part), Button::Left) => match crate::views::gantt::Held::new(&mut self.st, *task, *part, x, spot.value) {
                Some(h) => Grab::Bar(h),
                None => Grab::None,
            },
            (Act::Field(f), Button::Left) => {
                // A field on an island needs the keyboard, which islands do not take by themselves.
                if matches!(slot, Slot::Bar(_)) && self.shown.panel.is_none() {
                    let front = smooth_platform::wins::foreground();
                    if front != h && !self.screens.iter().any(|s| s.input == front) {
                        self.before = front;
                    }
                    win::focus(h);
                }
                self.set_field(Some(*f));
                self.place_caret(n, slot, *f, (x, y), win::held(VK_SHIFT));
                Grab::Text(*f, slot)
            }
            _ => {
                if button == Button::Left && matches!(slot, Slot::Bar(_)) {
                    self.squeeze(n, slot, true);
                }
                self.feel(n, slot, place, Some((x, y)));
                Grab::Press { win: h, slot, place, label: spot.label.clone(), button, x, y, drag: spot.drag.clone(), take: spot.take }
            }
        };
    }
    /// What was pressed gives way and lights up at that point; `None` when it is let go.
    fn feel(&mut self, n: usize, slot: Slot, place: Place, at: Option<(f32, f32)>) {
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            s.page.press(cx, place, at.map(|(x, y)| (x - s.rect.x, y - s.rect.y)))?;
            match s.page.spot(place).and_then(|p| p.pic.as_ref()) {
                Some(key) => s.page.poke(cx, key, if at.is_some() { Poke::Down } else { Poke::Up }),
                None => Ok(()),
            }
        });
    }
    /// A panel that has grown out of an island takes its place, but is not the bar.
    fn is_island(&self, n: usize, slot: Slot) -> bool {
        matches!(slot, Slot::Bar(_)) && matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(_)))
    }
    /// The glass gives way a little under the finger.
    fn squeeze(&mut self, n: usize, slot: Slot, down: bool) {
        let on = if down { self.motion.feedback() } else { self.motion.bounce() };
        let island = matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(i)) if *i != Island::Apps);
        // Letting go always counts, whatever the island has become since.
        if !down || island && !self.motion.reduced {
            let _ = self.screens[n].with(&self.st, self.motion, slot, |_, s| s.glass.press(down, on));
        }
    }

    fn release(&mut self, h: isize, button: Button, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        if matches!(self.grab, Grab::Window) {
            self.moved(h, x, y);
        }
        let (x, y) = self.screens[n].point(x, y);
        let monitor = self.screens[n].m.id;
        let grab = std::mem::replace(&mut self.grab, Grab::None);
        win::capture(None);
        match grab {
            Grab::Press { win, slot, place, label, button: b, .. } if win == h && b == button => {
                self.squeeze(n, slot, false);
                self.feel(n, slot, place, None);
                let hit = self.screens[n].hit(&self.st, x, y);
                let Some((spot, from)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
                // With Ctrl held a drop is only moved, never pressed.
                if slot == Slot::Bar(Island::Pill) && button == Button::Left && win::held(VK_CONTROL) && crate::views::drops::on(&self.st) {
                    return;
                }
                // The page may have changed in the meantime; then this is a different button.
                if hit != Some((slot, Some(place))) || spot.label != label {
                    return;
                }
                let at = At { monitor, slot, from, x, y };
                match button {
                    Button::Left => self.act(spot.act, at),
                    Button::Right => {
                        // The menu is about this one, so the card next to the results should be too.
                        if let Act::Result(i) = spot.act {
                            self.st.selected = i;
                            self.dirty |= topic::SEARCH;
                        }
                        let act = match (&spot.alt, slot) {
                            (Act::None, _) if self.is_island(n, slot) => Act::Open(What::Menu(Menu::Bar)),
                            // With Shift the program's own menu comes at once.
                            (Act::TrayMenu(i), _) if !win::held(VK_SHIFT) => match self.st.tray.get(*i) {
                                Some(t) => Act::Open(What::Menu(Menu::Tray(t.hwnd, t.uid))),
                                None => spot.alt,
                            },
                            _ => spot.alt,
                        };
                        self.act(act, at);
                    }
                    Button::Middle => match spot.act {
                        Act::App(id) if slot == Slot::Bar(Island::Apps) && self.st.cfg.bar.middle_click_closes => self.act(Act::CloseApp(id), at),
                        Act::App(id) => self.act(Act::NewWindow(id), at),
                        Act::Window(w) => self.act(Act::CloseWindow(w), at),
                        _ => {}
                    },
                }
            }
            Grab::Press { slot, place, .. } => {
                self.squeeze(n, slot, false);
                self.feel(n, slot, place, None);
            }
            Grab::Slide(s, ..) => self.slide_end(&s),
            // Let go without having moved, it was a click: show the step.
            Grab::Bar(h) => {
                h.end(&mut self.st);
                if h.moved {
                    self.plan_changed();
                } else {
                    let pick = (self.st.plan_pick != Some(h.task)).then_some(h.task);
                    self.act(Act::PlanPick(pick), self.keyboard());
                }
            }
            Grab::App(id, _) => self.drop_app(n, &id),
            Grab::Island(i, ..) => self.drop_island(i),
            Grab::Drop(..) => self.let_drop(n),
            Grab::Window => self.drop_window(),
            _ => {}
        }
        // What was pressed may have taken the bar off this screen.
        if let Some(n) = self.screens.iter().position(|s| s.m.id == monitor) {
            self.point(n, Some((x, y)));
        }
    }
    /// The button was released where we could not see it.
    pub fn let_go(&mut self) {
        match std::mem::replace(&mut self.grab, Grab::None) {
            Grab::None => {}
            Grab::Press { win, slot, place, .. } => {
                if let Some(n) = self.index(win) {
                    self.squeeze(n, slot, false);
                    self.feel(n, slot, place, None);
                }
            }
            Grab::Slide(s, ..) => self.slide_end(&s),
            Grab::Bar(h) => {
                h.end(&mut self.st);
                self.plan_changed();
            }
            Grab::App(id, win) => {
                if let Some(n) = self.index(win) {
                    self.drop_app(n, &id);
                }
            }
            Grab::Island(i, ..) => self.drop_island(i),
            Grab::Drop(..) => {
                self.st.pull = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Window => {
                self.shown.cargo = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Text(..) => {}
        }
    }

    fn slide(&mut self, s: &Slide, r: Rect, thick: bool, x: f32) {
        let v = if thick { (x - r.x - r.h / 2.0) / (r.w - r.h) } else { (x - r.x) / r.w };
        self.slide_to(s, v.clamp(0.0, 1.0));
    }
    pub fn slide_to(&mut self, s: &Slide, v: f32) {
        match s {
            Slide::Volume => {
                if self.st.sound.muted && v > 0.0 {
                    let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                }
                (self.st.sound.volume, self.st.sound.muted) = (v, false);
                let _ = self.to.audio.send(audio::Cmd::Volume(v));
                self.dirty |= topic::SOUND;
            }
            Slide::App(exe) => {
                for x in self.st.sound.sessions.iter_mut().filter(|x| x.exe == *exe) {
                    x.volume = v;
                }
                let _ = self.to.audio.send(audio::Cmd::Session(exe.clone(), v));
                self.dirty |= topic::SOUND;
            }
            Slide::Brightness(m) => {
                for x in self.st.screens.iter_mut().filter(|x| x.monitor == *m) {
                    x.level = v;
                }
                let _ = self.to.light.send(smooth_platform::power::Cmd::Set(*m, v));
                self.dirty |= topic::SOUND;
            }
            Slide::Seek => {
                if let Some(t) = &mut self.st.track {
                    (t.position, t.at) = (t.duration * v as f64, Instant::now());
                    self.dirty |= topic::MEDIA;
                }
            }
            Slide::Tint => self.set(|c| c.look.tint = 0.95 * v),
            Slide::Blur => self.set(|c| c.look.blur = (v * 20.0).round() / 20.0),
            Slide::Shade => self.set(|c| c.look.shade = ((v * 2.0 - 1.0) * 20.0).round() / 20.0),
            Slide::TopGap => self.set(|c| c.bar.top_gap = (120.0 * v).round()),
            Slide::EdgeGap => self.set(|c| c.bar.gap = (120.0 * v).round()),
            Slide::SideGap => self.set(|c| c.bar.side_gap = (200.0 * v).round()),
            Slide::Shadow => self.set(|c| c.look.shadow = (40.0 * v).round() / 20.0),
            Slide::ShadowSize => self.set(|c| c.look.shadow_size = (8.0 + 56.0 * v).round()),
            Slide::ShadowDrop => self.set(|c| c.look.shadow_drop = (24.0 * v).round()),
            Slide::Param(c) => {
                self.st.params.insert(*c, ((v as f64 * 10.0 - 5.0) * 10.0).round() / 10.0);
                self.dirty |= topic::SEARCH | topic::VIEW;
            }
            Slide::IconSize => self.set(|c| c.bar.icon_size = (Bar::ICON_SIZE_MIN + (Bar::ICON_SIZE_MAX - Bar::ICON_SIZE_MIN) * v).round()),
        }
    }
    fn slide_end(&mut self, s: &Slide) {
        // A song is moved once, when the finger lifts.
        if let (Slide::Seek, Some(t)) = (s, &self.st.track) {
            let _ = self.to.media.send(smooth_platform::media::Cmd::Seek(t.position));
        }
    }

    fn drag_app(&mut self, n: usize, x: f32) {
        let Grab::App(id, _) = &self.grab else { return };
        let id = id.clone();
        let scale = self.screens[n].scale;
        let _ = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Apps), |_, s| {
            s.page.held = Some(id.clone());
            s.page.carry(&id, x - s.rect.x, scale)
        });
        // The others make room.
        let Some(s) = self.screens[n].surface(Slot::Bar(Island::Apps)) else { return };
        let centres: Vec<(String, f32)> = s.page.out.spots.iter().filter_map(|p| Some((p.drag.clone()?, p.r.cx() + s.rect.x))).collect();
        let Some(from) = centres.iter().position(|c| c.0 == id) else { return };
        let to = drop_index(&centres.iter().map(|c| c.1).collect::<Vec<_>>(), from, x);
        if to != from {
            let place = |st: &State, k: &str| st.order.iter().position(|o| o == k);
            if let (Some(a), Some(b)) = (place(&self.st, &id), place(&self.st, &centres[to].0)) {
                move_item(&mut self.st.order, a, b);
                self.windows();
            }
        }
    }
    fn drop_app(&mut self, n: usize, _id: &str) {
        let _ = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Apps), |_, s| s.page.held = None);
        self.dirty |= topic::APPS;
        let pins: Vec<String> = self.st.order.iter().filter(|o| self.st.pins().contains(o)).cloned().collect();
        if pins != self.st.pins() {
            self.set(|c| c.bar.pins = Some(pins));
        }
    }
    /// Past its neighbour's middle it changes places with it; past the island's end the island comes along.
    fn drag_island(&mut self, n: usize, i: Island, x: f32) {
        self.shown.held = Some((i, x, self.drag_y));
        self.dirty |= topic::DRAG;
        // On its way to the other edge it only follows the pointer; it lands there when let go.
        let ctx = self.screens[n].ctx;
        if (self.drag_y > ctx.h / 2.0) != (self.st.cfg.bar.side(i) == Edge::Bottom) {
            self.shown.onto = None;
            if self.st.room.take().is_some() {
                self.dirty |= topic::VIEW;
            }
            return;
        }
        // Which third of the bar: near an end of the screen, or next to what already stands there.
        let zone = {
            let (cfg, screen) = (&self.st.cfg.bar, &self.screens[n]);
            let others = |z: Zone| screen.bar.iter().filter(move |b| b.0 != i && cfg.side(b.0) == cfg.side(i) && cfg.zone(b.0) == z).map(|b| b.1.rect);
            let left = others(Zone::Left).map(|r| r.right()).fold(64.0, f32::max);
            let right = others(Zone::Right).map(|r| r.x).fold(ctx.w - 64.0, f32::min);
            let middle = others(Zone::Middle).fold((ctx.w, 0.0), |a: (f32, f32), r| (a.0.min(r.x), a.1.max(r.right())));
            if x < left.max((ctx.w * 0.2).min(middle.0 - 8.0)) {
                Zone::Left
            } else if x > right.min((ctx.w * 0.8).max(middle.1 + 8.0)) {
                Zone::Right
            } else {
                Zone::Middle
            }
        };
        if zone != self.st.cfg.bar.zone(i) {
            self.set(|c| c.bar.stand(i, zone));
        }
        // Over the middle of another, the two would become one.
        let joins = self.st.cfg.bar.group_of(i).iter().all(|m| m.joinable());
        // Once room is made, it stays while the pointer is over the widened island.
        let kept = self.shown.onto.filter(|o| self.screens[n].bar.iter().any(|b| b.0 == *o && x >= b.1.rect.x && x < b.1.rect.right()));
        let onto = kept.or_else(|| self.screens[n].bar.iter().find(|b| joins && b.0 != i && b.0.joinable() && (x - b.1.rect.cx()).abs() < b.1.rect.w * 0.3 && self.st.cfg.bar.side(b.0) == self.st.cfg.bar.side(i)).map(|b| b.0));
        self.shown.onto = onto;
        let room = onto.map(|o| {
            let left = self.screens[n].surface(Slot::Bar(o)).map_or(x, |s| s.rect.x);
            let after = self.member(n, o, x - left);
            let wide = self.screens[n].surface(Slot::Bar(i)).map_or(crate::views::bar::H, |s| s.rect.w);
            (o, after, wide)
        });
        if room.map(|r| (r.0, r.1)) != self.st.room.map(|r| (r.0, r.1)) {
            self.st.room = room;
            self.dirty |= topic::VIEW;
        }
        if onto.is_some() {
            return;
        }
        // The first island to the right of the pointer comes after it.
        let next = self.screens[n].bar.iter().filter(|b| b.0 != i && b.1.rect.cx() > x && self.st.cfg.bar.side(b.0) == self.st.cfg.bar.side(i) && self.st.cfg.bar.zone(b.0) == zone).min_by(|a, b| a.1.rect.x.total_cmp(&b.1.rect.x)).map(|b| b.0);
        let mut bar = self.st.cfg.bar.clone();
        bar.place(i, next);
        if bar.order != self.st.cfg.bar.order {
            self.set(|c| c.bar = bar);
        }
    }
    /// Let go by the other edge, an island lands on the bar there.
    fn land_island(&mut self, i: Island, x: f32) {
        let Some(ctx) = self.screens.get(self.drag_screen).map(|s| s.ctx) else { return };
        let bar = &self.st.cfg.bar;
        let was_low = bar.side(i) == Edge::Bottom;
        // Without a second bar, only all the way to the edge makes one.
        let reach = if bar.second { ctx.h / 2.0 } else { 160.0 };
        if !(if was_low { self.drag_y < reach } else { self.drag_y > ctx.h - reach }) {
            return;
        }
        let group = bar.group_of(i);
        let to_other = was_low == (bar.edge == Edge::Bottom);
        let zone = if x < ctx.w * 0.25 {
            Zone::Left
        } else if x > ctx.w * 0.75 {
            Zone::Right
        } else {
            Zone::Middle
        };
        self.set(|c| {
            if !c.bar.second {
                c.bar.other.clear();
            }
            c.bar.second = true;
            c.bar.other.retain(|o| !group.contains(o));
            if to_other {
                c.bar.other.extend(group.clone());
            }
            c.bar.stand(i, zone);
        });
    }
    fn drop_island(&mut self, i: Island) {
        if let Some((_, x, _)) = self.shown.held.take() {
            self.land_island(i, x);
        }
        self.dirty |= topic::VIEW;
        let room = self.st.room.take();
        let Some(onto) = self.shown.onto.take() else { return };
        let mut bar = self.st.cfg.bar.clone();
        let zone = bar.zone(onto);
        if bar.join_after(i, onto, room.map_or(onto, |r| r.1)) {
            bar.stand(onto, zone);
            // The one that leads stays; the other runs into it.
            (self.shown.merged, self.shown.torn) = (Some((i, bar.group_of(onto)[0])), None);
            self.set(|c| c.bar = bar);
        }
    }
    fn pull_drop(&mut self, from: usize, dx: f32, dy: f32) {
        // Water gives, but not without end; and not past the edge of the screen.
        let up = if self.st.cfg.bar.side(Island::Pill) == Edge::Top { -1.0 } else { 1.0 };
        let dy = up * (up * dy).clamp(-crate::views::drops::PULL, 4.0);
        let at = smooth_motion::Animated::new;
        // Only the first step makes the island larger; after it, the island alone is painted again,
        // not everything on the screen.
        let first = self.st.pull.is_none();
        let dx = self.screens.get(self.drag_screen).map_or(dx, |s| crate::views::drops::within(&self.st, s.fonts(), from, dx));
        self.st.pull = Some(Pull { index: from, dx: at(dx), dy: at(dy) });
        self.dirty |= if first { topic::VIEW } else { topic::PILL };
    }
    /// The held drop is let go: it does what it was dropped to do and springs to its place.
    fn let_drop(&mut self, n: usize) {
        use crate::views::drops::{self, Moved};
        let Some((from, dx, dy)) = self.st.pull.as_ref().map(|p| (p.index, p.dx.target(), p.dy.target())) else { return };
        let sh = self.screens[n].fonts();
        let to = drops::under(&self.st, sh);
        let Some(was) = drops::stands(&self.st, sh, from) else {
            self.st.pull = None;
            return;
        };
        let away = if self.st.cfg.bar.side(Island::Pill) == Edge::Top { dy } else { -dy };
        let mut stands = from;
        match drops::moved(&self.st, from, to, away) {
            Some(Moved::Merge(on)) => self.set(move |c| c.bar.island_merged = on),
            Some(Moved::Order(order)) => {
                stands = to.unwrap_or(from);
                self.set(move |c| c.bar.island_order.clone_from(&order));
            }
            None => {}
        }
        let sh = self.screens[n].fonts();
        let now = drops::stands(&self.st, sh, stands).unwrap_or(was);
        let spring = self.motion.panel().map(|s| smooth_motion::Spring::new(s.omega, 0.55));
        let back = |from: f32| {
            let mut a = smooth_motion::Animated::new(from);
            a.go(Instant::now(), 0.0, spring);
            a
        };
        self.st.pull = Some(Pull { index: stands, dx: back(was.cx() + dx - now.cx()), dy: back(dy) });
        self.dirty |= topic::VIEW;
        self.after(Tick::Goo, 1);
    }
    /// Which of the islands that are one was taken hold of.
    fn member(&self, n: usize, i: Island, x: f32) -> Island {
        let ctx = self.screens[n].ctx;
        crate::views::bar::member(&self.st, self.screens[n].fonts(), ctx, i, x)
    }
    /// Has the pointer left the bar upwards, or downwards from a bar at the top?
    fn wheel(&mut self, h: isize, delta: i32, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        let (x, y) = self.screens[n].point(x, y);
        let Some((slot, _)) = self.screens[n].hit(&self.st, x, y) else { return };
        // The island at the top: turned down it opens the home panel, and up closes it again. Over
        // its list of notifications the list is what turns.
        if matches!(slot, Slot::Bar(Island::Pill)) && self.st.cfg.bar.side(Island::Pill) == smooth_core::config::Edge::Top {
            self.turned += delta;
            let steps = self.turned / 120;
            if steps == 0 {
                return;
            }
            self.turned -= steps * 120;
            if self.st.island == Some(Card::Notes) && crate::views::bar::opened(&self.st) {
                let last = crate::history::rows(&self.st.viewing, &self.st.unfolded).len().saturating_sub(crate::views::bar::NOTE_ROWS);
                self.st.notes_top = (self.st.notes_top.min(last) as i64 - steps as i64).clamp(0, last as i64) as usize;
                self.dirty |= topic::NOTES | topic::VIEW | topic::PILL;
                return;
            }
            // Turned the other way from a list: fingers moving down the touchpad pull the island down.
            self.gesture(n, slot, steps > 0, x, y);
            return;
        }
        let bar = matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(Island::Pill | Island::Status)));
        if bar {
            // Fine wheels send many small steps.
            self.turned += delta;
            let steps = self.turned / 60;
            if steps != 0 {
                self.turned -= steps * 60;
                self.volume(steps);
            }
            return;
        }
        let over_notes = self.screens[n].surface(slot).and_then(|s| s.page.edit(Field::Notes).map(|(r, _)| r.offset(s.rect.x, s.rect.y))).is_some_and(|r| x >= r.x && x < r.right() && y >= r.y && y < r.bottom());
        if over_notes {
            let by = (-delta as f32 / 120.0 * NOTCH) as isize;
            self.st.note_top.set(self.st.note_top.get().saturating_add_signed(by));
            self.dirty |= topic::EDIT;
            return;
        }
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            let what = s.what.clone();
            s.page.scroll(cx, &what, -delta as f32 / 120.0 * NOTCH)
        });
        self.hover = None;
        self.point(n, Some((x, y)));
        self.point_clip();
    }
    /// The island at the top pulled down opens the home panel. Pushed up it closes that, and
    /// pushed up with nothing open it goes away and asks not to be disturbed.
    fn gesture(&mut self, n: usize, slot: Slot, down: bool, x: f32, y: f32) {
        let monitor = self.screens[n].m.id;
        let home = self.is_open(&What::Home, monitor);
        if home != down {
            let Some(from) = self.screens[n].surface(slot).map(|s| s.rect) else { return };
            self.act(Act::Toggle(What::Home), At { monitor, slot, from, x, y });
        } else if !down {
            self.shut = true;
            self.close_island();
            self.set(|c| c.alerts.do_not_disturb = true);
            self.aside();
        }
    }
    /// Louder or quieter, and show how much.
    pub fn volume(&mut self, steps: i32) {
        let _ = self.to.audio.send(audio::Cmd::Step(steps));
        self.st.sound.volume = (self.st.sound.volume + steps as f32 / 100.0).clamp(0.0, 1.0);
        if steps > 0 {
            self.st.sound.muted = false;
        }
        self.volume_shown();
    }
    fn volume_shown(&mut self) {
        self.st.volume_until = Some(Instant::now() + Duration::from_millis(1500));
        self.dirty |= topic::SOUND | topic::PILL;
    }

    // Text.

    /// The field that has the caret when nothing else does.
    fn home_field(&self) -> Option<Field> {
        match self.panel()? {
            What::Start | What::Spotlight => Some(Field::Search),
            What::Clips => Some(Field::Clips),
            _ => None,
        }
    }
    pub fn set_field(&mut self, f: Option<Field>) {
        if self.st.field == f {
            return;
        }
        self.commit_field();
        self.st.field = f;
        if let Some(f) = f {
            self.st.drafts.entry(f).or_default();
        }
        self.dirty |= topic::EDIT;
    }
    fn place_caret(&mut self, n: usize, slot: Slot, f: Field, (x, y): (f32, f32), select: bool) {
        let Some((area, size)) = self.screens[n].surface(slot).and_then(|s| s.page.edit(f).map(|(r, q)| (r.offset(s.rect.x, s.rect.y), q))) else { return };
        let left = area.x;
        let sh = self.gfx.shared.clone();
        let top = self.st.note_top.get();
        let Some(t) = self.st.drafts.get_mut(&f) else { return };
        if f == Field::Notes {
            let on = (self.st.field == Some(f)).then_some(t.caret);
            let doc = crate::notes::lay(&sh, &t.text, area.w, on, &self.st.pal);
            t.place(doc.hit(x - left, y - area.y + top as f32), select);
            // The caret is where the pointer is: nothing to scroll to.
            self.st.note_seen.set(t.caret);
            self.dirty |= topic::EDIT;
            return;
        }        let shown = if f == Field::WifiPassword { "•".repeat(t.len()) } else { t.text.clone() };
        t.place(sh.char_at(&shown, size, 400, x - left), select);
        self.dirty |= topic::EDIT;
    }
    /// Up, down, Home and End in the notes. The answer is also for Left and Right: whether the
    /// line reads from the right, so that they have to change places.
    fn note_layout(&mut self) -> Option<crate::notes::Doc> {
        let f = Field::Notes;
        let (n, slot) = self.front()?;
        let w = self.screens[n].surface(slot).and_then(|s| s.page.edit(f).map(|(r, _)| r.w))?;
        let t = self.st.drafts.get(&f)?;
        Some(crate::notes::lay(&self.gfx.shared, &t.text, w, Some(t.caret), &self.st.pal))
    }
    fn line_key(&mut self, k: VIRTUAL_KEY, shift: bool) {
        let Some(doc) = self.note_layout() else { return };
        let Some(t) = self.st.drafts.get_mut(&Field::Notes) else { return };
        let at = doc.caret(t.caret);
        let y = at.y + at.h / 2.0;
        let to = match k {
            VK_HOME => doc.hit(if doc.rtl(t.caret) { 1e5 } else { -1e5 }, y),
            VK_END => doc.hit(if doc.rtl(t.caret) { -1e5 } else { 1e5 }, y),
            VK_UP => doc.hit(at.x, at.y - 6.0),
            _ => doc.hit(at.x, at.bottom() + 6.0),
        };
        t.place(to, shift);
        self.dirty |= topic::EDIT;
    }
    /// Typing into a field; `true` when it changed the text.
    fn edit_key(&mut self, f: Field, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let host = self.link_host();
        // Up, down, Home and End go by the lines as they are shown.
        if f == Field::Notes && (matches!(k, VK_UP | VK_DOWN) || !ctrl && matches!(k, VK_HOME | VK_END)) {
            self.line_key(k, shift);
            return false;
        }
        // In a line that reads from the right, the left arrow goes on.
        let k = match k {
            VK_LEFT | VK_RIGHT if f == Field::Notes && self.note_layout().zip(self.st.drafts.get(&f)).is_some_and(|(d, t)| d.rtl(t.caret)) => {
                if k == VK_LEFT {
                    VK_RIGHT
                } else {
                    VK_LEFT
                }
            }
            _ => k,
        };
        let t = self.st.drafts.entry(f).or_default();
        let before = t.text.clone();
        match k {
            VK_LEFT => t.go(if ctrl { Move::WordLeft } else { Move::Left }, shift),
            VK_RIGHT => t.go(if ctrl { Move::WordRight } else { Move::Right }, shift),
            VK_HOME => t.go(Move::Start, shift),
            VK_END => t.go(Move::End, shift),
            VK_BACK => t.delete(if ctrl { Move::WordLeft } else { Move::Left }),
            VK_DELETE => t.delete(if ctrl { Move::WordRight } else { Move::Right }),
            VK_A if ctrl => t.select_all(),
            VK_C | VK_X | VK_INSERT if ctrl => {
                let s = t.selected();
                // A password is never copied out.
                if !s.is_empty() && f != Field::WifiPassword {
                    clipboard::write(host, &clipboard::Clip::Text(s));
                    if k == VK_X {
                        t.insert("");
                    }
                }
            }
            VK_V if ctrl => {
                if let Some(clipboard::Clip::Text(s)) = clipboard::read(host) {
                    if f == Field::Notes {
                        t.insert_lines(&s);
                    } else {
                        t.insert(&s);
                    }
                }
            }
            _ => return false,
        }
        self.dirty |= topic::EDIT;
        self.st.drafts[&f].text != before
    }
    pub fn typed(&mut self, c: char) {
        if c.is_control() || win::held(VK_CONTROL) && !win::held(VK_MENU) {
            return;
        }
        if self.shown.menu.is_some() {
            return;
        }
        if self.st.field.is_none() {
            self.set_field(self.home_field());
        }
        let Some(f) = self.st.field else { return };
        self.show_focus(None);
        self.st.drafts.entry(f).or_default().insert(c.encode_utf8(&mut [0; 4]));
        if f == Field::Notes {
            self.note_shorthand(c);
        }
        self.dirty |= topic::EDIT;
        self.edited(f);
    }
    /// `[]` becomes a box to tick, and Enter goes on with a list: `typed` has been put in.
    pub fn note_shorthand(&mut self, typed: char) -> bool {
        let t = self.st.drafts.entry(Field::Notes).or_default();
        let before = t.before(t.caret);
        let Some((take, put)) = smooth_core::markdown::after_typing(&before, typed) else { return false };
        for _ in 0..take {
            t.delete(Move::Left);
        }
        t.insert_lines(&put);
        true
    }
    /// The text of a field is different now.
    pub fn edited(&mut self, f: Field) {
        match f {
            Field::Search => {
                let q = self.st.draft(f);
                // In a conversation what is typed is the next thing to say, unless a file is being named.
                let found = if self.st.chat.is_some() && !crate::answers::offering(&self.st, q) { vec![] } else { crate::search::results(&self.st, q) };
                (self.st.results, self.st.selected) = (found, 0);
                self.later(Tick::Files, 120);
                self.dirty |= topic::SEARCH | topic::VIEW;
                let asks_money = smooth_core::money::parse(self.st.draft(f).trim()).is_some();
                // Once in six hours is as often as they change.
                if asks_money && self.st.rates.as_ref().is_none_or(|r| r.at.elapsed().as_secs() > 6 * 3600) {
                    self.later(Tick::Rates, 300);
                }
            }
            Field::Town => self.later(Tick::Towns, 350),
            Field::Work => {
                self.st.work_pick = None;
                self.dirty |= topic::VIEW;
            }
            Field::Notes => self.keep_note(),
            Field::Rename => self.keep_name(),
            Field::Filter => self.filter_switcher(),
            Field::Clips => self.first_clip(),
            _ => {}
        }
    }

    // The keyboard.

    /// The keys of the work page: the offered names, and what is done to the work at hand.
    fn work_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        if !self.work_shown() || self.shown.menu.is_some() {
            return false;
        }
        let running = self.st.work.active().map(|w| w.running());
        let act = match k {
            VK_SPACE if ctrl && running == Some(true) => Act::WorkPause,
            VK_SPACE if ctrl && running == Some(false) => Act::WorkResume,
            VK_RETURN if ctrl && running.is_some() => Act::WorkStop,
            VK_B if ctrl && running == Some(true) => Act::WorkBreak(10),
            VK_T if ctrl && running.is_some() => Act::WorkStopIn(25),
            VK_TAB if !shift && !ctrl && self.st.field == Some(Field::Work) && !crate::views::work::ideas(&self.st).is_empty() => Act::WorkPick(self.st.work_pick.unwrap_or(0)),
            VK_UP | VK_DOWN if self.st.field == Some(Field::Work) => {
                let n = crate::views::work::ideas(&self.st).len();
                if n == 0 {
                    return false;
                }
                self.st.work_pick = Some(match self.st.work_pick {
                    None if k == VK_UP => n - 1,
                    None => 0,
                    Some(i) => (i + if k == VK_UP { n - 1 } else { 1 }) % n,
                });
                self.dirty |= topic::VIEW;
                return true;
            }
            _ => return false,
        };
        self.act(act, self.keyboard());
        true
    }

    fn key_down(&mut self, k: u16) {
        let k = VIRTUAL_KEY(k);
        let (ctrl, shift) = (win::held(VK_CONTROL), win::held(VK_SHIFT));
        let window = self.in_window.filter(|_| self.shown.panel.is_none());
        if window.is_none() && self.shown.panel.is_none() && self.shown.menu.is_none() {
            if self.st.island.is_none() || self.st.field.is_none() {
                return;
            }
            if k == VK_ESCAPE {
                return self.close_island();
            }
        }
        let menu = self.shown.menu.is_some();
        let searching = matches!(self.panel(), Some(What::Start | What::Spotlight)) && !self.st.draft(Field::Search).trim().is_empty();
        match k {
            VK_ESCAPE if menu => return self.close_menu(),
            // Out of the field first, then out of the window.
            VK_ESCAPE if window.is_some() => {
                return match self.st.field {
                    Some(_) => self.set_field(None),
                    None => self.close_window(window.unwrap_or_default()),
                }
            }
            VK_ESCAPE => {
                match self.st.field {
                    Some(f) if !self.st.draft(f).is_empty() && matches!(f, Field::Search | Field::Filter | Field::Clips) => {
                        self.st.drafts.insert(f, TextBox::default());
                        self.dirty |= topic::EDIT;
                        self.edited(f);
                    }
                    _ if self.st.chat.is_some() && self.panel() == Some(&What::Spotlight) => {
                        self.st.chat = None;
                        self.st.drafts.insert(Field::Search, TextBox::default());
                        (self.st.results, self.st.selected) = (vec![], 0);
                        self.dirty |= topic::EDIT | topic::VIEW | topic::SEARCH;
                    }
                    Some(Field::WifiPassword) => {
                        self.set_field(None);
                        self.forget_password();
                        self.dirty |= topic::VIEW;
                    }
                    _ => self.close(true),
                }
                return;
            }
            _ if self.clips_key(k, ctrl) => return,
            _ if self.work_key(k, ctrl, shift) => return,
            // Tab takes the offered file.
            VK_TAB if searching && crate::answers::offering(&self.st, self.st.draft(Field::Search)) && !self.st.results.is_empty() => {
                let act = self.st.results[self.st.selected.min(self.st.results.len() - 1)].act.clone();
                return self.act(act, self.keyboard());
            }
            VK_TAB => return self.step(if shift { -1 } else { 1 }),
            VK_UP | VK_DOWN if menu => return self.step(if k == VK_UP { -1 } else { 1 }),
            VK_UP | VK_DOWN if searching && self.focus.is_none() => {
                let n = self.st.results.len().min(crate::views::start::ROWS);
                if n > 0 {
                    self.st.selected = (self.st.selected + if k == VK_UP { n - 1 } else { 1 }) % n;
                    self.dirty |= topic::SEARCH;
                }
                return;
            }
            VK_RETURN if self.focus.is_none() => {
                let talking = self.panel() == Some(&What::Spotlight) && self.st.chat.is_some() && !crate::answers::offering(&self.st, self.st.draft(Field::Search));
                if talking && self.st.field == Some(Field::Search) {
                    let text = self.st.draft(Field::Search).trim().to_string();
                    if ctrl {
                        self.build_draft();
                    } else if !text.is_empty() {
                        self.say_on(text);
                    }
                } else if searching {
                    let hit = self.st.results.get(self.st.selected).cloned();
                    if let Some(h) = hit {
                        let admin = h.more.iter().find(|m| ctrl && matches!(m.2, Act::Admin(_))).map(|m| m.2.clone());
                        self.act(admin.unwrap_or(h.act), self.keyboard());
                    }
                } else if let Some(f) = self.st.field {
                    self.submit(f);
                } else if let Some(What::Welcome(n)) = self.panel() {
                    let next = if *n < 2 { Act::Open(What::Welcome(n + 1)) } else { Act::Close };
                    self.act(next, self.keyboard());
                }
                return;
            }
            VK_RETURN | VK_SPACE if self.focus.is_some() => return self.press_focus(false),
            VK_APPS | VK_F10 if (k == VK_APPS || shift) && !menu => return self.press_focus(true),
            _ => {}
        }
        if let (Some(f), None) = (self.st.field, self.focus) {
            if self.edit_key(f, k, ctrl, shift) {
                self.edited(f);
            }
            if f == Field::Notes || !matches!(k, VK_UP | VK_DOWN) {
                return;
            }
        }
        match k {
            VK_LEFT | VK_RIGHT if self.nudge(if k == VK_LEFT { -0.05 } else { 0.05 }) => {}
            VK_LEFT => self.go(-1.0, 0.0),
            VK_RIGHT => self.go(1.0, 0.0),
            VK_UP => self.go(0.0, -1.0),
            VK_DOWN => self.go(0.0, 1.0),
            _ => {}
        }
    }
    /// An action started from the keyboard happens on the open panel.
    pub fn keyboard(&self) -> At {
        if let Some(monitor) = self.in_window.filter(|_| self.shown.panel.is_none()) {
            let r = rect(0.0, 0.0, 0.0, 0.0);
            return At { monitor, slot: Slot::Sheet, from: r, x: 0.0, y: 0.0 };
        }
        let monitor = self.shown.panel.as_ref().map_or(self.st.monitor, |p| p.monitor);
        let r = self.screens.iter().find(|s| s.m.id == monitor).and_then(|s| s.island(Island::Pill)).unwrap_or_default();
        At { monitor, slot: Slot::Pop, from: r, x: r.cx(), y: r.y }
    }
    /// The surface that has the keyboard.
    pub fn front(&self) -> Option<(usize, Slot)> {
        if let Some(id) = self.in_window.filter(|_| self.shown.panel.is_none() && self.shown.menu.is_none()) {
            return Some((self.screens.iter().position(|s| s.m.id == id)?, Slot::Sheet));
        }
        let p = self.shown.menu.as_ref().or(self.shown.panel.as_ref())?;
        let n = self.screens.iter().position(|s| s.m.id == p.monitor)?;
        let slot = [Slot::Menu, Slot::Sheet, Slot::Pop].into_iter().find(|s| self.screens[n].surface(*s).is_some());
        Some((n, slot.or_else(|| crate::overlay::grows_from(&self.st, &p.what).map(Slot::Bar))?))
    }
    /// Move the focus along the reading order.
    fn step(&mut self, by: isize) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all = s.page.order();
        if all.is_empty() {
            return;
        }
        let now = self.focus.filter(|f| f.1 == slot).and_then(|f| all.iter().position(|p| *p == f.2));
        let next = match now {
            Some(i) => (i as isize + by).rem_euclid(all.len() as isize) as usize,
            None if by < 0 => all.len() - 1,
            // From a field to what comes after it.
            None => {
                let field = self.st.field.and_then(|f| all.iter().position(|p| matches!(s.page.spot(*p).map(|s| &s.act), Some(Act::Field(g)) if *g == f)));
                field.map_or(0, |i| (i + 1) % all.len())
            }
        };
        self.focus_on(n, slot, all[next]);
    }
    /// Move the focus to the nearest place in a direction.
    fn go(&mut self, dx: f32, dy: f32) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all: Vec<(Place, Rect)> = s.page.order().into_iter().filter_map(|p| Some((p, s.page.place(p)?))).collect();
        let here = match self.focus.filter(|f| f.1 == slot).and_then(|f| s.page.place(f.2)) {
            Some(r) => r,
            None => match self.st.field.and_then(|f| s.page.edit(f)) {
                Some((r, _)) => r,
                None => return self.step(1),
            },
        };
        let best = all
            .into_iter()
            .filter_map(|(p, r)| {
                let (ox, oy) = (r.cx() - here.cx(), r.cy() - here.cy());
                let (along, across) = if dx != 0.0 { (ox * dx, (oy.abs() - (r.h + here.h) / 2.0).max(0.0)) } else { (oy * dy, (ox.abs() - (r.w + here.w) / 2.0).max(0.0)) };
                let edge = if dx != 0.0 { along - (r.w + here.w) / 2.0 } else { along - (r.h + here.h) / 2.0 };
                (edge > -4.0 && along > 1.0).then(|| (p, edge.max(0.0) + across * 3.0 + if dx != 0.0 { oy.abs() } else { ox.abs() } * 0.2))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((p, _)) = best {
            self.focus_on(n, slot, p);
        }
    }
    fn focus_on(&mut self, n: usize, slot: Slot, p: Place) {
        let act = self.screens[n].spot(slot, p).map(|s| s.0.act.clone());
        if let Some(Act::Field(f)) = act {
            // A field shows its own caret.
            self.show_focus(None);
            self.set_field(Some(f));
            return;
        }
        if self.st.field.is_some() && self.st.field != self.home_field() {
            self.set_field(None);
        }
        self.show_focus(Some((self.screens[n].input, slot, p)));
    }
    pub fn show_focus(&mut self, f: Option<(isize, Slot, Place)>) {
        if f.is_none() && self.focus.is_none() {
            return;
        }
        if let Some((w, slot, _)) = self.focus.filter(|o| f.is_none_or(|n| (n.0, n.1) != (o.0, o.1))) {
            if let Some(n) = self.index(w) {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.focus(cx, &s.what.clone(), None));
            }
        }
        self.focus = f;
        if let Some((w, slot, p)) = f {
            if let Some(n) = self.index(w) {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.focus(cx, &s.what.clone(), Some(p)));
                self.focus_name = self.screens[n].spot(slot, p).map(|s| s.0.label.clone()).unwrap_or_default();
            }
        }
        crate::uia::focused(self);
    }
    fn press_focus(&mut self, menu: bool) {
        let Some((w, slot, p)) = self.focus else { return };
        let Some(n) = self.index(w) else { return };
        let Some((s, r)) = self.screens[n].spot(slot, p).map(|(s, r)| (s.clone(), r)) else { return };
        // Shift+F10 opens the normal menu, never the Shift+right click action (End task).
        let act = if menu { s.alt } else { s.act };
        let (x, y) = if matches!(act, Act::Tray(_) | Act::TrayMenu(_)) { r.center_point() } else { (r.x, r.bottom()) };
        self.act(act, At { monitor: self.screens[n].m.id, slot, from: r, x, y });
    }
    /// Arrow keys on a slider change it.
    fn nudge(&mut self, by: f32) -> bool {
        let Some((w, slot, p)) = self.focus else { return false };
        let Some(n) = self.index(w) else { return false };
        let Some((Act::Slide(s), v)) = self.screens[n].spot(slot, p).map(|(s, _)| (s.act.clone(), s.value)) else { return false };
        self.slide_to(&s, (v + by).clamp(0.0, 1.0));
        self.slide_end(&s);
        true
    }
    /// After repainting: places have new numbers or are gone, and pages may be new.
    pub fn check_focus(&mut self) {
        // A list changed under its chrome: a place kept by number would be another control.
        let swapped: Vec<(isize, Slot)> = self.screens.iter_mut().flat_map(|s| s.swapped().into_iter().map(move |slot| (s.input, slot))).collect();
        if let Some((w, slot, p)) = self.focus.filter(|f| swapped.contains(&(f.0, f.1))) {
            // The tab that was pressed is still there, and the keyboard goes on from it.
            let name = self.index(w).and_then(|n| self.screens[n].spot(slot, p)).map(|s| s.0.label.as_str());
            if name != Some(self.focus_name.as_str()) {
                self.show_focus(None);
            }
        }
        if self.hover.is_some_and(|h| swapped.contains(&(h.0, h.1))) {
            self.hover = None;
        }
        if std::mem::take(&mut self.focus_tray) && self.panel() == Some(&What::Quick(Quick::Main)) && self.shown.menu.is_none() {
            if let Some((n, slot)) = self.front() {
                let p = self.screens[n].surface(slot).and_then(|s| first_tray(s.page.order().into_iter().filter_map(|p| Some((p, &s.page.spot(p)?.act)))));
                if let Some(p) = p {
                    self.focus_on(n, slot, p);
                }
            }
        } else if let Some((w, slot, p)) = self.focus {
            let there = self.index(w).is_some_and(|n| self.screens[n].spot(slot, p).is_some());
            self.show_focus(there.then_some((w, slot, p)));
        }
        if let (Some((w, x, y)), Grab::None) = (self.pointer, &self.grab) {
            if let Some(n) = self.index(w) {
                let over = self.hover;
                let hit = self.screens[n].hit(&self.st, x, y).map(|(s, p)| (w, s, p));
                if hit == over {
                    if let Some((_, slot, place)) = over {
                        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
                // Nothing is boxed on the island at the top: it is one black shape, and stays one.
                let plain = matches!(s.what, What::Island(Island::Pill)) && cx.st.cfg.bar.side(Island::Pill) == Edge::Top;
                s.page.hover(cx, place.filter(|_| !plain))
            });
                    }
                } else {
                    self.point(n, Some((x, y)));
                }
            }
        }
        if self.st.field.is_some() {
            if let Some((n, slot)) = self.front() {
                let s = &self.screens[n];
                if let Some(r) = s.surface(slot).and_then(|f| Some(f.page.caret()?.offset(f.rect.x, f.rect.y))) {
                    let r = crate::surface::px(r, s.scale);
                    win::caret(s.input, r.x as i32, r.y as i32, r.h as i32);
                }
            }
        }
    }

    // Keys pressed anywhere, from the hook.

    pub fn key(&mut self, k: keys::Key) {
        use keys::Key;
        match k {
            Key::Caps => {
                self.st.caps = keys::caps();
                (self.st.keys_until, self.st.keys_caps) = (Some(Instant::now() + Duration::from_millis(1600)), true);
                self.dirty |= topic::VIEW;
                return;
            }
            Key::Layout => {
                self.lang_keys = true;
                return self.after(Tick::Lang, 150);
            }
            _ => {}
        }
        let toggle = |a: &mut App, w: What| {
            if a.panel() == Some(&w) && !a.soft {
                a.close(true)
            } else {
                a.open(w, Some(a.here()), None)
            }
        };
        match k {
            // Answered above.
            Key::Caps | Key::Layout => {}
            Key::Win => {
                if self.shown.panel.is_some() && !self.soft && self.panel() != Some(&What::Start) {
                    self.close(true)
                } else {
                    toggle(self, What::Start)
                }
            }
            Key::Search => toggle(self, What::Start),
            Key::Hot(mods, vk) => {
                if let Some(h) = self.st.cfg.hotkeys.iter().find(|h| h.keys == Chord { mods, vk }) {
                    self.run_hot(h.run);
                }
            }
            Key::Recorded(mods, vk) => self.recorded(Chord { mods, vk }),
            Key::Clips => toggle(self, What::Clips),
            Key::Quick => toggle(self, What::Quick(Quick::Main)),
            Key::Tray => {
                self.open(What::Quick(Quick::Main), Some(self.here()), None);
                // The icons only have places once Quick settings has been painted.
                self.focus_tray = true;
            }
            Key::App(n, new) => {
                // Counted along the bar of the main screen, whatever the others show.
                let at = At { monitor: self.st.main, ..self.keyboard() };
                if let Some(id) = self.st.tasks_on(at.monitor).get(n).map(|t| t.id.clone()) {
                    self.act(if new { Act::NewWindow(id) } else { Act::App(id) }, at);
                }
            }
            Key::VolumeUp => self.volume(2),
            Key::VolumeDown => self.volume(-2),
            Key::Mute => {
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.st.sound.muted ^= true;
                self.volume_shown();
            }
            Key::Switch(back) => {
                if self.st.switch.is_empty() {
                    self.windows();
                    self.switch_all = self.st.wins.iter().map(|w| w.hwnd).collect();
                    self.st.switch = self.switch_all.clone();
                    self.st.selected = 0;
                    self.st.drafts.remove(&Field::Filter);
                    // A quick press switches at once, without showing anything.
                    self.after(Tick::Switcher, 90);
                }
                self.choose(if back { -1 } else { 1 });
            }
            Key::SwitchKey(k) => self.switch_key(VIRTUAL_KEY(k)),
            Key::SwitchDone => {
                let to = self.st.switch.get(self.st.selected).copied();
                self.end_switch();
                if let Some(h) = to {
                    wins::activate(h);
                }
            }
        }
    }
    /// What a shortcut of one's own does. Panels close when it is pressed again.
    fn run_hot(&mut self, run: Run) {
        let toggle = |a: &mut App, w: What| {
            if a.panel() == Some(&w) && !a.soft {
                a.close(true)
            } else {
                a.open(w, Some(a.here()), None)
            }
        };
        match run {
            Run::Start => toggle(self, What::Start),
            Run::Spotlight => toggle(self, What::Spotlight),
            Run::Reminders | Run::Notes => {
                let page = if run == Run::Reminders { REMINDERS } else { MEMOS };
                if self.st.plan_at == Some(page) && self.panel() == Some(&What::Plan) && !self.soft {
                    return self.close(true);
                }
                self.show_page(page);
                if page == REMINDERS {
                    self.set_field(Some(Field::Reminder));
                }
            }
            Run::Clips => toggle(self, What::Clips),
            Run::Quick => toggle(self, What::Quick(Quick::Main)),
            Run::Home => toggle(self, What::Home),
            Run::Clock => toggle(self, What::Clock),
            Run::Weather => toggle(self, What::Weather),
            Run::Plan => toggle(self, What::Plan),
            // Pressed again in front of it, it closes; from anywhere else it comes forward.
            Run::Settings if self.in_window == Some(DIALOG) => self.close_window(DIALOG),
            Run::Settings => self.open_window(What::Settings(Page::General)),
            Run::Work => {
                if self.work_shown() && !self.soft {
                    return self.close(true);
                }
                if self.panel() != Some(&What::Plan) {
                    self.open(What::Plan, Some(self.here()), None);
                }
                self.act(Act::PlanOpen(Some(WORK)), self.keyboard());
            }
            // Pause what runs, or go on with what is paused.
            Run::WorkPause => match self.st.work.active().map(|w| w.running()) {
                Some(true) => self.act(Act::WorkPause, self.keyboard()),
                Some(false) => self.act(Act::WorkResume, self.keyboard()),
                None => self.run_hot(Run::Work),
            },
            Run::WorkFinish => self.act(Act::WorkStop, self.keyboard()),
            Run::Awake => {
                let on = self.st.cfg.general.awake || self.st.awake_until.is_some();
                self.keep_awake((!on).then_some(0));
            }
            Run::Screenshot => self.act(Act::Url("ms-screenclip:".into()), self.keyboard()),
            Run::Blackout => self.act(Act::Blackout, self.keyboard()),
        }
    }
    fn recorded(&mut self, keys: Chord) {
        let Some(run) = self.st.recording else { return };
        match (keys.mods, VIRTUAL_KEY(keys.vk)) {
            (0, VK_ESCAPE) => {}
            (0, VK_BACK | VK_DELETE) => self.set(|c| c.set_hotkey(run, None)),
            _ if keys.usable() => self.set(|c| c.set_hotkey(run, Some(keys))),
            // A plain letter would be lost to everything else: ask again.
            _ => {
                keys::RECORD.store(true, Relaxed);
                return;
            }
        }
        self.st.recording = None;
        self.dirty |= topic::VIEW;
    }
    fn choose(&mut self, by: isize) {
        let n = self.st.switch.len();
        if n > 0 {
            self.st.selected = (self.st.selected as isize + by).rem_euclid(n as isize) as usize;
            self.dirty |= topic::VIEW;
        }
    }
    pub fn open_switcher(&mut self) {
        if keys::SWITCHING.load(Relaxed) && !self.switch_all.is_empty() {
            self.open(What::Switcher, Some(self.here()), None);
        }
    }
    pub fn end_switch(&mut self) {
        self.cancel(Tick::Switcher);
        keys::SWITCHING.store(false, Relaxed);
        self.st.switch.clear();
        self.switch_all.clear();
        if self.panel() == Some(&What::Switcher) {
            self.close(false);
        }
    }
    fn switch_key(&mut self, k: VIRTUAL_KEY) {
        let filter = !self.st.draft(Field::Filter).is_empty();
        match k {
            VK_ESCAPE => return self.end_switch(),
            VK_LEFT => return self.choose(-1),
            VK_RIGHT => return self.choose(1),
            VK_UP | VK_DOWN => return self.go_switcher(if k == VK_UP { -1.0 } else { 1.0 }),
            VK_DELETE => {
                if let Some(h) = self.st.switch.get(self.st.selected).copied() {
                    wins::close(h);
                    self.st.switch.retain(|x| *x != h);
                    self.switch_all.retain(|x| *x != h);
                    self.st.selected = self.st.selected.min(self.st.switch.len().saturating_sub(1));
                    self.dirty |= topic::VIEW;
                }
                return;
            }
            VK_RETURN => return self.key(keys::Key::SwitchDone),
            VIRTUAL_KEY(0x31..=0x39) if !filter => {
                let i = (k.0 - VK_1.0) as usize;
                if i < self.st.switch.len() {
                    self.st.selected = i;
                    self.key(keys::Key::SwitchDone);
                }
                return;
            }
            VK_BACK => self.st.drafts.entry(Field::Filter).or_default().delete(Move::Left),
            _ => {
                let c = unsafe { char::from_u32(MapVirtualKeyW(k.0 as u32, MAPVK_VK_TO_CHAR) & 0xffff) };
                let Some(c) = c.filter(|c| c.is_alphanumeric() || *c == ' ') else { return };
                self.st.drafts.entry(Field::Filter).or_default().insert(&c.to_lowercase().to_string());
            }
        }
        self.filter_switcher();
    }
    /// One row up or down.
    fn go_switcher(&mut self, dy: f32) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let Some(here) = s.page.out.spots.get(self.st.selected).map(|s| s.r) else { return };
        let best = s.page.out.spots.iter().enumerate().filter(|(_, s)| (s.r.y - here.y) * dy > 1.0).min_by(|a, b| {
            let d = |r: &Rect| (r.y - here.y).abs() * 10.0 + (r.cx() - here.cx()).abs();
            d(&a.1.r).total_cmp(&d(&b.1.r))
        });
        if let Some((i, _)) = best {
            self.st.selected = i;
            self.dirty |= topic::VIEW;
        }
    }
    fn filter_switcher(&mut self) {
        let q = self.st.draft(Field::Filter).trim().to_string();
        let st = &self.st;
        let fits = |h: &isize| {
            let Some(w) = st.wins.iter().find(|w| w.hwnd == *h) else { return false };
            let app = st.owner.get(h).map(|o| st.app_name(o)).unwrap_or_default();
            q.is_empty() || smooth_core::search::score(&q, &app).max(smooth_core::search::score(&q, &w.title)).is_some()
        };
        let v: Vec<isize> = self.switch_all.iter().filter(|h| fits(h)).copied().collect();
        self.st.switch = v;
        self.st.selected = 0;
        self.dirty |= topic::VIEW | topic::EDIT;
        if self.waiting(Tick::Switcher) {
            self.later(Tick::Switcher, 0);
        }
    }

    /// Put a panel that opened by itself under the user's control.
    fn keep_open(&mut self, h: isize) {
        self.soft = false;
        self.cancel(Tick::Unhover);
        if !self.run.hands_off {
            win::focus(h);
        }
    }

    // Dragging from other programs.

    pub fn dragged(&mut self, h: isize, at: Option<(i32, i32)>) {
        let Some(n) = self.index(h) else { return };
        match at {
            Some((x, y)) => {
                self.at_the_edge(n);
                let (x, y) = self.screens[n].point(x, y);
                let on_pill = matches!(self.screens[n].hit(&self.st, x, y), Some((Slot::Bar(Island::Pill), _)));
                if on_pill && self.shown.panel.is_none() && self.st.cfg.home.stash {
                    (self.st.tab, self.st.day) = (Tab::Stash, self.st.today());
                    if let (m, Some(r)) = (self.screens[n].m.id, self.screens[n].island(Island::Pill)) {
                        self.open_soft(What::Home, m, r);
                    }
                }
                self.cancel(Tick::Unhover);
            }
            None => self.after(Tick::Unhover, 350),
        }
    }
    pub fn dropped(&mut self, _h: isize, files: Vec<String>, text: Option<String>) {
        use smooth_core::stash::StashKind;
        if !files.is_empty() {
            self.keep(StashKind::Files(files));
        } else if let Some(t) = text.filter(|t| !t.trim().is_empty()) {
            self.keep(StashKind::Text(t));
        }
        self.after(Tick::Unhover, 1200);
    }
    /// Asked for by a screen reader.
    pub fn asked(&mut self, h: isize, id: usize, what: Ask) {
        let Some((slot, place)) = crate::uia::decode(id) else { return };
        let Some(n) = self.index(h) else { return };
        let Some((s, r)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
        match (what, &s.act) {
            (Ask::Focus, _) => self.focus_on(n, slot, place),
            (Ask::Value(v), Act::Slide(x)) => {
                self.slide_to(x, v);
                self.slide_end(x);
            }
            (Ask::Text(t), Act::Field(f)) => {
                self.set_field(Some(*f));
                self.st.drafts.insert(*f, TextBox::new(&t));
                self.dirty |= topic::EDIT;
                self.edited(*f);
            }
            _ => self.act(s.act, At { monitor: self.screens[n].m.id, slot, from: r, x: r.x, y: r.bottom() }),
        }
    }

    /// Beside the pointer, far enough for its shadow not to change the colour being picked.
    pub fn cursor_tip(&mut self, text: String, x: i32, y: i32) {
        let id = util::monitor_at(x, y);
        let Some(s) = self.screens.iter().find(|s| s.m.id == id) else { return };
        let (ux, uy) = s.point(x - s.m.x, y - s.m.y);
        let side = if ux + 180.0 > s.ctx.w { -90.0 } else { 90.0 };
        self.shown.picker = Some(Panel { what: What::Tip(text), monitor: id, from: rect(ux + side - 20.0, uy + 10.0, 40.0, 20.0) });
        self.dirty |= topic::VIEW;
    }
}

fn first_tray<'a>(mut spots: impl Iterator<Item = (Place, &'a Act)>) -> Option<Place> {
    spots.find_map(|(p, a)| matches!(a, Act::Tray(_)).then_some(p))
}

fn pointer_moved(origin: &mut Option<(i32, i32)>, at: (i32, i32)) -> bool {
    match *origin {
        Some(start) if (at.0 - start.0).abs().max((at.1 - start.1).abs()) <= 4 => false,
        Some(_) => {
            *origin = None;
            true
        }
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn win_b_skips_controls_and_hidden_icons() {
        let controls = [(Place::Chrome(0), &Act::Wifi(true))];
        assert_eq!(first_tray(controls.into_iter()), None);
        let icons = [(Place::Chrome(1), &Act::Tray(3)), (Place::Chrome(2), &Act::Tray(6))];
        assert_eq!(first_tray(controls.into_iter().chain(icons)), Some(Place::Chrome(1)));
    }

    #[test]
    fn switcher_ignores_still_cursor_until_it_moves() {
        let mut origin = Some((500, 300));
        assert!(!pointer_moved(&mut origin, (500, 300)));
        assert!(!pointer_moved(&mut origin, (504, 297)));
        assert_eq!(origin, Some((500, 300)));
        assert!(pointer_moved(&mut origin, (505, 300)));
        assert_eq!(origin, None);
        assert!(pointer_moved(&mut origin, (500, 300)));
    }
}
