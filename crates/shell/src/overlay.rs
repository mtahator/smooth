//! One screen: its two windows, the islands and whatever is open above them.
use crate::clips::Flight;
use crate::layout;
use crate::state::*;
use crate::surface::{px, Cx, Place, Surface};
use crate::ui::{Ctx, Spot};
use crate::views;
use crate::win;
use smooth_compose::parts::{Frame, Lens};
use smooth_compose::play::{Away, Carrier, Held, Touch};
use smooth_compose::{Backdrop, Bitmap, Gfx, GlassStyle, Layer, Shadow, Thumbs};
use smooth_core::color::Color;
use smooth_core::config::{Edge, Island, Zone};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use smooth_platform::taskbar::Strip;
use smooth_platform::util::Monitor;
use smooth_platform::wins::Landing;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows_numerics::Vector3;

/// Something open on a screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub what: What,
    pub monitor: isize,
    /// What it belongs to: an island, a button, the point of a click.
    pub from: Rect,
}

/// A window taken from the bar by its picture, on its way to another place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cargo {
    pub win: isize,
    /// The pointer, on the desktop, and where on the picture it holds it, in units of the interface.
    pub at: (i32, i32),
    pub grip: (f32, f32),
    /// The part of the desktop where letting go puts it back.
    pub home: Rect,
    /// Where it goes when it is let go now, if anywhere.
    pub to: Option<Landing>,
}

/// Which island a panel grows out of, if it does.
/// The island that took one in.
fn t_leader(shown: &Shown) -> Island {
    shown.merged.map_or(Island::Pill, |m| m.1)
}

pub fn grows_from(st: &State, w: &What) -> Option<Island> {
    if st.cfg.bar.floating_panels {
        None
    } else {
        panel_owner(w)
    }
}

/// The island that normally expands, even when the panel is set to float.
pub fn panel_owner(w: &What) -> Option<Island> {
    match w {
        What::Home | What::Start | What::Code | What::Clips | What::Shot | What::Update => Some(Island::Pill),
        _ => None,
    }
}
/// The island this panel takes the place of. A panel asked for on the other bar than its island
/// does not: it opens where it was asked for, or it would be out of sight across the screen.
pub fn grows(st: &State, ctx: Ctx, p: &Panel) -> Option<Island> {
    grows_from(st, &p.what).filter(|i| layout::low(st, ctx, p.from.cy()) == (st.cfg.bar.side(*i) == Edge::Bottom))
}
pub fn in_the_middle(w: &What) -> bool {
    matches!(w, What::Settings(_) | What::Welcome(_) | What::Switcher | What::Spotlight)
}

/// How much of the bar a screen shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Here,
    /// Only the pill, because it has something to say.
    Pill,
    /// Nothing of it, but there is a panel in the middle of the screen.
    Panel,
    /// Nothing at all, and the window is gone too.
    Gone,
}

/// Is the island on the bar that was asked for? Without such a wish every island is.
fn on_edge(only: Option<Edge>, st: &State, i: Island) -> bool {
    only.is_none_or(|e| st.cfg.bar.side(i) == e)
}

/// What decides about that.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scene {
    /// The bar is not wanted right now.
    pub away: bool,
    /// The pointer called it back.
    pub revealed: bool,
    /// Something belonging to the bar is open.
    pub used: bool,
    pub middle: bool,
    pub news: bool,
}
impl Side {
    pub fn of(s: Scene) -> Side {
        match s {
            _ if !s.away || s.revealed || s.used => Side::Here,
            _ if s.news => Side::Pill,
            _ if s.middle => Side::Panel,
            _ => Side::Gone,
        }
    }
    pub fn shows(self, i: Island) -> bool {
        match self {
            Side::Here => true,
            Side::Pill => i == Island::Pill,
            Side::Panel | Side::Gone => false,
        }
    }
}

#[derive(Default, Clone)]
pub struct Shown {
    pub panel: Option<Panel>,
    pub menu: Option<Panel>,
    pub tip: Option<Panel>,
    /// The colour preview outlives hover and the bar itself.
    pub picker: Option<Panel>,
    /// An island under the pointer while it is being dragged, and the pointer's place.
    pub held: Option<(Island, f32, f32)>,
    /// The island the dragged one would join.
    pub onto: Option<Island>,
    /// One island that has just gone into another, and one that has just come out of another.
    pub merged: Option<(Island, Island)>,
    pub torn: Option<(Island, Island)>,
    pub cargo: Option<Cargo>,
    /// The page of the settings window, while it is open.
    pub settings: Option<Page>,
    /// Whether the window of the locked folder is.
    pub vault: bool,
}
impl Shown {
    /// What the window with this number shows, while it is wanted.
    pub fn window(&self, id: isize) -> Option<What> {
        match id {
            DIALOG => self.settings.map(What::Settings),
            VAULT_WINDOW => self.vault.then_some(What::Vault),
            _ => None,
        }
    }
}

/// The neck of water between an island and the one it has just come off, or is going into.
/// The one outline round everything on an edge: filled under the islands, drawn round over them.
struct Water {
    under: Layer,
    over: Layer,
    edge: Edge,
    ring: Color,
    drawn: Vec<smooth_motion::blob::Shape>,
}

struct Goo {
    layer: Layer,
    ends: (Island, Island),
    color: Color,
}

/// The layers of a screen, from the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Menu,
    Sheet,
    Pop,
    Bar(Island),
}

/// A window of its own is a screen with one thing on it. No monitor has these numbers.
pub const DIALOG: isize = -0x5E77;
pub const VAULT_WINDOW: isize = -0x5E78;

pub struct Overlay {
    /// Not a screen but a window of its own.
    pub dialog: bool,
    pub m: Monitor,
    pub scale: f32,
    pub ctx: Ctx,
    pub show: isize,
    pub input: isize,
    gfx: Rc<Gfx>,
    _target: DesktopWindowTarget,
    /// The islands, and what opens above them.
    bars: ContainerVisual,
    panels: ContainerVisual,
    touch: Touch,
    style: GlassStyle,
    wall: Option<Layer>,
    /// The picture live glass shows, and the last one it got.
    live: Option<Layer>,
    frame: Option<Rc<Bitmap>>,
    lens: Lens,
    thumbs: Thumbs,
    thumbs_at: Option<Instant>,
    strip: Option<Strip>,
    second_strip: Option<Strip>,
    pub bar: Vec<(Island, Surface)>,
    /// What takes each of them over the edge and back.
    carriers: Vec<(Island, Carrier)>,
    pop: Option<Surface>,
    sheet: Option<Surface>,
    menu: Option<Surface>,
    tip: Option<Surface>,
    /// The picture under the pointer, and the outline and the shade of the place the window goes to.
    cargo: Option<Surface>,
    target: Option<[Frame; 2]>,
    leaving: Vec<(Surface, Option<Carrier>)>,
    goo: Option<Goo>,
    /// While arranging, the water each bar is made of.
    water: Vec<Water>,
    /// Drag previews fading out after a drop, and when to remove them.
    fading_drags: Vec<(ContainerVisual, Instant)>,
    /// Only one screenshot can own the pill. Fading clipboard drags are independent.
    shot_flight: Option<ContainerVisual>,
    /// What is being dragged out of the stash.
    held: Option<Held>,
    region: Vec<(i32, i32, i32, i32, i32)>,
    pub side: Side,
    /// The pill is out without the others, so it takes the middle of the screen.
    alone: bool,
    /// What was out of sight goes to its new place unseen.
    unseen: bool,
    /// Something is full screen here, and the edge belongs to it.
    kept_off: bool,
    /// With two bars, the one the pointer has called while the other stays away.
    pub only: Option<Edge>,
    /// Do not disturb: the island at the top is put away until the pointer goes for it.
    pub tucked: bool,
    hide_at: Option<Instant>,
}

