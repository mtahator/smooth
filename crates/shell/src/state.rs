//! Everything the interface can show, and everything it can ask for.
use smooth_compose::Bitmap;
use smooth_core::agents::{Agent, Phase};
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Agents, AppsOn, Config, Island};
use smooth_core::date::Date;
use smooth_core::edit::TextBox;
use smooth_core::feeds::{Town, Weather};
use smooth_core::ics::Event;
use smooth_core::release::{Release, Version};
use smooth_core::stash::{Sort, Stash};
use smooth_core::store::{OwnEvent, ScreenTime, Todo};
use smooth_core::tasks::Task;
use smooth_core::usage::Plan;
use smooth_platform as os;
use smooth_platform::image::Pixels;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Something that can be shown in a piece of glass.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Island(Island),
    Home,
    Start,
    /// The search bar by itself.
    Spotlight,
    Code,
    /// What was copied, to choose from.
    Clips,
    /// The screenshot that was just taken.
    Shot,
    /// A new version, and what is new in it.
    Update,
    Switcher,
    Quick(Quick),
    Widget(Island),
    Weather,
    /// To-dos and projects.
    Plan,
    /// The time and one day of the calendar.
    Clock,
    /// The windows of one app.
    Windows(String),
    /// One of them, taken from there by the pointer.
    Carried(isize),
    Menu(Menu),
    Tip(String),
    Settings(Page),
    /// The locked folder, in a window of its own.
    Vault,
    Welcome(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Main,
    Tray,
    Wifi,
    Bluetooth,
    Sound,
    Power,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    App(String),
    StartApp(String),
    /// Asks first: many uninstallers do not.
    Uninstall(String),
    File(String),
    Bar,
    /// When the island at the top stays.
    Live,
    Power,
    Awake,
    /// One part of the bar while it is arranged, and the parts that are not on it.
    Module(Island),
    Add,
    Stash(u64),
    /// An icon of the notification area: its window and number there.
    Tray(isize, u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    General,
    Look,
    Bar,
    Home,
    Search,
    Alerts,
    Keys,
    Assistant,
    Ai,
    Feeds,
    Privacy,
    About,
}
impl Page {
    pub const ALL: [Page; 12] = [Page::General, Page::Look, Page::Bar, Page::Home, Page::Search, Page::Alerts, Page::Keys, Page::Assistant, Page::Ai, Page::Feeds, Page::Privacy, Page::About];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Stash,
    Todo,
    Notes,
}

/// Whether the service answers with the key, the address and the models as they are.
#[derive(Clone, Debug, PartialEq)]
pub enum Probe {
    Never,
    /// Being asked; the number tells its answer from that of an earlier check.
    Busy(u64),
    Done(bool, String),
}

/// Under this number stands the board with all projects.
pub const BOARD: u64 = 0;
/// And under this one what is being done now.
pub const WORK: u64 = u64::MAX;
/// Under these two the reminders and the notes of one's own.
pub const REMINDERS: u64 = u64::MAX - 1;
pub const MEMOS: u64 = u64::MAX - 2;

pub struct Vault {
    pub key: smooth_platform::vault::Key,
    pub items: Vec<smooth_core::vault::Item>,
    /// The one whose secret is on view, and the one about to be deleted.
    pub shown: Option<usize>,
    pub sure: Option<usize>,
    /// The form for a new master password is open.
    pub changing: bool,
}

/// What the reminders, the notes and the commands of the search do.
#[derive(Clone, Debug, PartialEq)]
pub enum Tool {
    RemindDone(u64),
    RemindDelete(u64),
    RemindSnooze(u64, i64),
    MemoNew,
    MemoOpen(u64),
    MemoDelete(u64),
    TestKey,
    /// Choose files to attach in the window of Windows for that.
    Browse,
    /// Go on into this folder after the `#`.
    Complete(String),
    VaultEnter,
    /// Open or leave the form for a new password, and apply it.
    VaultChange,
    VaultRekey,
    VaultAdd,
    VaultLock,
    VaultShow(usize),
    VaultCopy(usize),
    VaultDelete(usize),
    /// Attach this file to what is being written.
    Attach(String),
    Unattach(usize),
    AddFolder(String),
    /// Do what was told to the search.
    Cmd(smooth_core::command::Command),
    /// Put this into the search.
    Fill(String),
    /// Show a page of the window of the projects.
    Page(u64),
    Memo(u64),
    /// Make the project the assistant proposed, or take it back.
    Build,
    Unbuild,
    EndChat,
    ForgetKey,
    RemoveFolder(usize),
}

/// Rates of money to one dollar, and when they were read.
pub struct Rates {
    pub map: std::collections::HashMap<String, f64>,
    pub at: std::time::Instant,
}

/// Where a bar of the chart is taken hold of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarPart {
    Start,
    Whole,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanTab {
    Tree,
    Gantt,
    Flow,
    Notes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Search,
    Todo,
    Agenda,
    Project,
    /// The name of the picked step.
    Rename,
    Work,
    WorkNote,
    /// The notes of a project or a step: several lines.
    Notes,
    Task,
    Timer,
    WifiPassword,
    Town,
    Github,
    Calendar,
    /// A file or address with limits.
    Limits,
    Name,
    Font,
    Filter,
    /// The search in what was copied.
    Clips,
    /// A new reminder.
    Reminder,
    /// The key for the assistant.
    ApiKey,
    VaultPass,
    VaultAgain,
    VaultNew,
    VaultName,
    VaultValue,
    ApiUrl,
    StrongModel,
    SimpleModel,
    /// What the assistant is told about the user.
    About,
    /// A folder whose files are to be listed.
    Folder,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slide {
    Volume,
    Brightness(isize),
    App(String),
    Seek,
    Tint,
    EdgeGap,
    SideGap,
    TopGap,
    Shade,
    Blur,
    Shadow,
    ShadowSize,
    ShadowDrop,
    IconSize,
    /// A letter of the drawn equation.
    Param(char),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

/// A change to the settings.
pub type Change = Rc<dyn Fn(&mut Config)>;

/// What the island at the top shows once it has been clicked open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Card {
    Welcome,
    Player,
    Work,
    Timer,
    Event,
    Agents,
    /// The notifications that wait to be read.
    Notes,
}

/// What happens when something is clicked.
#[derive(Clone)]
pub enum Act {
    None,
    /// Open the island at the top.
    Island(Card),
    /// Put the island away although something is under way.
    NextLanguage,
    /// So many seconds more on the timer.
    TimerAdd(i64),
    Open(What),
    Toggle(What),
    Close,
    /// Start arranging the bar, or stop.
    Arrange(bool),
    App(String),
    Windows(String),
    Launch(String),
    Admin(String),
    NewWindow(String),
    Pin(String),
    Unpin(String),
    StartPin(String, bool),
    Uninstall(String),
    HideApp(String),
    ChooseIcon(String),
    ResetIcon(String),
    CloseApp(String),
    EndTask(String),
    EndProcess(u32),
    Window(isize),
    CloseWindow(isize),
    Media(os::media::Cmd),
    Timer(i64),
    Focus,
    TimerPause,
    TimerStop,
    Tab(Tab),
    /// Copy it and put it where the user was writing.
    Paste(u64),
    StashCopy(u64),
    StashPin(u64),
    StashDelete(u64),
    StashClear,
    Sort(Sort),
    /// Draw on a picture.
    Edit(String),
    TodoDone(usize),
    TodoDelete(usize),
    NoteOpen(u32),
    /// Open the program behind a notification on the island's card, or let that one go.
    NoteShow(usize),
    NoteDrop(usize),
    /// Show a thread of T3 Code.
    Agent(String),
    NoteDismiss(u32),
    NotesClear,
    CopyCode,
    Day(Date),
    Month,
    /// Show what is known about an event: its day, start and title.
    Pick(Date, i64, String),
    Unpick,
    PlanOpen(Option<u64>),
    PlanFull,
    PlanFold(u64),
    /// Open the projects at this step of this project.
    PlanShow(u64, u64),
    /// A step ticked off from outside its project.
    StepDone(u64, u64),
    Nothing,
    Tool(Tool),
    WorkPause,
    WorkResume,
    WorkStop,
    /// Pause, and go on by itself after so many minutes.
    WorkBreak(u32),
    WorkStopIn(u32),
    WorkAgain(u64),
    WorkDelete(u64),
    WorkExport,
    /// Start the offered name at this place.
    WorkPick(usize),
    /// Wait for the keys of a new shortcut.
    RecordKey(smooth_core::config::Run),
    /// Take a shortcut away.
    DropKey(smooth_core::config::Run),
    /// Tick the box on a line of the notes on show.
    NoteCheck(usize),
    /// Tick a box written in the notes of a project, or of one of its steps.
    NoteTick(u64, Option<u64>, usize),
    PlanBar(u64, BarPart),
    PlanShift(u64, i32),
    PlanStretch(u64, i32),
    PlanPick(Option<u64>),
    PlanTab(PlanTab),
    ProjectDelete,
    TaskDone(u64),
    TaskDoing(u64),
    TaskDelete(u64),
    /// Let this step come after the picked one, or no longer.
    TaskLink(u64),
    TodoToProject(usize),
    EventDelete(usize),
    Field(Field),
    Submit(Field),
    Slide(Slide),
    Result(usize),
    Session(Session),
    Wifi(bool),
    Bluetooth(bool),
    Connect(String, bool),
    Disconnect,
    Output(String),
    Mixer,
    Mute,
    MuteApp(String, bool),
    Mode(os::power::Mode),
    /// Keep the PC awake: for so many minutes, 0 until switched off; `None` stops.
    Awake(Option<i64>),
    Plan(u128),
    Tray(usize),
    TrayMenu(usize),
    Wallpaper(String),
    ScreenDay(i64),
    Url(String),
    Reveal(String),
    Copy(String),
    Town(Town),
    Set(Change),
    Autostart(bool),
    ClaudeSetup,
    /// Read the Claude account's limits, signing Claude Code in first if need be.
    ClaudeSignIn,
    /// Ask for a new version now.
    LookForUpdate,
    Update,
    ColorPicker,
    /// Spread out or gather the notifications of one program.
    NoteFold(String),
    /// Dismiss all that one program said.
    NoteDropApp(String),
    /// Silence a program, or let it speak again.
    NoteMute(String),
    /// A black screen over everything, while the computer goes on working.
    Blackout,
    Quit,
    RestartExplorer,
}

#[derive(Clone, Debug, PartialEq)]
pub enum IconRef {
    Glyph(char),
    App(String),
    File(String),
}

#[derive(Clone)]
pub struct Hit {
    pub title: String,
    pub sub: String,
    pub icon: IconRef,
    pub act: Act,
    pub kind: &'static str,
    /// Further things to do: glyph, name, action.
    pub more: Vec<(char, &'static str, Act)>,
    pub score: i32,
}

#[derive(Clone, Debug)]
pub struct Timer {
    pub total: i64,
    pub ends: Instant,
    pub paused: Option<Duration>,
    pub focus: bool,
}
impl Timer {
    pub fn left(&self) -> Duration {
        self.paused.unwrap_or_else(|| self.ends.saturating_duration_since(Instant::now()))
    }
}

/// Something the pill says for a few seconds.
#[derive(Clone, Debug)]
pub struct Toast {
    pub note: os::notify::Note,
    pub until: Instant,
    /// Where a click leads.
    pub to: To,
}
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    /// Whoever sent it.
    Sender,
    /// A thread of T3 Code.
    Thread(String),
    Update,
}

/// What is known about new versions.
#[derive(Clone, Debug, Default)]
pub struct Update {
    /// The newest one, which may be the one that is running.
    pub release: Option<Release>,
    pub stage: Stage,
    /// When GitHub answered last, in local time.
    pub looked: Option<i64>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Rest,
    Looking,
    Fetching(f32),
    /// In place; this copy is about to end.
    Ready,
    Failed(String),
}
impl Update {
    /// A version newer than this one.
    pub fn newer(&self) -> Option<&Release> {
        self.release.as_ref().filter(|r| r.version > Version::own())
    }
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Fetching(_) | Stage::Ready)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub digits: String,
    pub from: String,
    pub copied: bool,
    pub until: Instant,
}

/// A screenshot the pill has on offer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub id: u64,
    pub until: Instant,
    /// Its picture is still on the way there.
    pub away: bool,
}

