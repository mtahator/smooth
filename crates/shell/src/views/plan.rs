//! To-dos and projects: a board of all of them, each one as a tree of steps with its waterfall or
//! as a flowchart, with notes on the project and on every step.
use super::gantt;
use crate::state::*;
use crate::ui::*;
use smooth_compose::Align;
use smooth_core::color::{rgb, Color};
use smooth_core::date::Date;
use smooth_core::i18n::{long_date, month, tr};
use smooth_core::plan::{Project, Status, Task};
use smooth_core::{rect, Rect};

const W: f32 = 920.0;
const H: f32 = 660.0;
// One scale for the whole page: spacing in steps of 8 (4 inside a line of text), two heights of
// controls, two radii, and text of 22, 14, 13 and 12.
/// Around the page, and between its columns.
const PAD: f32 = 24.0;
const SIDE: f32 = 264.0;
/// The notes beside the steps, when there is room for them.
const NOTES: f32 = 360.0;
/// The widest a page gets.
const PAGE: f32 = 1440.0;
/// A field, a line of the list on the left.
const CONTROL: f32 = 40.0;
/// A key or a tab at the top of the page.
const SMALL: f32 = 32.0;
const CARD_ROUND: f32 = 12.0;
const ITEM_ROUND: f32 = 8.0;
const ROW: f32 = 52.0;
/// How far a part stands in from what it belongs to.
const INDENT: f32 = 28.0;
const CARD: f32 = 132.0;
const DETAILS: f32 = 176.0;
/// A box of the flowchart, and the room between rows of them.
const NODE: f32 = 50.0;
const GAP: f32 = 30.0;

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let (w, h) = if st.plan_full { (ctx.w - 32.0, ctx.h - 90.0) } else { (W, H) };
    (w.min(ctx.w - 24.0), h.min(ctx.h - 90.0))
}

/// The project on show.
fn chosen(st: &State) -> Option<&Project> {
    st.plan_at.and_then(|id| st.plan.project(id))
}
fn picked<'a>(st: &State, p: &'a Project) -> Option<&'a Task> {
    st.plan_pick.and_then(|id| p.task(id))
}
fn percent(v: f32) -> String {
    format!("{}%", (v * 100.0).floor() as u32)
}
fn date(d: Date) -> String {
    format!("{} {}", d.d, month(d.m))
}

/// Where a project stands, in words and in a colour.
fn standing(st: &State, p: &Project) -> (String, Color) {
    let c = st.pal;
    match p.status(st.today()) {
        Status::Empty => (tr("Break it into steps").into(), c.dim),
        Status::Done => (tr("Done").into(), c.good),
        Status::Late(n) => (format!("{} {n} {}", tr("Late by"), tr("days")), c.bad),
        Status::Behind(Some(d)) => (format!("{} {}", tr("At this pace it ends only on"), date(d)), c.warn),
        Status::Behind(None) => (tr("At risk: more steps than days").into(), c.warn),
        Status::OnTrack(d) => (format!("{} {}", tr("On track to end on"), date(d)), c.good),
        Status::Open => (tr("Under way").into(), c.dim),
    }
}

fn bar(ui: &mut Ui, r: Rect, v: f32) {
    let c = ui.c;
    ui.p.fill(r, r.h / 2.0, c.track);
    if v > 0.0 {
        ui.p.fill(rect(r.x, r.y, (r.w * v).max(r.h), r.h), r.h / 2.0, if v >= 1.0 { c.good } else { c.accent });
    }
}

/// Those still open first, the nearest date before the others.
fn projects(st: &State) -> Vec<&Project> {
    let mut list: Vec<&Project> = st.plan.projects.iter().collect();
    list.sort_by_key(|p| (p.status(st.today()) == Status::Done, p.due.map_or(i64::MAX, |d| d.days()), p.id));
    list
}

/// A line of the list on the left: a sign, a name and a number, each in its column.
fn entry(ui: &mut Ui, r: Rect, sign: impl FnOnce(&mut Ui, Rect), name: &str, count: (&str, Color), on: bool, act: Act) {
    let c = ui.c;
    if on {
        ui.p.fill(r, ITEM_ROUND, c.raised);
    }
    let mut t = r.inset(12.0, 0.0);
    sign(ui, t.cut_left(16.0));
    t.cut_left(12.0);
    ui.right(count.0, t.cut_right(40.0), 12.0, 600, count.1);
    t.cut_right(8.0);
    ui.text(name, t, 13.0, if on { 600 } else { 400 }, c.text);
    ui.spot(r, &if count.0.is_empty() { name.to_string() } else { format!("{name}, {}", count.0) }, ITEM_ROUND, act).role = Role::Radio(on);
}

