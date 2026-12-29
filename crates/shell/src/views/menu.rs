//! Right-click menus.
use crate::search;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_core::config::{Island, Stay, View};
use smooth_core::i18n::tr;
use smooth_core::rect;
use smooth_core::removal::{self, Remove};
use smooth_core::stash::StashKind;

struct Item {
    glyph: char,
    label: String,
    act: Act,
    bad: bool,
}
const ROW: f32 = 34.0;
const GAP: f32 = 9.0;
/// Marks a line that only says something.
const QUESTION: char = ' ';

/// Names what the uninstaller belongs to, which may be more than the app that was clicked.
pub fn question(st: &State, id: &str) -> String {
    let name = match st.app(id).map(|a| &a.remove) {
        Some(Remove::Entry(e)) => removal::title(&st.app_name(id), e),
        _ => st.app_name(id),
    };
    tr("Uninstall {}?").replace("{}", &name)
}
fn items(st: &State, monitor: isize, m: &Menu) -> Vec<Option<Item>> {
    let i = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: false });
    let bad = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: true });
    match m {
        Menu::App(id) => {
            let t = st.tasks.iter().find(|t| t.id == *id);
            let windows = st.windows_on(id, monitor).len();
            let open = windows > 0;
            let game = id.starts_with("steam:");
            let mut v = vec![];
            if open && !game {
                v.push(i(g::ADD, tr("New window"), Act::NewWindow(id.clone())));
            } else if !open {
                v.push(i(g::WINDOW, tr("Open"), Act::Launch(id.clone())));
            }
            if !game {
                v.push(i(g::SHIELD, tr("Run as administrator"), Act::Admin(id.clone())));
            }
            v.extend(search::place(st, id).map(|(glyph, label, act)| i(glyph, label, act)));
            if windows > 1 {
                // The way to them without a mouse to hover with.
                v.push(i(g::APPS, tr("All windows"), Act::Windows(id.clone())));
            }
            v.push(None);
            v.push(if t.is_some_and(|t| t.pinned) { i(g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.clone())) } else { i(g::PIN, tr("Pin to the bar"), Act::Pin(id.clone())) });
            v.push(if st.cfg.bar.icons.contains_key(id) { i(g::RESTART, tr("Original icon"), Act::ResetIcon(id.clone())) } else { i(g::PICTURE, tr("Change icon…"), Act::ChooseIcon(id.clone())) });
            v.push(i(g::HIDE, tr("Hide from the bar"), Act::HideApp(id.clone())));
            if open {
                v.push(None);
                v.push(i(g::CLOSE, if windows > 1 { tr("Close all windows") } else { tr("Close") }, Act::CloseApp(id.clone())));
                // Explorer is also the desktop.
                if !id.eq_ignore_ascii_case(smooth_core::tasks::EXPLORER) {
                    v.push(bad(g::STOP, tr("End task"), Act::EndTask(id.clone())));
                }
            }
            v
        }
        Menu::StartApp(id) => {
            let [run, pins, gone] = search::with_app(st, id);
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Launch(id.clone()))];
            v.extend(run.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            v.push(None);
            v.extend(pins.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            if !gone.is_empty() {
                v.push(None);
                v.extend(gone.into_iter().map(|(glyph, label, act)| bad(glyph, label, act)));
            }
            v
        }
        Menu::Uninstall(id) => {
            // The question comes first, right under the pointer, so a second click hits nothing.
            let first = Item { glyph: QUESTION, label: question(st, id), act: Act::None, bad: false };
            vec![Some(first), None, bad(g::DELETE, tr("Uninstall"), Act::Uninstall(id.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::File(path) => {
            vec![i(g::WINDOW, tr("Open"), Act::Url(path.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(path.clone())), i(g::COPY, tr("Copy the path"), Act::Copy(path.clone()))]
        }
        Menu::Bar => {
            let mut v = vec![];
            if st.update.newer().is_some() {
                v = vec![i(g::DOWNLOAD, tr("Update Smooth"), Act::Open(What::Update)), None];
            }
            v.push(i(g::MORE, tr(if st.arrange { "Done arranging" } else { "Arrange the bar" }), Act::Arrange(!st.arrange)));
            v.extend([
                i(g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General))),
                i(g::APPS, tr("What is on the bar"), Act::Open(What::Settings(Page::Bar))),
                None,
                i(g::SPEED, tr("Task Manager"), Act::Url("taskmgr.exe".into())),
                i(g::RESTART, tr("Restart Explorer"), Act::RestartExplorer),
                None,
                i(g::CLOSE, tr("Quit"), Act::Quit),
            ]);
            v
        }
        Menu::Live => {
            let now = st.cfg.bar.top_island;
            let mut v = vec![Some(Item { glyph: QUESTION, label: tr("The island at the top").into(), act: Act::None, bad: false }), None];
            for (stay, glyph, label) in [(Stay::Pinned, g::PIN, "Keep on screen"), (Stay::Busy, g::TIMER, "Show while something runs"), (Stay::Hidden, g::HIDE, "Only when pointed at")] {
                let act = Act::Set(std::rc::Rc::new(move |c| c.bar.top_island = stay));
                v.push(i(if now == stay { g::CHECK } else { glyph }, tr(label), act));
            }
            let one = st.cfg.bar.island_merged;
            let merge = Act::Set(std::rc::Rc::new(move |c| c.bar.island_merged = !one));
            v.extend([None, i(if one { g::CHECK } else { g::MORE }, tr("All in one bar"), merge)]);
            let quiet = st.cfg.alerts.do_not_disturb;
            v.push(i(if quiet { g::CHECK } else { g::MOON }, tr("Do not disturb"), Act::Set(std::rc::Rc::new(move |c| c.alerts.do_not_disturb = !quiet))));
            v.extend([None, i(g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Bar)))]);
            v
        }
        Menu::Module(m) => {
            let m = *m;
            let mut v = vec![Some(Item { glyph: QUESTION, label: super::settings::island_name(m).into(), act: Act::None, bad: false }), None];
            v.extend(views(st, m));
            v.push(None);
            if st.cfg.bar.group_of(m).len() > 1 {
                v.push(i(g::WINDOW, tr("Separate"), Act::Set(std::rc::Rc::new(move |c| {
                    c.bar.tear(m);
                }))));
            }
            v.push(bad(g::CLOSE, tr("Remove from the bar"), Act::Set(std::rc::Rc::new(move |c| c.bar.order.retain(|x| *x != m)))));
            v.push(None);
            v.push(i(g::MORE, tr(if st.arrange { "Done arranging" } else { "Arrange the bar" }), Act::Arrange(!st.arrange)));
            v.push(i(g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Bar))));
            v
        }
        Menu::Add => {
            let off: Vec<_> = Island::ALL.iter().copied().filter(|x| x.removable() && !st.cfg.bar.order.contains(x)).collect();
            if off.is_empty() {
                return vec![Some(Item { glyph: QUESTION, label: tr("Everything is on the bar").into(), act: Act::None, bad: false })];
            }
            off.into_iter().map(|x| i(g::ADD, super::settings::island_name(x), Act::Set(std::rc::Rc::new(move |c| c.bar.order.push(x))))).collect()
        }
        Menu::Awake => {
            let timed = st.awake_until.is_some();
            let off = !timed && !st.cfg.general.awake;
            let mark = |on: bool, other| if on { g::CHECK } else { other };
            let screen = st.cfg.general.awake_screen;
            let mut v = vec![i(mark(off, g::MOON), tr("Let it sleep"), Act::Awake(None)), i(mark(st.cfg.general.awake, g::CAFE), tr("Until I switch it off"), Act::Awake(Some(0)))];
            for (m, label) in [(30, tr("For 30 minutes")), (60, tr("For 1 hour")), (120, tr("For 2 hours")), (240, tr("For 4 hours"))] {
                v.push(i(g::TIMER, label, Act::Awake(Some(m))));
            }
            v.push(None);
            v.push(i(g::SCREEN, tr("Black screen, keep working"), Act::Blackout));
            v.extend([i(mark(screen, g::SCREEN), tr("Keep the screen on"), Act::Set(std::rc::Rc::new(move |c| c.general.awake_screen = !screen)))]);
            v.push(None);
            v.extend(views(st, Island::Awake));
            v
        }
        Menu::Power => vec![
            i(g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
            i(g::MOON, tr("Sleep"), Act::Session(Session::Sleep)),
            i(g::SIGN_OUT, tr("Sign out"), Act::Session(Session::SignOut)),
            None,
            i(g::RESTART, tr("Restart"), Act::Session(Session::Restart)),
            i(g::POWER, tr("Shut down"), Act::Session(Session::ShutDown)),
        ],
        Menu::Tray(hwnd, uid) => {
            let Some((n, t)) = st.tray.iter().enumerate().find(|(_, t)| (t.hwnd, t.uid) == (*hwnd, *uid)) else { return vec![] };
            // The first line of what it says about itself names it well enough.
            let name: String = t.tip.lines().next().unwrap_or("").chars().take(34).collect();
            let mut v = vec![];
            if !name.is_empty() {
                v.extend([Some(Item { glyph: QUESTION, label: name, act: Act::None, bad: false }), None]);
            }
            v.push(i(g::WINDOW, tr("Open"), Act::Tray(n)));
            v.push(i(g::MORE, tr("The program's own menu"), Act::TrayMenu(n)));
            let (glyph, label) = if st.cfg.bar.tray_pins.contains(&t.pin_key) { (g::UNPIN, tr("Unpin from the bar")) } else { (g::PIN, tr("Pin to the bar")) };
            v.push(i(glyph, label, super::quick::toggle_pin(t.pin_key.clone())));
            let pid = smooth_platform::tray::owner_pid(t);
            if !smooth_platform::wins::is_shell(pid) {
                v.extend([None, bad(g::STOP, tr("End task"), Act::EndProcess(pid))]);
            }
            v
        }
        Menu::Stash(id) => {
            let Some(x) = st.stash.items.iter().find(|i| i.id == *id) else { return vec![] };
            let mut v = vec![
                i(g::PASTE, tr("Paste"), Act::Paste(*id)),
                i(g::COPY, tr("Copy"), Act::StashCopy(*id)),
                i(if x.pinned { g::UNPIN } else { g::PIN }, if x.pinned { tr("Unpin") } else { tr("Keep") }, Act::StashPin(*id)),
                None,
            ];
            match &x.kind {
                StashKind::Files(f) => {
                    if let Some(f) = f.first() {
                        v.push(i(g::WINDOW, tr("Open"), Act::Url(f.clone())));
                        v.push(i(g::FOLDER, tr("Show in folder"), Act::Reveal(f.clone())));
                    }
                }
                StashKind::Text(_) if x.link().is_some() => v.extend(x.link().map(|l| i(g::GLOBE, tr("Open link"), Act::Url(l.into())))),
                StashKind::Image(p) => {
                    v.extend(x.written().map(|t| i(g::TEXT, tr("Copy the text in it"), Act::Copy(t.into()))));
                    v.extend([i(g::WINDOW, tr("Open"), Act::Url(p.clone())), i(g::EDIT, tr("Draw on it"), Act::Edit(p.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone()))])
                }
                _ => {}
            }
            if v.last().is_some_and(|l| l.is_some()) {
                v.push(None);
            }
            v.push(bad(g::DELETE, tr("Delete"), Act::StashDelete(*id)));
            v
        }
    }
}