/// What the pill is showing while closed; the first that applies.
#[derive(Clone, Debug, PartialEq)]
pub enum Pill {
    /// Agents that wait or work, when there is nothing else to tell.
    Agents,
    Volume,
    Brightness,
    /// The language or Caps Lock just changed.
    Keys,
    Clip,
    Toast,
    Shot,
    Code,
    Timer,
    Media,
    Next(usize),
    /// Notifications that were not looked at yet: a small round island.
    Notes,
    Idle,
}

/// How long something copied stays in the island, and how long it is spelled out there.
pub const COPY_STAYS: std::time::Duration = std::time::Duration::from_secs(180);
pub const COPY_SHOWS: std::time::Duration = std::time::Duration::from_secs(6);

/// How far a drop is from where it stands.
pub struct Pull {
    pub index: usize,
    pub dx: smooth_motion::Animated,
    pub dy: smooth_motion::Animated,
}

pub struct State {
    pub cfg: Config,
    pub look: os::util::SystemLook,
    pub pal: Palette,
    /// Taken from the wallpaper.
    pub accent: Color,
    /// Local time in seconds.
    pub now: i64,
    /// What is being worked on, and the second it was last counted at.
    pub work: smooth_core::track::Track,
    pub work_now: i64,
    /// The offered name the arrows have gone to.
    pub work_pick: Option<usize>,
    /// The action waiting for its new shortcut.
    pub recording: Option<smooth_core::config::Run>,
    /// The island the pointer has opened.
    pub peek: Option<smooth_core::config::Island>,
    /// How far the drops of the top island are apart, 0 to 1.
    pub split: smooth_motion::Animated,
    /// The drop held with Ctrl, or springing back after it.
    pub pull: Option<Pull>,
    /// Which of the things the resting island says in turn.
    pub turn: u32,
    /// What the window in front says about what is being done.
    pub mood: crate::mood::Mood,
    /// What was copied last, and until when the island shows it.
    pub copied: Option<(u64, Instant)>,
    /// Space an island keeps open for the one held over it: whose it is, after which of its members,
    /// and how wide.
    pub room: Option<(Island, Island, f32)>,
    /// The card the top island was clicked open to.
    pub island: Option<Card>,
    /// The user has put it away for what is under way now.
    pub user: String,

