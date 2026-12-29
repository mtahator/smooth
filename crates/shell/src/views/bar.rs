//! The bar: the islands and the pill at rest.
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_compose::Align;
use smooth_core::agents::Phase;
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Ai, Count, Detail, DiskShows, Edge, Island, View};
use smooth_core::date::{countdown, minutes, span, Date};
use smooth_core::feeds::Sky;
use smooth_core::i18n::{long_date, plural, tr, weekday_short};
use smooth_core::{rect, Rect};

pub const H: f32 = 40.0;
pub const PILL_H: f32 = 46.0;
/// The black island at the top is slimmer than the pill of the lower bar.
pub const ISLAND_H: f32 = 36.0;
/// A notification, with room for who wrote, what about and the first words.
const BANNER_H: f32 = 76.0;
const PLAYER: (f32, f32) = (340.0, 152.0);
const CARD_H: f32 = 108.0;
const WORK_H: f32 = 186.0;
/// The card of notifications: its width, a row of it, how many rows, and the line below them.
const NOTES_W: f32 = 380.0;
const NOTE_ROW: f32 = 66.0;
pub const NOTE_ROWS: usize = 4;
const NOTE_MORE: f32 = 36.0;
pub const SLOT: f32 = 42.0;
/// The sprite of the mark, among those of the apps.
const START: &str = "start:";
/// The picture of a screenshot in the pill.
const SHOT_H: f32 = 34.0;
const SHOT_GAP: f32 = 6.0;
pub const SHOT_ROUND: f32 = 10.0;
pub const CODE_SIZE: (f32, f32) = (400.0, 196.0);

/// Lays things out from left to right. Without a painter it only measures.
struct Flow<'u, 'a, 'p> {
    ui: Option<&'u mut Ui<'a, 'p>>,
    sh: &'u Shared,
    c: Palette,
    x: f32,
    h: f32,
}
impl<'a, 'p> Flow<'_, 'a, 'p> {
    fn add(&mut self, w: f32, f: impl FnOnce(&mut Ui<'a, 'p>, Rect)) {
        let r = rect(self.x, 0.0, w, self.h);
        if let Some(ui) = &mut self.ui {
            f(ui, r);
        }
        self.x += w;
    }
    fn gap(&mut self, w: f32) {
        self.x += w;
    }
    fn text(&mut self, s: &str, size: f32, weight: u16, col: Color) {
        self.sized(s, s, size, weight, col);
    }
    /// Text in the space `like` would take, so that the island does not twitch with every digit.
    fn sized(&mut self, s: &str, like: &str, size: f32, weight: u16, col: Color) {
        let w = self.sh.measure(s, size, weight, None).0.max(self.sh.measure(like, size, weight, None).0).ceil() + 1.0;
        self.add(w, |ui, r| ui.text(s, r, size, weight, col));
    }
    fn icon(&mut self, glyph: char, size: f32, col: Color) {
        self.add(size + 2.0, |ui, r| ui.p.icon(glyph, r, size, col));
    }
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, i: Island) -> (f32, f32) {
    let h = if i == Island::Pill { pill_height(st) } else { H };
    if i == Island::Pill && super::drops::on(st) {
        return (super::drops::width(st, sh), h);
    }
    let mut f = Flow { ui: None, sh, c: st.pal, x: 0.0, h };
    for (n, m) in st.cfg.bar.group_of(i).into_iter().enumerate() {
        f.x += if n > 0 { 1.0 } else { 0.0 };
        island(&mut f, st, ctx, m);
    }
    let room = st.room.filter(|r| st.cfg.bar.group_of(i).contains(&r.0)).map_or(0.0, |r| r.2);
    ((f.x + room).ceil(), h)
}
pub fn pill_height(st: &State) -> f32 {
    if st.arrange {
        return PILL_H;
    }
    if super::drops::on(st) {
        return ISLAND_H + if st.pull.is_some() { super::drops::PULL } else { 0.0 };
    }
    match st.pill() {
        _ if opened(st) => match st.island {
            Some(Card::Player) => PLAYER.1,
            Some(Card::Work) => WORK_H + if st.work.active().is_some_and(|w| !w.notes.is_empty()) { 24.0 } else { 0.0 },
            Some(Card::Welcome) | None => 88.0,
            Some(Card::Notes) => {
                let rows = crate::history::rows(&st.viewing, &st.unfolded).len();
                16.0 + NOTE_ROW * rows.min(NOTE_ROWS) as f32 + if rows > NOTE_ROWS { NOTE_MORE } else { 0.0 }
            }
            _ => CARD_H,
        },
        Pill::Toast => BANNER_H,
        // The picture of a screenshot needs its height.
        Pill::Shot => PILL_H,
        _ if island_top(st) => ISLAND_H,
        _ => PILL_H,
    }
}
/// Is the pill the black island at the top?
fn island_top(st: &State) -> bool {
    st.black(&What::Island(Island::Pill))
}
pub fn draw(ui: &mut Ui, i: Island) {
    let (st, ctx, c, h) = (ui.st, ui.ctx, ui.c, ui.p.area().h);
    let sh = ui.p.shared();
    let group = st.cfg.bar.group_of(i);
    if i == Island::Pill && super::drops::on(st) {
        return super::drops::draw(ui);
    }
    let mut x = 0.0;
    for (n, &m) in group.iter().enumerate() {
        if n > 0 {
            // The keys of the system stand together without lines between them.
            if !(m.part() && group[n - 1].part()) {
                ui.p.fill(rect(x, h * 0.28, 1.0, h * 0.44), 0.0, c.line);
            }
            x += 1.0;
        }
        let mut measure = Flow { ui: None, sh, c, x, h };
        island(&mut measure, st, ctx, m);
        let w = measure.x - x;
        let spots = ui.out.spots.len();
        if st.arrange && !m.part() && !matches!(m, Island::Pill | Island::Apps) {
            // While arranging, a click does nothing and the right button says what can be done.
            let a = if group.len() == 1 { ui.p.area() } else { rect(x, 0.0, w, h) };
            let s = ui.spot(a, super::settings::island_name(m), a.h / 2.0, Act::Nothing);
            s.alt = Act::Open(What::Menu(Menu::Module(m)));
        } else if let Some(whole) = whole(st, m).filter(|_| !st.arrange) {
            let a = if group.len() == 1 { ui.p.area() } else { rect(x, 0.0, w, h) };
            let s = ui.spot(a, &whole.0, a.h / 2.0, whole.1);
            s.alt = Act::Open(What::Menu(Menu::Bar));
            // The big island at the top does not light up under the pointer.
            if m == Island::Pill && st.cfg.bar.side(m) == Edge::Top {
                s.glow = None;
            }
            s.detail = detail(st, m);
            s.take = st.shot.map(|s| s.id).filter(|_| m == Island::Pill && st.pill() == Pill::Shot);
            // Without words on it, it says them when pointed at.
            s.tip = (m == Island::Ai && st.cfg.ai.detail == Detail::Rings && !small(st, m)).then(|| s.detail.clone());
        }
        island(&mut Flow { ui: Some(ui), sh, c, x, h }, st, ctx, m);
        // A right click anywhere on an island says how that one should stand.
        if !matches!(m, Island::Pill | Island::Apps) {
            for s in &mut ui.out.spots[spots..] {
                if matches!(s.alt, Act::None | Act::Open(What::Menu(Menu::Bar))) {
                    s.alt = Act::Open(What::Menu(Menu::Module(m)));
                }
            }
        }
        if m == Island::Pill && st.cfg.bar.side(m) == Edge::Top && !st.arrange {
            for s in &mut ui.out.spots[spots..] {
                if matches!(s.alt, Act::None | Act::Open(What::Menu(Menu::Bar))) {
                    s.alt = Act::Open(What::Menu(Menu::Live));
                }
            }
        }
        x += w;
        // The place where the held one would sit.
        if let Some((_, _, wide)) = st.room.filter(|r| r.1 == m && group.contains(&r.0)) {
            x += wide;
        }
    }
}

/// Which of the islands joined into one is at `x` from its left edge.
pub fn member(st: &State, sh: &Shared, ctx: Ctx, i: Island, x: f32) -> Island {
    let mut f = Flow { ui: None, sh, c: st.pal, x: 0.0, h: H };
    let group = st.cfg.bar.group_of(i);
    for &m in &group {
        island(&mut f, st, ctx, m);
        f.x += 1.0;
        if x < f.x {
            return m;
        }
    }
    *group.last().unwrap_or(&i)
}
/// Resting as a small circle: it opens when pointed at.
pub fn small(st: &State, i: Island) -> bool {
    match st.cfg.bar.view(i) {
        View::Open => false,
        View::Small => true,
        // Joined ones open together, under the pointer.
        View::Auto => st.peek != st.cfg.bar.group_of(i).first().copied(),
    }
}