/// The left side: the board, loose to-dos, the projects, then a place to start another.
fn side(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.text(tr("Projects"), a.cut_top(SMALL).inset(12.0, 0.0), 22.0, 600, c.text);
    a.cut_top(16.0);
    ui.field(a.cut_bottom(CONTROL), Field::Project, tr("New project: name friday"), Some(g::ADD), 13.0);
    a.cut_bottom(16.0);

    let line = |a: &mut Rect| {
        let r = a.cut_top(CONTROL);
        a.cut_top(4.0);
        r
    };
    let glyph = |g: char| move |ui: &mut Ui, r: Rect| ui.p.icon(g, r, 15.0, ui.c.accent);
    let open = st.todos.iter().filter(|t| !t.done).count() + st.note_checks().len();
    let running = st.work.active().map(|w| super::work::length(w.seconds(st.now_secs()))).unwrap_or_default();
    entry(ui, line(&mut a), glyph(g::HOME), tr("Dashboard"), ("", c.dim), st.plan_at == Some(BOARD), Act::PlanOpen(Some(BOARD)));
    entry(ui, line(&mut a), glyph(g::PLAY), tr("Work"), (&running, c.accent), st.plan_at == Some(WORK), Act::PlanOpen(Some(WORK)));
    if st.built.is_some_and(|id| st.plan_at == Some(id)) {
        entry(ui, line(&mut a), glyph(g::CLOSE), tr("Undo building"), ("", c.dim), false, Act::Tool(Tool::Unbuild));
    }
    entry(ui, line(&mut a), glyph(g::TODO), tr("To do"), (&open.to_string(), c.dim), st.plan_at.is_none(), Act::PlanOpen(None));
    let due = st.reminders.items.iter().filter(|r| !r.done).count();
    entry(ui, line(&mut a), glyph(g::BELL), tr("Reminders"), (&due.to_string(), c.dim), st.plan_at == Some(REMINDERS), Act::PlanOpen(Some(REMINDERS)));
    entry(ui, line(&mut a), glyph(g::FILE), tr("Notes"), (&st.memos.items.len().to_string(), c.dim), st.plan_at == Some(MEMOS), Act::PlanOpen(Some(MEMOS)));
    let shut = if st.vault.is_some() { "" } else { tr("Locked") };
    entry(ui, line(&mut a), glyph(g::KEY), tr("Locked folder"), (shut, c.dim), false, Act::Open(What::Vault));

    let list = projects(st);
    if list.is_empty() {
        return;
    }
    a.cut_top(12.0);
    ui.p.fill(a.cut_top(1.0).inset(12.0, 0.0), 0.0, c.line);
    a.cut_top(12.0);
    let fits = ((a.h / (CONTROL + 4.0)) as usize).max(1);
    let fits = if list.len() > fits { fits - 1 } else { fits };
    for p in list.iter().take(fits) {
        let (v, ink) = (p.progress(), standing(st, p).1);
        let ring = move |ui: &mut Ui, r: Rect| {
            let track = ui.c.track;
            ui.p.ring(r.cx(), r.cy(), 7.0, 2.4, v, if v >= 1.0 { ui.c.good } else { ui.c.accent }, track);
        };
        entry(ui, line(&mut a), ring, &p.name, (&percent(v), ink), st.plan_at == Some(p.id), Act::PlanOpen(Some(p.id)));
    }
    if list.len() > fits {
        ui.center(&format!("+{}", list.len() - fits), a.cut_top(20.0), 12.0, 600, c.faint);
    }
}
/// The line at the top of the right side: a title and the key that makes it all bigger or smaller.
fn title(ui: &mut Ui, a: &mut Rect, name: &str) -> Rect {
    let c = ui.c;
    let mut head = a.cut_top(SMALL);
    let full = ui.st.plan_full;
    let (glyph, label) = if full { (g::SMALL, tr("Make smaller")) } else { (g::FULL, tr("Fill the screen")) };
    let mut key = head.cut_right(SMALL);
    if full {
        // In the corner of the window, however narrow the page under it.
        key.x = ui.p.area().right() - PAD - SMALL;
    }
    ui.icon_button(key, glyph, label, Act::PlanFull);
    head.cut_right(4.0);
    // What belongs to the page stands beside that key, also when the key is out in the corner.
    let end = if full { key.x - 4.0 } else { head.right() };
    let tail = rect(end - 180.0, head.y, 180.0, head.h);
    ui.text(name, rect(head.x, head.y, head.w - 184.0, head.h), 22.0, 600, c.text);
    tail
}