impl Overlay {
    pub fn new(gfx: &Rc<Gfx>, st: &State, m: &Monitor) -> Result<Overlay> {
        let (show, input) = win::pair(m.x, m.y, m.w, m.h)?;
        Self::inside(gfx, st, m, show, input).inspect_err(|_| {
            win::destroy(input);
            win::destroy(show);
        })
    }
    /// A window of its own, in the middle of the given monitor.
    pub fn window(gfx: &Rc<Gfx>, st: &State, on: &Monitor, id: isize) -> Result<Overlay> {
        let scale = on.scale * st.cfg.general.size.factor();
        let (title, w) = if id == VAULT_WINDOW { (tr("Locked folder"), views::locked::W) } else { (tr("Settings"), views::settings::W) };
        // As high as the settings, by which such a window knows its own scale.
        let h = views::settings::H;
        // Smaller where the screen is small, keeping its shape.
        let scale = scale.min(on.w as f32 / (w + 24.0)).min(on.h as f32 / (h + 72.0));
        let (w, h) = ((w * scale).round() as i32, (h * scale).round() as i32);
        let off = if id == VAULT_WINDOW { (48.0 * scale) as i32 } else { 0 };
        let at = Monitor { id, x: on.x + ((on.w - w) / 2 + off).min(on.w - w).max(0), y: on.y + (on.h - h) / 2, w, h, scale: scale / st.cfg.general.size.factor(), ..on.clone() };
        let hwnd = win::dialog(title, at.x, at.y, w, h)?;
        let mut o = Self::inside(gfx, st, &at, hwnd, hwnd).inspect_err(|_| win::destroy(hwnd))?;
        o.dialog = true;
        o.side = Side::Panel;
        Ok(o)
    }
    fn inside(gfx: &Rc<Gfx>, st: &State, m: &Monitor, show: isize, input: isize) -> Result<Overlay> {
        let scale = m.scale * st.cfg.general.size.factor();
        let c = &gfx.compositor;
        // Not the topmost layer: live pictures of windows go above it.
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(smooth_platform::util::hwnd(show), false)? };
        let root = c.CreateContainerVisual()?;
        target.SetRoot(&root)?;
        let (bars, panels) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        let glow = st.pal.accent;
        let touch = Touch::new(gfx, (620.0 * scale, 150.0 * scale), glow.alpha(0.55))?;
        root.Children()?.InsertAtTop(&touch.visual)?;
        root.Children()?.InsertAtTop(&bars)?;
        root.Children()?.InsertAtTop(&panels)?;
        let o = Overlay {
            dialog: false,
            ctx: Ctx { apps: 0, monitor: m.id, w: m.w as f32 / scale, h: m.h as f32 / scale },
            m: m.clone(),
            scale,
            show,
            input,
            gfx: gfx.clone(),
            _target: target,
            bars,
            panels,
            touch,
            style: GlassStyle::new(gfx, Backdrop::Solid, scale, Self::shadow(st))?,
            wall: None,
            live: None,
            frame: None,
            lens: Lens::new(gfx)?,
            thumbs: Thumbs::new(show),
            thumbs_at: None,
            strip: None,
            second_strip: None,
            bar: vec![],
            carriers: vec![],
            pop: None,
            sheet: None,
            menu: None,
            tip: None,
            cargo: None,
            target: None,
            leaving: vec![],
            goo: None,
            water: vec![],
            fading_drags: vec![],
            shot_flight: None,
            held: None,
            region: vec![],
            side: Side::Here,
            alone: false,
            unseen: false,
            kept_off: false,
            only: None,
            tucked: false,
            hide_at: None,
        };
        win::visible(show, true);
        win::visible(input, true);
        Ok(o)
    }
    fn shadow(st: &State) -> Shadow {
        let look = &st.cfg.look;
        let strength = look.shadow * if st.pal.dark { 1.0 } else { 0.55 };
        Shadow { strength, size: look.shadow_size, drop: look.shadow_drop }
    }
    /// Where along an edge the pointer calls its bar, from and to. Windows have their close keys and
    /// tabs in the corners of the top, so up there only the middle does, as wide as what stands in it.
    pub fn calling(&self, st: &State, edge: Edge) -> (f32, f32) {
        if edge == Edge::Bottom {
            return (0.0, self.ctx.w);
        }
        let middle = self.bar.iter().filter(|b| st.cfg.bar.side(b.0) == edge && st.cfg.bar.zone(b.0) == Zone::Middle);
        let half = self.ctx.w / 2.0;
        middle.fold((half - 180.0, half + 180.0), |span, b| (span.0.min(b.1.rect.x - 24.0), span.1.max(b.1.rect.right() + 24.0)))
    }
    /// Pixels of the window as units of the interface.
    pub fn point(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, y as f32 / self.scale)
    }

    /// Glass made of a blurred picture of the wallpaper; `None` for live blur or a plain colour.
    pub fn restyle(&mut self, st: &State, motion: Motion, solid: bool, wall: Option<&Rc<Bitmap>>, live: bool) -> Result<()> {
        self.live = None;
        let backdrop = match wall {
            _ if solid => Backdrop::Solid,
            _ if live => {
                let l = self.gfx.layer()?;
                let (w, h) = (self.m.w as f32 / 8.0, self.m.h as f32 / 8.0);
                // Until the first picture arrives.
                l.paint(w, h, 1.0, |p| match &self.frame {
                    Some(f) => p.image(f, p.area(), 0.0, 1.0),
                    None => p.fill(p.area(), 0.0, st.pal.solid),
                })?;
                l.stretch()?;
                let brush = l.brush().cast()?;
                self.live = Some(l);
                Backdrop::Wallpaper(brush)
            }
            Some(b) => {
                let l = self.gfx.layer()?;
                l.paint(b.w as f32, b.h as f32, 1.0, |p| p.image(b, p.area(), 0.0, 1.0))?;
                l.stretch()?;
                let brush = l.brush().cast()?;
                self.wall = Some(l);
                Backdrop::Wallpaper(brush)
            }
            None if st.cfg.look.glass == smooth_core::config::Glass::Frost => Backdrop::Clear,
            None => Backdrop::Live,
        };
        self.style = GlassStyle::new(&self.gfx, backdrop, self.scale, Self::shadow(st))?;
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        for s in self.bar.iter_mut().map(|b| &mut b.1).chain([&mut self.pop, &mut self.sheet, &mut self.menu, &mut self.tip, &mut self.cargo].into_iter().flatten()) {
            s.redo(&cx, &self.style)?;
        }
        self.target = None;
        Ok(())
    }

    /// A newer picture of what is underneath.
    pub fn backdrop(&mut self, frame: Rc<Bitmap>) -> Result<()> {
        if let Some(l) = &self.live {
            l.paint(frame.w as f32, frame.h as f32, 1.0, |p| p.image(&frame, p.area(), 0.0, 1.0))?;
            self.frame = Some(frame);
        }
        Ok(())
    }
    /// Keep both windows of this screen out of pictures of it, or let them be seen again.
    pub fn hide_from_capture(&self, on: bool) -> bool {
        let shown = smooth_platform::backdrop::hide_from_capture(self.show, on);
        smooth_platform::backdrop::hide_from_capture(self.input, on);
        shown
    }

    /// The places that have glass, in the screen's pixels. The thin strips that call the bar back have none.
    pub fn under(&self) -> Vec<(i32, i32, i32, i32)> {
        self.region.iter().filter(|r| r.3 - r.1 > (4.0 * self.scale) as i32).map(|r| (r.0, r.1, r.2, r.3)).collect()
    }
    /// Keep maximised windows off the bar.
    pub fn reserve(&mut self, st: &State, on: bool) {
        if !on {
            (self.strip, self.second_strip) = (None, None);
            return;
        }
        let scale = self.scale;
        let height = |e: Edge| (layout::strip(st, e) * scale).round() as i32;
        let main = st.cfg.bar.edge;
        let other = if main == Edge::Bottom { Edge::Top } else { Edge::Bottom };
        self.strip.get_or_insert_with(|| Strip::new(self.show, win::STRIP)).set(&self.m, main == Edge::Top, height(main));
        if st.cfg.bar.second {
            // Windows knows a strip by its window, so the second one needs another.
            self.second_strip.get_or_insert_with(|| Strip::new(self.input, win::STRIP)).set(&self.m, main == Edge::Bottom, height(other));
        } else {
            self.second_strip = None;
        }
    }
    /// The part of the monitor the bar needs, down to the edge: `left, top, right, bottom`.
    pub fn area(&self, st: &State) -> (i32, i32, i32, i32) {
        let (m, h) = (&self.m, ((layout::strip(st, st.cfg.bar.edge) + 4.0 - layout::MARGIN) * self.scale).round() as i32);
        match st.cfg.bar.edge {
            Edge::Bottom => (m.x, m.y + m.h - h, m.x + m.w, m.y + m.h),
            Edge::Top => (m.x, m.y, m.x + m.w, m.y + h),
        }
    }
    pub fn forget_strip(&mut self) {
        (self.strip, self.second_strip) = (None, None);
    }

    /// Bring everything on this screen in line with the state.
    pub fn refresh(&mut self, st: &State, motion: Motion, shown: &Shown, dirty: u32) -> Result<()> {
        let sh = self.gfx.shared.clone();
        if self.dialog {
            return self.refresh_window(st, motion, shown, dirty);
        }
        let mine = |p: &Option<Panel>| p.clone().filter(|p| p.monitor == self.m.id);
        let (panel, menu, tip) = (mine(&shown.panel), mine(&shown.menu), mine(&shown.picker).or_else(|| mine(&shown.tip)));
        let from = panel.as_ref().and_then(|p| grows(st, self.ctx, p));
        let grown = from.zip(panel.as_ref()).map(|(i, p)| (i, views::size(st, &sh, self.ctx, &p.what)));
        let mut places = layout::islands(st, &sh, &mut self.ctx, grown);
        // Adding a pin changes the width of the whole bar. Keep the switches under the pointer.
        if matches!(panel.as_ref().map(|p| &p.what), Some(What::Quick(Quick::Tray))) {
            let old = self.surface(Slot::Bar(Island::Status)).filter(|s| s.what == What::Quick(Quick::Tray));
            if let (Some(old), Some((_, new))) = (old, places.iter().find(|p| p.0 == Island::Status)) {
                let dx = old.rect.x - new.x;
                places.retain_mut(|(i, r)| {
                    r.x += dx;
                    *i == Island::Status || (r.x >= layout::MARGIN && r.right() <= self.ctx.w - layout::MARGIN)
                });
            }
        }
        if self.alone {
            if let Some(p) = places.iter_mut().find(|p| p.0 == Island::Pill) {
                p.1.x = ((self.ctx.w - p.1.w) / 2.0).round();
            }
        }
        if let Some((i, x, y)) = shown.held {
            if let Some(p) = places.iter_mut().find(|p| p.0 == i) {
                p.1.x = x - p.1.w / 2.0;
                // Wherever it is carried, also across the screen.
                p.1.y = (y - p.1.h / 2.0).clamp(0.0, self.ctx.h - p.1.h);
            }
        }
        let bottom = st.cfg.bar.edge == Edge::Bottom;
        let edge = if bottom { (0.5, 1.0) } else { (0.5, 0.0) };
        let anchor = |i: Island| if st.cfg.bar.side(i) == Edge::Bottom { (0.5, 1.0) } else { (0.5, 0.0) };
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let size = (self.m.w as f32, self.m.h as f32);
        let first = self.bar.is_empty();
        let unseen = std::mem::take(&mut self.unseen);

        let mut old = std::mem::take(&mut self.bar);
        for (i, r) in &places {
            let what = panel.as_ref().map(|p| &p.what).filter(|_| from == Some(*i)).cloned().unwrap_or(What::Island(*i));
            match old.iter().position(|b| b.0 == *i) {
                Some(k) => {
                    let (_, mut s) = old.remove(k);
                    let held = shown.held.is_some_and(|h| h.0 == *i);
                    let opens = matches!(s.what, What::Island(_)) && !matches!(what, What::Island(_));
                    // Growing swings a little, going back does not.
                    let spring = match panel {
                        _ if unseen => None,
                        // Close behind the pointer, without jumps.
                        _ if held => motion.follow(),
                        None if r.w <= s.rect.w && r.h <= s.rect.h => motion.retreat(),
                        _ => motion.panel(),
                    };
                    s.update(&cx, &what, *r, dirty, spring)?;
                    s.glass.bare(*i == Island::Pill && matches!(s.what, What::Island(_)) && views::drops::on(st))?;
                    // Carried to the other edge, it changes its glass.
                    if s.black != st.black(&s.what) {
                        s.redo(&cx, &self.style)?;
                    }
                    if opens || held {
                        s.glass.lift(0.0, motion.feedback())?;
                        // Panels lie above the other islands.
                        if let Some((_, c)) = self.carriers.iter().find(|c| c.0 == *i) {
                            self.bars.Children()?.Remove(&c.visual)?;
                            self.bars.Children()?.InsertAtTop(&c.visual)?;
                        }
                    }
                    if *i == Island::Apps {
                        s.page.turn(&cx, panel.as_ref().is_some_and(|p| p.what == What::Start))?;
                    }
                    self.bar.push((*i, s));
                }
                None => {
                    let s = Surface::new(&cx, &self.style, size, &what, *r, anchor(*i))?;
                    // Pulled off another, it flows out of where that one is.
                    let source = shown.torn.filter(|t| t.0 == *i).and_then(|t| self.bar.iter().chain(old.iter()).find(|b| b.0 == t.1).map(|b| b.1.rect));
                    if let Some(from) = source.filter(|_| !first) {
                        // Out of the very place it was taken by.
                        let start = shown.held.filter(|h| h.0 == *i).map_or(from.right() - r.h, |h| (h.1 - r.h / 2.0).clamp(from.x, (from.right() - r.h).max(from.x)));
                        s.glass.move_to(s.shape(&cx, rect(start, from.y, r.h, r.h)), None)?;
                        s.glass.move_to(s.shape(&cx, *r), motion.panel())?;
                        if let Some((_, other)) = shown.torn.filter(|_| !motion.reduced) {
                            join_water(&mut self.goo, &self.gfx, &self.bars, st, (*i, other))?;
                        }
                    }
                    s.glass.bare(*i == Island::Pill && matches!(what, What::Island(_)) && views::drops::on(st))?;
                    let c = Carrier::new(&self.gfx, &s.glass)?;
                    self.bars.Children()?.InsertAtTop(&c.visual)?;
                    if first || !self.out(st, *i) {
                        c.stow()?;
                        s.glass.show()?;
                    } else {
                        s.glass.pop_in(px(*r, self.scale).center_point(), motion.popover())?;
                    }
                    self.carriers.push((*i, c));
                    self.bar.push((*i, s));
                }
            }
        }
        for (i, s) in old {
            // Taken into another, it runs into that one, which wobbles as it gets there.
            let into = shown.merged.filter(|m| m.0 == i).and_then(|m| self.bar.iter().find(|b| b.0 == m.1));
            match into {
                Some((_, t)) => {
                    let to = places.iter().find(|p| p.0 == t_leader(shown)).map_or(t.rect, |p| p.1);
                    s.glass.move_to(s.shape(&cx, rect(to.right() - to.h, to.y, to.h, to.h)), motion.panel())?;
                    t.glass.splash(motion.popover().mul_f32(2.6))?;
                    if let Some((_, other)) = shown.merged.filter(|_| !motion.reduced) {
                        join_water(&mut self.goo, &self.gfx, &self.bars, st, (i, other))?;
                    }
                    s.glass.pop_out(motion.popover().mul_f32(1.6))?;
                }
                None => s.glass.pop_out(motion.popover())?,
            }
            let c = self.carriers.iter().position(|c| c.0 == i).map(|k| self.carriers.remove(k).1);
            self.leaving.push((s, c));
        }

        self.fill(st)?;
        self.pour(Instant::now());
        if first {
            self.carry(st, motion, None, |i| self.out(st, i).then_some(true));
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };

        // What floats: at most one popover, one sheet, one menu, one tooltip.
        let floating = |p: &Option<Panel>, sheet: bool| p.clone().filter(|p| grows(st, cx.ctx, p).is_none() && in_the_middle(&p.what) == sheet);
        let apps = places.iter().find(|i| i.0 == Island::Apps && st.cfg.bar.magnify).map(|i| i.1);
        let rect_of = |p: &Panel| {
            let s = views::size(st, &sh, cx.ctx, &p.what);
            match &p.what {
                // Its top stays where it is while the list under it grows.
                What::Spotlight => layout::upper(cx.ctx, s),
                w if in_the_middle(w) => layout::middle(cx.ctx, s),
                What::Menu(_) => layout::at(st, cx.ctx, p.from.x, p.from.y, s),
                // Magnified apps reach above the bar.
                What::Tip(_) => layout::above(st, cx.ctx, p.from, s, if apps.is_some_and(|a| a.contains(p.from.cx(), p.from.cy())) { 19.0 } else { 9.0 }),
                w if st.cfg.bar.floating_panels && panel_owner(w).is_some() => layout::popover(st, cx.ctx, p.from, s),
                _ => layout::above(st, cx.ctx, p.from, s, 10.0),
            }
        };
        let slots = [(&mut self.pop, floating(&panel, false), edge), (&mut self.sheet, floating(&panel, true), (0.5, 0.5)), (&mut self.menu, menu, (0.0, 0.0)), (&mut self.tip, tip, edge)];
        for (slot, want, anchor) in slots {
            match (slot.as_mut(), want) {
                (Some(s), Some(p)) => {
                    let r = rect_of(&p);
                    let jump = matches!(p.what, What::Menu(_)) && s.what != p.what;
                    s.update(&cx, &p.what, r, dirty, if jump { None } else { motion.follow().filter(|_| s.what == p.what).or(motion.panel()) })?;
                }
                (None, Some(p)) => {
                    let r = rect_of(&p);
                    let s = Surface::new(&cx, &self.style, size, &p.what, r, anchor)?;
                    self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                    let at = match &p.what {
                        What::Menu(_) => (p.from.x, p.from.y),
                        _ if anchor == (0.5, 0.5) => (r.cx(), r.cy()),
                        _ => (p.from.cx(), if bottom { r.bottom() } else { r.y }),
                    };
                    let time = if p.what == What::Switcher { motion.popover().mul_f32(0.6) } else { motion.popover() };
                    s.glass.pop_in((at.0 * self.scale, at.1 * self.scale), time)?;
                    *slot = Some(s);
                }
                (Some(_), None) => {
                    let s = slot.take().unwrap();
                    s.glass.pop_out(motion.popover().mul_f32(0.8))?;
                    self.leaving.push((s, None));
                }
                (None, None) => {}
            }
        }
        self.haul(st, motion, shown.cargo.as_ref(), dirty)?;
        if self.cargo.is_none() {
            self.pictures(motion);
        }
        self.mask(st);
        Ok(())
    }

    /// A window has its page, and whatever menu or tip belongs to it.
    fn refresh_window(&mut self, st: &State, motion: Motion, shown: &Shown, dirty: u32) -> Result<()> {
        let Some(what) = shown.window(self.m.id) else { return Ok(()) };
        let sh = self.gfx.shared.clone();
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let size = (self.m.w as f32, self.m.h as f32);
        let mine = |p: &Option<Panel>| p.clone().filter(|p| p.monitor == self.m.id);
        let all = rect(0.0, 0.0, self.ctx.w, self.ctx.h);
        match self.sheet.as_mut() {
            Some(s) => s.update(&cx, &what, all, dirty, None)?,
            None => {
                let s = Surface::new(&cx, &self.style, size, &what, all, (0.5, 0.5))?;
                self.panels.Children()?.InsertAtBottom(&s.glass.root)?;
                s.glass.show()?;
                self.sheet = Some(s);
            }
        }
        for (slot, want) in [(&mut self.menu, mine(&shown.menu)), (&mut self.tip, mine(&shown.tip))] {
            let place = |p: &Panel| {
                let s = views::size(st, &sh, cx.ctx, &p.what);
                match p.what {
                    What::Menu(_) => layout::at(st, cx.ctx, p.from.x, p.from.y, s),
                    _ => layout::above(st, cx.ctx, p.from, s, 9.0),
                }
            };
            match (slot.as_mut(), want) {
                (Some(s), Some(p)) => {
                    let r = place(&p);
                    s.update(&cx, &p.what, r, dirty, None)?;
                }
                (None, Some(p)) => {
                    let s = Surface::new(&cx, &self.style, size, &p.what, place(&p), (0.0, 0.0))?;
                    self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                    s.glass.pop_in((p.from.x * self.scale, p.from.y * self.scale), motion.popover())?;
                    *slot = Some(s);
                }
                (Some(_), None) => {
                    let s = slot.take().unwrap();
                    s.glass.pop_out(motion.popover())?;
                    self.leaving.push((s, None));
                }
                (None, None) => {}
            }
        }
        Ok(())
    }

    /// The picture of a carried window, if any of it is on this screen.
    fn card(&self, c: &Cargo) -> Option<Rect> {
        let (x, y) = self.point(c.at.0 - self.m.x, c.at.1 - self.m.y);
        let (w, h) = views::widgets::PREVIEW;
        let r = rect(x - c.grip.0, y - c.grip.1, w, h);
        (r.right() > 0.0 && r.x < self.ctx.w && r.bottom() > 0.0 && r.y < self.ctx.h).then_some(r)
    }
    pub fn concerns(&self, c: &Cargo) -> bool {
        c.to.is_some_and(|l| l.monitor == self.m.id) || self.card(c).is_some()
    }
    /// The pointer moves with a window, or without one again. Screens next to each other each show
    /// their part of the picture.
    pub fn haul(&mut self, st: &State, motion: Motion, cargo: Option<&Cargo>, dirty: u32) -> Result<()> {
        if cargo.is_none() && self.cargo.is_none() && self.target.is_none() {
            return Ok(());
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let size = (self.m.w as f32, self.m.h as f32);
        let card = cargo.and_then(|c| Some((What::Carried(c.win), self.card(c)?)));
        match (self.cargo.as_mut(), &card) {
            (Some(s), Some((what, r))) => s.update(&cx, what, *r, dirty, None)?,
            (None, Some((what, r))) => {
                // At once: it takes the place of what the pointer was on.
                let s = Surface::new(&cx, &self.style, size, what, *r, (0.0, 0.0))?;
                self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                s.glass.show()?;
                self.cargo = Some(s);
            }
            (Some(_), None) => {
                let s = self.cargo.take().unwrap();
                s.glass.pop_out(motion.popover())?;
                self.leaving.push((s, None));
                self.thumbs.clear();
            }
            (None, None) => {}
        }
        if self.cargo.is_some() {
            self.thumbs_at = None;
            let list = self.wanted_pictures();
            self.thumbs.show(&list, 9.0 * self.scale);
        }

        let k = self.scale;
        let to = cargo.and_then(|c| c.to).filter(|l| l.monitor == self.m.id).map(|l| l.seen.offset(-self.m.x as f32, -self.m.y as f32).inset(3.0 * k, 3.0 * k));
        match (to, &self.target) {
            (Some(to), t) => {
                if t.is_none() {
                    let accent = st.pal.accent;
                    let f = [Frame::new(&self.gfx, size, (2.0 * k).round(), accent)?, Frame::new(&self.gfx, size, 0.0, accent.alpha(0.12))?];
                    for f in &f {
                        self.panels.Children()?.InsertAtBottom(&f.visual)?;
                    }
                    self.target = Some(f);
                }
                for f in self.target.iter().flatten() {
                    // It opens out of the picture.
                    if let (None, Some((_, r))) = (f.at(), &card) {
                        f.go(px(*r, k), 15.0 * k, None, motion.popover())?;
                    }
                    f.go(to, 11.0 * k, motion.follow(), motion.popover())?;
                }
            }
            (None, Some(t)) => {
                for f in t {
                    f.hide(motion.popover())?;
                }
            }
            (None, None) => {}
        }
        Ok(())
    }
    /// The open popover and what is between it and the edge, on the desktop.
    pub fn nest(&self, st: &State) -> Option<Rect> {
        let r = self.pop.as_ref()?.rect;
        let r = if st.cfg.bar.edge == Edge::Bottom { rect(r.x, r.y, r.w, self.ctx.h - r.y) } else { rect(r.x, 0.0, r.w, r.bottom()) };
        Some(px(r, self.scale).offset(self.m.x as f32, self.m.y as f32))
    }
    /// Live pictures of windows belong to the compositor, not to our glass, so they are placed by hand.
    fn pictures(&mut self, motion: Motion) {
        let list = self.wanted_pictures();
        if list.is_empty() {
            self.thumbs.clear();
            self.thumbs_at = None;
        } else {
            self.thumbs_at = Some(Instant::now() + if self.sheet.is_some() { motion.content_out() / 2 } else { motion.popover() });
        }
    }
    fn wanted_pictures(&self) -> Vec<(isize, Rect)> {
        let k = self.scale;
        [&self.sheet, &self.pop, &self.cargo].into_iter().flatten().flat_map(|s| s.page.out.thumbs.iter().map(move |(h, r)| (*h, px(r.offset(s.rect.x, s.rect.y), k)))).collect()
    }

    /// Take clicks exactly where there is glass.
    fn mask(&mut self, st: &State) {
        let k = self.scale;
        let mut v: Vec<_> = vec![];
        if (self.side != Side::Here || self.only.is_some() || self.tucked) && !self.kept_off {
            // A thread at the edge brings the bar back.
            let strip = (2.0 * k).round().max(2.0) as i32;
            for (on, y) in [(Edge::Bottom, self.m.h - strip), (Edge::Top, 0)] {
                if st.cfg.bar.second || st.cfg.bar.edge == on {
                    let (from, to) = self.calling(st, on);
                    v.push(((from * k) as i32, y, (to * k) as i32, y + strip, 0));
                }
            }
        }
        let resting: Vec<Rect> = self.bar.iter().filter(|b| self.out(st, b.0) && matches!(b.1.what, What::Island(_))).map(|b| b.1.rect).collect();
        for r in resting {
            let r = px(self.to_the_edge(st, r), k);
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, 0));
        }
        for s in self.bar.iter().filter(|b| self.out(st, b.0)).map(|b| &b.1).chain([&self.pop, &self.sheet, &self.menu].into_iter().flatten()) {
            let r = px(s.rect, k);
            v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, (views::radius(&s.what, s.rect.h) * k) as i32));
        }
        if v != self.region {
            win::region(self.input, &v);
            self.region = v;
        }
    }

    /// The part between the middle of an island and the edge of the screen. It belongs to the island
    /// too: the edge is easy to hit, and the pointer is there when it has called the bar.
    fn to_the_edge(&self, st: &State, r: Rect) -> Rect {
        if layout::low(st, self.ctx, r.cy()) {
            rect(r.x, r.cy(), r.w, self.ctx.h - r.cy())
        } else {
            rect(r.x, 0.0, r.w, r.cy())
        }
    }

    /// The places whose list changed under its chrome since anyone asked.
    pub fn swapped(&mut self) -> Vec<Slot> {
        let mut out = vec![];
        for (i, s) in &mut self.bar {
            if std::mem::take(&mut s.swapped) {
                out.push(Slot::Bar(*i));
            }
        }
        for (slot, s) in [(Slot::Pop, &mut self.pop), (Slot::Sheet, &mut self.sheet), (Slot::Menu, &mut self.menu)] {
            if let Some(s) = s {
                if std::mem::take(&mut s.swapped) {
                    out.push(slot);
                }
            }
        }
        for s in [&mut self.tip, &mut self.cargo].into_iter().flatten() {
            s.swapped = false;
        }
        out
    }
    pub fn surface(&self, s: Slot) -> Option<&Surface> {
        match s {
            Slot::Menu => self.menu.as_ref(),
            Slot::Sheet => self.sheet.as_ref(),
            Slot::Pop => self.pop.as_ref(),
            Slot::Bar(i) => self.bar.iter().find(|b| b.0 == i).map(|b| &b.1),
        }
    }
    /// Do something to a surface that may paint.
    pub fn fonts(&self) -> &smooth_compose::painter::Shared {
        &self.gfx.shared
    }
    pub fn with<R>(&mut self, st: &State, motion: Motion, s: Slot, f: impl FnOnce(&Cx, &mut Surface) -> R) -> Option<R> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let surface = match s {
            Slot::Menu => self.menu.as_mut(),
            Slot::Sheet => self.sheet.as_mut(),
            Slot::Pop => self.pop.as_mut(),
            Slot::Bar(i) => self.bar.iter_mut().find(|b| b.0 == i).map(|b| &mut b.1),
        }?;
        Some(f(&cx, surface))
    }
    /// What is at a point, from the top layer down.
    pub fn hit(&self, st: &State, x: f32, y: f32) -> Option<(Slot, Option<Place>)> {
        let mut slots = vec![Slot::Menu, Slot::Sheet, Slot::Pop];
        // An open panel covers its neighbours.
        let (open, rest): (Vec<_>, Vec<_>) = self.bar.iter().filter(|b| self.side.shows(b.0)).partition(|b| !matches!(b.1.what, What::Island(_)));
        slots.extend(open.into_iter().chain(rest).map(|b| Slot::Bar(b.0)));
        slots.into_iter().find_map(|s| {
            let f = self.surface(s)?;
            let below = || matches!(f.what, What::Island(_)).then(|| self.to_the_edge(st, f.rect)).filter(|e| e.contains(x, y)).map(|_| (x - f.rect.x, f.rect.h / 2.0));
            let (lx, ly) = f.local(x, y).or_else(below)?;
            Some((s, f.page.hit(lx, ly)))
        })
    }
    pub fn spot(&self, s: Slot, p: Place) -> Option<(&Spot, Rect)> {
        let f = self.surface(s)?;
        Some((f.page.spot(p)?, f.page.place(p)?.offset(f.rect.x, f.rect.y)))
    }
    pub fn island(&self, i: Island) -> Option<Rect> {
        self.bar.iter().find(|b| b.0 == i).map(|b| b.1.rect)
    }

    /// The pointer is over the apps, at `x` in units of the interface, or no longer there.
    pub fn magnify(&self, x: Option<f32>, motion: Motion) {
        let _ = match x {
            Some(x) => {
                let left = self.island(Island::Apps).map_or(0.0, |r| r.x);
                self.lens.follow((x - left) * self.scale)
            }
            None => Ok(()),
        }
        .and_then(|_| self.lens.strength(x.is_some() as u8 as f32, motion.popover()));
    }
    pub fn lens_to(&self, x: f32) {
        let left = self.island(Island::Apps).map_or(0.0, |r| r.x);
        let _ = self.lens.follow((x - left) * self.scale);
    }

    pub fn levels(&self, v: &[f32; 5], time: Duration) {
        for (_, s) in &self.bar {
            s.page.levels(v, time);
        }
    }
    pub fn has_wave(&self) -> bool {
        self.bar.iter().any(|b| self.side.shows(b.0) && b.1.page.has_wave())
    }

    /// Send islands over the edge (`false`) or bring them back (`true`), in a wave that starts at
    /// `from`, a place along the bar, or ends there. Returns how long the last one is on its way.
    fn carry(&self, st: &State, motion: Motion, from: Option<f32>, which: impl Fn(Island) -> Option<bool>) -> Duration {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let x = from.unwrap_or(self.ctx.w / 2.0);
        let away = |e: Edge| (76.0 + st.cfg.bar.gap_at(e)) * self.scale;
        // The pill alone comes out from below itself.
        let far = |r: Rect| if self.alone { 0.0 } else { (r.x - x).max(x - r.right()).max(0.0) };
        let list: Vec<_> = self.bar.iter().filter_map(|(i, s)| Some((*i, s, &self.carriers.iter().find(|c| c.0 == *i)?.1, which(*i)?))).collect();
        let (first, last) = list.iter().map(|l| far(l.1.rect)).fold((f32::MAX, 0.0f32), |a, f| (a.0.min(f), a.1.max(f)));
        let mut longest = Duration::ZERO;
        for (i, s, c, on) in list {
            let dy = if layout::low(st, self.ctx, s.rect.cy()) { away(Edge::Bottom) } else { -away(Edge::Top) };
            let f = far(s.rect);
            // Gathered under the pointer, from where they spread out.
            let pull = if self.alone { 0.0 } else { ((x - s.rect.cx()) * 0.24).clamp(-150.0, 150.0) * self.scale };
            // The island at the top has a way of its own to come and go.
            if i == Island::Pill && !layout::low(st, self.ctx, s.rect.cy()) && !motion.reduced {
                let lift = s.rect.cy() * self.scale;
                let _ = if on {
                    c.wake(lift, motion.wake_fall(), motion.wake_wide(), motion.wake_tall(), motion.popover())
                } else {
                    longest = longest.max(motion.popover() * 3);
                    c.doze(lift, motion.sink(), motion.popover())
                };
                continue;
            }
            let _ = if on {
                let after = motion.wave(f - first);
                if i == Island::Apps {
                    let _ = s.page.emerge(&cx, x - s.rect.x, after);
                }
                // What grows from less swings further, so the place of the pointer stands out.
                let near = (1.0 - f / 600.0).max(0.0);
                c.enter(Away { x: pull, y: dy, scale: 0.66 - 0.36 * near }, motion.emerge(near), after, motion.content_out())
            } else {
                // The furthest go first, the last one is where the pointer was.
                let after = motion.wave((last - f) * 0.4);
                longest = longest.max(after);
                c.leave(Away { x: pull * 0.6, y: dy, scale: 0.72 }, motion.sink(), after, motion.popover())
            };
        }
        longest + motion.popover()
    }

    /// Is this island out on this screen?
    fn out(&self, st: &State, i: Island) -> bool {
        self.side.shows(i) && on_edge(self.only, st, i) && !(self.tucked && i == Island::Pill)
    }

    /// Step aside, or come back. `from`: where along the bar the pointer is, if it is on this screen.
    pub fn step_aside(&mut self, st: &State, motion: Motion, side: Side, only: Option<Edge>, tucked: bool, from: Option<f32>) {
        let was = std::mem::replace(&mut self.side, side);
        let had = std::mem::replace(&mut self.only, only);
        let hid = std::mem::replace(&mut self.tucked, tucked);
        if was == side && had == only && hid == tucked {
            return;
        }
        if side.shows(Island::Pill) {
            let alone = side == Side::Pill;
            self.unseen |= !was.shows(Island::Pill) && self.alone != alone;
            self.alone = alone;
        }
        let time = self.carry(st, motion, from, |i| Some(side.shows(i) && on_edge(only, st, i) && !(tucked && i == Island::Pill)).filter(|on| *on != (was.shows(i) && on_edge(had, st, i) && !(hid && i == Island::Pill))));
        if side == Side::Gone {
            // Gone from the screen altogether, so the system can hand it to the video or the game.
            self.hide_at = Some(Instant::now() + time + Duration::from_millis(60));
            if !self.kept_off {
                win::raise(self.input);
            }
        } else if was == Side::Gone {
            self.wake();
        }
        self.mask(st);
    }
    fn wake(&mut self) {
        self.hide_at = None;
        win::visible(self.show, true);
        win::raise(self.show);
        win::raise(self.input);
    }
    /// Leave the edge to what is full screen: neither the pointer nor clicks end up with us there.
    pub fn keep_off(&mut self, st: &State, on: bool) {
        if std::mem::replace(&mut self.kept_off, on) != on {
            self.mask(st);
        }
    }
    /// The pointer touches the edge where the bar is hidden: answer at once.
    pub fn touched(&mut self, motion: Motion, x: f32, edge: Edge) {
        let time = motion.bloom();
        if time.is_zero() || self.side == Side::Here && self.only.is_none() && !self.tucked {
            return;
        }
        if self.side == Side::Gone {
            self.wake();
            self.hide_at = Some(Instant::now() + time);
        }
        let _ = self.touch.at(x * self.scale, if edge == Edge::Bottom { self.m.h as f32 } else { 0.0 }, time);
    }
    /// An island rises to meet the pointer.
    pub fn lift(&self, st: &State, i: Island, up: bool, motion: Motion) {
        let Some(s) = self.surface(Slot::Bar(i)).filter(|s| i != Island::Apps && (!up || matches!(s.what, What::Island(_)))) else { return };
        let dy = if layout::low(st, self.ctx, s.rect.cy()) { -3.0 } else { 3.0 } * self.scale;
        let _ = s.glass.lift(if up && !motion.reduced { dy.round() } else { 0.0 }, motion.follow());
    }
    /// Would something of this size show here, with the pointer there on the desktop?
    pub fn touches(&self, (w, h): (f32, f32), at: (i32, i32)) -> bool {
        // As it leans, it takes a little more.
        let (x, y, r) = (at.0 - self.m.x, at.1 - self.m.y, (w.max(h) * self.scale) as i32 + 40);
        x > -r && x < self.m.w + r && y > -r && y < self.m.h + r
    }
    /// Something of the stash hangs on the pointer. Screens next to each other show their part of it.
    pub fn hold(&mut self, motion: Motion, b: &Bitmap, size: (f32, f32), at: (i32, i32), lean: f32) -> Result<()> {
        let k = self.scale;
        if self.held.is_none() {
            if !self.touches(size, at) {
                return Ok(());
            }
            let (w, h) = ((size.0 * k).round(), (size.1 * k).round());
            // By its lower part, so that the place it goes to can be seen.
            let v = Held::new(&self.gfx, b, (w, h), (w / 2.0, h * 0.86), k, motion.follow())?;
            self.panels.Children()?.InsertAtTop(&v.root)?;
            self.held = Some(v);
            // Over windows that stay on top as well.
            self.raise();
        }
        let v = self.held.as_ref().unwrap();
        v.at((at.0 - self.m.x) as f32, (at.1 - self.m.y) as f32)?;
        v.lean(lean, motion.swing())
    }
    /// The button is up. What was held goes into the program below, or is gone at once.
    pub fn let_go(&mut self, motion: Motion, gently: bool) {
        let Some(v) = self.held.take() else { return };
        let time = if gently { motion.popover() } else { Duration::ZERO };
        if !time.is_zero() {
            let _ = v.leave(motion.retreat(), time);
        }
        self.fading_drags.push((v.root, Instant::now() + time));
    }
    pub fn end_flight(&mut self) -> bool {
        let Some(v) = self.shot_flight.take() else { return false };
        let _ = self.panels.Children().and_then(|c| c.Remove(&v));
        true
    }
    /// The picture of a screenshot flies from the pointer into the pill. Says when it is there; `None`
    /// if it cannot go.
    pub fn fly(&mut self, st: &State, motion: Motion, f: &Flight) -> Option<Duration> {
        if st.pill() != Pill::Shot {
            return None;
        }
        let (b, at) = (&f.picture, f.at);
        let time = motion.flight();
        let k = self.scale;
        let pill = self.surface(Slot::Bar(Island::Pill)).filter(|s| !time.is_zero() && self.side.shows(Island::Pill) && matches!(s.what, What::Island(_)))?.rect;
        let to = px(views::bar::shot_place(st)?.offset(pill.x, pill.y), k);
        // As large as the pointer can hold, and all of it on the screen.
        let w = (f.width * k).min(self.m.w as f32 / 3.0);
        let h = w * to.h / to.w;
        let on = |at: i32, size: f32, all: i32| (at as f32 - size / 2.0).clamp(12.0 * k, (all as f32 - size - 12.0 * k).max(12.0 * k));
        let from = rect(on(at.0 - self.m.x, w, self.m.w), on(at.1 - self.m.y, h, self.m.h), w, h);
        let v = smooth_compose::play::fly(&self.gfx, b, k, from, to, views::bar::SHOT_ROUND * k, f.fresh, time).ok()?;
        self.panels.Children().and_then(|c| c.InsertAtTop(&v)).ok()?;
        self.shot_flight = Some(v);
        Some(time)
    }
    /// Something has landed in an island: it gives way for a moment.
    pub fn land(&self, i: Island, motion: Motion) {
        if let Some(s) = self.surface(Slot::Bar(i)).filter(|_| !motion.reduced && self.side.shows(i)) {
            let _ = s.glass.press(true, None).and_then(|_| s.glass.press(false, motion.bounce()));
        }
    }
    /// For games: not even the thread at the edge stays.
    pub fn vanish(&self, gone: bool) {
        win::visible(self.input, !gone);
    }

    /// Finish what was scheduled. Returns when to look again.
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        let mut soon = |t: Option<Instant>| {
            if let Some(t) = t {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        };
        for s in self.bar.iter_mut().map(|b| &mut b.1).chain([&mut self.pop, &mut self.sheet, &mut self.menu, &mut self.tip, &mut self.cargo].into_iter().flatten()) {
            soon(s.tick(now));
        }
        self.leaving.retain_mut(|(s, c)| {
            let t = s.tick(now);
            soon(t);
            // A surface on its way out lives until its glass is hidden.
            let keep = s.glass.leaving();
            if !keep {
                let _ = match c {
                    Some(c) => self.bars.Children().and_then(|k| k.Remove(&c.visual)),
                    None => self.panels.Children().and_then(|k| k.Remove(&s.glass.root)),
                };
            }
            keep
        });
        if self.thumbs_at.is_some_and(|t| now >= t) {
            self.thumbs_at = None;
            let list = self.wanted_pictures();
            self.thumbs.show(&list, 9.0 * self.scale);
        }
        soon(self.thumbs_at);
        if !self.water.is_empty() && self.pour(now) {
            soon(Some(now + Duration::from_millis(15)));
        }
        if self.goo.is_some() {
            if self.flow(now) {
                soon(Some(now + Duration::from_millis(15)));
            } else if let Some(goo) = self.goo.take() {
                let _ = self.bars.Children().and_then(|c| c.Remove(&goo.layer.visual));
            }
        }
        let panels = &self.panels;
        self.fading_drags.retain(|(v, t)| {
            if now >= *t {
                let _ = panels.Children().and_then(|c| c.Remove(v));
            }
            now < *t
        });
        soon(self.fading_drags.iter().map(|f| f.1).min());
        if self.hide_at.is_some_and(|t| now >= t) {
            self.hide_at = None;
            win::visible(self.show, false);
        }
        soon(self.hide_at);
        next
    }
    /// Draw the neck where the two islands are now. False when there is nothing left of it.
    fn flow(&self, now: Instant) -> bool {
        let Some(goo) = &self.goo else { return false };
        let find = |i: Island| self.bar.iter().find(|b| b.0 == i).map(|b| &b.1).or_else(|| self.leaving.iter().map(|l| &l.0).find(|s| s.what == What::Island(i) && s.glass.leaving()));
        let (Some(a), Some(b)) = (find(goo.ends.0), find(goo.ends.1)) else { return false };
        let dips = |r: Rect| rect(r.x / self.scale, r.y / self.scale, r.w / self.scale, r.h / self.scale);
        let (mut l, mut r) = (dips(a.glass.shape(now).rect), dips(b.glass.shape(now).rect));
        if l.cx() > r.cx() {
            std::mem::swap(&mut l, &mut r);
        }
        let shapes = [(l.x, l.y, l.w, l.h), (r.x, r.y, r.w, r.h)];
        let lines = smooth_motion::blob::outline(&shapes, crate::views::drops::REACH, 1.0);
        let pad = crate::views::drops::REACH;
        let (x, y) = (l.x - pad, l.y.min(r.y) - pad);
        let (w, h) = (l.right().max(r.right()) + pad - x, l.bottom().max(r.bottom()) + pad - y);
        let _ = goo.layer.visual.SetOffset(Vector3 { X: x * self.scale, Y: y * self.scale, Z: 0.0 });
        let drawn = goo.layer.paint(w.min(self.ctx.w), h.min(self.ctx.h), self.scale, |p| p.outlines(&moved(&lines, x, y), goo.color, None));
        drawn.is_ok() && !(a.glass.settled(now) && b.glass.settled(now))
    }
    /// Start or stop the water of arranging, as the state says.
    fn fill(&mut self, st: &State) -> Result<()> {
        if st.arrange && self.water.is_empty() {
            for edge in [Edge::Bottom, Edge::Top] {
                let (under, over) = (self.gfx.layer()?, self.gfx.layer()?);
                self.bars.Children()?.InsertAtBottom(&under.visual)?;
                self.bars.Children()?.InsertAtTop(&over.visual)?;
                self.water.push(Water { under, over, edge, ring: st.pal.accent.alpha(0.8), drawn: vec![] });
            }
        } else if !st.arrange {
            for w in self.water.drain(..) {
                self.bars.Children()?.Remove(&w.under.visual)?;
                self.bars.Children()?.Remove(&w.over.visual)?;
            }
        }
        // Over whatever island has come since.
        for w in &self.water {
            self.bars.Children()?.Remove(&w.over.visual)?;
            self.bars.Children()?.InsertAtTop(&w.over.visual)?;
        }
        Ok(())
    }
    /// Draw the water where the islands are now. True while any of them still moves.
    fn pour(&mut self, now: Instant) -> bool {
        let mut moving = false;
        for water in &mut self.water {
            let mut shapes = vec![];
            for (i, s) in &self.bar {
                let low = s.rect.y > self.ctx.h / 2.0;
                if low == (water.edge == Edge::Bottom) && self.side.shows(*i) {
                    let r = s.glass.shape(now).rect;
                    let r = (r.x / self.scale, r.y / self.scale, r.w / self.scale, r.h / self.scale);
                    shapes.push(r);
                    moving |= !s.glass.settled(now);
                }
            }
            if shapes == water.drawn {
                continue;
            }
            let pad = crate::views::drops::REACH;
            let x = shapes.iter().fold(f32::MAX, |a, s| a.min(s.0)) - pad;
            let y = shapes.iter().fold(f32::MAX, |a, s| a.min(s.1)) - pad;
            let w = shapes.iter().fold(f32::MIN, |a, s| a.max(s.0 + s.2)) + pad - x;
            let h = shapes.iter().fold(f32::MIN, |a, s| a.max(s.1 + s.3)) + pad - y;
            let lines = if shapes.is_empty() { vec![] } else { moved(&smooth_motion::blob::outline(&shapes, pad, 1.0), x, y) };
            let (w, h) = if shapes.is_empty() { (1.0, 1.0) } else { (w, h) };
            for (layer, color, width) in [(&water.under, Color::BLACK, None), (&water.over, water.ring, Some(1.5))] {
                if !shapes.is_empty() {
                    let _ = layer.visual.SetOffset(Vector3 { X: x * self.scale, Y: y * self.scale, Z: 0.0 });
                }
                let _ = layer.paint(w, h, self.scale, |p| p.outlines(&lines, color, width));
            }
            water.drawn = shapes;
        }
        moving
    }
    pub fn raise(&self) {
        if self.side != Side::Gone {
            win::raise(self.show);
            win::raise(self.input);
        } else if !self.kept_off {
            win::raise(self.input);
        }
    }
}