    pub apps: Vec<os::apps::App>,
    pub wins: Vec<os::wins::Win>,
    /// Window → app id.
    pub owner: HashMap<isize, String>,
    pub names: HashMap<String, String>,
    pub active: isize,
    pub attention: HashSet<isize>,
    pub tasks: Vec<Task>,
    pub order: Vec<String>,
    pub taskbar_pins: Vec<String>,
    /// The same pins as Windows keeps them.
    pub shortcuts: Vec<smooth_core::tasks::Shortcut>,
    pub icons: RefCell<HashMap<String, Option<Rc<Bitmap>>>>,
    pub wanted: RefCell<HashSet<String>>,

    pub track: Option<os::media::Track>,
    pub players: Vec<os::media::Player>,
    pub cover: Option<(Arc<Pixels>, Rc<Bitmap>, Option<Color>)>,
    pub levels: [f32; os::audio::BANDS],
    pub sound: os::audio::Sound,
    pub mixer: bool,
    pub net: os::net::Net,
    pub battery: Option<os::power::Battery>,
    pub screens: Vec<os::power::Screen>,
    pub mode: Option<os::power::Mode>,
    pub plans: Vec<os::power::Plan>,
    pub in_use: os::privacy::InUse,

    pub stats: os::stats::Stats,
    pub cpu: VecDeque<f32>,
    pub traffic: VecDeque<(f32, f32)>,
    pub top: Vec<os::stats::Process>,

