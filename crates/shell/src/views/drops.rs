//! When more than one thing goes on, the island at the top shows the most pressing as a bar and each
//! other one as a drop of water beside it, which pulls away from it as it comes. They can also be
//! run into one bar, by hand or because there are many.
use super::bar;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::agents::Phase;
use smooth_core::color::Color;
use smooth_core::config::{Edge, Island, Stay};
use smooth_motion::blob;
use smooth_core::i18n::tr;
use smooth_core::date::{countdown, minutes};
use smooth_core::{rect, Rect};

const H: f32 = 36.0;
/// Between two drops: run together, and apart.
const JOINED: f32 = -5.0;
const APART: f32 = 10.0;
const SIDE: f32 = 12.0;
/// How far the water reaches: drops nearer than half of it are one.
pub const REACH: f32 = 10.0;
/// How far a held drop may be pulled away from the edge.
pub const PULL: f32 = 64.0;
/// How far past the outermost drop a held one may go, and the room kept for that.
const ROAM: f32 = 70.0;
const SPARE: f32 = 140.0;

/// What goes on, the most pressing first.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Live {
    Timer,
    Work,
    Media,
    Next(usize),
    Agents,
    /// What was copied a moment ago.
    Clip,
    /// The time, to have something for a notification to come out of.
    Clock,
    /// A notification that has just arrived.
    Note,
}

impl Live {
    fn name(self) -> &'static str {
        match self {
            Live::Timer => "timer",
            Live::Work => "work",
            Live::Media => "media",
            Live::Next(_) => "next",
            Live::Agents => "agents",
            Live::Clip => "clip",
            Live::Clock => "clock",
            Live::Note => "note",
        }
    }
}

/// What a drop dropped, with Ctrl held, does.
pub enum Moved {
    /// One bar for all, or a drop each again.
    Merge(bool),
    Order(Vec<String>),
}

/// The drop at `from` was let go: `to` is the drop under the pointer, `down` how far it was pulled
/// down. With the bar in the middle it runs together into one; two others trade places.
pub fn moved(st: &State, from: usize, to: Option<usize>, down: f32) -> Option<Moved> {
    // Pulled out of the one bar.
    if st.cfg.bar.island_merged && down > 30.0 {
        return Some(Moved::Merge(false));
    }
    let to = to.filter(|to| *to != from)?;
    if !merged(st) && (from == 0 || to == 0) {
        return Some(Moved::Merge(true));
    }
    let mut all = lives(st);
    let fixed = |l: &Live| matches!(l, Live::Clock | Live::Note);
    if from.max(to) >= all.len() || fixed(&all[from]) || fixed(&all[to]) {
        return None;
    }
    all.swap(from, to);
    let mut order: Vec<String> = all.iter().filter(|l| !fixed(l)).map(|l| l.name().to_string()).collect();
    // What is not going on now keeps its place for later.
    let rest: Vec<String> = st.cfg.bar.island_order.iter().filter(|n| !order.contains(n)).cloned().collect();
    order.extend(rest);
    Some(Moved::Order(order))
}

/// The notification that comes out as a drop of its own: the island is one that stays.
pub fn note(st: &State) -> Option<u32> {
    let stays = match st.cfg.bar.top_island {
        Stay::Pinned => true,
        Stay::Busy => st.busy(),
        Stay::Hidden => false,
    };
    let toast = st.toast.as_ref().filter(|t| t.until > std::time::Instant::now() && t.to == To::Sender);
    toast.filter(|_| stays && st.pill() == Pill::Toast).map(|t| t.note.id)
}

pub fn lives(st: &State) -> Vec<Live> {
    let mut v = vec![];
    if st.timer.is_some() {
        v.push(Live::Timer);
    }
    if st.work.active().is_some() {
        v.push(Live::Work);
    }
    if st.track.as_ref().is_some_and(|t| t.playing) {
        v.push(Live::Media);
    }
    if let Some(i) = st.next_event() {
        v.push(Live::Next(i));
    }
    if !st.busy_agents().is_empty() {
        v.push(Live::Agents);
    }
    if st.copied().is_some() {
        v.push(Live::Clip);
    }
    // As moved by hand; what was never moved keeps its turn, after those.
    v.sort_by_key(|l| st.cfg.bar.island_order.iter().position(|n| n == l.name()).unwrap_or(usize::MAX));
    // Paused music that the island still shows keeps the middle; what goes on stands beside it
    // rather than hiding behind it.
    if !v.is_empty() && st.pill() == Pill::Media && !v.contains(&Live::Media) {
        v.insert(0, Live::Media);
    }
    if note(st).is_some() {
        if v.is_empty() {
            v.push(Live::Clock);
        }
        v.insert(1, Live::Note);
    } else if !st.unseen.is_empty() && !matches!(st.pill(), Pill::Toast | Pill::Notes) {
        v.push(Live::Note);
    }
    v
}

