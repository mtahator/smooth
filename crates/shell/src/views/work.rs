//! What is being done now, and what it adds up to: the timer at the top, then the week, the tags,
//! the day as a strip of time, and what was done before.
use crate::state::*;
use crate::ui::*;
use smooth_compose::Align;
use smooth_core::color::{Color, Palette};
use smooth_core::date::Date;
use smooth_core::i18n::{tr, weekday_short};
use smooth_core::track::{From, Idea, Then, Work};
use smooth_core::{rect, Rect};

const GAP: f32 = 12.0;
const ROW: f32 = 50.0;
const IDEA: f32 = 34.0;
const DAY_HEAD: f32 = 30.0;

/// Hours and minutes; with seconds while something runs.
pub fn length(secs: i64) -> String {
    let m = secs / 60;
    if m >= 60 {
        format!("{}h {:02}m", m / 60, m % 60)
    } else {
        format!("{m}m")
    }
}
pub fn ticking(secs: i64) -> String {
    format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}
/// Every tag has its own shade of the accent, the same everywhere.
pub fn shade(c: &Palette, tag: &str) -> Color {
    let n = tag.chars().fold(0u32, |a, ch| a.wrapping_mul(31).wrapping_add(ch as u32));
    let other = if c.dark { Color::BLACK } else { Color::WHITE };
    match n % 5 {
        0 => c.accent,
        1 => c.accent.mix(c.text, 0.45),
        2 => c.accent.mix(other, 0.32),
        3 => c.accent.mix(c.text, 0.7),
        _ => c.accent.mix(c.text, 0.22),
    }
}

/// A tile: a raised surface with a hairline of light around it.
fn tile(ui: &mut Ui, r: Rect) {
    ui.p.fill(r, 18.0, ui.c.card);
    ui.p.stroke(r, 18.0, 1.0, ui.c.line);
}

/// The names offered for what is typed. While something runs they show only once typing begins.
pub fn ideas(st: &State) -> Vec<Idea> {
    let typed = st.draft(Field::Work);
    if typed.trim().is_empty() && st.work.active().is_some() {
        return vec![];
    }
    st.work.ideas(&st.plan, typed, st.now_secs(), if typed.trim().is_empty() { 4 } else { 5 })
}

pub fn draw(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let offered = ideas(st);
    // What the typed name will be filed under, before Enter says so.
    let typed = st.draft(Field::Work).trim();
    let under = if typed.is_empty() || typed.contains('#') { String::new() } else { st.work.belongs(typed, &st.plan) };
    let under = if st.work_pick.is_some() { String::new() } else { under };
    let top = if st.work.active().is_some() { 228.0 } else { 122.0 };
    let extra = offered.len() as f32 * IDEA + if offered.is_empty() { 0.0 } else { 6.0 };
    let hero = a.cut_top((top + extra).min(a.h * 0.72));
    a.cut_top(GAP);
    tile(ui, hero);
    let mut h = hero.inset(18.0, 14.0);
    let c = ui.c;
    match st.work.active() {
        Some(w) => {
            running(ui, &mut h, w);
            h.cut_top(10.0);
            ui.field(h.cut_top(32.0), Field::Work, tr("Switch to something else…"), Some(g::PLAY), 12.5);
        }
        None => {
            let mut head = h.cut_top(28.0);
            ui.right(tr("Enter starts  ·  Tab takes the offer  ·  ↑↓ choose"), head.cut_right(330.0), 11.0, 400, c.faint);
            ui.text(tr("What are you doing?"), head, 20.0, 600, c.text);
            h.cut_top(10.0);
            ui.field(h.cut_top(40.0), Field::Work, tr("Type a name and press Enter"), Some(g::PLAY), 14.0);
        }
    }
    if !under.is_empty() {
        // Said in the corner of the field.
        let y = if st.work.active().is_some() { h.y - 32.0 } else { h.y - 40.0 };
        let says = format!("→ {under}");
        let wide = (ui.p.measure(&says, 11.5, 600) + 16.0).min(200.0);
        let chip = rect(h.right() - wide - 6.0, y + if st.work.active().is_some() { 6.0 } else { 10.0 }, wide, 20.0);
        ui.p.fill(chip, 10.0, shade(&c, &under).alpha(0.22));
        ui.center(&says, chip, 11.5, 600, c.text);
    }
    if !offered.is_empty() {
        h.cut_top(6.0);
    }
    let pick = st.work_pick.unwrap_or(0);
    for (n, i) in offered.iter().enumerate() {
        if h.h < IDEA {
            break;
        }
        let row = h.cut_top(IDEA).inset(0.0, 1.0);
        let on = n == pick && !typed.is_empty() || st.work_pick == Some(n);
        if on {
            ui.p.fill(row, 10.0, c.accent.alpha(0.16));
        }
        ui.spot(row, &format!("{} {}", tr("Start on it"), i.name), 10.0, Act::WorkPick(n));
        let mut r = row.inset(10.0, 0.0);
        ui.p.circle(r.x + 4.0, r.cy(), 3.5, shade(&c, &i.tag));
        r.cut_left(18.0);
        if on {
            ui.right("Tab", r.cut_right(30.0), 11.0, 600, c.accent);
        }
        if i.seconds >= 60 {
            ui.right(&length(i.seconds), r.cut_right(66.0), 11.5, 400, c.faint);
        }
        let kind = match i.from {
            From::Project => tr("Project").to_string(),
            From::Step => i.tag.clone(),
            From::Before if i.tag.is_empty() => tr("Before").to_string(),
            From::Before => i.tag.clone(),
        };
        ui.right(&kind, r.cut_right((r.w * 0.36).min(180.0)), 11.5, 400, c.dim);
        ui.text(&i.name, r, 13.0, 600, c.text);
    }
    ui.out.body = Some((a, height(st)));
}

