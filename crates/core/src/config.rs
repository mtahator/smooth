//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::color::Color;
use crate::feeds::Town;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(Edge { Bottom, Top });
choice!(
    /// What a shortcut of one's own calls up.
    Run { Start, Clips, Quick, Home, Clock, Weather, Plan, Work, WorkPause, WorkFinish, Awake, Screenshot, Settings, Spotlight, Reminders, Notes, Blackout }
);

/// Keys held together: the modifiers as bits (Ctrl 1, Alt 2, Shift 4, Win 8) and the key itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chord {
    pub mods: u8,
    pub vk: u16,
}
impl Chord {
    /// Enough to be a shortcut: a key with Ctrl, Alt or Win, or a function key.
    pub fn usable(self) -> bool {
        self.mods & (1 | 2 | 8) != 0 || (0x70..=0x87).contains(&self.vk)
    }
    pub fn name(self) -> String {
        let mut out: Vec<String> = [(8, "Win"), (1, "Ctrl"), (2, "Alt"), (4, "Shift")].iter().filter(|m| self.mods & m.0 != 0).map(|m| m.1.to_string()).collect();
        let vk = self.vk;
        let named = [(0x08, "Backspace"), (0x09, "Tab"), (0x0D, "Enter"), (0x20, "Space"), (0x21, "PgUp"), (0x22, "PgDn"), (0x23, "End"), (0x24, "Home"), (0x25, "←"), (0x26, "↑"), (0x27, "→"), (0x28, "↓"), (0x2D, "Ins"), (0x2E, "Del"), (0xBA, ";"), (0xBB, "="), (0xBC, ","), (0xBD, "-"), (0xBE, "."), (0xBF, "/"), (0xC0, "`"), (0xDB, "["), (0xDC, "\\"), (0xDD, "]"), (0xDE, "'")];
        out.push(match vk {
            0x30..=0x39 | 0x41..=0x5A => (vk as u8 as char).to_string(),
            0x60..=0x69 => format!("Num {}", vk - 0x60),
            0x70..=0x87 => format!("F{}", vk - 0x6F),
            _ => named.iter().find(|n| n.0 == vk).map_or_else(|| format!("#{vk}"), |n| n.1.to_string()),
        });
        out.join(" + ")
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkey {
    pub run: Run,
    pub keys: Chord,
}
choice!(
    /// How much of the calendar the clock shows.
    CalView { Day, Three, Month }
);
choice!(
    /// What the status island holds; the settings keep their order.
    Chunk { Weather, System, Awake, Clock }
);
choice!(
    /// Which open apps the bar of a screen shows, when there is one on every screen. `MainAndOwn`: all of them on the
    /// main one, elsewhere those with a window there. `Own`: on each those with a window there; pins stay on the main one.
    AppsOn { Everywhere, MainAndOwn, Own }
);
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// How much of the AI limits the bar shows: only rings, one inside the other, or also words.
    Detail { Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(
    /// What the disk island tells: the space that is left, or how busy the drive is.
    DiskShows { Free, Activity }
);
choice!(Glass { Live, Frost, Wallpaper, Solid });
choice!(Theme { Dark, Light, Auto });
choice!(MotionStyle { Springy, Calm });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(Units { Celsius, Fahrenheit });
choice!(Lang { Auto, En, Pl });
choice!(Size { Normal, Small, Large, Larger });
choice!(Engine { Google, DuckDuckGo, Bing, Brave });

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Status,
    Pill,
    Apps,
    Memory,
    Cpu,
    Disk,
    Network,
    Ai,
    Github,
    ScreenTime,
    Wallpaper,
    Todo,
    Weather,
    Sound,
    Battery,
    Awake,
    Clock,
    Tray,
}

impl Island {
    pub const ALL: &'static [Island] =
        &[Island::Status, Island::Pill, Island::Apps, Island::Memory, Island::Cpu, Island::Disk, Island::Network, Island::Ai, Island::Github, Island::ScreenTime, Island::Wallpaper, Island::Todo, Island::Weather, Island::Sound, Island::Battery, Island::Awake, Island::Clock, Island::Tray];
    /// Whether it can share one island with others.
    pub fn joinable(self) -> bool {
        !matches!(self, Island::Pill | Island::Apps)
    }
    /// A small key of the system: the network, the sound, the battery, staying awake, the clock.
    pub fn part(self) -> bool {
        matches!(self, Island::Status | Island::Sound | Island::Battery | Island::Awake | Island::Clock)
    }
    /// Never shrinks to a small circle.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Pill | Island::Apps) || self.part()
    }
    /// The pill and the apps are the bar itself; everything else can be taken off it.
    pub fn removable(self) -> bool {
        !matches!(self, Island::Pill | Island::Apps)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stay {
    /// While a timer or a work runs.
    #[default]
    Busy,
    Pinned,
    /// Only when pointed at.
    Hidden,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub games: Games,
    pub feeds: Feeds,
    pub ai: Ai,
    pub hotkeys: Vec<Hotkey>,
}
impl Config {
    pub fn hotkey(&self, run: Run) -> Option<Chord> {
        self.hotkeys.iter().find(|h| h.run == run).map(|h| h.keys)
    }
    /// One action has one shortcut and one shortcut does one thing; `None` takes it away.
    pub fn set_hotkey(&mut self, run: Run, keys: Option<Chord>) {
        self.hotkeys.retain(|h| h.run != run && Some(h.keys) != keys);
        if let Some(keys) = keys {
            self.hotkeys.push(Hotkey { run, keys });
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    pub language: Lang,
    pub name: String,
    pub size: Size,
    pub replace_taskbar: bool,
    pub win_key: bool,
    pub alt_tab: bool,
    pub media_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    pub clock: Clock,
    pub week_starts_monday: bool,
    pub welcomed: bool,
    /// Keep the PC from sleeping until switched off.
    pub awake: bool,
    /// Let other programs on this PC, an AI assistant above all, ask and change things.
    pub api: bool,
    /// While kept awake the screen stays on as well.
    pub awake_screen: bool,
    pub cal_view: CalView,
    /// Ask GitHub for new versions.
    pub updates: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    pub glass: Glass,
    /// 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    /// How strongly what is behind the glass is blurred, 0–1.
    pub blur: f32,
    /// `#rrggbb`; empty follows the wallpaper.
    pub accent: String,
    /// A colour for the glass itself, and how much lighter (to 1) or darker (to -1) it is.
    pub glass_color: String,
    pub shade: f32,
    pub font: String,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub marquee: bool,
    pub album_colour: bool,
    /// 0 (none) – 2 (twice as dark).
    pub shadow: f32,
    /// How far the shadow spreads.
    pub shadow_size: f32,
    /// How far below its glass the shadow falls.
    pub shadow_drop: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    /// When the island at the top stands there by itself.
    pub top_island: Stay,
    /// What goes on at the top shares one bar instead of a drop each.
    pub island_merged: bool,
    /// The order of what goes on at the top, as moved by hand.
    pub island_order: Vec<String>,
    pub edge: Edge,
    /// Extra room between the bar and the edge of the screen.
    pub gap: f32,
    /// Extra room between the ends of a bar and the sides of the screen.
    pub side_gap: f32,
    /// How far the bar at the top is from the top; `gap` is for the one at the bottom.
    pub top_gap: f32,
    /// The bar at the top is black, like the island of a phone.
    pub black_top: bool,
    pub order: Vec<Island>,
    /// Those that are one island together with the one before them.
    pub joined: Vec<Island>,
    /// A second bar on the opposite edge, and the islands that live there.
    pub second: bool,
    pub other: Vec<Island>,
    /// Those that stand at the left or the right end of their bar; the rest are in the middle.
    pub left: Vec<Island>,
    pub right: Vec<Island>,
    pub status: Vec<Chunk>,
    pub all_screens: bool,
    /// Only with a bar on every screen.
    pub apps_on: AppsOn,
    /// Open panels beside the bar without moving its islands.
    pub floating_panels: bool,
    pub hide: Hide,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    /// App icon size in device-independent pixels.
    pub icon_size: f32,
    pub magnify: bool,
    pub middle_click_closes: bool,
    pub labels: bool,
    /// Islands that can be switched off rest as a small circle and open under the pointer.
    pub compact: bool,
    pub disk: DiskShows,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    pub icons: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
    /// The to-do island has been put on a bar from before there was one.
    /// A file that says nothing about it is from before; a bar made now already has the island.
    #[serde(default)]
    pub todo_added: bool,
    /// The search bar by itself has been given its shortcut, once.
    #[serde(default)]
    pub spotlight_added: bool,
    /// The status island has been taken apart into islands of its own, joined together.
    #[serde(default)]
    pub modular: bool,
    /// Islands the user has told how to stand: at full size, as a small circle, or opening under the
    /// pointer. The others follow `compact`.
    pub open: Vec<Island>,
    pub shut: Vec<Island>,
    pub auto: Vec<Island>,
    /// Persistent notification icon identities, in the order they were pinned.
    pub tray_pins: Vec<String>,
}

/// How an island stands on the bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Open,
    Small,
    /// Small until it is pointed at.
    Auto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Left,
    Middle,
    Right,
}

impl Bar {
    pub fn view(&self, i: Island) -> View {
        match i {
            Island::Pill | Island::Apps => View::Open,
            _ if self.open.contains(&i) => View::Open,
            _ if self.shut.contains(&i) => View::Small,
            _ if self.auto.contains(&i) => View::Auto,
            // The keys of the system are small as it is.
            _ if i.part() || !self.compact => View::Open,
            _ => View::Auto,
        }
    }
    pub fn set_view(&mut self, i: Island, v: View) {
        for list in [&mut self.open, &mut self.shut, &mut self.auto] {
            list.retain(|x| *x != i);
        }
        match v {
            View::Open => self.open.push(i),
            View::Small => self.shut.push(i),
            View::Auto => self.auto.push(i),
        }
    }
    /// A bar from before every part was an island of its own: the same parts, still joined.
    fn take_apart(&mut self) {
        use Island::*;
        let Some(at) = self.order.iter().position(|i| *i == Status) else { return };
        let mut parts = vec![];
        for c in &self.status {
            match c {
                Chunk::Weather if !self.order.contains(&Weather) => parts.push(Weather),
                Chunk::Weather => {}
                Chunk::System => parts.extend([Status, Sound, Battery]),
                Chunk::Awake => parts.push(Awake),
                Chunk::Clock => parts.push(Clock),
            }
        }
        if parts.is_empty() {
            return;
        }
        let was_joined = self.joined.contains(&Status);
        self.order.retain(|i| *i == Status || !parts.contains(i));
        let at = self.order.iter().position(|i| *i == Status).unwrap_or(at);
        self.order.splice(at..=at, parts.iter().copied());
        self.joined.retain(|i| !parts.contains(i));
        self.joined.extend(parts.iter().copied().skip(if was_joined { 0 } else { 1 }));
        // Whatever led the status island leads them now.
        for list in [&mut self.other, &mut self.left, &mut self.right] {
            if list.contains(&Status) && !list.contains(&parts[0]) {
                list.push(parts[0]);
            }
        }
    }
    /// Drop what cannot be joined: unknown ones, the first of the row and neighbours of what stands alone.
    pub fn tidy(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.joined.retain(|i| seen.insert(*i));
        let ok: Vec<Island> = self.order.windows(2).filter(|w| w[0].joinable() && w[1].joinable() && self.joined.contains(&w[1])).map(|w| w[1]).collect();
        self.joined.retain(|i| ok.contains(i));
    }
    /// The islands as they stand, each with what has been joined to it.
    pub fn groups(&self) -> Vec<Vec<Island>> {
        let mut out: Vec<Vec<Island>> = vec![];
        for &i in &self.order {
            match out.last_mut() {
                Some(g) if self.joined.contains(&i) => g.push(i),
                _ => out.push(vec![i]),
            }
        }
        out
    }
    pub fn group_of(&self, i: Island) -> Vec<Island> {
        self.groups().into_iter().find(|g| g.contains(&i)).unwrap_or_else(|| vec![i])
    }
    /// Put the island of `who`, all of it, before another one, or at the end.
    pub fn place(&mut self, who: Island, before: Option<Island>) {
        let group = self.group_of(who);
        self.order.retain(|i| !group.contains(i));
        let at = before.and_then(|b| self.order.iter().position(|i| *i == b)).unwrap_or(self.order.len());
        self.order.splice(at..at, group);
    }
    /// How far the bar on that edge stands from it.
    pub fn gap_at(&self, edge: Edge) -> f32 {
        match edge {
            Edge::Bottom => self.gap,
            Edge::Top => self.top_gap,
        }
    }
    /// The edge an island is on; those joined go with their first.
    pub fn side(&self, i: Island) -> Edge {
        match self.edge {
            e if !self.second || !self.other.contains(&self.group_of(i)[0]) => e,
            Edge::Bottom => Edge::Top,
            Edge::Top => Edge::Bottom,
        }
    }
    /// Where along its bar an island stands.
    pub fn zone(&self, i: Island) -> Zone {
        let first = self.group_of(i)[0];
        if self.left.contains(&first) {
            Zone::Left
        } else if self.right.contains(&first) {
            Zone::Right
        } else {
            Zone::Middle
        }
    }
    /// Stand it, and all joined to it, somewhere along its bar.
    pub fn stand(&mut self, i: Island, zone: Zone) {
        let group = self.group_of(i);
        self.left.retain(|x| !group.contains(x));
        self.right.retain(|x| !group.contains(x));
        match zone {
            Zone::Left => self.left.extend(group),
            Zone::Right => self.right.extend(group),
            Zone::Middle => {}
        }
    }
    /// Make one island of two.
    pub fn join(&mut self, who: Island, onto: Island) -> bool {
        let (from, to) = (self.group_of(who), self.group_of(onto));
        if from.contains(&onto) || !from.iter().chain(&to).all(|i| i.joinable()) {
            return false;
        }
        self.order.retain(|i| !from.contains(i));
        let at = to.last().and_then(|l| self.order.iter().position(|i| i == l)).map_or(self.order.len(), |p| p + 1);
        self.joined.extend(from.iter().copied().filter(|i| !self.joined.contains(i)).collect::<Vec<_>>());
        self.order.splice(at..at, from);
        true
    }
    /// Join `who` into `onto`, to sit right after its member `after`.
    pub fn join_after(&mut self, who: Island, onto: Island, after: Island) -> bool {
        let from = self.group_of(who);
        if !self.join(who, onto) {
            return false;
        }
        if !from.contains(&after) && self.group_of(onto).contains(&after) {
            self.order.retain(|i| !from.contains(i));
            let at = self.order.iter().position(|i| *i == after).map_or(self.order.len(), |p| p + 1);
            self.order.splice(at..at, from);
        }
        true
    }
    /// Take one out of the island it shares; it stands right after it.
    pub fn tear(&mut self, who: Island) -> bool {
        let group = self.group_of(who);
        if group.len() < 2 {
            return false;
        }
        // Without its first, the next one leads.
        if group[0] == who {
            for list in [&mut self.other, &mut self.left, &mut self.right] {
                if list.contains(&who) && !list.contains(&group[1]) {
                    list.push(group[1]);
                }
            }
            self.joined.retain(|i| *i != group[1]);
        }
        self.joined.retain(|i| *i != who);
        self.order.retain(|i| *i != who);
        let at = group.iter().rev().filter(|i| **i != who).find_map(|l| self.order.iter().position(|i| i == l)).map_or(self.order.len(), |p| p + 1);
        self.order.insert(at, who);
        true
    }
}

impl Bar {
    pub fn toggle_tray_pin(&mut self, key: &str) {
        if self.tray_pins.iter().any(|k| k == key) {
            self.tray_pins.retain(|k| k != key);
        } else {
            self.tray_pins.push(key.to_owned());
            if !self.order.contains(&Island::Tray) {
                let at = self.order.iter().position(|i| *i == Island::Status).unwrap_or(0);
                self.order.insert(at, Island::Tray);
            }
        }
    }
}

impl Bar {
    pub const ICON_SIZE_MIN: f32 = 16.0;
    pub const ICON_SIZE_MAX: f32 = 32.0;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub files: bool,
    pub recent: bool,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
    /// Folders whose files are listed by their names, for attaching and finding.
    pub folders: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub in_pill: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    pub muted: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Read what T3 Code knows.
    pub t3: bool,
    pub codex: bool,
    /// Ask Anthropic with the key Claude Code is signed in with. Off until asked for.
    pub claude: bool,
    /// Ask the Antigravity running on this PC, with the key it left for that.
    pub antigravity: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub detail: Detail,
    pub warn: bool,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
    /// The order of the accounts, as arranged; in the panel and in the rings, from the outside in.
    pub order: Vec<String>,
    /// Questions go to the small, fast model instead of the large one.
    pub quick: bool,
    /// The address of the service; Anthropic's when left empty.
    pub url: String,
    /// The model for hard work and the one for simple questions, by the names the service gives them.
    pub strong: String,
    pub simple: String,
    /// What the assistant is told about the user.
    pub about: String,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: Lang::Auto,
            name: String::new(),
            size: Size::Normal,
            replace_taskbar: true,
            win_key: true,
            alt_tab: true,
            media_keys: true,
            clips_key: true,
            clock: Clock::Auto,
            week_starts_monday: true,
            welcomed: false,
            awake: false,
            api: false,
            awake_screen: true,
            cal_view: CalView::Day,
            updates: true,
        }
    }
}
impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            glass: Glass::Live,
            tint: 0.62,
            accent: String::new(),
            glass_color: String::new(),
            shade: 0.0,
            font: String::new(),
            style: MotionStyle::Springy,
            speed: MotionSpeed::Normal,
            marquee: true,
            album_colour: true,
            shadow: 1.0,
            shadow_size: 34.0,
            shadow_drop: 6.0,
            blur: 0.5,
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        use Island::*;
        Self {
            edge: Edge::Bottom,
            gap: 0.0,
            side_gap: 0.0,
            top_gap: 0.0,
            black_top: true,
            order: vec![Disk, Memory, Cpu, Status, Sound, Battery, Awake, Clock, Pill, Apps, Todo, Ai],
            joined: vec![Sound, Battery, Awake, Clock],
            second: false,
            other: vec![Island::Pill],
            left: vec![],
            right: vec![],
            status: Chunk::ALL.to_vec(),
            all_screens: true,
            apps_on: AppsOn::Everywhere,
            floating_panels: false,
            hide: Hide::Never,
            reserve_space: true,
            icon_size: 26.0,
            magnify: true,
            middle_click_closes: false,
            labels: true,
            compact: true,
            disk: DiskShows::Free,
            pins: None,
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            start_pins: None,
            todo_added: true,
            spotlight_added: false,
            modular: true,
            open: vec![],
            shut: vec![],
            auto: vec![],
            tray_pins: vec![],
            top_island: Stay::Busy,
            island_merged: false,
            island_order: vec![],
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { media: true, timer: true, stash: true, todo: true, notifications: true, calendar: true, focus_minutes: 25 }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, files: true, recent: true, all_apps: true, folders: vec![] }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self { do_not_disturb: false, in_pill: true, codes: true, seconds: 6, agents: Agents::Off, shots: true, muted: vec![] }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], clipboard: true }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self { t3: true, codex: true, claude: false, antigravity: false, sources: vec![], number: Number::Fullest, count: Count::Left, detail: Detail::Rings, warn: true, accounts: BTreeMap::new(), order: vec![], quick: false, url: String::new(), strong: String::new(), simple: String::new(), about: String::new() }
    }
}
impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
}
impl Config {
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(t) = text.parse::<toml::Table>() else { return Config::default() };
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
            ai: section(&t, "ai"),
            hotkeys: t.get("hotkeys").and_then(|v| v.clone().try_into().ok()).unwrap_or_default(),
        };
        c.repair();
        c
    }
    pub fn repair(&mut self) {
        let mut seen = std::collections::HashSet::new();
        self.bar.order.retain(|i| seen.insert(*i));
        for (must, at) in [(Island::Pill, self.bar.order.len() / 2), (Island::Apps, usize::MAX)] {
            if !self.bar.order.contains(&must) {
                self.bar.order.insert(at.min(self.bar.order.len()), must);
            }
        }
        if !std::mem::replace(&mut self.bar.todo_added, true) && !self.bar.order.contains(&Island::Todo) {
            let after = self.bar.order.iter().position(|i| *i == Island::Apps);
            self.bar.order.insert(after.map_or(self.bar.order.len(), |i| i + 1), Island::Todo);
        }
        // Alt+Space, unless it or the search has already been given something else.
        let keys = Chord { mods: 2, vk: 0x20 };
        if !std::mem::replace(&mut self.bar.spotlight_added, true) && self.hotkey(Run::Spotlight).is_none() && !self.hotkeys.iter().any(|h| h.keys == keys) {
            self.set_hotkey(Run::Spotlight, Some(keys));
        }
        if !std::mem::replace(&mut self.bar.modular, true) {
            self.bar.take_apart();
        }
        self.bar.tidy();
        let mut seen = std::collections::HashSet::new();
        self.bar.status.retain(|i| seen.insert(*i as u8));
        for (n, c) in Chunk::ALL.iter().enumerate() {
            if !self.bar.status.contains(c) {
                self.bar.status.insert(n.min(self.bar.status.len()), *c);
            }
        }
        self.look.tint = if self.look.tint.is_finite() { self.look.tint.clamp(0.0, 0.95) } else { 0.62 };
        self.bar.icon_size = if self.bar.icon_size.is_finite() { self.bar.icon_size.clamp(Bar::ICON_SIZE_MIN, Bar::ICON_SIZE_MAX).round() } else { 26.0 };
        let within = |v: f32, least: f32, most: f32, or: f32| if v.is_finite() { v.clamp(least, most) } else { or };
        self.look.shadow = within(self.look.shadow, 0.0, 2.0, 1.0);
        self.look.shadow_size = within(self.look.shadow_size, 8.0, 64.0, 34.0);
        self.look.shadow_drop = within(self.look.shadow_drop, 0.0, 24.0, 6.0);
        self.look.blur = within(self.look.blur, 0.0, 1.0, 0.5);
        self.bar.gap = within(self.bar.gap, 0.0, 120.0, 0.0);
        self.bar.side_gap = within(self.bar.side_gap, 0.0, 200.0, 0.0);
        self.bar.top_gap = within(self.bar.top_gap, 0.0, 120.0, 0.0);
        self.look.shade = within(self.look.shade, -1.0, 1.0, 0.0);
        if !self.look.glass_color.is_empty() && Color::parse(&self.look.glass_color).is_none() {
            self.look.glass_color.clear();
        }
        if !matches!(self.look.accent.as_str(), "" | "windows") && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
    }
    /// The settings another program may see and change: how it looks and behaves, nothing that
    /// names an address, a file or an account.
    pub fn exposed(&self) -> serde_json::Value {
        let all = serde_json::to_value(toml::Value::try_from(self).unwrap_or(toml::Value::Table(Default::default()))).unwrap_or_default();
        let mut out = serde_json::Map::new();
        for (section, keys) in EXPOSED {
            let mut some = serde_json::Map::new();
            for k in *keys {
                if let Some(v) = all.get(section).and_then(|s| s.get(k)) {
                    some.insert((*k).into(), v.clone());
                }
            }
            out.insert((*section).into(), some.into());
        }
        out.into()
    }

    /// These settings with some of the exposed ones changed. All of it or nothing.
    pub fn patched(&self, patch: &serde_json::Value) -> Result<Config, String> {
        let mut all = toml::Table::try_from(self).map_err(|e| e.to_string())?;
        let mut any = false;
        for (section, values) in patch.as_object().ok_or("expected an object")? {
            let keys = EXPOSED.iter().find(|x| x.0 == section).map(|x| x.1).ok_or_else(|| format!("no such section: {section}"))?;
            let table = all.get_mut(section).and_then(|t| t.as_table_mut()).ok_or("no such section")?;
            for (k, v) in values.as_object().ok_or_else(|| format!("{section} must be an object"))? {
                if !keys.contains(&k.as_str()) {
                    return Err(format!("{section}.{k} cannot be changed this way"));
                }
                let v = toml::Value::try_from(v).map_err(|_| format!("bad value for {section}.{k}"))?;
                table.insert(k.clone(), v);
                any = true;
            }
        }
        if !any {
            return Err("nothing to change".into());
        }
        let mut c: Config = self.clone();
        fn strict<T: for<'a> Deserialize<'a>>(all: &toml::Table, k: &str) -> Result<T, String> {
            all.get(k).cloned().ok_or("missing")?.try_into().map_err(|e: toml::de::Error| format!("{k}: {}", e.message()))
        }
        c.general = strict(&all, "general")?;
        c.look = strict(&all, "look")?;
        c.bar = strict(&all, "bar")?;
        // A bar written back without this would get the island again.
        c.bar.todo_added = true;
        c.bar.modular = true;
        c.bar.spotlight_added = true;
        c.repair();
        Ok(c)
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else {
            // A new one gets what an old one is given once.
            let mut new = Config::default();
            new.repair();
            return new;
        };
        if t.parse::<toml::Table>().is_err() {
            // A slip made by hand would otherwise be lost for good with the next change.
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
        }
        Config::parse(&t)
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(path, text.as_bytes())
    }
}