/// The tabs of a project and whether its notes stand beside them.
fn view(st: &State, width: f32) -> (PlanTab, bool) {
    let beside = st.plan_full && width >= NOTES + 460.0;
    (if beside && st.plan_tab == PlanTab::Notes { PlanTab::Tree } else { st.plan_tab }, beside)
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let left = a.cut_left(if st.plan_full { SIDE } else { SIDE - 40.0 });
    side(ui, left);
    a.cut_left(PAD * 2.0);
    ui.p.fill(rect(a.x - PAD, a.y, 1.0, a.h), 0.0, c.line);

    // On a whole screen the page keeps to a width the eye can take in.
    let spare = (a.w - PAGE).max(0.0);
    let mut a = rect(a.x + (spare / 2.0).round(), a.y, a.w - spare, a.h);
    if st.plan_at == Some(BOARD) {
        return board(ui, a);
    }
    if st.plan_at == Some(REMINDERS) {
        title(ui, &mut a, tr("Reminders"));
        return super::keep::reminders(ui, a);
    }
    if st.plan_at == Some(MEMOS) {
        title(ui, &mut a, tr("Notes"));
        return super::keep::notes(ui, a);
    }
    if st.plan_at == Some(WORK) {
        title(ui, &mut a, tr("Work"));
        a.cut_top(16.0);
        return super::work::draw(ui, a);
    }
    let Some(p) = chosen(st) else {
        title(ui, &mut a, tr("To do"));
        ui.text(tr("Quick things that belong to no project"), a.cut_top(20.0), 12.5, 400, c.dim);
        a.cut_top(10.0);
        ui.field(a.cut_bottom(38.0), Field::Todo, tr("Add a to-do"), Some(g::ADD), 13.0);
        a.cut_bottom(8.0);
        if st.todos.is_empty() && st.note_checks().is_empty() {
            ui.empty(a, g::TODO, tr("All done"), tr("Write down what you must not forget"));
        } else {
            ui.out.body = Some((a, (st.todos.len() + st.note_checks().len()) as f32 * 42.0));
        }
        return;
    };

    let mut tail = title(ui, &mut a, &p.name);
    if st.plan_sure {
        ui.button(tail.cut_right(136.0), None, tr("Delete for good"), Kind::Normal, Act::ProjectDelete);
    } else {
        ui.icon_button(tail.cut_right(SMALL), g::DELETE, tr("Delete project"), Act::ProjectDelete);
    }

    a.cut_top(4.0);
    let (says, ink) = standing(st, p);
    let mut line = a.cut_top(20.0);
    let mut word = |ui: &mut Ui, s: &str, weight: u16, col: Color| {
        let w = ui.p.measure(s, 13.0, weight);
        ui.text(s, line.cut_left(w.min(line.w)), 13.0, weight, col);
    };
    if let Some(d) = p.due {
        word(ui, &format!("{} {}   ·   ", tr("Due"), date(d)), 400, c.dim);
    }
    word(ui, &says, 600, ink);
    if let Some(t) = p.next() {
        word(ui, &format!("   ·   {}: {}", tr("Next step"), t.title), 400, c.dim);
    }
    a.cut_top(16.0);

    let (tab, beside) = view(st, a.w);
    let mut tabs = vec![(tr("Tree"), PlanTab::Tree), (tr("Gantt chart"), PlanTab::Gantt), (tr("Flowchart"), PlanTab::Flow)];
    if !beside {
        tabs.push((tr("Notes"), PlanTab::Notes));
    }
    let tabs: Vec<_> = tabs.into_iter().map(|(name, t)| (name.to_string(), tab == t, Act::PlanTab(t))).collect();
    let mut tools = a.cut_top(SMALL);
    let cells = tools.cut_left((tabs.len() as f32 * 112.0).min(tools.w - 176.0));
    ui.segments(cells, &tabs);
    // The progress ends where the page ends.
    ui.right(&percent(p.progress()), tools.cut_right(48.0), 14.0, 600, c.text);
    tools.cut_right(12.0);
    let track = tools.cut_right((tools.w - 72.0).clamp(0.0, 200.0));
    bar(ui, rect(track.x, track.cy() - 3.0, track.w, 6.0), p.progress());
    tools.cut_right(12.0);
    ui.right(&format!("{}/{}", p.done(), p.count()), tools.cut_right(40.0), 12.0, 400, c.dim);
    a.cut_top(16.0);

    let whose = picked(st, p).map_or(&p.name, |t| &t.title);
    if beside {
        let side = a.cut_right(NOTES);
        a.cut_right(PAD);
        ui.p.fill(side, CARD_ROUND, c.card);
        let mut side = side.inset(8.0, 8.0);
        let mut head = side.cut_top(SMALL);
        head.cut_left(12.0);
        ui.text(&format!("{}: {whose}", tr("Notes")), head, 14.0, 600, c.text);
        side.cut_top(4.0);
        if let Some(t) = picked(st, p) {
            details(ui, p, t, side.cut_top(DETAILS));
            side.cut_top(8.0);
        }
        ui.notes_bare(side, tr("Write anything here"));
    }
    if tab == PlanTab::Notes {
        ui.text(whose, a.cut_top(20.0), 14.0, 600, c.text);
        a.cut_top(8.0);
        return ui.notes(a, tr("Write anything here"));
    }

    let hint = match picked(st, p) {
        Some(t) if tab == PlanTab::Flow => format!("{} {}", tr("New step after"), t.title),
        Some(t) => format!("{} {}", tr("New step under"), t.title),
        None => tr("Add a step: name friday").to_string(),
    };
    // The steps and the field for one more share a card, as high as the card of the notes.
    ui.p.fill(a, CARD_ROUND, c.card);
    let mut a = a.inset(8.0, 8.0);
    ui.field(a.cut_bottom(CONTROL), Field::Task, &hint, Some(g::ADD), 13.0);
    a.cut_bottom(8.0);

    // The details of the picked step, under what it was picked in.
    if let Some(t) = picked(st, p).filter(|_| !beside && !p.tasks.is_empty()) {
        details(ui, p, t, a.cut_bottom(DETAILS));
        a.cut_bottom(8.0);
    }
    if tab == PlanTab::Gantt && !p.tasks.is_empty() {
        gantt::header(ui, p, a.cut_top(gantt::HEAD));
        ui.out.body = Some((a, gantt::height(st, p)));
    } else if p.tasks.is_empty() {
        ui.empty(a, g::TODO, tr("No steps yet"), tr("Write down what has to be done"));
    } else if tab == PlanTab::Flow {
        ui.out.body = Some((a, layout(p, a.w).1));
    } else {
        ui.out.body = Some((a, p.tree(&|i| st.plan_closed.contains(&i)).len() as f32 * ROW));
    }
}
pub fn body(ui: &mut Ui) {
    let st = ui.st;
    if st.plan_at == Some(BOARD) {
        return cards(ui);
    }
    if st.plan_at == Some(REMINDERS) {
        return super::keep::reminder_rows(ui);
    }
    if st.plan_at == Some(MEMOS) {
        return super::keep::note_rows(ui);
    }
    if st.plan_at == Some(WORK) {
        return super::work::rows(ui);
    }
    match chosen(st) {
        None => todos(ui),
        Some(p) if st.plan_tab == PlanTab::Flow => flow(ui, p),
        Some(p) if st.plan_tab == PlanTab::Gantt => gantt::rows(ui, p),
        Some(p) => tree(ui, p),
    }
}