/// A neck between two islands, in place of the last one. Arranging has water of its own.
fn join_water(goo: &mut Option<Goo>, gfx: &Rc<Gfx>, bars: &ContainerVisual, st: &State, ends: (Island, Island)) -> Result<()> {
    if let Some(old) = goo.take() {
        bars.Children()?.Remove(&old.layer.visual)?;
    }
    if !st.arrange {
        *goo = Some(Goo::new(gfx, bars, st, ends)?);
    }
    Ok(())
}

/// The outlines as seen from a layer that begins at `(x, y)`.
fn moved(lines: &[Vec<(f32, f32)>], x: f32, y: f32) -> Vec<Vec<(f32, f32)>> {
    lines.iter().map(|l| l.iter().map(|p| (p.0 - x, p.1 - y)).collect()).collect()
}

impl Goo {
    /// Under all the islands, so that only what is between them shows.
    fn new(gfx: &Rc<Gfx>, bars: &ContainerVisual, st: &State, ends: (Island, Island)) -> Result<Goo> {
        let layer = gfx.layer()?;
        bars.Children()?.InsertAtBottom(&layer.visual)?;
        let what = What::Island(ends.0);
        let color = if st.black(&what) { Color::BLACK } else { st.pal_of(&what).solid.alpha(0.8) };
        Ok(Goo { layer, ends, color })
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.thumbs.clear();
        (self.strip, self.second_strip) = (None, None);
        crate::uia::forget(self.input);
        crate::drop::refuse(self.input);
        win::destroy(self.input);
        if self.show != self.input {
            win::destroy(self.show);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn floating_panels_leave_their_islands_in_place() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false, accent: None };
        let mut st = State::new(Default::default(), look);
        for floating in [false, true, false] {
            st.cfg.bar.floating_panels = floating;
            for what in [What::Start, What::Home, What::Clips, What::Code, What::Shot, What::Update] {
                assert_eq!(grows_from(&st, &what), (!floating).then_some(Island::Pill));
            }
            // Quick settings always floats next to the key that asked for it.
            assert_eq!(grows_from(&st, &What::Quick(Quick::Main)), None);
            assert_eq!(grows_from(&st, &What::Widget(Island::Github)), None);
        }
    }
    #[test]
    fn the_bar_leaves_only_when_nobody_needs_it() {
        let away = Scene { away: true, ..Default::default() };
        assert_eq!(Side::of(Scene { news: true, middle: true, ..Default::default() }), Side::Here);
        assert_eq!(Side::of(away), Side::Gone);
        assert_eq!(Side::of(Scene { revealed: true, ..away }), Side::Here);
        assert_eq!(Side::of(Scene { used: true, news: true, ..away }), Side::Here);
        assert_eq!(Side::of(Scene { news: true, middle: true, ..away }), Side::Pill);
        assert_eq!(Side::of(Scene { middle: true, ..away }), Side::Panel);
        assert!(Side::Pill.shows(Island::Pill) && !Side::Pill.shows(Island::Apps));
    }
}