/// The work at hand: its name and time, and what can be done to it, each with its key.
fn running(ui: &mut Ui, h: &mut Rect, w: &Work) {
    let (st, c) = (ui.st, ui.c);
    let now = st.now_secs();
    let mut top = h.cut_top(52.0);
    let time = top.cut_right(200.0);
    ui.right(&ticking(w.seconds(now)), time, 38.0, 600, if w.running() { c.text } else { c.faint });
    ui.text(&w.name, top.cut_top(30.0), 20.0, 600, c.text);
    let state = match st.work.until {
        Some((at, Then::Resume)) => tr("On a break until {}").replace("{}", &st.clock(smooth_core::date::minutes(at))),
        Some((at, Then::Stop)) => tr("Stops at {}").replace("{}", &st.clock(smooth_core::date::minutes(at))),
        None if w.running() => tr("In progress").into(),
        None => tr("Paused").into(),
    };
    let mut line = top.cut_top(20.0);
    ui.p.circle(line.x + 4.0, line.cy(), 4.0, if w.running() { c.good } else { c.warn });
    line.cut_left(16.0);
    let mut about = state;
    if !w.tag.is_empty() {
        about = format!("{}  ·  {about}  ·  {} {}", w.tag, tr("all together"), length(st.work.spent(&w.tag, now)));
    }
    ui.text(&about, line, 12.0, 400, c.dim);
    h.cut_top(10.0);
    let mut keys = h.cut_top(34.0);
    let (glyph, label, act) = if w.running() { (g::PAUSE, tr("Pause"), Act::WorkPause) } else { (g::PLAY, tr("Go on"), Act::WorkResume) };
    ui.button(keys.cut_left(118.0), Some(glyph), label, Kind::Primary, act);
    keys.cut_left(8.0);
    ui.button(keys.cut_left(104.0), Some(g::CHECK), tr("Finish"), Kind::Normal, Act::WorkStop);
    keys.cut_left(8.0);
    ui.button(keys.cut_left(130.0), None, tr("10 min break"), Kind::Quiet, Act::WorkBreak(10));
    ui.button(keys.cut_left(130.0), None, tr("Stop in 25 min"), Kind::Quiet, Act::WorkStopIn(25));
    let mut hints = h.cut_top(20.0);
    for (at, key) in [(122.0, "Ctrl+Space"), (108.0, "Ctrl+Enter"), (134.0, "Ctrl+B"), (130.0, "Ctrl+T")] {
        ui.center(key, hints.cut_left(at), 10.5, 400, c.faint);
        hints.cut_left(4.0);
    }
    h.cut_top(6.0);
    ui.field(h.cut_top(32.0), Field::WorkNote, tr("Add a note to it"), Some(g::ADD), 12.5);
}

