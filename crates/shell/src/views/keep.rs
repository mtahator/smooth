//! Reminders and notes of one's own: two pages of the window of the projects.
use crate::state::*;
use crate::ui::*;
use smooth_core::date::{minutes, Date};
use smooth_core::i18n::{month, tr};
use smooth_core::remind::{Reminder, Repeat};
use smooth_core::{rect, Rect};

const ROW: f32 = 56.0;
const NOTE: f32 = 48.0;
const LIST: f32 = 236.0;

/// "Today 17:00", "Tomorrow 9:00 · every day".
pub fn when(st: &State, at: i64, repeat: Repeat) -> String {
    let (day, today) = (Date::of(at), st.today());
    let day = match day.days() - today.days() {
        0 => tr("Today").to_string(),
        1 => tr("Tomorrow").to_string(),
        _ => format!("{} {}", day.d, month(day.m)),
    };
    let again = match repeat {
        Repeat::Never => String::new(),
        Repeat::Daily => format!("  ·  {}", tr("Every day")),
        Repeat::Weekly => format!("  ·  {}", tr("Every week")),
        Repeat::Monthly => format!("  ·  {}", tr("Every month")),
    };
    format!("{day} {}{again}", st.clock(minutes(at)))
}

pub fn reminders(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.text(tr("Told at their time, also after a restart"), a.cut_top(20.0), 12.5, 400, c.dim);
    a.cut_top(12.0);
    ui.field(a.cut_bottom(40.0), Field::Reminder, tr("New reminder: call Sam tomorrow 5pm"), Some(g::ADD), 13.0);
    a.cut_bottom(8.0);
    if st.reminders.items.is_empty() {
        ui.empty(a, g::BELL, tr("No reminders"), tr("Also from the search: /r tea in 5 minutes"));
    } else {
        ui.out.body = Some((a, st.reminders.items.len() as f32 * ROW));
    }
}

fn reminder(ui: &mut Ui, mut r: Rect, x: &Reminder) {
    let (st, c) = (ui.st, ui.c);
    ui.p.fill(r, 12.0, c.card);
    let tick = r.cut_left(48.0).center(20.0, 20.0);
    if x.done {
        ui.p.circle(tick.cx(), tick.cy(), 10.0, c.accent);
        ui.p.icon(g::CHECK, tick, 11.0, c.on_accent);
    } else {
        ui.p.stroke(tick, 10.0, 1.5, if x.rang { c.accent } else { c.faint });
    }
    ui.spot(tick.inset(-8.0, -8.0), &format!("{}: {}", tr("Done"), x.title), 12.0, Act::Tool(Tool::RemindDone(x.id)));
    let del = r.cut_right(44.0).center(32.0, 32.0);
    ui.icon_button(del, g::DELETE, tr("Delete"), Act::Tool(Tool::RemindDelete(x.id)));
    if x.rang && !x.done {
        let b = r.cut_right(96.0).center(92.0, 30.0);
        ui.button(b, None, tr("In 10 min"), Kind::Normal, Act::Tool(Tool::RemindSnooze(x.id, 600)));
        r.cut_right(6.0);
    }
    let ink = if x.done { c.faint } else { c.text };
    ui.text(&x.title, rect(r.x, r.y + 8.0, r.w, 22.0), 14.0, 600, ink);
    let late = !x.done && x.at <= st.now_secs();
    let shade = if late { c.accent } else { c.dim };
    ui.text(&when(st, x.at, x.repeat), rect(r.x, r.y + 30.0, r.w, 18.0), 12.0, 400, shade);
}

pub fn reminder_rows(ui: &mut Ui) {
    let st = ui.st;
    let mut a = ui.p.area();
    for x in st.reminders.listed() {
        reminder(ui, a.cut_top(ROW).inset(0.0, 3.0), x);
    }
}

pub fn notes(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    a.cut_top(12.0);
    let mut side = a.cut_left(LIST.min(a.w * 0.4));
    a.cut_left(16.0);
    ui.button(side.cut_top(36.0), Some(g::ADD), tr("New note"), Kind::Normal, Act::Tool(Tool::MemoNew));
    side.cut_top(8.0);
    if !st.memos.items.is_empty() {
        ui.out.body = Some((side, st.memos.items.len() as f32 * NOTE));
    }
    let Some(m) = st.memo_at.and_then(|id| st.memos.get(id)) else {
        ui.empty(a, g::FILE, tr("No note picked"), tr("Also from the search: /n an idea"));
        return;
    };
    let mut head = a.cut_top(32.0);
    ui.icon_button(head.cut_right(32.0), g::DELETE, tr("Delete"), Act::Tool(Tool::MemoDelete(m.id)));
    let title = if m.title().is_empty() { tr("New note") } else { m.title() };
    ui.text(title, head, 15.0, 600, c.text);
    a.cut_top(8.0);
    ui.notes(a, tr("Write anything here"));
}

pub fn note_rows(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    for m in st.memos.listed() {
        let r = a.cut_top(NOTE).inset(0.0, 2.0);
        let on = st.memo_at == Some(m.id);
        if on {
            ui.p.fill(r, 8.0, c.raised);
        }
        let title = if m.title().is_empty() { tr("New note") } else { m.title() };
        let t = r.inset(12.0, 0.0);
        ui.text(title, rect(t.x, t.y + 4.0, t.w, 20.0), 13.0, if on { 600 } else { 400 }, c.text);
        ui.text(&when(st, m.at, Repeat::Never), rect(t.x, t.y + 23.0, t.w, 17.0), 11.5, 400, c.faint);
        ui.spot(r, title, 8.0, Act::Tool(Tool::MemoOpen(m.id))).role = Role::Radio(on);
    }
}