    pub notes: Vec<os::notify::Note>,
    pub notes_denied: bool,
    pub toast: Option<Toast>,
    /// Notifications that the island holds until they are looked at, the newest first, and the ones
    /// its card shows now.
    pub unseen: Vec<os::notify::Note>,
    pub viewing: Vec<os::notify::Note>,
    /// The threads of T3 Code, once they are known.
    pub agents: Option<Vec<Agent>>,
    pub code: Option<Code>,
    pub shot: Option<Shot>,
    pub volume_until: Option<Instant>,
    /// The brightness Windows last told of, and until when the island shows that it changed.
    pub brightness: Option<f32>,
    pub brightness_until: Option<Instant>,
    /// The programs whose notifications are spread out, and how far down the island's list is turned.
    pub unfolded: Vec<String>,
    pub notes_top: usize,
    /// The language and Caps Lock, and until when the top island says they changed.
    pub lang: String,
    pub caps: bool,
    pub keys_until: Option<Instant>,
    /// What changed last was Caps Lock, not the language.
    pub keys_caps: bool,
    pub tray: Vec<os::tray::Icon>,

    pub weather: Option<Weather>,
    pub towns: Vec<Town>,
    pub events: Vec<Event>,
    /// Addresses of calendars that could never be fetched.
    pub unread_calendars: Vec<String>,
    /// Kept awake for a while: when that ends, in local time.
    pub awake_until: Option<i64>,
    /// The event the clock shows in full.
    pub picked: Option<(Date, i64, String)>,
    pub plan: smooth_core::plan::Plan,
    /// The project on show and the step picked in it.
    pub plan_at: Option<u64>,
    pub reminders: smooth_core::remind::Reminders,
    pub memos: smooth_core::memo::Memos,
    /// The note of one's own that is open.
    pub memo_at: Option<u64>,
    /// Files attached to what is being written.
    pub attached: Vec<String>,
    /// What was typed and attached, put by while files are being chosen.
    pub browsing: Option<(String, Vec<String>)>,
    /// The files of the chosen folders.
    pub index: smooth_platform::folders::Index,
    pub params: std::collections::BTreeMap<char, f64>,
    pub rates: Option<Rates>,
    pub chat: Option<crate::assist::Chat>,
    /// Questions asked so far, to tell their answers apart.
    pub asked: u64,
    /// The project last built by the assistant.
    pub built: Option<u64>,
    pub ai_key: bool,
    /// The last check of the service, asked for in Settings.
    pub probe: Probe,
    /// The locked folder while it is open, and whether there is one at all.
    pub vault: Option<Vault>,
    pub vault_there: bool,
    /// A secret put on the clipboard, to be taken off again.
    pub secret_copied: Option<String>,
    pub ai_used: smooth_core::ai::Used,
    pub plan_pick: Option<u64>,
    pub plan_tab: PlanTab,
    /// The projects fill the screen.
    pub plan_full: bool,
    /// The bar is being arranged: parts move, clicks do nothing.
    pub arrange: bool,
    /// The days of the chart stand still while one of its bars is dragged.
    pub gantt_hold: Option<(smooth_core::date::Date, i64)>,
    /// Steps whose parts are folded away.
    pub plan_closed: std::collections::HashSet<u64>,
    /// Whose notes are in the field, and the first line of them in sight.
    pub note_of: Option<(u64, Option<u64>)>,
    pub note_top: std::cell::Cell<usize>,
    /// Where the caret was when the notes were last drawn, to follow it only when it moves.
    pub note_seen: std::cell::Cell<usize>,
    /// Deleting the project has been asked for once.
    pub plan_sure: bool,
    pub own: Vec<OwnEvent>,
    pub todos: Vec<Todo>,
    pub stash: Stash,
    pub screen: ScreenTime,
    pub accounts: Vec<Plan>,
    pub found: crate::jobs::Found,
    pub github: Vec<(Date, u8, u32)>,
    pub update: Update,
    pub wallpaper: Option<Rc<Bitmap>>,
    pub wallpapers: Vec<String>,
    pub recent: Vec<(String, String)>,
    pub timer: Option<Timer>,