/// One bar for all of them: chosen, or because drops would be too many.
fn merged(st: &State) -> bool {
    st.cfg.bar.island_merged || lives(st).iter().filter(|l| **l != Live::Note).count() > 3
}

/// Is the island a set of drops now? What only comes and goes takes the whole of it instead.
pub fn on(st: &State) -> bool {
    !st.arrange
        && !bar::opened(st)
        && st.black(&What::Island(Island::Pill))
        && st.cfg.bar.group_of(Island::Pill).len() == 1
        && (note(st).is_some() || !matches!(st.pill(), Pill::Toast | Pill::Shot | Pill::Volume | Pill::Brightness | Pill::Keys | Pill::Code))
        && lives(st).len() > 1
}

/// The words of a drop, and as wide as they may get.
fn words(st: &State, what: Live) -> (String, f32) {
    match what {
        Live::Timer => (st.timer.as_ref().map_or(String::new(), |t| countdown(t.left().as_secs_f32().ceil() as i64)), 60.0),
        Live::Work => (st.work.active().map_or(String::new(), |w| format!("{}  {}", super::work::length(w.seconds(st.now_secs())), w.name)), 180.0),
        Live::Media => (st.track.as_ref().map_or(String::new(), |t| t.title.clone()), 140.0),
        Live::Next(i) => (st.events.get(i).map_or(String::new(), |e| format!("{}  {}", st.clock(minutes(e.start)), e.title)), 180.0),
        Live::Agents => {
            let list = st.busy_agents();
            let text = match list[..] {
                [a] => a.title.clone(),
                _ => format!("{}  {}", list.len(), bar::doing(list.first().map_or(Phase::Working, |a| a.phase))),
            };
            (text, 160.0)
        }
        Live::Clip => (st.copied().map_or(String::new(), super::clips::title), 180.0),
        Live::Clock => (st.clock(minutes(st.now)), 60.0),
        Live::Note => match &st.toast {
            Some(t) if note(st).is_some() => (format!("{}: {} {}", t.note.app, t.note.title, t.note.body).replace('\n', " "), 240.0),
            _ => (format!("{} {}", st.unseen.len(), tr("new")), 80.0),
        },
    }
}

/// Stretched out to be read, for what has only just come.
fn long(st: &State, what: Live) -> bool {
    what == Live::Note && note(st).is_some() || what == Live::Clip && st.just_copied()
}

/// How wide a drop is when all of it is out.
fn full(st: &State, sh: &Shared, what: Live) -> f32 {
    let (text, most) = words(st, what);
    // Sharing one bar, each says less.
    let most = if merged(st) { most.min(110.0) } else { most };
    // Digits that change must not make it twitch.
    let like: String = text.chars().map(|c| if c.is_ascii_digit() { '8' } else { c }).collect();
    let wide = sh.measure(&like, 13.0, 600, None).0.ceil().min(most) + 2.0;
    H + wide + 14.0 + if what == Live::Media { 28.0 } else { 0.0 }
}

/// Where the drops are, `t` of the way apart, counted from the middle of the island. The most
/// pressing one stays in the middle and is a bar; the others are round and take turns right and left
/// of it. In one bar they stand side by side.
fn places(st: &State, sh: &Shared, t: f32) -> Vec<(Live, Rect)> {
    let all = lives(st);
    if merged(st) {
        let widths: Vec<f32> = all.iter().map(|l| full(st, sh, *l)).collect();
        let mut x = -widths.iter().sum::<f32>() / 2.0;
        return all.into_iter().zip(widths).map(|(l, w)| {
            x += w;
            (l, rect(x - w, 0.0, w, H))
        }).collect();
    }
    let gap = JOINED + (APART - JOINED) * t;
    let mut out: Vec<(Live, Rect)> = vec![];
    let (mut left, mut right) = (0.0, 0.0);
    for (n, what) in all.into_iter().enumerate() {
        if n == 0 {
            let whole = full(st, sh, what);
            (left, right) = (-whole / 2.0, whole / 2.0);
            out.push((what, rect(left, 0.0, whole, H)));
            continue;
        }
        // A notification stretches out as it comes, to be read.
        let w = if long(st, what) { H + (full(st, sh, what) - H) * t.clamp(0.0, 1.0) } else { H };
        if n % 2 == 1 {
            out.push((what, rect(right + gap, 0.0, w, H)));
            right += gap + w;
        } else {
            left -= gap + w;
            out.push((what, rect(left, 0.0, w, H)));
        }
    }
    out
}