/// What `exposed` shows, by section.
const EXPOSED: &[(&str, &[&str])] = &[
    ("general", &["language", "size", "clock", "week_starts_monday"]),
    ("look", &["theme", "glass", "tint", "blur", "accent", "glass_color", "shade", "shadow", "shadow_size", "shadow_drop", "style", "speed", "marquee", "album_colour"]),
    ("bar", &["edge", "gap", "side_gap", "top_gap", "black_top", "hide", "reserve_space", "all_screens", "order", "joined", "second", "other", "left", "right", "status", "compact"]),
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_looks_are_changed_from_outside() {
        let c = Config::default();
        let new = c.patched(&serde_json::json!({ "look": { "tint": 0.5 }, "bar": { "edge": "top" } })).unwrap();
        assert_eq!((new.look.tint, new.bar.edge), (0.5, Edge::Top));
        assert!(c.patched(&serde_json::json!({ "feeds": { "github": "x" } })).is_err());
        assert!(c.patched(&serde_json::json!({ "general": { "api": true } })).is_err());
        assert!(c.patched(&serde_json::json!({ "bar": { "edge": "left" } })).is_err());
        assert_eq!(c.exposed()["look"].as_object().unwrap().len(), EXPOSED[1].1.len());
    }
    #[test]
    fn islands_join_and_come_apart() {
        use Island::*;
        let mut b = Bar { order: vec![Cpu, Status, Pill, Ai, Disk], ..Default::default() };
        assert!(!b.join(Ai, Pill) && b.join(Ai, Cpu));
        assert_eq!(b.groups(), [vec![Cpu, Ai], vec![Status], vec![Pill], vec![Disk]]);
        assert!(b.join(Disk, Ai));
        b.place(Cpu, None);
        assert_eq!(b.groups(), [vec![Status], vec![Pill], vec![Cpu, Ai, Disk]]);
        assert!(b.tear(Cpu) && !b.tear(Cpu));
        assert_eq!(b.groups(), [vec![Status], vec![Pill], vec![Ai, Disk], vec![Cpu]]);
        b.order.retain(|i| *i != Ai);
        b.tidy();
        assert_eq!(b.groups(), [vec![Status], vec![Pill], vec![Disk], vec![Cpu]]);
    }
    #[test]
    fn a_second_bar_is_on_the_other_edge() {
        let mut b = Bar::default();
        assert_eq!(b.side(Island::Pill), Edge::Bottom);
        b.second = true;
        assert_eq!((b.side(Island::Pill), b.side(Island::Apps)), (Edge::Top, Edge::Bottom));
        b.edge = Edge::Top;
        assert_eq!((b.side(Island::Pill), b.side(Island::Apps)), (Edge::Bottom, Edge::Top));
    }
    #[test]
    fn what_is_joined_stands_together() {
        use Island::*;
        let mut b = Bar { order: vec![Cpu, Status, Pill], ..Default::default() };
        assert!(b.join(Status, Cpu));
        b.stand(Status, Zone::Right);
        assert_eq!((b.zone(Cpu), b.zone(Status), b.zone(Pill)), (Zone::Right, Zone::Right, Zone::Middle));
        assert!(b.tear(Cpu));
        assert_eq!(b.zone(Status), Zone::Right);
        b.stand(Status, Zone::Middle);
        assert_eq!(b.zone(Status), Zone::Middle);
    }
    #[test]
    fn an_old_status_island_is_taken_apart() {
        use Island::*;
        let c = Config::parse("[bar]\norder = [\"cpu\", \"status\", \"pill\", \"apps\"]\nstatus = [\"clock\", \"system\", \"awake\", \"weather\"]\nright = [\"status\"]\n");
        assert_eq!(c.bar.group_of(Status), [Clock, Status, Sound, Battery, Awake, Weather]);
        assert_eq!(c.bar.zone(Battery), Zone::Right);
        let again = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert_eq!(again, c);
    }
    #[test]
    fn middle_click_keeps_the_old_default_and_remembers_the_choice() {
        let mut c = Config::parse("[bar]\nmagnify = false");
        assert!(!c.bar.middle_click_closes);
        c.bar.middle_click_closes = true;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(saved.bar.middle_click_closes);
        assert!(!saved.bar.magnify);
    }

    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.repair();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into()]);
        assert!(!Config::parse("[bar]\nall_screens = false").bar.floating_panels);
        c.bar.floating_panels = true;
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }

    #[test]
    fn tray_pins_keep_their_order_and_their_place_on_the_bar() {
        let mut c = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\"]");
        assert!(c.bar.tray_pins.is_empty() && !c.bar.order.contains(&Island::Tray));
        c.bar.toggle_tray_pin("app:chat:1");
        c.bar.toggle_tray_pin("guid:2222");
        assert_eq!(c.bar.tray_pins, ["app:chat:1", "guid:2222"]);
        assert!(c.bar.order.windows(2).any(|pair| pair == [Island::Tray, Island::Status]));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.tray_pins, ["guid:2222"]);
        // Put it last, to see that pinning again does not move it.
        let at = c.bar.order.iter().position(|i| *i == Island::Tray).unwrap();
        c.bar.order.rotate_left(at + 1);
        c.bar.toggle_tray_pin("guid:2222");
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.order.last(), Some(&Island::Tray));
        assert_eq!(c.bar.order.iter().filter(|i| **i == Island::Tray).count(), 1);
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.62, "Ola", Size::Normal));
        for must in [Island::Pill, Island::Apps] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("smooth-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
        assert_eq!(Config::parse("[look]\naccent = \"windows\"\n").look.accent, "windows");
    }
}