/// What is finished, the latest first.
fn history(st: &State) -> impl Iterator<Item = &Work> {
    let now = st.now_secs();
    let mut done: Vec<&Work> = st.work.works.iter().filter(|w| w.done).collect();
    done.sort_by_key(|w| std::cmp::Reverse(w.last(now)));
    done.into_iter().take(100)
}
/// The history falls into the days it was done on.
fn days_in_history(st: &State) -> usize {
    let mut days: Vec<i64> = history(st).map(|w| Date::of(w.last(st.now_secs())).days()).collect();
    days.dedup();
    days.len()
}
pub fn height(st: &State) -> f32 {
    86.0 + GAP + 176.0 + GAP + 86.0 + GAP + 34.0 + days_in_history(st) as f32 * DAY_HEAD + history(st).count().max(1) as f32 * ROW
}

pub fn rows(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let now = st.now_secs();
    let today = st.today();
    let mut a = ui.p.area();
    let week = today.week_start(true);
    let month = Date::new(today.y, today.m, 1);
    let days: Vec<i64> = (0..7).map(|i| st.work.total(week.add(i), 1, now)).collect();

    // Today, this week, a working day of it on average, this month.
    let tiles = a.cut_top(86.0);
    let worked = days.iter().filter(|d| **d >= 60).count() as i64;
    let week_sum = st.work.total(week, 7, now);
    let sums = [(tr("Today"), st.work.total(today, 1, now)), (tr("This week"), week_sum), (tr("Daily average"), week_sum / worked.max(1)), (tr("This month"), st.work.total(month, today.d as i64, now))];
    for (n, (r, (name, secs))) in tiles.columns(4, GAP).into_iter().zip(sums).enumerate() {
        tile(ui, r);
        let mut t = r.inset(16.0, 12.0);
        ui.text(name, t.cut_top(18.0), 12.0, 600, c.dim);
        ui.text(&length(secs), t.cut_top(38.0), 26.0, 600, if n == 0 { c.accent } else { c.text });
    }
    a.cut_top(GAP);

    // The week as bars, and which projects its time went to.
    let mut both = a.cut_top(176.0);
    let chart = both.cut_left((both.w * 0.52).round());
    both.cut_left(GAP);
    tile(ui, chart);
    let mut t = chart.inset(16.0, 12.0);
    ui.text(tr("This week"), t.cut_top(18.0), 12.0, 600, c.dim);
    t.cut_top(8.0);
    let most = days.iter().copied().max().unwrap_or(0).max(3600) as f32;
    let labels = t.cut_bottom(18.0);
    for (i, (r, l)) in t.columns(7, 10.0).into_iter().zip(labels.columns(7, 10.0)).enumerate() {
        let day = week.add(i as i64);
        let bar = rect(r.cx() - 11.0, r.y, 22.0, r.h);
        ui.p.fill(bar, 7.0, c.track);
        let tall = (r.h * days[i] as f32 / most).round();
        if tall > 0.0 {
            ui.p.fill(rect(bar.x, bar.bottom() - tall.max(8.0), bar.w, tall.max(8.0)), 7.0, if day == today { c.accent } else { c.accent.alpha(0.55) });
        }
        ui.center(weekday_short(day.weekday()), l, 11.0, if day == today { 700 } else { 400 }, if day == today { c.accent } else { c.faint });
        let says = format!("{}: {}", weekday_short(day.weekday()), length(days[i]));
        ui.spot(r, &says, 7.0, Act::Nothing).tip = Some(says.clone());
    }
    tile(ui, both);
    let mut t = both.inset(16.0, 12.0);
    ui.text(tr("By project"), t.cut_top(18.0), 12.0, 600, c.dim);
    t.cut_top(6.0);
    let tags = st.work.tags(week, 7, now);
    let all: i64 = tags.iter().map(|x| x.1).sum();
    if tags.is_empty() {
        ui.center(tr("Nothing yet this week"), t, 12.0, 400, c.faint);
    }
    for (tag, secs) in tags.iter().take(4) {
        let mut r = t.cut_top(32.0);
        let mut head = r.cut_top(18.0);
        let share = format!("{}%", (*secs * 100 + all / 2) / all.max(1));
        ui.right(&share, head.cut_right(40.0), 11.0, 400, c.faint);
        ui.right(&length(*secs), head.cut_right(70.0), 12.0, 600, c.text);
        ui.text(if tag.is_empty() { tr("No project") } else { tag }, head, 12.0, 400, c.dim);
        let line = rect(r.x, r.y + 2.0, r.w, 6.0);
        ui.p.fill(line, 3.0, c.track);
        ui.p.fill(rect(line.x, line.y, (line.w * *secs as f32 / all.max(1) as f32).max(6.0), line.h), 3.0, shade(&c, tag));
    }
    a.cut_top(GAP);

    // The day, from its first hour of work to its last.
    let strip = a.cut_top(86.0);
    tile(ui, strip);
    let mut t = strip.inset(16.0, 12.0);
    ui.text(tr("Today"), t.cut_top(18.0), 12.0, 600, c.dim);
    t.cut_top(6.0);
    let stretches = st.work.day(today, now);
    let from = stretches.first().map_or(8, |s| s.0 / 3600).min(8);
    let to = stretches.iter().map(|s| (s.1 + 3599) / 3600).max().unwrap_or(18).max(18);
    let line = t.cut_top(22.0);
    ui.p.fill(line, 7.0, c.track);
    let x = |secs: i64| line.x + line.w * ((secs - from * 3600) as f32 / ((to - from) * 3600) as f32).clamp(0.0, 1.0);
    for (s, e, w) in &stretches {
        let r = rect(x(*s), line.y, (x(*e) - x(*s)).max(3.0), line.h);
        ui.p.fill(r, 5.0, shade(&c, &w.tag));
        let says = format!("{}  {}–{}", w.name, st.clock(s / 60), st.clock(e / 60));
        ui.spot(r, &says, 5.0, Act::Nothing).tip = Some(says.clone());
    }
    let marks = t.cut_top(16.0);
    let step = ((to - from) + 5) / 6;
    for hour in (from..=to).step_by(step as usize) {
        let at = x(hour * 3600);
        ui.p.text(&st.clock((hour % 24) * 60), rect((at - 30.0).clamp(line.x, line.right() - 60.0), marks.y, 60.0, marks.h), Ui::style(10.5, 400, c.faint, Align::Center));
    }
    a.cut_top(GAP);

    let mut head = a.cut_top(34.0);
    ui.button(head.cut_right(130.0).center(130.0, 28.0), None, tr("Export to CSV"), Kind::Normal, Act::WorkExport);
    ui.text(tr("Done before"), head, 14.0, 600, c.text);
    if history(st).next().is_none() {
        ui.text(tr("What you finish shows here"), a.cut_top(ROW), 12.5, 400, c.faint);
    }
    let mut last = None;
    for w in history(st) {
        let day = Date::of(w.last(now));
        if last != Some(day.days()) {
            last = Some(day.days());
            let mut head = a.cut_top(DAY_HEAD).inset(4.0, 4.0);
            let name = if day == today { tr("Today").to_string() } else { format!("{} {}.{:02}", weekday_short(day.weekday()), day.d, day.m) };
            ui.right(&length(st.work.total(day, 1, now)), head.cut_right(160.0), 12.0, 600, c.dim);
            ui.text(&name, head, 12.0, 600, c.dim);
        }
        let row = a.cut_top(ROW).inset(0.0, 3.0);
        if !ui.p.sees(row) {
            continue;
        }
        ui.p.fill(row, 13.0, c.well);
        let mut r = row.inset(12.0, 4.0);
        ui.p.circle(r.x + 4.0, r.cy(), 4.0, shade(&c, &w.tag));
        r.cut_left(18.0);
        ui.icon_button(r.cut_right(28.0).center(26.0, 26.0), g::CLOSE, tr("Delete"), Act::WorkDelete(w.id));
        ui.icon_button(r.cut_right(30.0).center(28.0, 28.0), g::PLAY, tr("Go on"), Act::WorkAgain(w.id));
        r.cut_right(8.0);
        ui.right(&length(w.seconds(now)), r.cut_right(80.0), 13.0, 600, c.text);
        ui.text(&w.name, r.cut_top(19.0), 13.0, 600, c.text);
        let mut about = format!("{}–{}", st.clock(smooth_core::date::minutes(w.started())), st.clock(smooth_core::date::minutes(w.last(now))));
        if !w.tag.is_empty() {
            about += &format!("  ·  {}", w.tag);
        }
        if let Some((_, note)) = w.notes.last() {
            about += &format!("  ·  {note}");
        }
        ui.text(&about, r, 11.5, 400, c.faint);
    }
}