/// How far the held drop is from its place, now or where it is headed.
fn offset(st: &State, headed: bool) -> Option<(usize, f32, f32)> {
    let now = std::time::Instant::now();
    let p = st.pull.as_ref()?;
    let (x, y) = if headed { (p.dx.target(), p.dy.target()) } else { (p.dx.value(now), p.dy.value(now)) };
    Some((p.index, x, y))
}

/// Where the drop `n` stands, from the middle of the island.
pub fn stands(st: &State, sh: &Shared, n: usize) -> Option<Rect> {
    places(st, sh, 1.0).get(n).map(|p| p.1)
}

/// A held drop stops where the island ends: `dx` as far as it may go.
pub fn within(st: &State, sh: &Shared, n: usize, dx: f32) -> f32 {
    let all = places(st, sh, 1.0);
    let reach = all.iter().fold(0.0f32, |a, (_, r)| a.max(-r.x).max(r.right()));
    all.get(n).map_or(0.0, |(_, r)| dx.clamp(-reach - ROAM - r.x, reach + ROAM - r.right()))
}

/// The drop that the held one lies over.
pub fn under(st: &State, sh: &Shared) -> Option<usize> {
    let (from, dx, dy) = offset(st, true)?;
    let all = places(st, sh, 1.0);
    let held = all.get(from)?.1.offset(dx, dy);
    let over = |r: Rect| (held.right().min(r.right()) - held.x.max(r.x)).max(0.0) * (held.bottom().min(r.bottom()) - held.y.max(r.y)).max(0.0);
    let best = all.iter().enumerate().filter(|(n, _)| *n != from).map(|(n, p)| (n, over(p.1))).max_by(|a, b| a.1.total_cmp(&b.1))?;
    (best.1 > H * H * 0.2).then_some(best.0)
}