/// The little that a resting island still shows.
fn seed(f: &mut Flow, st: &State, i: Island) {
    let c = f.c;
    // Screen time is its number; a picture of the app would not say how long.
    if i == Island::ScreenTime {
        f.gap(12.0);
        f.text(&span(st.screen.total(Date::of(st.now))), 12.5, 600, c.text);
        f.gap(12.0);
        return;
    }
    let pad = (f.h - 24.0) / 2.0;
    f.x += pad;
    f.add(24.0, |ui, r| match i {
        Island::Memory | Island::Cpu | Island::Disk => {
            let s = &st.stats;
            let (v, glyph) = match i {
                Island::Memory => (if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 }, g::MEMORY),
                Island::Cpu => (s.cpu, g::CPU),
                _ => (s.disks.first().filter(|d| d.total > 0).map_or(0.0, |d| 1.0 - d.free as f32 / d.total as f32), g::DISK),
            };
            ui.p.ring(r.cx(), r.cy(), 11.0, 2.4, v, load_color(&c, v), c.track);
            ui.p.icon(glyph, r, 10.0, c.text);
        }
        Island::Ai => rings(ui, st, r),
        Island::Weather => match &st.weather {
            Some(w) => ui.center(sky_glyph(w.sky, w.day), r, 15.0, 400, c.text),
            None => ui.p.icon(g::MORE, r, 14.0, c.dim),
        },
        Island::Network => ui.p.icon(g::NETWORK, r, 15.0, if st.stats.down > 1024.0 { c.accent } else { c.text }),
        Island::Github => ui.p.icon(g::CODE, r, 14.0, c.text),
        Island::Wallpaper => {
            let r = r.center(26.0, 26.0);
            match &st.wallpaper {
                Some(b) => ui.p.image(b, r, 13.0, 1.0),
                None => ui.p.fill(r, 13.0, c.track),
            }
        }
        Island::Todo => {
            let open = st.todos.iter().filter(|t| !t.done).count() + st.ready().len() + st.note_checks().len();
            if open > 0 {
                ui.p.fill(r.center(22.0, 22.0), 11.0, c.accent.alpha(0.2));
                ui.center(&open.min(99).to_string(), r, 12.0, 600, c.accent);
            } else {
                ui.p.icon(g::TODO, r, 15.0, c.text);
            }
        }
        _ => {}
    });
    f.x += pad;
}

/// Rings one inside the other, each in the colour of its service. One that has said nothing yet
/// stays an empty track.
fn rings(ui: &mut Ui, st: &State, r: Rect) {
    let (c, cfg) = (ui.c, &st.cfg.ai);
    let on = services(st);
    if on.is_empty() {
        ui.p.ring(r.cx(), r.cy(), 10.6, 2.3, 0.0, c.faint, c.track);
    }
    for (i, id) in on.into_iter().enumerate() {
        let used = st.accounts.iter().find(|p| p.id == id).and_then(|p| p.main(cfg.number, utc(st))).map(|w| w.used / 100.0);
        let own = service_color(&c, id);
        let col = used.filter(|v| *v > 0.9).map_or(own, |v| load_color(&c, v));
        ui.p.ring(r.cx(), r.cy(), 10.6 - 3.7 * i as f32, 2.3, used.map_or(0.0, |v| cfg.shown(v)), col, own.alpha(0.2));
    }
}

/// What an island says, in words.
fn detail(st: &State, i: Island) -> String {
    let s = &st.stats;
    match i {
        Island::Memory if s.mem_total > 0 => format!("{}, {}", percent(s.mem_used as f32 / s.mem_total as f32), bytes(s.mem_used)),
        Island::Cpu => percent(s.cpu),
        Island::Disk => s.disks.first().map_or(String::new(), |d| match st.cfg.bar.disk {
            DiskShows::Free => format!("{}: {} {}", d.letter, bytes(d.free), tr("free")),
            DiskShows::Activity => format!("{}: {} {}", d.letter, percent(d.busy), tr("active")),
        }),
        Island::Network => format!("{} {}, {} {}", tr("Download"), speed(s.down), tr("Upload"), speed(s.up)),
        Island::Ai => {
            let all: Vec<_> = on_bar(st).map(|(p, w)| format!("{} {}", p.name, percent(st.cfg.ai.shown(w.used / 100.0)))).collect();
            let what = if st.cfg.ai.count == Count::Left && !all.is_empty() { format!("{} ", tr("Left:")) } else { String::new() };
            what + &all.join(", ")
        }
        Island::ScreenTime => span(st.screen.total(Date::of(st.now))),
        Island::Todo => super::plan::summary(st),
        Island::Weather => st.weather.as_ref().map_or(String::new(), |w| degrees(st, w.temp)),
        _ => String::new(),
    }
}

/// Islands that are one big button: what they are called and what they open.
fn whole(st: &State, i: Island) -> Option<(String, Act)> {
    let w = |s: &'static str| Some((tr(s).to_string(), Act::Toggle(What::Widget(i))));
    match i {
        // At the top a click first opens the island itself; pointing at it does not.
        Island::Pill if !opened(st) && st.cfg.bar.side(i) == Edge::Top && matches!(st.pill(), Pill::Idle | Pill::Next(_) | Pill::Media | Pill::Timer | Pill::Agents) && card_for(st) != Card::Welcome => Some((tr("Home").to_string(), Act::Island(card_for(st)))),
        // An open card has keys of its own; the rest of it only takes the right button.
        Island::Pill if opened(st) && st.island != Some(Card::Welcome) => Some((tr("Home").to_string(), Act::Nothing)),
        Island::Pill => Some(match st.pill() {
            Pill::Toast => {
                let t = st.toast.as_ref()?;
                (
                    format!("{}: {}. {}", t.note.app, t.note.title, t.note.body),
                    match &t.to {
                        // A click reads what waits; our own messages lead straight on.
                        To::Sender if st.unseen.first().is_some_and(|n| n.id == t.note.id && n.at == t.note.at) => Act::Island(Card::Notes),
                        To::Sender => Act::NoteOpen(t.note.id),
                        To::Thread(id) => Act::Agent(id.clone()),
                        To::Update => Act::Open(What::Update),
                    },
                )
            }
            Pill::Notes => (tr("Notification").to_string(), Act::Island(Card::Notes)),
            Pill::Agents => match st.busy_agents()[..] {
                [a] => (format!("{}: {}", a.title, doing(a.phase)), Act::Agent(a.id.clone())),
                _ => ("T3 Code".into(), st.t3().map_or(Act::Toggle(What::Home), |a| Act::App(a.id.clone()))),
            },
            Pill::Shot => (tr("Screenshot").into(), Act::Open(What::Shot)),
            Pill::Code => (format!("{}: {}", tr("Copy"), st.code.as_ref()?.digits), Act::CopyCode),
            Pill::Clip => (tr("Clipboard").into(), Act::Open(What::Clips)),
            Pill::Media => (st.track.as_ref().map(|t| format!("{} – {}", t.title, t.artist))?, Act::Toggle(What::Home)),
            _ => (tr("Home").to_string(), Act::Toggle(What::Home)),
        }),
        Island::Weather => Some((tr("Weather").into(), Act::Toggle(What::Weather))),
        Island::Memory => w("Memory"),
        Island::Cpu => w("Processor"),
        Island::Disk => w("Disks"),
        Island::Network => w("Network"),
        Island::Ai => w("AI limits"),
        Island::Github => w("GitHub"),
        Island::ScreenTime => w("Screen time"),
        Island::Wallpaper => w("Wallpaper"),
        Island::Todo => Some((tr("Projects").into(), Act::Toggle(What::Plan))),
        Island::Status | Island::Sound | Island::Battery | Island::Awake | Island::Clock | Island::Apps | Island::Tray => None,
    }
}

/// The AI accounts on the bar, each with the limit that stands for it.
fn on_bar(st: &State) -> impl Iterator<Item = (&smooth_core::usage::Plan, smooth_core::usage::Window)> {
    let seats = smooth_core::usage::seats(&st.cfg.ai, &st.accounts);
    st.accounts.iter().zip(seats).filter(|x| x.1 == smooth_core::config::Seat::Bar).filter_map(|(p, _)| Some((p, p.main(st.cfg.ai.number, utc(st))?)))
}

pub fn percent(v: f32) -> String {
    format!("{}%", (v.clamp(0.0, 1.0) * 100.0).round() as u32)
}
pub fn load_color(c: &Palette, v: f32) -> Color {
    if v > 0.92 {
        c.bad
    } else if v > 0.8 {
        c.warn
    } else {
        c.accent
    }
}
/// The empty part next to it. That is all there is to see of a limit with nothing left, so it has to say so.
pub fn load_track(c: &Palette, v: f32) -> Color {
    if v > 0.8 {
        load_color(c, v).alpha(0.3)
    } else {
        c.track
    }
}
/// How far a limit is used, in words.
pub fn limit(ai: &Ai, used: f32) -> String {
    let p = percent(ai.shown(used / 100.0));
    match ai.count {
        Count::Left => tr("{} left").replace("{}", &p),
        Count::Used => p,
    }
}
pub fn speed(v: f64) -> String {
    format!("{}/s", bytes(v as u64))
}

fn gauge(f: &mut Flow, v: f32, glyph: char) {
    let c = f.c;
    f.add(24.0, |ui, r| {
        ui.p.ring(r.cx(), r.cy(), 11.0, 2.4, v, load_color(&c, v), c.track);
        ui.p.icon(glyph, r, 10.0, c.dim);
    });
}

