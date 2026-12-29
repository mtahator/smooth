//! One bar in the upper part of the screen, for finding, asking and telling.
use super::start;
use crate::assist::Chat;
use crate::state::*;
use crate::ui::*;
use smooth_core::ai::Draft;
use smooth_core::command::{self, Command};
use smooth_core::graph::{self, Graph};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_compose::{Align, TextStyle};

const PAD: f32 = 14.0;
const FIELD: f32 = 52.0;
const CHIPS: f32 = 38.0;
const PLOT: f32 = 340.0;
const PARAM: f32 = 34.0;
const WIDE: f64 = 10.0;
const TALK: f32 = 400.0;
const STEP: f32 = 26.0;
const PHASE: f32 = 34.0;
const CARD: f32 = 58.0;

/// The conversation is shown, unless a file is being named for it.
fn talking(st: &State) -> Option<&Chat> {
    st.chat.as_ref().filter(|_| !crate::answers::offering(st, st.draft(Field::Search)))
}

/// The equation being typed, when there is one.
fn equation(st: &State) -> Option<Graph> {
    graph::parse(st.draft(Field::Search).trim())
}

/// The field, the attached files and what is under them.
fn head(st: &State) -> f32 {
    PAD + FIELD + if st.attached.is_empty() { 0.0 } else { CHIPS } + PAD
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let w = 780.0f32.min(ctx.w - 24.0);
    let q = st.draft(Field::Search).trim();
    if let Some(c) = talking(st) {
        let waiting = c.busy && c.draft.is_none() && c.answer().is_none();
        return (w, head(st) + if waiting { 60.0 } else { TALK.min(ctx.h * 0.6) });
    }
    if let Some(g) = equation(st) {
        return (w, head(st) + 8.0 + PLOT + g.params.len() as f32 * PARAM);
    }
    if q.is_empty() {
        return (w, head(st));
    }
    let list = start::list_height(st);
    (w, head(st) + list + 12.0 + 20.0)
}

pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let mut a = ui.p.area().inset(PAD, PAD);
    let hint = match talking(st) {
        Some(c) if c.draft.is_some() => tr("Answer, or say what to change"),
        Some(_) => tr("Ask something more"),
        None => tr("Search, calculate or type / for commands"),
    };
    bar(ui, &mut a, hint);
    if let Some(c) = talking(st) {
        return chat(ui, a, c);
    }
    if let Some(g) = equation(st) {
        return plot(ui, a, &g);
    }
    if !st.draft(Field::Search).trim().is_empty() {
        a.cut_top(4.0);
        start::results(ui, a);
    }
}

/// The search field, with `+` beside it for what takes files, and the files attached so far.
pub fn bar(ui: &mut Ui, a: &mut Rect, placeholder: &str) {
    let (st, c) = (ui.st, ui.c);
    let mut top = a.cut_top(FIELD - 4.0);
    let takes = matches!(command::parse(st.draft(Field::Search).trim()), Some(Command::Ask(_) | Command::Do(_) | Command::Plan(_) | Command::Note(_) | Command::Task(_) | Command::Project(_)));
    // While a file is being named, the key opens the window of Windows for choosing it.
    let naming = crate::answers::attaching(st.draft(Field::Search)).is_some();
    if takes || naming {
        let b = top.cut_right(top.h).center(36.0, 36.0);
        top.cut_right(6.0);
        ui.p.fill(b, 18.0, c.track);
        if naming {
            ui.icon_button(b, g::FOLDER, tr("Browse…"), Act::Tool(Tool::Browse));
        } else {
            ui.icon_button(b, g::ADD, tr("Attach a file"), Act::Tool(Tool::Fill(format!("{} #", st.draft(Field::Search).trim_end()))));
        }
    }
    ui.field(top, Field::Search, placeholder, Some(g::SEARCH), 16.0);
    a.cut_top(4.0);
    if st.attached.is_empty() {
        return;
    }
    let mut row = a.cut_top(CHIPS).inset(2.0, 5.0);
    for (i, path) in st.attached.iter().enumerate() {
        let name = path.trim_end_matches('\\').rsplit('\\').next().unwrap_or(path);
        let w = (ui.p.measure(name, 12.0, 600) + 54.0).min(220.0);
        if row.w < w {
            ui.text(&format!("+{}", st.attached.len() - i), row, 12.0, 600, c.dim);
            break;
        }
        let mut chip = row.cut_left(w);
        row.cut_left(8.0);
        ui.p.fill(chip, chip.h / 2.0, c.track);
        chip.cut_left(8.0);
        ui.p.icon(g::FILE, chip.cut_left(16.0), 13.0, c.accent);
        chip.cut_left(5.0);
        ui.icon_button(chip.cut_right(28.0), g::CLOSE, &format!("{}: {name}", tr("Remove")), Act::Tool(Tool::Unattach(i)));
        ui.text(name, chip, 12.0, 600, c.text);
    }
}