/// The room the island needs: for where the drops are, and already for where they are headed.
pub fn width(st: &State, sh: &Shared) -> f32 {
    let now = std::time::Instant::now();
    let t = st.split.value(now).max(st.split.target());
    let reach = places(st, sh, t).iter().fold(0.0f32, |a, (_, r)| a.max(-r.x).max(r.right()));
    // Room to carry one about.
    let spare = if st.pull.is_some() { SPARE } else { 0.0 };
    ((reach + SIDE + spare) * 2.0).ceil()
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let sh = ui.p.shared();
    let area = ui.p.area();
    let t = st.split.value(std::time::Instant::now());
    // The drops keep to the line of the bar, also when the island is made taller to carry one.
    let lip = (bar::ISLAND_H - H) / 2.0;
    let y = if st.cfg.bar.side(Island::Pill) == Edge::Top { lip } else { area.h - lip - H };
    let mut places: Vec<(Live, Rect)> = places(st, sh, t).into_iter().map(|(l, r)| (l, r.offset(area.cx(), y))).collect();
    let held = offset(st, false).filter(|h| h.0 < places.len());
    let one = merged(st);
    // One bar stays where it is while a part of it is carried off.
    let whole = one.then(|| {
        let (a, b) = (places[0].1, places[places.len() - 1].1);
        rect(a.x, y, b.right() - a.x, H)
    });
    if let Some((n, dx, dy)) = held {
        places[n].1 = places[n].1.offset(dx, dy);
    }
    let carried = held.map(|h| places[h.0].1);
    let mut shapes: Vec<Rect> = match whole {
        Some(whole) => [Some(whole), carried].into_iter().flatten().collect(),
        None => places.iter().map(|p| p.1).collect(),
    };
    shapes.sort_by(|a, b| a.x.total_cmp(&b.x));
    let shapes: Vec<blob::Shape> = shapes.iter().map(|r| (r.x, r.y, r.w, r.h)).collect();
    ui.p.outlines(&blob::outline(&shapes, REACH, 1.0), Color::BLACK, None);
    if one {
        for (n, (_, r)) in places.iter().enumerate().skip(1) {
            if held.is_none_or(|h| h.0 != n && h.0 != n - 1) {
                ui.p.fill(rect(r.x - 0.5, r.y + 9.0, 1.0, H - 18.0), 0.0, c.line);
            }
        }
    }
    for (n, &(what, r)) in places.iter().enumerate() {
        let cell = rect(r.x, r.y, H, H);
        // What the held one lies over is not seen through it.
        let covered = carried.is_some_and(|held| held != r && cell.cx() > held.x - 8.0 && cell.cx() < held.right() + 8.0 && (cell.cy() - held.cy()).abs() < H * 0.7);
        match what {
            _ if covered => {}
            Live::Timer => {
                if let Some(timer) = &st.timer {
                    let left = timer.left().as_secs_f32() / timer.total.max(1) as f32;
                    ui.p.ring(cell.cx(), cell.cy(), 11.0, 2.5, left, c.accent, c.track);
                }
            }
            Live::Work if st.work.active().is_some_and(|w| !w.running()) => {
                ui.p.ring(cell.cx(), cell.cy(), 11.0, 2.0, 1.0, c.line, c.line);
                ui.p.icon(g::PAUSE, cell, 11.0, c.dim);
            }
            Live::Work => {
                ui.p.ring(cell.cx(), cell.cy(), 11.0, 2.0, 1.0, c.accent.alpha(0.35), c.accent.alpha(0.35));
                ui.p.circle(cell.cx(), cell.cy(), 4.5, c.accent);
            }
            Live::Media => {
                let a = cell.center(26.0, 26.0);
                match (&st.cover, &st.track) {
                    (Some(k), _) => ui.p.image(&k.1, a, 13.0, 1.0),
                    (None, Some(track)) => ui.picture(&IconRef::App(track.app.clone()), a.center(22.0, 22.0)),
                    _ => {}
                }
            }
            Live::Next(_) => ui.p.icon(g::CALENDAR, cell, 14.0, c.accent),
            Live::Agents => {
                let waits = st.busy_agents().iter().any(|a| a.phase.waits());
                ui.p.icon(g::CODE, cell, 14.0, if waits { c.warn } else { c.text });
            }
            Live::Clip => ui.p.icon(g::COPY, cell, 14.0, c.accent),
            Live::Clock => ui.p.icon(g::CALENDAR, cell, 14.0, c.accent),
            // The program's own mark, and how many wait.
            Live::Note => match st.unseen.first().or(st.toast.as_ref().map(|t| &t.note)) {
                Some(n) => {
                    ui.sender(n, cell.center(22.0, 22.0));
                    if note(st).is_none() {
                        bar::badge_count(ui, cell, st.unseen.len());
                    }
                }
                None => ui.p.icon(g::BELL, cell, 14.0, c.accent),
            },
        }
        // Words come out as the drop grows to hold them.
        let shows = if n == 0 || one { 1.0 } else if long(st, what) { ((t - 0.4) / 0.6).clamp(0.0, 1.0) } else { 0.0 };
        let wave = if what == Live::Media && shows > 0.9 { 28.0 } else { 0.0 };
        let line = rect(r.x + H, r.y, r.w - H - 12.0 - wave, H);
        let text = words(st, what).0;
        // Words go only when the held one lies on them.
        let hidden = carried.is_some_and(|held| held != r && line.x < held.right() - 6.0 && line.right() > held.x + 6.0 && (line.cy() - held.cy()).abs() < H * 0.7);
        if shows > 0.02 && line.w > 18.0 && !hidden {
            ui.text(&text, line, 13.0, 600, c.text.alpha(shows));
        }
        if wave > 0.0 && !covered {
            ui.out.wave = Some((rect(r.right() - 34.0, r.cy() - 8.0, 22.0, 16.0), bar::music_color(st)));
        }
        // Names that stay put: a click is lost if the name under it changes.
        let (label, act) = match what {
            Live::Timer => (tr("Timer"), Act::Island(Card::Timer)),
            Live::Work => (tr("Work"), Act::Island(Card::Work)),
            Live::Media => (tr("Media"), Act::Island(Card::Player)),
            Live::Next(_) => (tr("Calendar"), Act::Island(Card::Event)),
            Live::Agents => ("T3 Code", Act::Island(Card::Agents)),
            Live::Clip => (tr("Clipboard"), Act::Open(What::Clips)),
            Live::Clock => (tr("Home"), Act::Toggle(What::Home)),
            Live::Note => (tr("Notification"), Act::Island(Card::Notes)),
        };
        let s = ui.spot(r, label, H / 2.0, act);
        s.alt = Act::Open(What::Menu(Menu::Live));
        s.glow = None;
    }
}