pub fn sky_glyph(s: Sky, day: bool) -> &'static str {
    match s {
        Sky::Clear if day => "☀️",
        Sky::Clear => "🌙",
        Sky::Partly if day => "⛅",
        Sky::Partly | Sky::Cloudy => "☁️",
        Sky::Fog => "🌫️",
        Sky::Rain => "🌧️",
        Sky::Snow => "🌨️",
        Sky::Storm => "⛈️",
    }
}
pub fn degrees(st: &State, t: f32) -> String {
    let t = if st.cfg.weather.units == smooth_core::config::Units::Fahrenheit { t * 1.8 + 32.0 } else { t };
    format!("{}°", t.round() as i32)
}
pub fn net_glyph(st: &State) -> char {
    let n = &st.net;
    if n.name.is_empty() {
        g::OFFLINE
    } else if n.wireless {
        g::WIFI[n.bars.min(4) as usize]
    } else {
        g::ETHERNET
    }
}
pub fn volume_glyph(st: &State) -> char {
    let s = &st.sound;
    match (s.volume * 100.0) as u32 {
        _ if s.muted => g::MUTE,
        0 => g::VOLUME[0],
        1..=33 => g::VOLUME[1],
        34..=66 => g::VOLUME[2],
        _ => g::VOLUME[3],
    }
}
pub fn battery_glyph(b: &smooth_platform::power::Battery) -> char {
    let i = (b.percent as usize + 5) / 10;
    if b.plugged {
        g::CHARGING[i.min(10)]
    } else {
        g::BATTERY[i.min(10)]
    }
}

fn pinned_tray(st: &State) -> impl Iterator<Item = usize> + '_ {
    st.cfg.bar.tray_pins.iter().filter_map(|key| st.tray.iter().position(|t| t.available() && t.pin_key == *key))
}

fn tray(f: &mut Flow, st: &State, ctx: Ctx) {
    let pins: Vec<_> = pinned_tray(st).collect();
    if pins.is_empty() {
        return;
    }
    let slots = ((ctx.w * 0.18 / 32.0) as usize).max(2);
    let visible = if pins.len() > slots { slots - 1 } else { pins.len() };
    f.gap(5.0);
    for &i in &pins[..visible] {
        f.add(32.0, |ui, r| super::quick::tray_icon(ui, i, r.center(32.0, 32.0)));
    }
    if visible < pins.len() {
        f.add(36.0, |ui, r| {
            let q = r.center(36.0, 32.0);
            ui.center(&format!("+{}", pins.len() - visible), q, 12.0, 600, ui.c.dim);
            ui.spot(q, tr("In the background"), 11.0, Act::Open(What::Quick(Quick::Main)));
        });
    }
    f.gap(5.0);
}

/// The services that have a ring, from the outside in: those switched on or heard of, in the
/// arranged order. One sent to the panel or hidden has none.
pub fn services(st: &State) -> Vec<&'static str> {
    let ai = &st.cfg.ai;
    let seats = smooth_core::usage::seats(ai, &st.accounts);
    let mut on: Vec<&str> = [("claude", ai.claude || st.claude_ready), ("codex", ai.codex), ("antigravity", ai.antigravity)]
        .into_iter()
        .filter(|(id, enabled)| match st.accounts.iter().position(|p| p.id == *id) {
            Some(i) => seats[i] == smooth_core::config::Seat::Bar,
            None => *enabled,
        })
        .map(|x| x.0)
        .collect();
    on.sort_by_key(|id| smooth_core::usage::rank(ai, id));
    on
}
/// Each service its own shade of the accent: Codex the palest, Claude the accent itself,
/// Antigravity the deepest.
pub fn service_color(c: &Palette, id: &str) -> Color {
    match id {
        "codex" => c.accent.mix(c.text, 0.72),
        "antigravity" => c.accent.mix(if c.dark { Color::BLACK } else { Color::WHITE }, 0.34),
        _ => c.accent,
    }
}
/// The network, the sound, the battery, staying awake and the clock: a small key each, and one
/// that looks like a single island when they are joined.
fn part(f: &mut Flow, st: &State, i: Island) {
    let group = st.cfg.bar.group_of(i);
    let mut lead = if group[0] == i { 6.0 } else { 0.0 };
    let mut trail = if group.last() == Some(&i) { 6.0 } else { 0.0 };
    let mut measure = Flow { ui: None, sh: f.sh, c: f.c, x: 0.0, h: f.h };
    face(&mut measure, st, i);
    // Alone, it is at least round.
    if group.len() == 1 {
        let spare = ((f.h - measure.x - 18.0 - lead - trail) / 2.0).max(0.0);
        (lead, trail) = (lead + spare, trail + spare);
    }
    f.gap(lead);
    let from = f.x;
    let width = measure.x + 18.0;
    // The clickable area goes under what is drawn, so reserve it first.
    let (label, says, act, menu) = match i {
        Island::Status => (tr("Network"), if st.net.name.is_empty() { tr("Not connected").to_string() } else { st.net.name.clone() }, Act::Toggle(What::Quick(Quick::Main)), Menu::Bar),
        Island::Sound => (tr("Sound"), percent(st.sound.volume), Act::Toggle(What::Quick(Quick::Main)), Menu::Bar),
        Island::Battery => (tr("Quick settings"), st.battery.as_ref().map_or(String::new(), |b| format!("{}%", b.percent)), Act::Toggle(What::Quick(Quick::Main)), Menu::Bar),
        Island::Awake => {
            let on = st.awake_until.is_some() || st.cfg.general.awake;
            (tr("Keep awake"), tr(if on { "The PC is kept awake" } else { "The PC may sleep" }).to_string(), Act::Awake((!on).then_some(0)), Menu::Awake)
        }
        _ => (tr("Calendar"), smooth_core::i18n::long_date(Date::of(st.now)) + ", " + &st.clock(minutes(st.now)), Act::Toggle(What::Clock), Menu::Bar),
    };
    let r = rect(from, 4.0, width, f.h - 8.0);
    if let Some(ui) = &mut f.ui {
        let (act, menu) = if st.arrange { (Act::Nothing, Menu::Module(i)) } else { (act, menu) };
        let s = ui.spot(r, label, 16.0, act);
        s.alt = Act::Open(What::Menu(menu));
        s.detail = says;
    }
    f.gap(9.0);
    face(f, st, i);
    f.gap(9.0 + trail);
}
/// What such a key shows.
fn face(f: &mut Flow, st: &State, i: Island) {
    let c = f.c;
    match i {
        Island::Status => {
            // As beside the clock in Windows: what one types in, and whether in capitals.
            if st.caps {
                f.add(11.0, |ui, r| ui.p.caps(rect(r.x, r.cy() - 6.5, 11.0, 13.0), c.text));
                f.gap(8.0);
            }
            if !st.lang.is_empty() {
                let (lang, on) = (st.lang.clone(), !st.arrange);
                f.add(22.0, |ui, r| {
                    ui.center(&lang, r, 11.5, 700, c.text);
                    if on {
                        ui.spot(rect(r.x - 3.0, r.cy() - 14.0, r.w + 6.0, 28.0), tr("Language"), 10.0, Act::NextLanguage);
                    }
                });
                f.gap(9.0);
            }
            if !st.in_use.microphone.is_empty() {
                f.icon(g::MIC, 13.0, c.warn);
                f.gap(7.0);
            }
            if !st.in_use.camera.is_empty() {
                f.icon(g::CAMERA, 13.0, c.good);
                f.gap(7.0);
            }
            f.icon(net_glyph(st), 15.0, if st.net.online { c.text } else { c.dim });
        }
        Island::Sound => f.icon(volume_glyph(st), 15.0, if st.sound.muted { c.dim } else { c.text }),
        Island::Battery => match &st.battery {
            Some(b) => {
                f.icon(battery_glyph(b), 17.0, if b.percent <= 10 && !b.plugged { c.bad } else { c.text });
                if !small(st, i) {
                    f.gap(3.0);
                    f.sized(&format!("{}%", b.percent), "88%", 12.5, 400, c.dim);
                }
            }
            // A machine without one runs from the socket.
            None => f.icon(g::POWER, 14.0, c.faint),
        },
        Island::Awake => {
            let left = st.awake_until.map(|t| ((t - st.now).max(0) + 59) / 60);
            let on = left.is_some() || st.cfg.general.awake;
            f.icon(g::CAFE, 15.0, if on { c.warn } else { c.faint });
            if let Some(m) = left.filter(|_| !small(st, i)) {
                f.gap(5.0);
                f.text(&format!("{m} min"), 12.0, 600, c.warn);
            }
        }
        Island::Tray => {}
        _ => {
            let day = Date::of(st.now);
            if !small(st, i) {
                f.text(&format!("{} {}", weekday_short(day.weekday()), day.d), 13.0, 400, c.dim);
                f.gap(7.0);
            }
            f.sized(&st.clock(minutes(st.now)), &st.clock(20 * 60), 13.5, 600, c.text);
        }
    }
}
fn island(f: &mut Flow, st: &State, ctx: Ctx, i: Island) {
    let c = f.c;
    let day = Date::of(st.now);
    // The keys of the system keep their place to be clicked, and only say less.
    if i == Island::Tray {
        return tray(f, st, ctx);
    }
    if small(st, i) && !i.part() {
        return seed(f, st, i);
    }
    match i {
        Island::Pill => return pill(f, st),
        Island::Apps => return apps(f, st, ctx),
        _ if i.part() => return part(f, st, i),
        _ => {}
    }
    f.gap(10.0);
    match i {
        Island::Weather => match &st.weather {
            Some(w) => {
                f.text(sky_glyph(w.sky, w.day), 15.0, 400, c.text);
                f.gap(7.0);
                f.text(&degrees(st, w.temp), 13.0, 600, c.text);
            }
            None => f.text(tr("Weather"), 12.5, 400, c.dim),
        },
        Island::Memory => {
            let s = &st.stats;
            let v = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
            gauge(f, v, g::MEMORY);
            f.gap(8.0);
            f.sized(&percent(v), "88%", 13.0, 600, c.text);
            f.gap(6.0);
            f.sized(&bytes(s.mem_used), &bytes(s.mem_total), 12.5, 400, c.dim);
        }
        Island::Cpu => {
            let v = st.stats.cpu;
            f.icon(g::CPU, 15.0, c.dim);
            f.gap(7.0);
            f.sized(&percent(v), "88%", 13.0, 600, c.text);
            f.gap(8.0);
            f.add(52.0, |ui, r| {
                let mut h: Vec<f32> = st.cpu.iter().copied().collect();
                while h.len() < 30 {
                    h.insert(0, 0.0);
                }
                ui.p.chart(rect(r.x, 11.0, r.w, r.h - 22.0), &h[h.len() - 30..], 1.6, load_color(&c, v), true);
            });
        }
        Island::Disk => {
            let d = st.stats.disks.first().cloned().unwrap_or_default();
            match st.cfg.bar.disk {
                DiskShows::Free => {
                    let v = if d.total > 0 { 1.0 - d.free as f32 / d.total as f32 } else { 0.0 };
                    gauge(f, v, g::DISK);
                    f.gap(8.0);
                    f.text(&bytes(d.free), 13.0, 600, c.text);
                    f.gap(5.0);
                    f.text(tr("free"), 12.5, 400, c.dim);
                }
                DiskShows::Activity => {
                    gauge(f, d.busy, g::DISK);
                    f.gap(8.0);
                    f.sized(&percent(d.busy), "88%", 13.0, 600, c.text);
                }
            }
        }
        Island::Network => {
            for (glyph, v) in [('↓', st.stats.down), ('↑', st.stats.up)] {
                f.text(&glyph.to_string(), 13.0, 600, c.accent);
                f.gap(4.0);
                f.sized(&speed(v), "88.8 MB/s", 12.5, 400, c.text);
                f.gap(if glyph == '↓' { 8.0 } else { 0.0 });
            }
        }
        Island::Ai => {
            let mut any = false;
            let cfg = &st.cfg.ai;
            if cfg.detail == Detail::Rings {
                f.x += (f.h - 24.0) / 2.0;
                f.add(24.0, |ui, r| rings(ui, st, r));
                f.x += (f.h - 24.0) / 2.0;
                // Opened for the pointer, it says how much each one has.
                if st.cfg.bar.compact || st.cfg.bar.open.contains(&i) {
                    for id in services(st) {
                        let used = st.accounts.iter().find(|p| p.id == id).and_then(|p| p.main(cfg.number, utc(st))).map(|w| w.used / 100.0);
                        f.gap(3.0);
                        f.add(7.0, |ui, r| ui.p.fill(r.center(7.0, 7.0), 3.5, service_color(&c, id)));
                        f.gap(5.0);
                        f.sized(&used.map_or("–".into(), |v| percent(cfg.shown(v))), "88%", 13.0, 600, c.text);
                        f.gap(6.0);
                    }
                    f.gap(6.0);
                }
                return;
            }
            for (p, w) in on_bar(st) {
                let v = w.used / 100.0;
                let shown = cfg.shown(v);
                f.gap(if any { 12.0 } else { 0.0 });
                any = true;
                f.add(20.0, |ui, r| ui.p.ring(r.cx(), r.cy(), 8.5, 3.0, shown, load_color(&c, v), load_track(&c, v)));
                f.gap(7.0);
                if cfg.detail == Detail::Names {
                    f.text(&p.name, 12.5, 400, c.dim);
                    f.gap(5.0);
                }
                f.sized(&percent(shown), "88%", 13.0, 600, c.text);
            }
            if !any {
                f.icon(g::BOLT, 14.0, c.dim);
                f.gap(7.0);
                f.text(tr("AI limits"), 12.5, 400, c.dim);
            }
        }
        Island::Github => {
            let today = st.github.iter().find(|d| d.0 == day).map_or(0, |d| d.2);
            f.icon(g::CODE, 14.0, c.dim);
            f.gap(8.0);
            f.text(&today.to_string(), 13.0, 600, c.text);
            f.gap(5.0);
            f.text(tr("today"), 12.5, 400, c.dim);
            f.gap(9.0);
            for i in (0..7).rev() {
                let level = st.github.iter().find(|d| d.0 == day.add(-i)).map_or(0, |d| d.1);
                f.add(10.0, |ui, r| ui.p.fill(r.center(10.0, 10.0), 3.0, level_color(&c, level)));
                f.gap(if i > 0 { 3.0 } else { 0.0 });
            }
        }
        Island::ScreenTime => {
            for (id, _) in st.screen.top(day, 3) {
                f.add(20.0, |ui, r| ui.picture(&IconRef::App(id), r.center(20.0, 20.0)));
                f.gap(3.0);
            }
            f.gap(5.0);
            f.text(&span(st.screen.total(day)), 13.0, 600, c.text);
        }
        Island::Wallpaper => {
            f.x += 5.0;
            f.add(74.0, |ui, r| {
                let r = r.inset(0.0, 5.0);
                match &st.wallpaper {
                    Some(b) => ui.p.image(b, r, r.h / 2.0, 1.0),
                    None => ui.p.fill(r, r.h / 2.0, c.track),
                }
            });
            f.gap(5.0);
            return;
        }
        Island::Todo => {
            // What is still to do, and how far the projects under way are.
            let open = st.todos.iter().filter(|t| !t.done).count() + st.ready().len() + st.note_checks().len();
            let under: Vec<_> = st.plan.projects.iter().filter(|p| !p.tasks.is_empty() && p.done() < p.tasks.len()).collect();
            f.icon(g::TODO, 15.0, c.text);
            f.gap(6.0);
            f.text(&open.to_string(), 13.0, 600, if open > 0 { c.text } else { c.dim });
            if !under.is_empty() {
                let done: usize = under.iter().map(|p| p.done()).sum();
                let all: usize = under.iter().map(|p| p.count()).sum();
                let v = done as f32 / all as f32;
                f.gap(10.0);
                f.add(18.0, |ui, r| ui.p.ring(r.cx(), r.cy(), 7.5, 2.8, v, c.accent, c.track));
                f.gap(5.0);
                f.sized(&percent(v), "88%", 12.5, 600, c.text);
            }
        }
        _ => {}
    }
    f.gap(14.0);
}