// The board.

fn columns(width: f32) -> usize {
    ((width / 260.0) as usize).max(1)
}
/// Steps with a date, the nearest first: whose they are and what they are called.
fn coming(st: &State) -> Vec<(u64, Date, String, String)> {
    let mut all: Vec<_> = st.plan.projects.iter().flat_map(|p| p.leaves().filter(|t| t.done_on.is_none()).filter_map(move |t| Some((p.id, t.due?, t.title.clone(), p.name.clone())))).collect();
    all.sort_by_key(|x| x.1);
    all.truncate(8);
    all
}

fn board(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let today = st.today();
    title(ui, &mut a, tr("Dashboard"));
    a.cut_top(16.0);
    let status = |p: &Project| p.status(today);
    let under = st.plan.projects.iter().filter(|p| status(p) != Status::Done).count();
    let risk = st.plan.projects.iter().filter(|p| matches!(status(p), Status::Late(_) | Status::Behind(_))).count();
    let week = st.plan.projects.iter().flat_map(|p| p.leaves()).filter(|t| t.done_on.is_some_and(|d| today.days() - d.days() < 7)).count();
    let open = st.todos.iter().filter(|t| !t.done).count();
    let figures = [(under, tr("Active projects"), c.text), (risk, tr("Late or at risk"), if risk > 0 { c.warn } else { c.text }), (week, tr("Steps done this week"), c.good), (open, tr("Open to-dos"), c.text)];
    let row = a.cut_top(72.0);
    let w = (row.w - 3.0 * 8.0) / 4.0;
    for (i, (n, name, ink)) in figures.into_iter().enumerate() {
        let r = rect(row.x + i as f32 * (w + 8.0), row.y, w, row.h);
        ui.p.fill(r, 12.0, c.card);
        ui.text(&n.to_string(), rect(r.x + 12.0, r.y + 10.0, r.w - 20.0, 30.0), 24.0, 600, ink);
        ui.text(name, rect(r.x + 12.0, r.y + 44.0, r.w - 16.0, 18.0), 11.5, 400, c.dim);
    }
    a.cut_top(12.0);
    if st.plan.projects.is_empty() {
        return ui.empty(a, g::TODO, tr("No projects yet"), tr("Name one at the bottom left"));
    }
    let rows = st.plan.projects.len().div_ceil(columns(a.w));
    let next = coming(st).len();
    let below = if next > 0 { 34.0 + next as f32 * 34.0 } else { 0.0 };
    ui.out.body = Some((a, rows as f32 * CARD + below));
}

