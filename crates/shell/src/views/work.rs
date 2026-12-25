//! What is being done now, and what it adds up to: the timer at the top, then the week, the tags,
//! the day as a strip of time, and what was done before.
use crate::state::*;
use crate::ui::*;
use smooth_compose::Align;
use smooth_core::color::{Color, Palette};
use smooth_core::date::Date;
use smooth_core::i18n::{tr, weekday_short};
use smooth_core::track::{Then, Work};
use smooth_core::{rect, Rect};

const HERO: f32 = 148.0;
const GAP: f32 = 12.0;
const ROW: f32 = 52.0;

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

pub fn draw(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let now = st.now_secs();
    // With nothing done yet there are no earlier names to offer.
    let hero = a.cut_top(if st.work.works.is_empty() { HERO - 40.0 } else { HERO });
    a.cut_top(GAP);
    tile(ui, hero);
    let mut h = hero.inset(18.0, 14.0);
    match st.work.active() {
        Some(w) => {
            let mut top = h.cut_top(46.0);
            let time = top.cut_right(190.0);
            ui.right(&ticking(w.seconds(now)), time, 34.0, 600, if w.running() { c.text } else { c.faint });
            ui.text(&w.name, top.cut_top(28.0), 20.0, 600, c.text);
            let state = match st.work.until {
                Some((at, Then::Resume)) => tr("On a break until {}").replace("{}", &st.clock(smooth_core::date::minutes(at))),
                Some((at, Then::Stop)) => tr("Stops at {}").replace("{}", &st.clock(smooth_core::date::minutes(at))),
                None if w.running() => tr("In progress").into(),
                None => tr("Paused").into(),
            };
            let tag = if w.tag.is_empty() { String::new() } else { format!("#{}  ·  ", w.tag) };
            ui.text(&format!("{tag}{state}"), top, 12.0, 400, c.dim);
            h.cut_top(8.0);
            let mut keys = h.cut_top(34.0);
            let (glyph, label, act) = if w.running() { (g::PAUSE, tr("Pause"), Act::WorkPause) } else { (g::PLAY, tr("Go on"), Act::WorkResume) };
            ui.button(keys.cut_left(118.0), Some(glyph), label, Kind::Primary, act);
            keys.cut_left(8.0);
            ui.button(keys.cut_left(104.0), Some(g::CHECK), tr("Finish"), Kind::Normal, Act::WorkStop);
            keys.cut_left(8.0);
            ui.button(keys.cut_left(130.0), None, tr("10 min break"), Kind::Quiet, Act::WorkBreak(10));
            ui.button(keys.cut_left(130.0), None, tr("Stop in 25 min"), Kind::Quiet, Act::WorkStopIn(25));
            h.cut_top(8.0);
            ui.field(h.cut_top(32.0), Field::WorkNote, tr("Add a note to it"), Some(g::ADD), 12.5);
        }
        None => {
            ui.text(tr("What are you doing?"), h.cut_top(30.0), 20.0, 600, c.text);
            h.cut_top(8.0);
            ui.field(h.cut_top(38.0), Field::Work, tr("Name it, with a #tag, and press Enter"), Some(g::PLAY), 13.5);
            h.cut_top(10.0);
            let mut chips = h.cut_top(28.0);
            for w in st.work.works.iter().rev().take(4) {
                let wide = (ui.p.measure(&w.name, 12.0, 400) + 28.0).min(170.0);
                if wide > chips.w {
                    break;
                }
                ui.button(chips.cut_left(wide), None, &w.name, Kind::Quiet, Act::WorkAgain(w.id));
                chips.cut_left(6.0);
            }
        }
    }
    ui.out.body = Some((a, height(st)));
}

fn history(st: &State) -> impl Iterator<Item = &Work> {
    st.work.works.iter().rev().filter(|w| w.done).take(100)
}
pub fn height(st: &State) -> f32 {
    86.0 + GAP + 168.0 + GAP + 86.0 + GAP + 34.0 + history(st).count().max(1) as f32 * ROW
}

pub fn rows(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let now = st.now_secs();
    let today = st.today();
    let mut a = ui.p.area();
    let week = today.week_start(true);
    let month = Date::new(today.y, today.m, 1);

    // Today, this week, this month.
    let tiles = a.cut_top(86.0);
    let sums = [(tr("Today"), st.work.total(today, 1, now)), (tr("This week"), st.work.total(week, 7, now)), (tr("This month"), st.work.total(month, today.d as i64, now))];
    for (r, (name, secs)) in tiles.columns(3, GAP).into_iter().zip(sums) {
        tile(ui, r);
        let mut t = r.inset(16.0, 12.0);
        ui.text(name, t.cut_top(18.0), 12.0, 600, c.dim);
        ui.text(&length(secs), t.cut_top(38.0), 28.0, 600, c.text);
    }
    a.cut_top(GAP);

    // The week as bars, and where its time went.
    let mut both = a.cut_top(168.0);
    let chart = both.cut_left((both.w * 0.56).round());
    both.cut_left(GAP);
    tile(ui, chart);
    let mut t = chart.inset(16.0, 12.0);
    ui.text(tr("This week"), t.cut_top(18.0), 12.0, 600, c.dim);
    t.cut_top(8.0);
    let days: Vec<i64> = (0..7).map(|i| st.work.total(week.add(i), 1, now)).collect();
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
    ui.text(tr("By tag"), t.cut_top(18.0), 12.0, 600, c.dim);
    t.cut_top(6.0);
    let tags = st.work.tags(week, 7, now);
    let all: i64 = tags.iter().map(|x| x.1).sum();
    if tags.is_empty() {
        ui.center(tr("Nothing yet this week"), t, 12.0, 400, c.faint);
    }
    for (tag, secs) in tags.iter().take(4) {
        let mut r = t.cut_top(31.0);
        let mut head = r.cut_top(18.0);
        ui.right(&length(*secs), head.cut_right(70.0), 12.0, 600, c.text);
        ui.text(if tag.is_empty() { tr("No tag") } else { tag }, head, 12.0, 400, c.dim);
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
    for w in history(st) {
        let row = a.cut_top(ROW).inset(0.0, 3.0);
        if !ui.p.sees(row) {
            continue;
        }
        ui.p.fill(row, 13.0, c.well);
        let mut r = row.inset(12.0, 5.0);
        ui.p.circle(r.x + 4.0, r.cy(), 4.0, shade(&c, &w.tag));
        r.cut_left(18.0);
        ui.icon_button(r.cut_right(28.0).center(26.0, 26.0), g::CLOSE, tr("Delete"), Act::WorkDelete(w.id));
        ui.icon_button(r.cut_right(30.0).center(28.0, 28.0), g::PLAY, tr("Go on"), Act::WorkAgain(w.id));
        r.cut_right(8.0);
        ui.right(&length(w.seconds(now)), r.cut_right(80.0), 13.0, 600, c.text);
        ui.text(&w.name, r.cut_top(20.0), 13.0, 600, c.text);
        let day = Date::of(w.started());
        let mut about = format!("{} {}.{:02}", weekday_short(day.weekday()), day.d, day.m);
        if !w.tag.is_empty() {
            about += &format!("  ·  #{}", w.tag);
        }
        if let Some((_, note)) = w.notes.last() {
            about += &format!("  ·  {note}");
        }
        ui.text(&about, r, 11.5, 400, c.faint);
    }
}