/// Seconds since 1970 in UTC; the state keeps local time.
pub fn utc(_: &State) -> i64 {
    smooth_platform::util::now()
}
pub fn level_color(c: &Palette, level: u8) -> Color {
    match level {
        0 => c.track,
        n => c.accent.alpha([0.35, 0.55, 0.78, 1.0][(n as usize - 1).min(3)]),
    }
}

fn apps(f: &mut Flow, st: &State, ctx: Ctx) {
    let c = f.c;
    let icon = st.cfg.bar.icon_size;
    f.gap(5.0);
    f.add(SLOT, |ui, r| {
        let a = r.center(36.0, 32.0);
        ui.out.sprites.push(Sprite { key: START.into(), r: a.center(icon, icon), draw: Drawn::Mark, magnify: true });
        let s = ui.spot(a, tr("Start"), 11.0, Act::Toggle(What::Start));
        s.alt = Act::Open(What::Menu(Menu::Power));
        s.pic = Some(START.into());
    });
    let tasks = st.tasks_on(ctx.monitor);
    let n = tasks.len().min(ctx.apps);
    for t in &tasks[..n] {
        f.add(SLOT, |ui, r| {
            let name = st.app_name(&t.id);
            let on = t.windows.contains(&st.active);
            let alert = st.alert(t);
            let open = if t.windows.is_empty() { String::new() } else { format!(", {}", plural(t.windows.len() as u64, "window", "windows", ["okno", "okna", "okien"])) };
            let s = ui.spot(r.center(38.0, 34.0), &format!("{name}{open}"), 11.0, Act::App(t.id.clone()));
            s.alt = Act::Open(What::Menu(Menu::App(t.id.clone())));
            s.tip = Some(name.clone());
            s.drag = Some(t.id.clone());
            s.pic = s.drag.clone();
            let icon = rect(r.cx() - icon / 2.0, r.cy() - icon / 2.0 - 1.0, icon, icon);
            let key = st.cfg.bar.icons.get(&t.id).unwrap_or(&t.id);
            let draw = match ui.st.icon(key) {
                Some(b) => Drawn::Icon(b, 1.0),
                None => Drawn::Letter(name),
            };
            ui.out.sprites.push(Sprite { key: t.id.clone(), r: icon, draw, magnify: true });
            if !t.windows.is_empty() {
                let w = if on {
                    16.0
                } else if t.windows.len() > 1 {
                    9.0
                } else {
                    4.0
                };
                let col = if alert {
                    c.warn
                } else if on {
                    c.accent
                } else {
                    c.faint
                };
                ui.out.sprites.push(Sprite { key: format!("dot:{}", t.id), r: rect(r.cx() - w / 2.0, r.bottom() - 6.0, w, 3.4), draw: Drawn::Dot(col), magnify: false });
            }
        });
    }
    if n < tasks.len() {
        f.add(SLOT, |ui, r| {
            let alert = tasks[n..].iter().any(|t| st.alert(t));
            ui.p.icon(g::MORE, r, 16.0, if alert { c.warn } else { c.dim });
            ui.spot(r.center(36.0, 32.0), tr("More apps"), 11.0, Act::Toggle(What::Widget(Island::Apps)));
        });
    }
    f.gap(5.0);
}