fn cards(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    let cols = columns(a.w);
    let w = (a.w - (cols - 1) as f32 * 8.0) / cols as f32;
    let list = projects(st);
    let grid = a.cut_top(list.len().div_ceil(cols) as f32 * CARD);
    for (i, p) in list.into_iter().enumerate() {
        let r = rect(grid.x + (i % cols) as f32 * (w + 8.0), grid.y + (i / cols) as f32 * CARD, w, CARD - 8.0);
        ui.p.fill(r, 14.0, c.card);
        let (says, ink) = standing(st, p);
        let mut t = r.inset(14.0, 12.0);
        let mut head = t.cut_top(40.0);
        let ring = head.cut_right(40.0);
        ui.p.ring(ring.cx(), ring.cy(), 17.0, 4.0, p.progress(), if p.progress() >= 1.0 { c.good } else { c.accent }, c.track);
        ui.center(&percent(p.progress()), ring, 10.0, 600, c.text);
        ui.text(&p.name, rect(head.x, head.y, head.w - 8.0, 20.0), 14.0, 600, c.text);
        let due = p.due.map_or(String::new(), |d| format!("{} {}", tr("Due"), date(d)));
        ui.text(&due, rect(head.x, head.y + 21.0, head.w - 8.0, 16.0), 11.5, 400, c.dim);
        t.cut_top(8.0);
        ui.text(&says, t.cut_top(18.0), 12.0, 600, ink);
        if let Some(n) = p.next() {
            ui.text(&format!("{}: {}", tr("Next step"), n.title), t.cut_top(18.0), 12.0, 400, c.dim);
        }
        if p.count() > 0 {
            ui.text(&format!("{}/{}", p.done(), p.count()), t.cut_top(18.0), 11.5, 400, c.faint);
        }
        ui.spot(r, &format!("{}, {}, {says}", p.name, percent(p.progress())), 14.0, Act::PlanOpen(Some(p.id)));
    }
    let next = coming(st);
    if next.is_empty() {
        return;
    }
    a.cut_top(8.0);
    ui.text(tr("Coming up"), a.cut_top(26.0), 13.0, 600, c.text);
    for (project, due, name, of) in next {
        let r = a.cut_top(34.0).inset(0.0, 2.0);
        ui.p.fill(r, 10.0, c.card);
        ui.spot(r, &format!("{name}, {of}, {}", date(due)), 10.0, Act::PlanOpen(Some(project)));
        let mut x = r.inset(10.0, 0.0);
        check(ui, x.cut_left(22.0), false);
        x.cut_left(8.0);
        ui.right(&date(due), x.cut_right(100.0), 12.0, 600, if due < st.today() { c.bad } else { c.dim });
        ui.right(&of, x.cut_right(x.w * 0.35), 12.0, 400, c.faint);
        ui.text(&name, x, 12.5, 400, c.text);
    }
}

// One project.

pub(super) fn check(ui: &mut Ui, r: Rect, done: bool) {
    let c = ui.c;
    let b = r.center(18.0, 18.0);
    if done {
        ui.p.fill(b, 9.0, c.accent);
        ui.p.icon(g::CHECK, b, 11.0, c.on_accent);
    } else {
        ui.p.stroke(b, 9.0, 1.6, c.faint);
    }
}

fn todos(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    // Boxes written in notes are to-dos like any other.
    for (project, task, line, name, of) in st.note_checks() {
        let mut r = a.cut_top(42.0);
        let row = rect(r.x, r.y + 2.0, r.w, 38.0);
        ui.p.fill(row, 10.0, ui.c.well);
        ui.spot(row, &format!("{name}, {of}"), 10.0, Act::NoteTick(project, task, line));
        r.cut_left(10.0);
        ui.p.stroke(r.cut_left(20.0).center(18.0, 18.0), 6.0, 1.6, ui.c.faint);
        r.cut_left(10.0);
        ui.right(of, r.cut_right((r.w * 0.3).round()).center((r.w * 0.3).round() - 20.0, 20.0), 11.5, 400, ui.c.faint);
        ui.text(&name, r, 13.0, 400, ui.c.text);
    }
    for (i, t) in st.todos.iter().enumerate() {
        let r = a.cut_top(42.0).inset(0.0, 2.0);
        ui.p.fill(r, 11.0, c.card);
        ui.spot(r, &t.text, 11.0, Act::TodoDone(i)).role = Role::Toggle(t.done);
        let mut x = r.inset(8.0, 0.0);
        check(ui, x.cut_left(24.0), t.done);
        x.cut_left(8.0);
        ui.icon_button(x.cut_right(28.0).center(26.0, 26.0), g::CLOSE, tr("Delete"), Act::TodoDelete(i));
        ui.icon_button(x.cut_right(28.0).center(26.0, 26.0), g::APPS, tr("Make it a project"), Act::TodoToProject(i)).tip = Some(tr("Make it a project").into());
        ui.text(&t.text, x, 13.0, 400, if t.done { c.faint } else { c.text });
    }
}

/// What is under a step's name.
fn about(st: &State, p: &Project, t: &Task) -> (String, Color) {
    let c = st.pal;
    let today = st.today();
    if let Some(d) = t.done_on {
        return (format!("{} {}", tr("Done"), date(d)), c.faint);
    }
    let mut says = vec![];
    let mut ink = c.dim;
    if p.has_parts(t.id) {
        let (done, all) = p.part(t.id);
        says.push(format!("{done}/{all}  ·  {}", percent(done as f32 / all.max(1) as f32)));
    }
    if let Some(w) = p.waits(t).first() {
        says.push(format!("{} {}", tr("Waits for"), w.title));
        ink = c.faint;
    } else if t.doing {
        says.push(tr("In progress").to_string());
        ink = c.accent;
    } else if !p.has_parts(t.id) {
        says.push(tr("Ready").to_string());
    }
    if let Some(d) = t.due {
        says.push(format!("{} {}", tr("Due"), date(d)));
        if d < today {
            ink = c.bad;
        }
    }
    (says.join("  ·  "), ink)
}