/// How an island can stand, with a mark at how it does.
fn views(st: &State, island: Island) -> [Option<Item>; 3] {
    let now = st.cfg.bar.view(island);
    [(View::Open, g::WINDOW, "Always open"), (View::Small, g::HIDE, "Always small"), (View::Auto, g::MORE, "Open when pointed at")].map(|(view, glyph, label)| {
        let act = Act::Set(std::rc::Rc::new(move |c| c.bar.set_view(island, view)));
        Some(Item { glyph: if now == view { g::CHECK } else { glyph }, label: tr(label).into(), act, bad: false })
    })
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, m: &Menu) -> (f32, f32) {
    let v = items(st, ctx.monitor, m);
    let w = v.iter().flatten().map(|i| sh.measure(&i.label, 13.0, if i.glyph == QUESTION { 600 } else { 400 }, None).0 - if i.glyph == QUESTION { 28.0 } else { 0.0 });
    let w = w.fold(120.0, f32::max).min(320.0);
    (w.ceil() + 68.0, v.iter().map(|i| if i.is_some() { ROW } else { GAP }).sum::<f32>() + 14.0)
}

pub fn draw(ui: &mut Ui, m: &Menu) {
    let c = ui.c;
    let mut a = ui.p.area().inset(7.0, 7.0);
    for i in items(ui.st, ui.ctx.monitor, m) {
        let Some(i) = i else {
            let r = a.cut_top(GAP);
            ui.p.fill(rect(r.x + 8.0, r.cy() - 0.5, r.w - 16.0, 1.0), 0.0, c.line);
            continue;
        };
        let r = a.cut_top(ROW);
        if i.glyph == QUESTION {
            ui.text(&i.label, r.inset(11.0, 0.0), 13.0, 600, c.text);
            continue;
        }
        ui.spot(r, &i.label, 11.0, i.act);
        let mut q = r.inset(11.0, 0.0);
        let col = if i.bad { c.bad } else { c.text };
        ui.p.icon(i.glyph, q.cut_left(16.0), 14.0, if i.bad { c.bad } else { c.dim });
        q.cut_left(12.0);
        ui.text(&i.label, q, 13.0, 400, col);
    }
}