/// What an agent is up to.
pub fn doing(p: Phase) -> &'static str {
    match p {
        Phase::Question => tr("Waiting for your answer"),
        Phase::Approval => tr("Waiting for your permission"),
        Phase::Failed => tr("Stopped by an error"),
        Phase::Done => tr("Finished"),
        Phase::Working | Phase::Idle => tr("At work"),
    }
}
pub fn greeting(st: &State) -> String {
    let hello = match minutes(st.now) / 60 {
        5..=11 => tr("Good morning"),
        12..=17 => tr("Good afternoon"),
        18..=22 => tr("Good evening"),
        _ => tr("Good night"),
    };
    let name = if st.cfg.general.name.is_empty() { st.user.split(' ').next().unwrap_or("") } else { &st.cfg.general.name };
    if name.is_empty() {
        hello.into()
    } else {
        format!("{hello}, {name}")
    }
}
/// Things that are so, to pass the time with: one a line.
const FACTS: &str = include_str!("../facts.txt");

/// What the resting island says now: the greeting in turn with what matters today. What comes next
/// and the weather come round most often.
pub fn turn(st: &State) -> (Option<char>, String) {
    let today = Date::of(st.now);
    let hello = (None, greeting(st));
    let next = [0, 1].into_iter().find_map(|add| {
        let found = st.agenda(today.add(add)).into_iter().find(|e| e.0 > st.now)?;
        let when = st.clock(minutes(found.0));
        let text = if add == 0 { format!("{when}  {}", found.2) } else { format!("{} {when}  {}", tr("Tomorrow"), found.2) };
        Some((Some(g::CALENDAR), text))
    });
    let weather = st.weather.as_ref().map(|w| {
        let rain = w.hours.iter().take(6).find(|h| h.3 >= 50.0).map(|h| format!("  ·  {} {}", tr("rain around"), st.clock(i64::from(h.0) * 60)));
        (None, format!("{}  {}{}", degrees(st, w.temp), super::widgets::sky_name(w.sky), rain.unwrap_or_default()))
    });
    let year = Date::new(today.y, 1, 1).at(0);
    let left = (Date::new(today.y + 1, 1, 1).at(0) - today.at(0)) / 86400;
    let day = (today.at(0) - year) / 86400 + 1;
    let date = (Some(g::CALENDAR), smooth_core::i18n::long_date(today));
    let count = (None, format!("{} {day}  ·  {left} {}", tr("Day"), tr("days left this year")));
    // A day of its own says so.
    let special = match (today.m, today.d) {
        (1, 1) => Some("Happy New Year"),
        (3, 20 | 21) => Some("Happy Nowruz"),
        (12, 25) => Some("Merry Christmas"),
        _ => None,
    };
    // Another one each time round, starting somewhere else each day.
    let facts: Vec<&str> = FACTS.lines().filter(|l| !l.trim().is_empty()).collect();
    let fact = (None, special.map_or_else(|| facts[(day as usize * 37 + st.turn as usize / 8) % facts.len()].to_string(), |s| tr(s).to_string()));
    let round: Vec<_> = [Some(hello), next.clone(), weather.clone(), Some(date), next, weather, Some(fact), Some(count)].into_iter().flatten().collect();
    round[st.turn as usize % round.len()].clone()
}

/// The colour of the album cover, if that is wanted and there is one.
pub fn music_color(st: &State) -> Color {
    st.cover.as_ref().and_then(|c| c.2).filter(|_| st.cfg.look.album_colour).unwrap_or(st.pal.accent)
}

/// Where the picture of a screenshot sits in the pill.
pub fn shot_place(st: &State) -> Option<Rect> {
    let p = st.stash.get(st.shot?.id)?.picture?;
    let w = (SHOT_H * p.w as f32 / p.h.max(1) as f32).clamp(SHOT_H, 64.0).round();
    Some(rect(SHOT_GAP, (PILL_H - SHOT_H) / 2.0, w, SHOT_H))
}

/// Has the pill at the top opened for the pointer?
pub fn opened(st: &State) -> bool {
    let here = st.cfg.bar.side(Island::Pill) == Edge::Top;
    // What only comes and goes takes the island whatever was open, and a card stays only while there
    // is something to show on it.
    let free = matches!(st.pill(), Pill::Idle | Pill::Next(_) | Pill::Media | Pill::Timer | Pill::Agents | Pill::Keys | Pill::Clip | Pill::Notes);
    let has = st.island.is_some_and(|card| match card {
        Card::Welcome => true,
        Card::Notes => !st.viewing.is_empty(),
        Card::Player => st.track.is_some(),
        Card::Work => st.work.active().is_some(),
        Card::Timer => st.timer.is_some(),
        Card::Event => st.next_event().is_some(),
        Card::Agents => !st.busy_agents().is_empty(),
    });
    !st.arrange && here && free && has
}

/// The card a click on the small island opens.
fn card_for(st: &State) -> Card {
    match st.pill() {
        Pill::Media => Card::Player,
        Pill::Timer => Card::Timer,
        Pill::Next(_) => Card::Event,
        Pill::Agents => Card::Agents,
        _ if st.work.active().is_some() => Card::Work,
        _ => Card::Welcome,
    }
}

/// How many wait, on the corner of the round island.
pub(super) fn badge_count(ui: &mut Ui, r: Rect, n: usize) {
    if n > 1 {
        let c = ui.c;
        let at = rect(r.right() - 17.0, r.y + 2.0, 15.0, 15.0);
        ui.p.circle(at.cx(), at.cy(), 7.5, c.accent);
        ui.text(&n.min(9).to_string(), rect(at.x + 4.5, at.y, at.w, at.h), 10.0, 700, Color::BLACK);
    }
}

/// The round mark at the head of a card, with how far along it is around it.
fn badge(ui: &mut Ui, glyph: char, done: Option<f32>) {
    let c = ui.c;
    ui.p.circle(36.0, 36.0, 20.0, c.accent.alpha(0.16));
    if let Some(v) = done {
        ui.p.ring(36.0, 36.0, 19.0, 2.5, v, c.accent, c.track);
    }
    ui.p.icon(glyph, rect(27.0, 27.0, 18.0, 18.0), 16.0, c.accent);
}
/// A row of keys along the bottom of a card; the one that puts the island away comes last.
fn keys(ui: &mut Ui, mut row: Rect, list: &[(Option<char>, &str, Kind, Act)]) {
    let n = list.len().max(1) as f32;
    let w = ((row.w - 8.0 * (n - 1.0)) / n).floor();
    for (glyph, label, kind, act) in list {
        ui.button(row.cut_left(w), *glyph, label, *kind, act.clone()).glow = Some(14.0);
        row.cut_left(8.0);
    }
}

/// The notifications that waited, each with a key that opens its program.
fn notes_card(f: &mut Flow, st: &State) {
    let c = f.c;
    f.add(NOTES_W, |ui, r| {
        let rows = crate::history::rows(&st.viewing, &st.unfolded);
        let top = st.notes_top.min(rows.len().saturating_sub(NOTE_ROWS));
        for (i, row) in rows.iter().skip(top).take(NOTE_ROWS).enumerate() {
            let n = &st.viewing[row.at];
            let app = crate::history::key(n).to_string();
            let y = 8.0 + NOTE_ROW * i as f32;
            if i > 0 {
                ui.p.fill(rect(r.x + 64.0, y, r.w - 80.0, 1.0), 0.0, c.line);
            }
            // A gathered line spreads out where it is pointed at, beside its keys.
            if row.under > 0 {
                ui.spot(rect(r.x + 8.0, y + 4.0, r.w - 150.0, NOTE_ROW - 8.0), &format!("{}: {}", n.app, tr("Show all")), 12.0, Act::NoteFold(app.clone()));
            }
            ui.sender(n, rect(r.x + 16.0, y + 15.0, 36.0, 36.0));
            let words = rect(r.x + 64.0, y + 7.0, r.w - 64.0 - 136.0, 16.0);
            let who = if row.under > 0 { format!("{}  ·  +{}", n.app, row.under) } else { n.app.clone() };
            ui.text(&who, words, 11.0, 600, if row.under > 0 { c.accent } else { c.faint });
            if row.fold {
                let w = ui.p.measure(tr("Show less"), 11.0, 600) + 16.0;
                ui.button(rect(words.right() - w, y + 4.0, w, 20.0), None, tr("Show less"), Kind::Quiet, Act::NoteFold(app.clone()));
            }
            ui.text(if n.title.is_empty() { &n.app } else { &n.title }, rect(words.x, y + 24.0, words.w, 18.0), 13.0, 600, c.text);
            ui.text(&n.body.replace('\n', " · "), rect(words.x, y + 43.0, words.w, 17.0), 12.0, 400, c.dim);
            ui.button(rect(r.right() - 126.0, y + 19.0, 52.0, 28.0), None, tr("Open"), Kind::Primary, Act::NoteShow(row.at)).glow = Some(14.0);
            if !n.aumid.is_empty() {
                ui.icon_button(rect(r.right() - 68.0, y + 19.0, 28.0, 28.0), g::SILENT, tr("Mute this app"), Act::NoteMute(n.aumid.clone()));
            }
            let drop = if row.under > 0 { Act::NoteDropApp(app) } else { Act::NoteDrop(row.at) };
            ui.icon_button(rect(r.right() - 38.0, y + 19.0, 28.0, 28.0), g::CLOSE, tr("Dismiss"), drop);
        }
        if rows.len() > NOTE_ROWS {
            // How far down the list is turned.
            let track = rect(r.right() - 6.0, 12.0, 3.0, NOTE_ROW * NOTE_ROWS as f32 - 8.0);
            let len = track.h * NOTE_ROWS as f32 / rows.len() as f32;
            ui.p.fill(rect(track.x, track.y + (track.h - len) * top as f32 / (rows.len() - NOTE_ROWS) as f32, track.w, len), 1.5, c.faint);
            ui.button(rect(r.x + 16.0, 12.0 + NOTE_ROW * NOTE_ROWS as f32, r.w - 32.0, 28.0), None, tr("All notifications"), Kind::Normal, Act::Toggle(What::Home)).glow = Some(14.0);
        }
    });
}