/// The buttons and what went wrong stay; what was said scrolls above them.
fn chat(ui: &mut Ui, mut a: Rect, chat: &Chat) {
    let c = ui.c;
    a.cut_top(8.0);
    let waiting = chat.busy && chat.draft.is_none() && chat.answer().is_none();
    if waiting {
        ui.center(tr("Thinking…"), a, 13.0, 600, c.dim);
        return;
    }
    let mut foot = a.cut_bottom(34.0);
    let proposed = chat.draft.as_ref().is_some_and(|d| if chat.acting { !crate::assist::commands(d).is_empty() } else { !d.phases.is_empty() });
    if proposed && !chat.busy {
        ui.button(foot.cut_left(120.0), Some(g::CHECK), if chat.acting { tr("Do it") } else { tr("Build") }, Kind::Primary, Act::Tool(Tool::Build));
        foot.cut_left(8.0);
        ui.text("Ctrl + Enter", foot.cut_left(90.0), 11.5, 400, c.faint);
    }
    ui.button(foot.cut_right(96.0), None, tr("Close"), Kind::Normal, Act::Tool(Tool::EndChat));
    if let Some(answer) = chat.answer() {
        foot.cut_right(8.0);
        ui.button(foot.cut_right(96.0), None, tr("Copy"), Kind::Normal, Act::Copy(answer.to_string()));
        foot.cut_right(8.0);
        ui.button(foot.cut_right(140.0), None, tr("Save as note"), Kind::Normal, Act::Tool(Tool::Cmd(Command::Note(answer.to_string()))));
    }
    if chat.busy {
        ui.text(tr("Thinking…"), foot, 12.0, 600, c.dim);
    } else if let Some(e) = &chat.error {
        ui.text(e, foot, 12.0, 600, c.bad);
    }
    a.cut_bottom(8.0);
    ui.out.body = Some((a, height(ui, chat, a.w)));
}

fn said_height(ui: &Ui, text: &str, mine: bool, w: f32) -> f32 {
    ui.p.height(text, if mine { 12.5 } else { 14.0 }, if mine { 600 } else { 400 }, w - 12.0) + 14.0
}

fn height(ui: &Ui, chat: &Chat, w: f32) -> f32 {
    let said: f32 = chat.turns.iter().filter(|t| t.mine || !chat.planning).map(|t| said_height(ui, &t.text, t.mine, w)).sum();
    let draft = chat.draft.as_ref().map_or(0.0, |d| d.questions.iter().map(|q| said_height(ui, q, false, w)).sum::<f32>() + if d.phases.is_empty() { 0.0 } else { (if d.about.is_empty() { 0.0 } else { said_height(ui, &d.about, false, w) }) + 36.0 + d.phases.iter().map(|p| PHASE + p.steps.len() as f32 * STEP + 8.0).sum::<f32>() });
    let cards = chat.draft.as_ref().filter(|_| chat.acting).map_or(0.0, |d| crate::assist::commands(d).len() as f32 * CARD);
    said + draft + cards + 8.0
}

fn said(ui: &mut Ui, a: &mut Rect, text: &str, mine: bool) {
    let h = said_height(ui, text, mine, a.w);
    let r = a.cut_top(h).inset(6.0, 6.0);
    let (size, weight, color) = if mine { (12.5, 600, ui.c.dim) } else { (14.0, 400, ui.c.text) };
    ui.p.text(text, rect(r.x, r.y, r.w, h), TextStyle { size, weight, align: Align::Left, color, wrap: true });
}

pub fn body(ui: &mut Ui) {
    let st = ui.st;
    let Some(chat) = talking(st) else { return };
    let mut a = ui.p.area();
    for t in chat.turns.iter().filter(|t| t.mine || !chat.planning) {
        said(ui, &mut a, &t.text, t.mine);
    }
    let Some(d) = &chat.draft else { return };
    for q in &d.questions {
        said(ui, &mut a, q, false);
    }
    if !d.phases.is_empty() && !d.about.is_empty() {
        said(ui, &mut a, &d.about, false);
    }
    if chat.acting {
        for told in crate::assist::commands(d).iter().filter_map(|c| crate::answers::told(st, c)) {
            card(ui, a.cut_top(CARD).inset(4.0, 3.0), &told);
        }
    } else if !d.phases.is_empty() {
        proposal(ui, a, d);
    }
}