/// Everything about one step, and the keys that change it.
fn details(ui: &mut Ui, p: &Project, t: &Task, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(i) = p.tasks.iter().position(|x| x.id == t.id) else { return };
    let (from, to) = p.timeline(st.today())[i];
    ui.p.fill(r, 14.0, c.card);
    let mut a = r.inset(10.0, 10.0);

    let mut head = a.cut_top(32.0);
    ui.icon_button(head.cut_right(28.0).center(26.0, 26.0), g::CLOSE, tr("Close"), Act::PlanPick(None));
    head.cut_right(4.0);
    ui.field(head, Field::Rename, tr("Name of the step"), None, 13.0);
    a.cut_top(8.0);

    let (says, ink) = about(st, p, t);
    ui.text(&says, a.cut_top(18.0), 12.0, 400, ink);
    let names = |list: Vec<&Task>| list.iter().map(|x| x.title.as_str()).collect::<Vec<_>>().join(", ");
    let after = names(t.after.iter().filter_map(|x| p.task(*x)).collect());
    let then = names(p.tasks.iter().filter(|x| x.after.contains(&t.id)).collect());
    let links = [(tr("After"), after), (tr("Before"), then)].into_iter().filter(|x| !x.1.is_empty()).map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("   ·   ");
    ui.text(&links, a.cut_top(18.0), 12.0, 400, c.dim);
    a.cut_top(6.0);

    let mut row = a.cut_top(28.0);
    let open = t.done_on.is_none() && !p.has_parts(t.id);
    let days = to.days() - from.days() + 1;
    ui.text(&format!("{} – {}", date(from), date(to)), row.cut_left(128.0), 12.0, 600, c.text);
    if open {
        let key = |ui: &mut Ui, r: Rect, glyph: char, label: &str, act: Act| {
            ui.icon_button(r.center(26.0, 26.0), glyph, label, act).tip = Some(label.into());
        };
        key(ui, row.cut_left(26.0), g::LEFT, tr("Earlier"), Act::PlanShift(t.id, -1));
        key(ui, row.cut_left(26.0), g::RIGHT, tr("Later"), Act::PlanShift(t.id, 1));
        row.cut_left(10.0);
        key(ui, row.cut_left(26.0), g::MINUS, tr("Shorter"), Act::PlanStretch(t.id, -1));
        ui.center(&format!("{days} {}", tr("days")), row.cut_left(56.0), 12.0, 600, c.text);
        key(ui, row.cut_left(26.0), g::ADD, tr("Longer"), Act::PlanStretch(t.id, 1));
    } else {
        ui.text(&format!("{days} {}", tr("days")), row.cut_left(80.0), 12.0, 400, c.dim);
    }
    a.cut_top(8.0);

    let row = a.cut_top(30.0);
    let w = (row.w - 2.0 * 6.0) / 3.0;
    let at = |n: f32| rect(row.x + n * (w + 6.0), row.y, w, row.h);
    let done = t.done_on.is_some();
    ui.button(at(0.0), Some(g::CHECK), if done { tr("Not done") } else { tr("Done") }, if done { Kind::Normal } else { Kind::Primary }, Act::TaskDone(t.id));
    if open {
        let (glyph, label) = if t.doing { (g::PAUSE, tr("Put aside")) } else { (g::PLAY, tr("Start on it")) };
        ui.button(at(1.0), Some(glyph), label, Kind::Normal, Act::TaskDoing(t.id));
    }
    ui.button(at(2.0), Some(g::DELETE), tr("Delete"), Kind::Normal, Act::TaskDelete(t.id));
}

/// The key that makes a step come after the picked one, or no longer.
fn link(ui: &mut Ui, p: &Project, t: &Task, b: Rect) -> bool {
    let c = ui.c;
    let Some(first) = picked(ui.st, p).filter(|x| x.id != t.id && !p.needs(x.id, t.id) && !p.above(t.id).contains(&x.id)) else { return false };
    let on = t.after.contains(&first.id);
    if on {
        ui.p.fill(b, b.h / 2.0, c.accent.alpha(0.3));
    }
    let label = format!("{} {}", if on { tr("No longer after") } else { tr("Do it after") }, first.title);
    ui.icon_button(b, g::LINK, &label, Act::TaskLink(t.id)).tip = Some(label.clone());
    true
}