/// The work under way: how long, and what can be done with it.
fn work_card(f: &mut Flow, st: &State) {
    let c = f.c;
    f.add(PLAYER.0, |ui, r| {
        let Some(w) = st.work.active() else { return };
        let now = st.now_secs();
        let running = w.running();
        badge(ui, if running { g::PLAY } else { g::PAUSE }, None);
        ui.text(&w.name, rect(r.x + 68.0, 17.0, r.w - 176.0, 20.0), 15.0, 600, c.text);
        let about = tr(if running { "In progress" } else { "Paused" });
        let about = if w.tag.is_empty() || w.tag == w.name { about.to_string() } else { format!("{}  ·  {about}", w.tag) };
        ui.text(&about, rect(r.x + 68.0, 38.0, r.w - 176.0, 18.0), 12.0, 400, c.dim);
        ui.right(&super::work::ticking(w.seconds(now)), rect(r.right() - 120.0, 19.0, 104.0, 34.0), 22.0, 600, if running { c.text } else { c.faint });
        let row = |y| rect(r.x + 16.0, y, r.w - 32.0, 30.0);
        let pause = if running { (Some(g::PAUSE), tr("Pause"), Kind::Primary, Act::WorkPause) } else { (Some(g::PLAY), tr("Go on"), Kind::Primary, Act::WorkResume) };
        keys(ui, row(68.0), &[pause, (Some(g::CHECK), tr("Finish"), Kind::Normal, Act::WorkStop)]);
        keys(ui, row(106.0), &[(None, tr("10 min break"), Kind::Normal, Act::WorkBreak(10)), (None, tr("Stop in 25 min"), Kind::Normal, Act::WorkStopIn(25))]);
        ui.field(row(144.0), Field::WorkNote, tr("Add a note to it"), Some(g::ADD), 12.5);
        if let Some(n) = w.notes.last() {
            ui.text(&n.1, rect(r.x + 20.0, 182.0, r.w - 40.0, 18.0), 11.5, 400, c.dim);
        }
    });
}

/// A running timer, an event that is near, or the agents, each with its own keys.
fn small_card(f: &mut Flow, st: &State, card: Card) {
    let c = f.c;
    f.add(PLAYER.0, |ui, r| {
        let row = rect(r.x + 16.0, 68.0, r.w - 32.0, 30.0);
        let head = |ui: &mut Ui, title: &str, about: &str, room: f32| {
            ui.text(title, rect(r.x + 68.0, 17.0, r.w - 84.0 - room, 20.0), 15.0, 600, c.text);
            ui.text(about, rect(r.x + 68.0, 38.0, r.w - 84.0 - room, 18.0), 12.0, 400, c.dim);
        };
        match card {
            Card::Timer => {
                let Some(t) = &st.timer else { return };
                let left = t.left().as_secs_f32();
                badge(ui, g::TIMER, Some(left / t.total.max(1) as f32));
                head(ui, tr(if t.focus { "Focus" } else { "Timer" }), tr(if t.paused.is_some() { "Paused" } else { "In progress" }), 110.0);
                ui.right(&countdown(left.ceil() as i64), rect(r.right() - 124.0, 19.0, 108.0, 34.0), 26.0, 600, c.text);
                let go = if t.paused.is_some() { (Some(g::PLAY), tr("Resume"), Kind::Primary, Act::TimerPause) } else { (Some(g::PAUSE), tr("Pause"), Kind::Primary, Act::TimerPause) };
                keys(ui, row, &[go, (None, tr("+5 min"), Kind::Normal, Act::TimerAdd(300)), (None, tr("Stop"), Kind::Normal, Act::TimerStop)]);
            }
            Card::Event => {
                let Some(e) = st.next_event().and_then(|i| st.events.get(i)) else { return };
                let about = if e.place.is_empty() { st.clock(minutes(e.start)) } else { format!("{}  ·  {}", st.clock(minutes(e.start)), e.place) };
                badge(ui, g::CALENDAR, None);
                head(ui, &e.title, &about, 0.0);
                keys(ui, row, &[(Some(g::CALENDAR), tr("Calendar"), Kind::Primary, Act::Toggle(What::Clock)), (None, tr("Home"), Kind::Normal, Act::Toggle(What::Home))]);
            }
            _ => {
                let list = st.busy_agents();
                let Some(a) = list.first() else { return };
                let about = if list.len() > 1 { format!("{}  ·  +{}", doing(a.phase), list.len() - 1) } else { doing(a.phase).to_string() };
                badge(ui, g::APPS, None);
                head(ui, &a.title, &about, 0.0);
                keys(ui, row, &[(None, tr("Open"), Kind::Primary, Act::Agent(a.id.clone())), (None, tr("Home"), Kind::Normal, Act::Toggle(What::Home))]);
            }
        }
    });
}

/// The opened island while something plays: cover and names, how far it is, and the keys.
fn player(f: &mut Flow, st: &State) {
    let c = f.c;
    let Some(t) = &st.track else { return };
    f.add(PLAYER.0, |ui, r| {
        let tint = music_color(st);
        let cover = rect(r.x + 16.0, 16.0, 56.0, 56.0);
        match &st.cover {
            Some(k) => ui.p.image(&k.1, cover, 14.0, 1.0),
            None => {
                ui.p.fill(cover, 14.0, c.track);
                ui.picture(&IconRef::App(t.app.clone()), cover.center(32.0, 32.0));
            }
        }
        let words = rect(r.x + 86.0, 24.0, r.w - 86.0 - 54.0, 20.0);
        ui.text(&t.title, words, 14.5, 600, c.text);
        ui.text(if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist }, rect(words.x, 45.0, words.w, 18.0), 12.5, 400, c.dim);
        ui.out.wave = Some((rect(r.right() - 42.0, 34.0, 26.0, 20.0), tint));
        let now = t.now();
        if t.duration > 0.0 {
            let line = rect(r.x + 62.0, 86.0, r.w - 124.0, 14.0);
            let bar = rect(line.x, line.cy() - 2.5, line.w, 5.0);
            let v = (now / t.duration) as f32;
            ui.p.fill(bar, 2.5, c.track);
            ui.p.fill(rect(bar.x, bar.y, (bar.w * v).max(5.0), bar.h), 2.5, tint);
            if t.can_seek {
                let s = ui.spot(line, tr("Position"), 0.0, Act::Slide(Slide::Seek));
                s.role = Role::Slider;
                s.glow = None;
                s.value = v;
            }
            ui.text(&countdown(now as i64), rect(r.x + 16.0, 84.0, 42.0, 18.0), 11.0, 400, c.dim);
            ui.right(&countdown(t.duration as i64), rect(r.right() - 58.0, 84.0, 42.0, 18.0), 11.0, 400, c.dim);
        }
        use smooth_platform::media::Cmd;
        super::home::transport_keys(ui, rect(r.x, 108.0, r.w, 32.0), t.playing, t.can_prev.then_some(Cmd::Prev), Some(Cmd::Toggle), t.can_next.then_some(Cmd::Next));
    });
}

/// While the bar is arranged the pill says how, adds what is missing and ends it.
fn arranging(f: &mut Flow) {
    let c = f.c;
    let says = tr("Drag to move, drop onto another to join");
    f.gap(16.0);
    let wide = f.sh.measure(says, 12.5, 400, None).0.ceil() + 2.0;
    f.add(wide, |ui, r| ui.text(says, r, 12.5, 400, c.dim));
    f.gap(14.0);
    f.add(72.0, |ui, r| ui.button(r.center(72.0, 28.0), Some(g::ADD), tr("Add"), Kind::Normal, Act::Open(What::Menu(Menu::Add))).glow = Some(14.0));
    f.gap(6.0);
    f.add(68.0, |ui, r| ui.button(r.center(68.0, 28.0), None, tr("Done"), Kind::Primary, Act::Arrange(false)).glow = Some(14.0));
    f.gap(8.0);
}