/// One thing that is about to be made.
fn card(ui: &mut Ui, r: Rect, t: &crate::answers::Told) {
    let c = ui.c;
    ui.p.fill(r, 14.0, c.well);
    let mut r = r.inset(10.0, 0.0);
    let tile = r.cut_left(32.0).center(32.0, 32.0);
    ui.p.fill(tile, 9.0, c.accent.alpha(0.18));
    ui.p.icon(t.glyph, tile, 15.0, c.accent);
    r.cut_left(12.0);
    let w = ui.p.measure(t.what, 11.5, 400) + 4.0;
    ui.right(t.what, r.cut_right(w), 11.5, 400, c.faint);
    r.cut_right(8.0);
    let line = t.line();
    if line.is_empty() {
        ui.text(&t.title, r, 13.5, 600, c.text);
    } else {
        ui.text(&t.title, rect(r.x, r.y + 7.0, r.w, 20.0), 13.5, 600, c.text);
        ui.text(&line, rect(r.x, r.y + 27.0, r.w, 17.0), 11.5, 400, c.dim);
    }
}

/// The plan as it would be made: phases, their steps, and when each could run.
fn proposal(ui: &mut Ui, mut a: Rect, d: &Draft) {
    let c = ui.c;
    // A step begins when the last of those it waits for has ended.
    let mut spans: Vec<(&str, u32, u32)> = vec![];
    for s in d.phases.iter().flat_map(|p| &p.steps) {
        let from = s.after.iter().filter_map(|t| spans.iter().find(|x| x.0 == t)).map(|x| x.2).max().unwrap_or(0);
        spans.push((&s.title, from, from + s.days.max(1)));
    }
    let all = spans.iter().map(|x| x.2).max().unwrap_or(1) as f32;
    let head = a.cut_top(36.0).inset(6.0, 4.0);
    let due = if d.due.is_empty() { String::new() } else { format!("  ·  {}", d.due) };
    ui.text(&format!("{}  ·  {all:.0} {}{due}", d.name, tr("days")), head, 16.0, 600, c.text);
    let mut n = 0;
    for p in &d.phases {
        let mut group = a.cut_top(PHASE + p.steps.len() as f32 * STEP + 8.0).inset(2.0, 3.0);
        ui.p.fill(group, 14.0, c.well);
        group = group.inset(8.0, 0.0);
        ui.text(&p.title, group.cut_top(PHASE).inset(6.0, 6.0), 13.0, 600, c.accent);
        for s in &p.steps {
            let mut r = group.cut_top(STEP).inset(6.0, 2.0);
            let track = r.cut_right(r.w * 0.34);
            r.cut_right(10.0);
            let days = s.days.max(1);
            ui.right(&format!("{days} {}", if days == 1 { tr("day") } else { tr("days") }), r.cut_right(64.0), 11.5, 400, c.faint);
            r.cut_left(10.0);
            ui.text(&s.title, r, 12.5, 400, c.text);
            let (from, to) = spans.get(n).map_or((0, 1), |x| (x.1, x.2));
            n += 1;
            let x = track.x + track.w * from as f32 / all;
            ui.p.fill(rect(x, track.cy() - 4.0, (track.w * (to - from) as f32 / all).max(4.0), 8.0), 4.0, c.accent.alpha(0.75));
        }
    }
}

fn plot(ui: &mut Ui, mut a: Rect, graph: &Graph) {
    let (st, c) = (ui.st, ui.c);
    a.cut_top(8.0);
    let mut foot = a.cut_bottom(graph.params.len() as f32 * PARAM);
    let r = a;
    ui.p.fill(r, 14.0, c.well);
    let unit = r.w as f64 / (2.0 * WIDE);
    let high = r.h as f64 / 2.0 / unit;
    let unit = unit as f32;
    let at = |x: f32, y: f32| (r.cx() + x * unit, r.cy() - y * unit);
    ui.p.clip(r);
    for i in -(WIDE as i32)..=WIDE as i32 {
        let (x, _) = at(i as f32, 0.0);
        ui.p.fill(rect(x.round(), r.y, 1.0, r.h), 0.0, if i == 0 { c.faint } else { c.line });
    }
    for i in -(high as i32)..=high as i32 {
        let (_, y) = at(0.0, i as f32);
        ui.p.fill(rect(r.x, y.round(), r.w, 1.0), 0.0, if i == 0 { c.faint } else { c.line });
    }
    let params = graph.params.iter().map(|p| (*p, st.params.get(p).copied().unwrap_or(1.0))).collect();
    let lines: Vec<Vec<(f32, f32)>> = graph.lines(WIDE, high, &params).into_iter().map(|l| l.into_iter().map(|p| at(p.0, p.1)).collect()).collect();
    ui.p.polylines(&lines, c.accent, 2.5);
    ui.text(&format!("±{WIDE:.0}"), rect(r.right() - 44.0, r.y + 6.0, 40.0, 16.0), 11.0, 600, c.faint);
    ui.p.unclip();
    for p in &graph.params {
        let mut row = foot.cut_top(PARAM).inset(2.0, 6.0);
        let v = params[p];
        ui.text(&format!("{p} = {v:.1}"), row.cut_left(76.0), 13.0, 600, c.text);
        ui.slider(row, ((v + 5.0) / 10.0) as f32, None, &p.to_string(), Slide::Param(*p));
    }
}