/// The steps as a tree, each with its place in the waterfall on the right.
fn tree(ui: &mut Ui, p: &Project) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    let when = p.schedule();
    let longest = when.iter().map(|w| w.1).max().unwrap_or(1) as f32;
    let fall = if a.w >= 520.0 { (a.w * 0.26).min(300.0) } else { 0.0 };
    let next = p.next().map(|t| t.id);
    for (n, (i, depth)) in p.tree(&|i| st.plan_closed.contains(&i)).into_iter().enumerate() {
        let t = &p.tasks[i];
        let mut r = a.cut_top(ROW);
        let indent = depth.min(6) as f32 * INDENT;
        // A line down the side ties the parts to what they belong to.
        for level in 0..depth.min(6) {
            ui.p.fill(rect(r.x + level as f32 * INDENT + 16.0, r.y, 1.0, ROW), 0.0, c.line);
        }
        r.cut_left(indent);
        let on = st.plan_pick == Some(t.id);
        let done = t.done_on.is_some();
        if on {
            ui.p.fill(r.inset(0.0, 1.0), ITEM_ROUND, c.raised);
            ui.p.stroke(r.inset(0.0, 1.0), ITEM_ROUND, 1.0, c.accent);
        } else if n > 0 {
            ui.p.fill(rect(r.x + 64.0, r.y, r.w - 72.0, 1.0), 0.0, c.line);
        }
        ui.spot(r.inset(0.0, 1.0), &t.title, ITEM_ROUND, Act::PlanPick((!on).then_some(t.id))).role = Role::Radio(on);
        let mut x = r.inset(4.0, 0.0);
        let fold = x.cut_left(24.0);
        let parts = p.has_parts(t.id);
        if parts {
            let closed = st.plan_closed.contains(&t.id);
            let (glyph, label) = if closed { (g::RIGHT, tr("Unfold")) } else { (g::DOWN, tr("Fold")) };
            ui.icon_button(fold.center(24.0, SMALL), glyph, &format!("{label}: {}", t.title), Act::PlanFold(t.id));
        }
        let b = x.cut_left(SMALL);
        check(ui, b, done);
        ui.spot(b.center(SMALL, SMALL), &format!("{}: {}", tr("Done"), t.title), SMALL / 2.0, Act::TaskDone(t.id)).role = Role::Toggle(done);
        x.cut_left(4.0);
        ui.icon_button(x.cut_right(SMALL).center(SMALL, SMALL), g::CLOSE, tr("Delete"), Act::TaskDelete(t.id));
        let play = x.cut_right(SMALL);
        if !done && !parts {
            let (glyph, label) = if t.doing { (g::PAUSE, tr("Put aside")) } else { (g::PLAY, tr("Start on it")) };
            ui.icon_button(play.center(SMALL, SMALL), glyph, label, Act::TaskDoing(t.id));
        }
        // Kept free even with nothing picked, so that nothing moves when something is.
        let tie = x.cut_right(SMALL);
        if st.plan_pick.is_some() {
            link(ui, p, t, tie.center(SMALL, SMALL));
        }
        if fall > 0.0 {
            x.cut_right(8.0);
            // Lined up over all rows, however far in the row itself starts.
            let lane = x.cut_right(fall);
            let lane = rect(lane.x, r.cy() - 3.0, lane.w, 6.0);
            x.cut_right(16.0);
            ui.p.fill(lane, 3.0, c.well);
            let (from, to) = when[i];
            let span = rect(lane.x + lane.w * from as f32 / longest, lane.y, (lane.w * (to - from) as f32 / longest).max(6.0), lane.h);
            let ink = if done { c.good } else if t.doing || next == Some(t.id) { c.accent } else { c.faint };
            ui.p.fill(span, 3.0, if parts { ink.alpha(0.5) } else { ink });
        }
        let noted = if t.notes.trim().is_empty() { "" } else { "  ✎" };
        let (says, ink) = about(st, p, t);
        ui.text(&format!("{}{noted}", t.title), rect(x.x, r.y + 8.0, x.w, 20.0), 13.0, 600, if done { c.faint } else { c.text });
        ui.text(&says, rect(x.x, r.y + 28.0, x.w, 16.0), 12.0, 400, ink);
    }
}
/// Where each step's box goes, from the top: by how deep it lies, side by side as far as they fit.
fn layout(p: &Project, w: f32) -> (Vec<Rect>, f32) {
    let depth = p.depths();
    let deepest = depth.iter().copied().max().unwrap_or(0);
    let mut places = vec![Rect::default(); p.tasks.len()];
    let across = ((w / 190.0) as usize).clamp(3, 6);
    let each = ((w - 12.0 * (across - 1) as f32) / across as f32).min(190.0);
    let mut y = 6.0;
    for d in 0..=deepest {
        let row: Vec<usize> = (0..p.tasks.len()).filter(|&i| depth[i] == d).collect();
        for line in row.chunks(across) {
            let all = line.len() as f32 * each + (line.len() - 1) as f32 * 12.0;
            for (n, &i) in line.iter().enumerate() {
                places[i] = rect((w - all) / 2.0 + n as f32 * (each + 12.0), y, each, NODE);
            }
            y += NODE + GAP;
        }
    }
    (places, y - GAP + 6.0)
}