/// The opened island: who and when on the left, what is going on on the right.
fn island_card(f: &mut Flow, st: &State) {
    let c = f.c;
    f.gap(24.0);
    let day = Date::of(st.now);
    let hello = greeting(st);
    let wide = f.sh.measure(&hello, 18.0, 600, None).0.ceil().clamp(200.0, 300.0) + 2.0;
    f.add(wide, |ui, r| {
        ui.text(&hello, rect(r.x, 14.0, r.w, 24.0), 18.0, 600, c.text);
        ui.text(&long_date(day), rect(r.x, 40.0, r.w, 18.0), 12.5, 400, c.dim);
        if let Some(w) = &st.weather {
            ui.text(sky_glyph(w.sky, w.day), rect(r.x, 60.0, 18.0, 18.0), 13.0, 400, c.text);
            ui.text(&format!("{}  {}", degrees(st, w.temp), super::widgets::sky_name(w.sky)), rect(r.x + 22.0, 60.0, r.w - 22.0, 18.0), 12.5, 400, c.dim);
        }
    });
    f.gap(20.0);
    f.add(1.0, |ui, r| ui.p.fill(rect(r.x, 18.0, 1.0, r.h - 36.0), 0.0, c.line));
    f.gap(20.0);
    f.add(200.0, |ui, r| {
        // What is being done now; else what comes next; else what waits.
        let (head, main, ink, foot) = if let Some(w) = st.work.active() {
            let time = super::work::length(w.seconds(st.now_secs()));
            (tr("Work"), w.name.clone(), c.text, time)
        } else if let Some(e) = st.agenda(day).into_iter().find(|e| e.0 > st.now) {
            (tr("Coming up"), e.2.clone(), c.text, st.clock(minutes(e.0)))
        } else {
            let open = st.todos.iter().filter(|t| !t.done).count() + st.ready().len() + st.note_checks().len();
            let first = st.todos.iter().find(|t| !t.done).map(|t| t.text.clone()).unwrap_or_else(|| tr("All done").into());
            (tr("To do"), first, c.text, open.to_string())
        };
        ui.text(head, rect(r.x, 16.0, r.w, 16.0), 11.5, 600, c.accent);
        ui.text(&main, rect(r.x, 34.0, r.w, 20.0), 13.5, 600, ink);
        ui.text(&foot, rect(r.x, 56.0, r.w, 20.0), 12.5, 400, c.dim);
    });
    // Something under way keeps the island in sight, until it is put away from here.
    f.gap(24.0);
}