    // The interface itself.
    pub tab: Tab,
    pub day: Date,
    pub month: bool,
    pub drafts: BTreeMap<Field, TextBox>,
    pub field: Option<Field>,
    pub results: Vec<Hit>,
    /// What the list of copied things shows, and which part of them.
    pub clips: Vec<u64>,
    pub sort: Sort,
    /// Which of them, in search, in that list and in the switcher.
    pub selected: usize,
    pub screen_day: i64,
    pub wifi_ask: Option<String>,
    pub switch: Vec<isize>,
    pub monitor: isize,
    /// The main one of the screens with a bar.
    pub main: isize,
    pub claude_ready: bool,
    pub autostart: bool,
}

/// The colours that go with these looks.
pub fn palette(dark: bool, accent: Color, look: &smooth_core::config::Look) -> Palette {
    let mut p = Palette::new(dark, accent, look.tint);
    if look.glass == smooth_core::config::Glass::Frost {
        p = p.frosted(look.tint);
    }
    p.dyed(Color::parse(&look.glass_color), look.shade)
}

impl State {
    /// Is this one of the black islands at the top?
    pub fn black(&self, what: &What) -> bool {
        // While arranging, all are of one water, so that those near one another run together.
        matches!(what, What::Island(i) if self.arrange || self.cfg.bar.black_top && self.cfg.bar.side(*i) == smooth_core::config::Edge::Top)
    }
    /// The colours of one view.
    pub fn pal_of(&self, what: &What) -> Palette {
        if self.black(what) {
            Palette::island(self.pal.accent)
        } else {
            let mut p = self.pal;
            // A page of text over clear glass needs more of the tint than an island does.
            if self.cfg.look.glass == smooth_core::config::Glass::Frost && !matches!(what, What::Island(_)) {
                p.tint = (p.tint.0.alpha(p.tint.0.a.max(0.9)), p.tint.1.alpha(p.tint.1.a.max(0.92)));
            }
            p
        }
    }
    pub fn new(cfg: Config, look: os::util::SystemLook) -> State {
        let accent = smooth_core::color::rgb(0x7aa2f7);
        let now = os::util::local_now();
        State {
            pal: Palette::new(true, accent, cfg.look.tint),
            cfg,
            look,
            accent,
            now,
            user: String::new(),
            apps: vec![],
            wins: vec![],
            owner: Default::default(),
            names: Default::default(),
            active: 0,
            attention: Default::default(),
            agents: None,
            tasks: vec![],
            order: vec![],
            taskbar_pins: vec![],
            shortcuts: vec![],
            icons: Default::default(),
            wanted: Default::default(),
            track: None,
            players: vec![],
            cover: None,
            levels: Default::default(),
            sound: Default::default(),
            mixer: false,
            net: Default::default(),
            battery: None,
            screens: vec![],
            mode: None,
            plans: vec![],
            unread_calendars: vec![],
            awake_until: None,
            picked: None,
            plan: Default::default(),
            plan_at: None,
            reminders: Default::default(),
            memos: Default::default(),
            memo_at: None,
            attached: vec![],
            browsing: None,
            index: Default::default(),
            params: Default::default(),
            rates: None,
            chat: None,
            asked: 0,
            built: None,
            ai_key: false,
            probe: Probe::Never,
            vault: None,
            vault_there: false,
            secret_copied: None,
            ai_used: Default::default(),
            plan_pick: None,
            plan_tab: PlanTab::Tree,
            plan_full: false,
            arrange: false,
            plan_closed: Default::default(),
            gantt_hold: None,
            note_of: None,
            note_top: Default::default(),
            note_seen: Default::default(),
            work: Default::default(),
            work_now: 0,
            work_pick: None,
            recording: None,
            peek: None,
            split: smooth_motion::Animated::new(0.0),
            pull: None,
            turn: 0,
            mood: Default::default(),
            copied: None,
            room: None,
            island: None,
            plan_sure: false,
            in_use: Default::default(),
            stats: Default::default(),
            cpu: Default::default(),
            traffic: Default::default(),
            top: vec![],
            notes: vec![],
            notes_denied: false,
            toast: None,
            unseen: vec![],
            viewing: vec![],
            code: None,
            shot: None,
            volume_until: None,
            brightness: None,
            brightness_until: None,
            unfolded: vec![],
            notes_top: 0,
            lang: String::new(),
            caps: false,
            keys_until: None,
            keys_caps: false,
            tray: vec![],
            weather: None,
            towns: vec![],
            events: vec![],
            own: vec![],
            todos: vec![],
            stash: Default::default(),
            screen: Default::default(),
            accounts: vec![],
            found: Default::default(),
            github: vec![],
            update: Update::default(),
            wallpaper: None,
            wallpapers: vec![],
            recent: vec![],
            timer: None,
            tab: Tab::Stash,
            day: Date::of(now),
            month: false,
            drafts: Default::default(),
            field: None,
            results: vec![],
            clips: vec![],
            sort: Sort::All,
            selected: 0,
            screen_day: 0,
            wifi_ask: None,
            switch: vec![],
            monitor: 0,
            main: 0,
            claude_ready: false,
            autostart: false,
        }
    }
    pub fn today(&self) -> Date {
        Date::of(self.now)
    }
    pub fn h24(&self) -> bool {
        use smooth_core::config::Clock;
        match self.cfg.general.clock {
            Clock::Auto => self.look.h24,
            Clock::H24 => true,
            Clock::H12 => false,
        }
    }
    pub fn clock(&self, minutes: i64) -> String {
        smooth_core::date::clock(minutes, self.h24())
    }
    /// The steps of projects that can be taken now, those under way first, then by their dates:
    /// the project, the step, its name and the project's.
    pub fn ready(&self) -> Vec<(u64, u64, &str, &str)> {
        let mut all: Vec<_> = self.plan.projects.iter().flat_map(|p| p.leaves().filter(|t| t.done_on.is_none() && p.waits(t).is_empty()).map(move |t| (p, t))).collect();
        all.sort_by_key(|(_, t)| (!t.doing, t.due.map_or(i64::MAX, |d| d.days())));
        all.into_iter().map(|(p, t)| (p.id, t.id, t.title.as_str(), p.name.as_str())).collect()
    }
    /// The boxes still to tick in the notes of the projects and their steps: whose notes, the
    /// line, what it says and the project's name.
    pub fn note_checks(&self) -> Vec<(u64, Option<u64>, usize, String, &str)> {
        let mut all = vec![];
        for p in &self.plan.projects {
            let notes = std::iter::once((None, p.notes.as_str())).chain(p.tasks.iter().map(|t| (Some(t.id), t.notes.as_str())));
            for (task, text) in notes.filter(|n| n.1.contains('[')) {
                all.extend(smooth_core::markdown::checks(text).into_iter().filter(|c| !c.1).map(|c| (p.id, task, c.0, c.2, p.name.as_str())));
            }
        }
        all
    }
    pub fn now_secs(&self) -> i64 {
        self.work_now.max(self.now)
    }
    pub fn draft(&self, f: Field) -> &str {
        self.drafts.get(&f).map_or("", |t| t.text.as_str())
    }
    /// Which of the listed clips to begin with: the one copied last. Those kept for good stand above
    /// it. In a search the best is always the first.
    pub fn newest(&self) -> usize {
        let kept = |id: &u64| self.stash.get(*id).is_some_and(|i| i.pinned);
        self.clips.iter().position(|id| !kept(id)).filter(|_| self.draft(Field::Clips).trim().is_empty()).unwrap_or(0)
    }
    /// The picture for an app or file, or nothing yet; a missing one is asked for.
    pub fn icon(&self, key: &str) -> Option<Rc<Bitmap>> {
        let icons = self.icons.borrow();
        match icons.get(key) {
            Some(i) => i.clone(),
            None => {
                self.wanted.borrow_mut().insert(key.to_string());
                None
            }
        }
    }
    /// The app behind a notification. Some programs send theirs under a name of their own.
    pub fn sender(&self, n: &os::notify::Note) -> String {
        let (id, name) = (&n.aumid, &n.app);
        let under = |a: &str| id.strip_prefix(a).is_some_and(|r| r.starts_with('.'));
        let app = self.apps.iter().find(|a| a.id == *id).or_else(|| self.apps.iter().filter(|a| under(&a.id)).max_by_key(|a| a.id.len()));
        app.or_else(|| self.apps.iter().find(|a| !name.is_empty() && a.name == *name)).map_or(id, |a| &a.id).clone()
    }
    pub fn app_name(&self, id: &str) -> String {
        if let Some(a) = self.app(id) {
            return a.name.clone();
        }
        self.names.get(id).cloned().unwrap_or_else(|| os::util::file_stem(id))
    }
    pub fn app(&self, id: &str) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.id == id)
    }
    pub fn pins(&self) -> &[String] {
        self.cfg.bar.pins.as_deref().unwrap_or(&self.taskbar_pins)
    }
    /// Whether the bar of a screen leaves out what is on the others.
    fn own_only(&self, monitor: isize) -> bool {
        let b = &self.cfg.bar;
        b.all_screens && (b.apps_on == AppsOn::Own || b.apps_on == AppsOn::MainAndOwn && monitor != self.main)
    }
    /// The app buttons of one screen.
    pub fn tasks_on(&self, monitor: isize) -> Vec<Task> {
        if !self.own_only(monitor) {
            return self.tasks.clone();
        }
        smooth_core::tasks::only(&self.tasks, monitor == self.main, |h| self.wins.iter().any(|w| w.hwnd == h && w.monitor == monitor))
    }
    /// The windows an app button of that screen stands for, front to back. If they are all elsewhere, those.
    pub fn windows_on(&self, id: &str, monitor: isize) -> Vec<&os::wins::Win> {
        let all: Vec<_> = self.wins.iter().filter(|w| self.owner.get(&w.hwnd).is_some_and(|o| o == id)).collect();
        let own: Vec<_> = all.iter().copied().filter(|w| w.monitor == monitor).collect();
        if own.is_empty() || !self.own_only(monitor) {
            all
        } else {
            own
        }
    }
    /// Work or a timer under way, which keeps the top island in sight.
    pub fn busy(&self) -> bool {
        // A paused work is not over: it goes only when finished.
        self.timer.is_some() || self.work.active().is_some() || self.copied().is_some()
    }
    /// What was copied, while the island still shows it.
    pub fn copied(&self) -> Option<&smooth_core::stash::StashItem> {
        let (id, _) = self.copied.filter(|c| c.1 > Instant::now())?;
        self.stash.items.iter().find(|i| i.id == id)
    }
    /// Copied only now: its words are spelled out, not only marked.
    pub fn just_copied(&self) -> bool {
        self.copied.is_some_and(|c| c.1 > Instant::now() + (COPY_STAYS - COPY_SHOWS))
    }
    pub fn pill(&self) -> Pill {
        let now = Instant::now();
        let toast = self.toast.as_ref().map(|t| t.until).filter(|t| *t > now);
        let shot = self.shot.map(|s| s.until).filter(|t| *t > now);
        if self.volume_until.is_some_and(|t| t > now) {
            Pill::Volume
        } else if self.brightness_until.is_some_and(|t| t > now) {
            Pill::Brightness
        } else if self.keys_until.is_some_and(|t| t > now) {
            Pill::Keys
        } else if shot.is_some() && shot > toast {
            // Of these two whichever came last.
            Pill::Shot
        } else if toast.is_some() {
            Pill::Toast
        } else if self.code.as_ref().is_some_and(|c| c.until > now) {
            Pill::Code
        } else if self.timer.is_some() {
            Pill::Timer
        } else if self.track.as_ref().is_some_and(|t| t.playing) {
            Pill::Media
        } else if let Some(i) = self.next_event() {
            Pill::Next(i)
        } else if !self.busy_agents().is_empty() {
            Pill::Agents
        } else if self.copied().is_some() {
            Pill::Clip
        } else if !self.unseen.is_empty() {
            Pill::Notes
        } else if self.track.is_some() {
            Pill::Media
        } else {
            Pill::Idle
        }
    }
    /// T3 Code, if it is installed.
    pub fn t3(&self) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.name.starts_with("T3 Code"))
    }
    /// The agents that wait for the user, or else those at work, if that is of interest.
    pub fn busy_agents(&self) -> Vec<&Agent> {
        let all = || self.agents.iter().flatten();
        let waiting: Vec<_> = all().filter(|a| a.phase.waits()).collect();
        if waiting.is_empty() && self.cfg.alerts.agents == Agents::All {
            all().filter(|a| a.phase == Phase::Working).collect()
        } else {
            waiting
        }
    }
    /// Does a program want the user?
    pub fn alert(&self, t: &Task) -> bool {
        t.windows.iter().any(|w| self.attention.contains(w)) || !t.windows.is_empty() && self.t3().is_some_and(|a| a.id == t.id) && self.agents.iter().flatten().any(|a| a.phase.waits())
    }
    /// An event starting within the hour.
    pub fn next_event(&self) -> Option<usize> {
        self.events.iter().position(|e| !e.all_day && e.start >= self.now - 300 && e.start <= self.now + 3600)
    }
    /// Events of one day, own ones included, in order: start, end, title, place, index of an own event.
    pub fn agenda(&self, day: Date) -> Vec<(i64, i64, String, String, Option<usize>)> {
        let (a, b) = (day.at(0), day.add(1).at(0));
        let mut v: Vec<_> = self
            .events
            .iter()
            .filter(|e| e.start < b && e.end.max(e.start + 1) > a)
            .map(|e| (if e.all_day { a } else { e.start }, if e.all_day { b } else { e.end }, e.title.clone(), e.place.clone(), None))
            .collect();
        v.extend(self.own.iter().enumerate().filter(|(_, e)| e.start >= a && e.start < b).map(|(i, e)| (e.start, e.start, e.title.clone(), String::new(), Some(i))));
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.cmp(&b.2)));
        v
    }
    /// The calendar's own account of an entry of the agenda.
    pub fn event_of(&self, day: Date, start: i64, title: &str) -> Option<&Event> {
        let (a, b) = (day.at(0), day.add(1).at(0));
        self.events.iter().find(|e| e.title == title && if e.all_day { e.start < b && e.end.max(e.start + 1) > a } else { e.start == start })
    }
    pub fn unread(&self) -> usize {
        self.notes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_second_screen_shows_what_is_on_it() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false, accent: None });
        st.main = 1;
        for (hwnd, id, monitor) in [(10, "a", 1), (11, "a", 2), (12, "b", 1)] {
            st.wins.push(os::wins::Win { hwnd, title: "x".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized: false, monitor });
            st.owner.insert(hwnd, id.into());
        }
        let task = |id: &str, windows: &[isize], pinned| Task { id: id.into(), windows: windows.to_vec(), pinned };
        st.tasks = vec![task("pin", &[], true), task("a", &[10, 11], false), task("b", &[12], false)];
        let shown = |st: &State, m| st.tasks_on(m).iter().map(|t| format!("{}{}", t.id, t.windows.len())).collect::<Vec<_>>().join(" ");
        let windows = |st: &State, id, m| st.windows_on(id, m).iter().map(|w| w.hwnd).collect::<Vec<_>>();
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "pin0 a2 b1".into()));
        st.cfg.bar.apps_on = AppsOn::MainAndOwn;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "a1".into()));
        assert_eq!((windows(&st, "a", 1), windows(&st, "a", 2)), (vec![10, 11], vec![11]));
        assert_eq!(windows(&st, "b", 2), [12], "better the one elsewhere than a second one");
        st.cfg.bar.apps_on = AppsOn::Own;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a1 b1".into(), "a1".into()));
        // With a single bar nothing may go missing.
        st.cfg.bar.all_screens = false;
        assert_eq!(shown(&st, 1), "pin0 a2 b1");
    }
    #[test]
    fn a_holiday_lasts_all_day() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false, accent: None });
        let d = Date::new(2026, 12, 24);
        st.events = vec![Event { title: "Holiday".into(), place: String::new(), start: d.at(0), end: d.add(2).at(0), all_day: true, ..Default::default() }];
        for day in [d, d.add(1)] {
            let v = st.agenda(day);
            assert_eq!((v.len(), v[0].0, v[0].1), (1, day.at(0), day.add(1).at(0)));
        }
        assert!(st.agenda(d.add(2)).is_empty());
    }
}