/// From the bottom of one box to the top of another, with two bends.
fn connect(ui: &mut Ui, from: Rect, to: Rect, col: Color) {
    let (x1, x2, mid) = (from.cx(), to.cx(), to.y - GAP / 2.0);
    ui.p.fill(rect(x1 - 1.0, from.bottom(), 2.0, mid - from.bottom()), 0.0, col);
    ui.p.fill(rect(x1.min(x2) - 1.0, mid - 1.0, (x1 - x2).abs() + 2.0, 2.0), 0.0, col);
    ui.p.fill(rect(x2 - 1.0, mid, 2.0, to.y - mid), 0.0, col);
    ui.p.circle(x2, to.y - 3.0, 3.5, col);
}

fn flow(ui: &mut Ui, p: &Project) {
    let (st, c) = (ui.st, ui.c);
    let area = ui.p.area();
    let places: Vec<Rect> = layout(p, area.w).0.into_iter().map(|r| r.offset(area.x, area.y)).collect();
    let solid = if c.dark { rgb(0x2a2633) } else { rgb(0xf3f2f7) };
    let at = |id: u64| p.tasks.iter().position(|t| t.id == id);
    // The lines first, so that the boxes lie on them: what belongs together faintly, what follows clearly.
    for (i, t) in p.tasks.iter().enumerate() {
        if let Some(j) = t.parent.and_then(at) {
            connect(ui, places[j], places[i], c.track);
        }
        for a in &t.after {
            let Some(j) = at(*a) else { continue };
            let lit = st.plan_pick == Some(t.id) || st.plan_pick == Some(*a);
            let col = if lit { c.accent } else if p.tasks[j].done_on.is_some() { c.good.alpha(0.6) } else { c.faint };
            connect(ui, places[j], places[i], col);
        }
    }
    let next = p.next().map(|t| t.id);
    for (t, &r) in p.tasks.iter().zip(&places) {
        let on = st.plan_pick == Some(t.id);
        let done = t.done_on.is_some();
        let waiting = !done && !p.waits(t).is_empty();
        ui.p.fill(r, 12.0, solid);
        let tint = if done { c.good.alpha(0.16) } else if t.doing || next == Some(t.id) { c.accent.alpha(0.16) } else { c.card };
        ui.p.fill(r, 12.0, tint);
        let edge = if on || t.doing { c.accent } else if done { c.good } else if next == Some(t.id) { c.accent.alpha(0.7) } else { c.track };
        ui.p.stroke(r, 12.0, if on { 2.0 } else { 1.3 }, edge);
        ui.spot(r, &t.title, 12.0, Act::PlanPick((!on).then_some(t.id))).role = Role::Radio(on);
        let mut x = r.inset(6.0, 0.0);
        let b = x.cut_left(24.0);
        check(ui, b, done);
        ui.spot(b.center(24.0, 24.0), &format!("{}: {}", tr("Done"), t.title), 12.0, Act::TaskDone(t.id)).role = Role::Toggle(done);
        x.cut_left(4.0);
        if st.plan_pick.is_some() {
            let key = rect(x.right() - 23.0, x.cy() - 11.0, 22.0, 22.0);
            if link(ui, p, t, key) {
                x.cut_right(24.0);
            }
        }
        let ink = if done || waiting { c.faint } else { c.text };
        // Two lines, if the name needs them.
        let h = ui.p.shared().measure(&t.title, 12.0, 600, Some(x.w)).1.min(34.0);
        ui.p.clip(rect(x.x, r.cy() - h / 2.0, x.w, h + 1.0));
        ui.p.text(&t.title, rect(x.x, r.cy() - h / 2.0, x.w, h + 2.0), smooth_compose::TextStyle { size: 12.0, weight: 600, align: Align::Left, color: ink, wrap: true });
        ui.p.unclip();
    }
}

/// All of it in words, for those who cannot see it.
pub fn summary(st: &State) -> String {
    let open = st.todos.iter().filter(|t| !t.done).count();
    let mut says = format!("{}: {open}", tr("To do"));
    for p in &st.plan.projects {
        says += &format!(", {} {}", p.name, percent(p.progress()));
        if let Some(d) = p.due {
            says += &format!(" ({} {})", tr("Due"), long_date(d));
        }
    }
    says
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_never_cover_each_other() {
        let mut p = smooth_core::plan::Plan::default();
        let id = p.add_project("x", None);
        let first = p.add_task(id, "first", None, None).unwrap();
        for n in 0..9 {
            p.add_task(id, &n.to_string(), None, Some(first));
        }
        for w in [500.0, 1500.0] {
            let (places, h) = layout(p.project(id).unwrap(), w);
            for (i, a) in places.iter().enumerate() {
                assert!(a.x >= 0.0 && a.right() <= w && a.bottom() <= h);
                assert!(places[i + 1..].iter().all(|b| a.right() <= b.x || b.right() <= a.x || a.bottom() <= b.y || b.bottom() <= a.y));
            }
        }
    }
}