fn pill(f: &mut Flow, st: &State) {
    let c = f.c;
    if st.arrange {
        return arranging(f);
    }
    match st.pill() {
        _ if opened(st) => match st.island {
            Some(Card::Player) => player(f, st),
            Some(Card::Notes) => notes_card(f, st),
            Some(Card::Work) => work_card(f, st),
            Some(card @ (Card::Timer | Card::Event | Card::Agents)) => small_card(f, st, card),
            _ => island_card(f, st),
        },
        Pill::Idle if st.cfg.bar.side(Island::Pill) == Edge::Top && st.work.active().is_some() => {
            // Work under way shows like a live activity.
            let Some(w) = st.work.active() else { return };
            f.gap(18.0);
            // Paused, it stays, dimmed, until it is finished.
            let ink = if w.running() { c.accent } else { c.dim };
            if w.running() {
                f.add(8.0, |ui, r| ui.p.circle(r.cx(), r.cy(), 4.0, c.accent));
            } else {
                f.icon(g::PAUSE, 11.0, c.dim);
            }
            f.gap(10.0);
            f.sized(&super::work::length(w.seconds(st.now_secs())), "88:88:88", 13.5, 600, ink);
            f.gap(10.0);
            let wide = f.sh.measure(&w.name, 13.0, 400, None).0.ceil().min(180.0) + 2.0;
            f.add(wide, |ui, r| ui.text(&w.name, r, 13.0, 400, c.text));
            f.gap(18.0);
        }
        Pill::Idle => {
            // At the top the words take turns; below it greets and no more.
            let (glyph, text) = if island_top(st) { turn(st) } else { (None, greeting(st)) };
            f.gap(18.0);
            match glyph {
                Some(glyph) => f.icon(glyph, 13.0, c.accent),
                None => f.add(8.0, |ui, r| ui.p.circle(r.cx(), r.cy(), 3.5, c.accent)),
            }
            f.gap(9.0);
            let wide = f.sh.measure(&text, 13.5, 600, None).0.ceil().min(380.0) + 2.0;
            f.add(wide, |ui, r| ui.text(&text, r, 13.5, 600, c.text));
            f.gap(20.0);
        }
        Pill::Agents => {
            let list = st.busy_agents();
            let Some(a) = list.first() else { return };
            let waits = a.phase.waits();
            f.gap(11.0);
            f.add(26.0, |ui, r| match st.t3() {
                Some(a) => ui.picture(&IconRef::App(a.id.clone()), r.center(26.0, 26.0)),
                None => ui.p.icon(g::CODE, r, 16.0, c.dim),
            });
            f.gap(10.0);
            let n = list.len() as u64;
            let title = match n {
                1 => a.title.clone(),
                _ if waits => plural(n, "agent waits for you", "agents wait for you", ["agent czeka na Ciebie", "agenci czekają na Ciebie", "agentów czeka na Ciebie"]),
                _ => plural(n, "agent at work", "agents at work", ["agent pracuje", "agenci pracują", "agentów pracuje"]),
            };
            let w = f.sh.measure(&title, 13.0, 600, None).0.ceil() + 2.0;
            f.add(w.clamp(60.0, 230.0), |ui, r| {
                if n > 1 || island_top(st) {
                    return ui.text(&title, r, 13.0, 600, if waits { c.warn } else { c.text });
                }
                ui.text(&title, rect(r.x, 6.0, r.w, 18.0), 13.0, 600, c.text);
                ui.text(doing(a.phase), rect(r.x, 23.0, r.w, 16.0), 11.5, 400, if waits { c.warn } else { c.dim });
            });
            f.gap(18.0);
        }
        Pill::Media if island_top(st) => {
            let Some(t) = &st.track else { return };
            f.gap(6.0);
            f.add(24.0, |ui, r| {
                let r = r.center(24.0, 24.0);
                match &st.cover {
                    Some(k) => ui.p.image(&k.1, r, 8.0, 1.0),
                    None => ui.picture(&IconRef::App(t.app.clone()), r),
                }
            });
            f.gap(10.0);
            let w = f.sh.measure(&t.title, 13.0, 600, None).0.ceil() + 2.0;
            f.add(w.clamp(90.0, 200.0), |ui, r| {
                let style = Ui::style(13.0, 600, c.text, Align::Left);
                if ui.p.measure(&t.title, 13.0, 600) > r.w && st.cfg.look.marquee && st.look.animations {
                    ui.out.marquee = Some((r, t.title.clone(), style));
                } else {
                    ui.p.text(&t.title, r, style);
                }
            });
            f.gap(18.0);
            f.add(22.0, |ui, r| ui.out.wave = Some((r.center(22.0, 16.0), music_color(st))));
            f.gap(12.0);
        }
        Pill::Media => {
            let Some(t) = &st.track else { return };
            f.gap(8.0);
            f.add(30.0, |ui, r| {
                let r = r.center(30.0, 30.0);
                match &st.cover {
                    Some(k) => ui.p.image(&k.1, r, 9.0, 1.0),
                    None => ui.picture(&IconRef::App(t.app.clone()), r),
                }
            });
            f.gap(10.0);
            let w = f.sh.measure(&t.title, 13.0, 600, None).0.max(f.sh.measure(&t.artist, 11.5, 400, None).0).ceil() + 2.0;
            let shown = w.clamp(60.0, 210.0);
            f.add(shown, |ui, r| {
                let full = ui.p.measure(&t.title, 13.0, 600);
                let (title, artist) = if t.artist.is_empty() { (r, None) } else { (rect(r.x, 6.0, r.w, 18.0), Some(rect(r.x, 23.0, r.w, 16.0))) };
                let style = Ui::style(13.0, 600, c.text, Align::Left);
                if full > r.w && st.cfg.look.marquee && st.look.animations {
                    ui.out.marquee = Some((title, t.title.clone(), style));
                } else {
                    ui.p.text(&t.title, title, style);
                }
                if let Some(a) = artist {
                    ui.text(&t.artist, a, 11.5, 400, c.dim);
                }
            });
            f.gap(14.0);
            f.add(26.0, |ui, r| ui.out.wave = Some((r.center(26.0, 20.0), music_color(st))));
            f.gap(16.0);
        }
        Pill::Timer => {
            let Some(t) = &st.timer else { return };
            let left = t.left().as_secs_f32();
            f.gap(10.0);
            f.add(28.0, |ui, r| {
                ui.p.ring(r.cx(), r.cy(), 12.0, 3.0, left / t.total.max(1) as f32, c.accent, c.track);
                ui.p.icon(if t.focus { g::FOCUS } else { g::TIMER }, r, 11.0, c.dim);
            });
            f.gap(10.0);
            f.sized(&countdown(left.ceil() as i64), &countdown(t.total), 15.0, 600, c.text);
            f.gap(8.0);
            f.text(
                if t.paused.is_some() {
                    tr("Paused")
                } else if t.focus {
                    tr("Focus")
                } else {
                    tr("Timer")
                },
                12.5,
                400,
                c.dim,
            );
            f.gap(10.0);
            f.add(30.0, |ui, r| {
                let r = r.center(30.0, 30.0);
                let (gl, l) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
                ui.icon_button(r, gl, l, Act::TimerPause);
            });
            f.gap(8.0);
        }
        Pill::Toast => {
            let Some(Toast { note: n, .. }) = &st.toast else { return };
            f.gap(18.0);
            f.add(40.0, |ui, r| {
                let at = r.center(40.0, 40.0);
                match smooth_core::color::Color::parse(&n.body) {
                    _ if !n.aumid.is_empty() || n.face.is_some() => ui.sender(n, at),
                    Some(picked) => ui.p.fill(at, 12.0, picked),
                    None if n.app == smooth_core::APP => super::welcome::mark(ui, r.center(30.0, 30.0)),
                    None => ui.p.icon(g::BELL, r, 22.0, c.dim),
                }
            });
            f.gap(14.0);
            let body = n.body.replace('\n', " · ");
            let title = if n.title.is_empty() { &n.app } else { &n.title };
            let w = f.sh.measure(title, 13.5, 600, None).0.max(f.sh.measure(&body, 12.5, 400, None).0).clamp(230.0, 310.0).ceil() + 2.0;
            f.add(w, |ui, r| {
                ui.text(&n.app, rect(r.x, 10.0, r.w, 16.0), 11.0, 600, c.faint);
                ui.text(title, rect(r.x, 28.0, r.w, 20.0), 13.5, 600, c.text);
                ui.text(&body, rect(r.x, 49.0, r.w, 18.0), 12.5, 400, c.dim);
            });
            f.gap(8.0);
            f.add(30.0, |ui, r| {
                ui.icon_button(r.center(28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
            });
            f.gap(14.0);
        }
        Pill::Notes => {
            let Some(n) = st.unseen.first() else { return };
            f.add(ISLAND_H, |ui, r| {
                let r = r.center(ISLAND_H, ISLAND_H);
                ui.sender(n, r.center(24.0, 24.0));
                badge_count(ui, r, st.unseen.len());
            });
        }
        Pill::Shot => {
            let Some((shot, item, place)) = st.shot.and_then(|s| Some((s, st.stash.get(s.id)?, shot_place(st)?))) else { return };
            f.gap(SHOT_GAP);
            f.add(place.w, |ui, r| {
                let r = r.center(place.w, place.h);
                match item.face().and_then(|p| st.icon(&format!("{}{p}", crate::icons::BIG))) {
                    Some(b) if !shot.away => {
                        ui.p.image(&b, r, SHOT_ROUND, 1.0);
                        ui.p.stroke(r, SHOT_ROUND, 1.0, c.line);
                    }
                    // Its place, until it is there.
                    _ => ui.p.fill(r, SHOT_ROUND, c.track),
                }
            });
            f.gap(11.0);
            let (title, sub) = (tr("Screenshot"), tr("Drag it anywhere"));
            let w = f.sh.measure(title, 13.0, 600, None).0.max(f.sh.measure(sub, 11.5, 400, None).0).ceil() + 2.0;
            f.add(w, |ui, r| {
                ui.text(title, rect(r.x, 6.0, r.w, 18.0), 13.0, 600, c.text);
                ui.text(sub, rect(r.x, 23.0, r.w, 16.0), 11.5, 400, c.dim);
            });
            f.gap(20.0);
        }
        Pill::Code => {
            let Some(k) = &st.code else { return };
            f.gap(18.0);
            f.icon(g::KEY, 14.0, c.dim);
            f.gap(9.0);
            f.text(&spaced(&k.digits), 16.0, 600, c.text);
            f.gap(10.0);
            f.icon(if k.copied { g::CHECK } else { g::COPY }, 14.0, if k.copied { c.good } else { c.dim });
            f.gap(18.0);
        }
        Pill::Clip => {
            let Some(item) = st.copied() else { return };
            let title = super::clips::title(item);
            f.gap(16.0);
            f.icon(g::COPY, 14.0, c.accent);
            f.gap(10.0);
            let wide = f.sh.measure(&title, 13.0, 600, None).0.ceil().min(220.0) + 2.0;
            f.add(wide, |ui, r| ui.text(&title, r, 13.0, 600, c.text));
            f.gap(18.0);
        }
        Pill::Keys => {
            let text = if st.keys_caps { tr(if st.caps { "Caps Lock on" } else { "Caps Lock off" }).to_string() } else { st.lang.clone() };
            f.gap(16.0);
            if st.keys_caps {
                let ink = if st.caps { c.text } else { c.dim };
                f.add(13.0, |ui, r| ui.p.caps(rect(r.x, r.cy() - 7.5, 13.0, 15.0), ink));
            } else {
                f.icon(g::GLOBE, 15.0, c.text);
            }
            f.gap(10.0);
            f.text(&text, 13.5, 600, c.text);
            f.gap(18.0);
        }
        Pill::Brightness => {
            let v = st.brightness.unwrap_or(0.0);
            f.gap(16.0);
            f.icon(g::SUN, 16.0, c.text);
            f.gap(12.0);
            f.add(130.0, |ui, r| {
                let b = rect(r.x, r.cy() - 3.0, r.w, 6.0);
                ui.p.fill(b, 3.0, c.track);
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(6.0), b.h), 3.0, c.accent);
            });
            f.gap(12.0);
            f.sized(&percent(v), "100%", 13.0, 600, c.text);
            f.gap(16.0);
        }
        Pill::Volume => {
            let v = if st.sound.muted { 0.0 } else { st.sound.volume };
            f.gap(16.0);
            f.icon(volume_glyph(st), 16.0, c.text);
            f.gap(12.0);
            f.add(130.0, |ui, r| {
                let b = rect(r.x, r.cy() - 3.0, r.w, 6.0);
                ui.p.fill(b, 3.0, c.track);
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(if v > 0.0 { 6.0 } else { 0.0 }), b.h), 3.0, c.accent);
            });
            f.gap(12.0);
            f.sized(&percent(v), "100%", 13.0, 600, c.text);
            f.gap(16.0);
        }
        Pill::Next(i) => {
            let e = &st.events[i];
            let min = (e.start - st.now + 59) / 60;
            f.gap(16.0);
            f.icon(g::CALENDAR, 15.0, c.accent);
            f.gap(10.0);
            let w = f.sh.measure(&e.title, 13.0, 600, None).0.min(210.0).ceil() + 1.0;
            f.add(w, |ui, r| ui.text(&e.title, r, 13.0, 600, c.text));
            f.gap(8.0);
            f.text(&if min > 0 { format!("{} {min} min", tr("in")) } else { tr("now").to_string() }, 12.5, 400, c.dim);
            f.gap(18.0);
        }
    }
}

/// `482913` → `482 913`.
pub fn spaced(d: &str) -> String {
    let n = d.chars().count();
    if n < 5 || d.contains(['-', ' ']) {
        return d.into();
    }
    d.chars().take(n / 2).chain([' ']).chain(d.chars().skip(n / 2)).collect()
}

/// A one-time code from a notification.
pub fn code(ui: &mut Ui) {
    let Some(k) = &ui.st.code else { return };
    let c = ui.c;
    let mut a = ui.p.area().inset(22.0, 20.0);
    let mut head = a.cut_top(22.0);
    ui.icon_button(head.cut_right(24.0), g::CLOSE, tr("Close"), Act::Close);
    ui.p.icon(g::KEY, head.cut_left(18.0), 14.0, c.dim);
    head.cut_left(8.0);
    ui.text(&format!("{} {}", tr("Code from"), k.from), head, 13.0, 400, c.dim);
    a.cut_top(16.0);
    let row = a.cut_top(60.0);
    let n = k.digits.chars().count();
    let half = if n >= 5 { n / 2 } else { n };
    let (w, gap, mid) = (((row.w - 16.0) / n as f32 - 6.0).min(48.0), 6.0, 14.0);
    let total = n as f32 * w + (n as f32 - 1.0) * gap + if half < n { mid - gap } else { 0.0 };
    let mut x = row.cx() - total / 2.0;
    for (i, ch) in k.digits.chars().enumerate() {
        let r = rect(x, row.y, w, row.h);
        ui.p.fill(r, 13.0, if k.copied { c.good.alpha(0.22) } else { c.card });
        ui.center(&ch.to_string(), r, 28.0, 600, if k.copied { c.good } else { c.text });
        x += w + if i + 1 == half { mid } else { gap };
    }
    let b = a.cut_bottom(38.0);
    let (gl, l) = if k.copied { (g::CHECK, tr("Copied")) } else { (g::COPY, tr("Copy")) };
    ui.button(b, Some(gl), l, if k.copied { Kind::Normal } else { Kind::Primary }, Act::CopyCode);
}

#[cfg(test)]
mod tests {
    #[test]
    fn codes_are_split_in_half() {
        assert_eq!(super::spaced("482913"), "482 913");
        assert_eq!(super::spaced("1234"), "1234");
        assert_eq!(super::spaced("AB-12-CD"), "AB-12-CD");
    }
}
