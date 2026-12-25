//! What the clock opens: the time and the calendar — a day, three days or a month — and what
//! is known about an event.
use crate::state::*;
use crate::ui::*;
use smooth_core::color::{rgb, Color};
use smooth_core::config::CalView;
use smooth_core::date::{minutes, Date};
use smooth_core::i18n::{capital, long_date, month, tr, weekday_short};
use smooth_core::{rect, Rect};

const PAD: f32 = 16.0;
/// The height of one hour.
const HOUR: f32 = 52.0;
/// Where the hour names end and the days begin.
const GUTTER: f32 = 58.0;
/// Room above midnight, so that its name is not cut in half.
const TOP: f32 = 10.0;
/// Starting this many seconds after another one, an event still leaves that one's title to be read.
const CLEAR: i64 = 40 * 60;
/// Dots under a day: so many in a row, so many in all.
const ROW: usize = 5;
const DOTS: usize = 20;
/// The height of a week of the month.
const WEEK: f32 = 48.0;

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let (w, h) = match st.cfg.general.cal_view {
        CalView::Day => (420.0, 680.0),
        CalView::Three => (580.0, 700.0),
        CalView::Month => (452.0, 720.0),
    };
    (w, f32::min(h, ctx.h - 90.0))
}

/// An event of the day as `State::agenda` gives it.
type Entry = (i64, i64, String, String, Option<usize>);

fn split(st: &State, day: Date) -> (Vec<Entry>, Vec<Entry>) {
    st.agenda(day).into_iter().partition(|(start, end, _, _, own)| super::home::all_day(*start, *end, own.is_some()))
}

/// The colour of an event. Calendars do not say theirs, so it follows the name: the same thing
/// looks the same every time.
pub fn color_of(title: &str) -> Color {
    const HUES: [u32; 8] = [0x3f7fe8, 0x2e9e63, 0xd97a12, 0xd0483f, 0x8a5cd1, 0x1795b8, 0xc65b86, 0x6d7fd6];
    let h = title.trim().to_lowercase().bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
    rgb(HUES[(h >> 8) as usize % HUES.len()])
}

/// Where each event goes across the day, as fractions of its width, and how deep it lies on others.
/// `spans` are sorted by their start. Events that begin together stand side by side; one that begins
/// well into another lies on top of it, a step to the right.
fn arrange(spans: &[(i64, i64)]) -> Vec<(f32, f32, usize)> {
    let mut out: Vec<(f32, f32, usize)> = vec![];
    for (i, &(start, end)) in spans.iter().enumerate() {
        let under: Vec<usize> = (0..i).filter(|&j| spans[j].1 > start).collect();
        let beside = under.iter().filter(|&&j| start - spans[j].0 < CLEAR).count();
        let depth = under.len() - beside;
        let together = spans.iter().filter(|s| (s.0 - start).abs() < CLEAR && s.1 > start && s.0 < end).count().max(beside + 1);
        let step = (depth as f32 * 0.06).min(0.36);
        let w = (1.0 - step) / together as f32;
        out.push((step + beside as f32 * w, step + (beside + 1) as f32 * w, depth));
    }
    out
}

/// A dot for every event of the day, in its colour, in rows under it. Past `DOTS` a plus says so.
fn dots(ui: &mut Ui, day: Date, cx: f32, top: f32, faded: bool) {
    let list = ui.st.agenda(day);
    let shown = if list.len() > DOTS { DOTS - 1 } else { list.len() };
    let cells = list.len().min(DOTS);
    let at = |i: usize| {
        let row = i / ROW;
        let in_row = (cells - row * ROW).min(ROW);
        (cx + (i % ROW) as f32 * 6.0 - (in_row as f32 - 1.0) * 3.0, top + 2.5 + row as f32 * 5.5)
    };
    for (i, e) in list.iter().take(shown).enumerate() {
        let (x, y) = at(i);
        let c = color_of(&e.2);
        ui.p.circle(x, y, 2.1, if faded { c.alpha(0.45) } else { c });
    }
    if list.len() > DOTS {
        let (x, y) = at(DOTS - 1);
        let c = ui.c.text;
        ui.p.fill(rect(x - 2.6, y - 0.7, 5.2, 1.4), 0.5, c);
        ui.p.fill(rect(x - 0.7, y - 2.6, 1.4, 5.2), 0.5, c);
    }
}

/// The number of a day: the chosen one is larger, today wears a colour of its own.
fn number(ui: &mut Ui, d: Date, q: Rect, size: f32, faded: bool) {
    let (st, c) = (ui.st, ui.c);
    let (on, now) = (d == st.day, d == st.today());
    let grow = if on { 1.0 } else { 0.78 };
    let r = q.w / 2.0 * grow;
    if on {
        ui.p.circle(q.cx(), q.cy(), r, if now { c.warn } else { c.accent });
    } else if now {
        ui.p.stroke(q.center(r * 2.0, r * 2.0), r, 1.8, c.warn);
    }
    let ink = if on { c.on_accent } else if now { c.warn } else if faded { c.faint } else { c.text };
    ui.center(&d.d.to_string(), q, if on { size + 4.0 } else { size }, if on || now { 600 } else { 400 }, ink);
}

/// The seven days of the week that is looked at.
fn week(ui: &mut Ui, a: &mut Rect) {
    let (st, c) = (ui.st, ui.c);
    let first = st.day.week_start(st.cfg.general.week_starts_monday);
    let days: Vec<Date> = (0..7).map(|i| first.add(i)).collect();
    let rows = days.iter().map(|d| st.agenda(*d).len().min(DOTS).div_ceil(ROW)).max().unwrap_or(0);
    let h = 16.0 + 42.0 + 4.0 + rows as f32 * 5.5;
    let three = st.cfg.general.cal_view == CalView::Three;
    for (d, r) in days.iter().zip(a.cut_top(h).columns(7, 2.0)) {
        let d = *d;
        if three && (1..3).contains(&(d.days() - st.day.days())) {
            ui.p.fill(r, 12.0, c.card);
        }
        let name = weekday_short(d.weekday()).trim_end_matches('.').to_uppercase();
        let ink = if d == st.today() { c.warn } else if d == st.day { c.text } else { c.faint };
        ui.center(&name, rect(r.x, r.y + 1.0, r.w, 14.0), 10.5, 600, ink);
        number(ui, d, rect(r.cx() - 20.0, r.y + 17.0, 40.0, 40.0), 14.0, false);
        dots(ui, d, r.cx(), r.y + 60.0, false);
        ui.spot(r, &long_date(d), 12.0, Act::Day(d)).role = Role::Radio(d == st.day);
    }
}

fn month_grid(ui: &mut Ui, a: &mut Rect) {
    let (st, c) = (ui.st, ui.c);
    let first = Date::new(st.day.y, st.day.m, 1);
    let start = first.week_start(st.cfg.general.week_starts_monday);
    let weeks = ((first.days() - start.days()) as usize + first.month_len() as usize).div_ceil(7);
    ui.text(&format!("{} {}", month(st.day.m), st.day.y), a.cut_top(24.0).inset(4.0, 0.0), 14.0, 600, c.text);
    for (i, r) in a.cut_top(18.0).columns(7, 2.0).into_iter().enumerate() {
        let d = start.add(i as i64);
        ui.center(&weekday_short(d.weekday()).trim_end_matches('.').to_uppercase(), r, 10.5, 600, c.faint);
    }
    for w in 0..weeks {
        for (i, r) in a.cut_top(WEEK).columns(7, 2.0).into_iter().enumerate() {
            let d = start.add((w * 7 + i) as i64);
            let other = d.m != st.day.m;
            number(ui, d, rect(r.cx() - 13.0, r.y, 26.0, 26.0), 12.5, other);
            dots(ui, d, r.cx(), r.y + 27.0, other);
            ui.spot(r, &long_date(d), 10.0, Act::Day(d)).role = Role::Radio(d == st.day);
        }
    }
}

/// Where the calendar lives on the web.
fn address(st: &State) -> String {
    let feeds = &st.cfg.feeds.calendars;
    let on = |s: &str| feeds.iter().any(|u| u.contains(s));
    if !on("google.") && (on("outlook.") || on("office365.")) {
        return "https://outlook.live.com/calendar/".into();
    }
    let view = if st.cfg.general.cal_view == CalView::Month { "month" } else { "day" };
    format!("https://calendar.google.com/calendar/r/{view}/{}/{}/{}", st.day.y, st.day.m, st.day.d)
}

fn pick(day: Date, e: &Entry) -> Act {
    Act::Pick(day, e.0, e.2.clone())
}

/// The chosen event, if it still is there.
fn picked(st: &State) -> Option<(Date, Entry)> {
    let (day, start, title) = st.picked.as_ref()?;
    st.agenda(*day).into_iter().find(|e| e.0 == *start && e.2 == *title).map(|e| (*day, e))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let today = st.today();
    let view = st.cfg.general.cal_view;

    let head = a.cut_top(56.0);
    ui.text(&st.clock(minutes(st.now)), rect(head.x, head.y, head.w, 36.0), 30.0, 600, c.text);
    ui.text(&capital(&long_date(today)), rect(head.x, head.y + 36.0, head.w, 18.0), 12.5, 400, c.dim);
    let step = |n: i32| {
        Act::Day(match view {
            CalView::Day => st.day.add(n as i64),
            CalView::Three => st.day.add(3 * n as i64),
            CalView::Month => st.day.add_months(n),
        })
    };
    let mut keys = rect(head.x, head.y + 6.0, head.w, 30.0);
    ui.icon_button(keys.cut_right(30.0).center(28.0, 28.0), g::RIGHT, tr("Later"), step(1));
    ui.icon_button(keys.cut_right(30.0).center(28.0, 28.0), g::LEFT, tr("Earlier"), step(-1));
    if st.day != today {
        ui.button(keys.cut_right(68.0).inset(2.0, 2.0), None, tr("Today"), Kind::Normal, Act::Day(today));
    }
    ui.icon_button(keys.cut_right(32.0).center(28.0, 28.0), g::WINDOW, tr("Open calendar"), Act::Url(address(st))).tip = Some(tr("Open calendar").into());
    a.cut_top(6.0);

    let tabs = [(CalView::Day, tr("Day")), (CalView::Three, tr("3 days")), (CalView::Month, tr("Month"))];
    let tabs: Vec<_> = tabs.into_iter().map(|(v, name)| (name.to_string(), v == view, Act::Set(std::rc::Rc::new(move |cfg| cfg.general.cal_view = v)))).collect();
    ui.segments(a.cut_top(32.0), &tabs);
    a.cut_top(10.0);

    if view == CalView::Month {
        month_grid(ui, &mut a);
    } else {
        week(ui, &mut a);
    }
    a.cut_top(8.0);

    let chosen = picked(st);
    if chosen.is_none() && view != CalView::Month {
        whole_days(ui, &mut a);
    }

    let hint = if st.day == today { tr("Add to today: lunch 13:00") } else { tr("Add to this day: lunch 13:00") };
    ui.field(a.cut_bottom(38.0), Field::Agenda, hint, Some(g::ADD), 13.0);
    a.cut_bottom(8.0);
    ui.p.fill(rect(a.x, a.y - 1.0, a.w, 1.0), 0.0, c.track);

    match chosen {
        Some((day, e)) => {
            ui.out.turn = 1;
            let h = details(ui, rect(0.0, 0.0, a.w, 4000.0), day, &e, false);
            ui.out.body = Some((a, h));
        }
        None if view == CalView::Month => {
            ui.out.turn = 2;
            let n = st.agenda(st.day).len();
            ui.out.body = Some((a, if n == 0 { a.h } else { 8.0 + n as f32 * 44.0 }));
        }
        None => {
            ui.out.body = Some((a, TOP * 2.0 + 24.0 * HOUR));
            ui.out.start = start(st);
        }
    }
}

/// The days side by side: one, or three.
fn days(st: &State) -> Vec<Date> {
    let n = if st.cfg.general.cal_view == CalView::Three { 3 } else { 1 };
    (0..n).map(|i| st.day.add(i)).collect()
}

/// Above the hours: the names of the columns, and what lasts all day.
fn whole_days(ui: &mut Ui, a: &mut Rect) {
    let (st, c) = (ui.st, ui.c);
    let days = days(st);
    let whole: Vec<Vec<Entry>> = days.iter().map(|d| split(st, *d).0).collect();
    let rows = whole.iter().map(|w| w.len().min(3)).max().unwrap_or(0);
    let names = if days.len() > 1 { 20.0 } else { 0.0 };
    let mut r = a.cut_top(names + rows as f32 * 23.0 + 4.0);
    r.cut_left(GUTTER);
    for ((d, list), mut col) in days.iter().zip(&whole).zip(r.columns(days.len(), 4.0)) {
        if names > 0.0 {
            let name = format!("{} {}", capital(weekday_short(d.weekday()).trim_end_matches('.')), d.d);
            ui.center(&name, col.cut_top(names), 12.0, 600, if *d == st.today() { c.warn } else { c.dim });
        }
        for (i, e) in list.iter().take(3).enumerate() {
            let r = col.cut_top(23.0).inset(0.0, 1.0);
            ui.p.fill(r, 6.0, color_of(&e.2));
            let mut t = r.inset(7.0, 0.0);
            if i == 2 && list.len() > 3 {
                ui.right(&format!("+{}", list.len() - 3), t.cut_right(24.0), 11.0, 600, Color::WHITE);
            }
            ui.text(&e.2, t, 11.5, 600, Color::WHITE);
            ui.spot(r, &e.2, 6.0, pick(*d, e));
        }
    }
}

/// How far down the day is when it is first seen: shortly before now, or before what comes first.
fn start(st: &State) -> f32 {
    let midnight = st.day.at(0);
    let first = if days(st).contains(&st.today()) {
        // The same hour, on the first day shown.
        midnight + (st.now - st.today().at(0)) - 2 * 3600
    } else {
        days(st).into_iter().filter_map(|d| split(st, d).1.first().map(|e| e.0 - d.at(0) + midnight)).min().map_or(midnight + 8 * 3600, |t| t - 3600)
    };
    ((first - midnight) as f32 / 3600.0).max(0.0) * HOUR
}

pub fn body(ui: &mut Ui) {
    let st = ui.st;
    if let Some((day, e)) = picked(st) {
        let a = ui.p.area();
        details(ui, a, day, &e, true);
    } else if st.cfg.general.cal_view == CalView::Month {
        list(ui);
    } else {
        hours(ui);
    }
}

/// Under the month: what the chosen day holds.
fn list(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    let entries = st.agenda(st.day);
    if entries.is_empty() {
        ui.empty(a, g::CALENDAR, tr("Nothing planned"), &capital(&long_date(st.day)));
        return;
    }
    a.cut_top(8.0);
    for e in &entries {
        let r = a.cut_top(44.0).inset(0.0, 2.0);
        ui.p.fill(r, 11.0, c.card);
        ui.p.fill(rect(r.x + 8.0, r.y + 9.0, 4.0, r.h - 18.0), 2.0, color_of(&e.2));
        let mut t = r.inset(20.0, 0.0);
        let when = if super::home::all_day(e.0, e.1, e.4.is_some()) { tr("All day").to_string() } else { st.clock(minutes(e.0)) };
        ui.text(&when, t.cut_left(64.0), 12.0, 600, c.dim);
        ui.text(&e.2, t, 13.0, 400, c.text);
        ui.spot(r, &e.2, 11.0, pick(st.day, e));
    }
}

fn hours(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let a = ui.p.area();
    let days = days(st);
    for h in 0..=24 {
        let line = a.y + TOP + h as f32 * HOUR;
        ui.p.fill(rect(a.x + GUTTER, line, a.w - GUTTER, 1.0), 0.0, c.track);
        if (1..24).contains(&h) {
            ui.right(&st.clock((h * 60) as _), rect(a.x, line - 8.0, GUTTER - 8.0, 16.0), 10.5, 400, c.faint);
        }
    }
    let span = (a.w - GUTTER) / days.len() as f32;
    for (n, day) in days.iter().enumerate() {
        let x = a.x + GUTTER + n as f32 * span;
        ui.p.fill(rect(x, a.y + TOP, 1.0, 24.0 * HOUR), 0.0, c.track);
        let (midnight, next) = (day.at(0), day.add(1).at(0));
        let y = |t: i64| a.y + TOP + (t.clamp(midnight, next) - midnight) as f32 / 3600.0 * HOUR;
        let (_, timed) = split(st, *day);
        let spans: Vec<(i64, i64)> = timed.iter().map(|e| (e.0, e.1.max(e.0 + 1800))).collect();
        let (left, width) = (x + 3.0, span - 6.0);
        for (e, (from, to, depth)) in timed.iter().zip(arrange(&spans)) {
            let (start, end, title, place, _) = e;
            let top = y(*start) + 1.0;
            let bottom = y((*end).max(start + 1800)).max(top + 22.0);
            let r = rect(left + from * width, top, (to - from) * width - 2.0, bottom - top - 1.0);
            let past = (*end).max(*start) < st.now;
            let fill = color_of(title);
            ui.p.fill(r, 8.0, if past { fill.alpha(0.55) } else { fill });
            if depth > 0 {
                ui.p.stroke(r, 8.0, 1.2, Color::WHITE.alpha(0.75));
            }
            let mut t = r.inset(7.0, 3.0);
            let from_to = format!("{} – {}", st.clock(minutes(*start)), st.clock(minutes(*end)));
            line(ui, &mut t, title, 12.5, 600);
            line(ui, &mut t, &from_to, 11.0, 400);
            // Some programs write the name once more where the place belongs.
            if place != title {
                line(ui, &mut t, place, 11.0, 400);
            }
            ui.spot(r, &format!("{title}, {from_to}"), 8.0, pick(*day, e));
        }
        if *day == st.today() {
            let now = y(st.now);
            ui.p.fill(rect(x, now - 1.0, span, 2.0), 1.0, c.bad);
            ui.p.circle(x, now, 4.5, c.bad);
        }
    }
}

/// One line of an event's text, if there is still room for it.
fn line(ui: &mut Ui, t: &mut Rect, s: &str, size: f32, weight: u16) {
    if s.is_empty() || t.h < 13.0 {
        return;
    }
    ui.text(s, t.cut_top(16.0), size, weight, Color::WHITE);
}

/// Everything known about an event. Returns how tall it is; without `paint` it only measures.
fn details(ui: &mut Ui, area: Rect, day: Date, e: &Entry, paint: bool) -> f32 {
    let (st, c) = (ui.st, ui.c);
    let (start, end, title, place, own) = e;
    let known = st.event_of(day, *start, title);
    let wide = area.w - 40.0;
    let height = |ui: &Ui, s: &str, size: f32, weight: u16| ui.p.shared().measure(s, size, weight, Some(wide)).1.ceil() + 2.0;
    let mut y = area.y + 10.0;
    if paint {
        ui.button(rect(area.x, y, 92.0, 28.0), Some(g::BACK), tr("Back"), Kind::Quiet, Act::Unpick);
        if let Some(k) = own {
            ui.icon_button(rect(area.right() - 30.0, y, 28.0, 28.0), g::DELETE, tr("Delete"), Act::EventDelete(*k));
        }
    }
    y += 40.0;

    // A row: a mark on the left, text beside it.
    let mut row = |ui: &mut Ui, glyph: Option<char>, text: &str, size: f32, weight: u16, color: Color| {
        let h = height(ui, text, size, weight);
        if paint {
            match glyph {
                Some(gl) => ui.p.icon(gl, rect(area.x + 6.0, y, 20.0, 20.0), 14.0, c.dim),
                None => ui.p.fill(rect(area.x + 9.0, y + 6.0, 14.0, 14.0), 4.0, color_of(title)),
            }
            let t = smooth_compose::TextStyle { size, weight, align: smooth_compose::Align::Left, color, wrap: true };
            ui.p.text(text, rect(area.x + 40.0, y, wide, h), t);
        }
        y += h + 12.0;
    };
    row(ui, None, title, 18.0, 600, c.text);

    let whole = super::home::all_day(*start, *end, own.is_some());
    let when = if whole {
        // What the calendar says, not the part of it that falls on this day.
        let (first, last) = known.map_or((day, day), |k| (Date::of(k.start), Date::of((k.end - 1).max(k.start))));
        let span = if first == last { capital(&long_date(first)) } else { format!("{} – {}", capital(&long_date(first)), long_date(last)) };
        format!("{span}\n{}", tr("All day"))
    } else if end > start {
        format!("{}\n{} – {}", capital(&long_date(day)), st.clock(minutes(*start)), st.clock(minutes(*end)))
    } else {
        format!("{}\n{}", capital(&long_date(day)), st.clock(minutes(*start)))
    };
    row(ui, Some(g::CLOCK), &when, 13.0, 400, c.text);
    if !place.is_empty() && place != title {
        row(ui, Some(g::PLACE), place, 13.0, 400, c.text);
    }
    if let Some(k) = known {
        if !k.guests.is_empty() {
            let extra = k.guests.len().saturating_sub(8);
            let mut names = k.guests.iter().take(8).cloned().collect::<Vec<_>>().join("\n");
            if extra > 0 {
                names += &format!("\n+{extra}");
            }
            row(ui, Some(g::PERSON), &names, 13.0, 400, c.text);
        }
        if !k.notes.is_empty() {
            row(ui, Some(g::TEXT), &k.notes, 12.5, 400, c.dim);
        }
        if !k.calendar.is_empty() {
            row(ui, Some(g::CALENDAR), &k.calendar, 12.5, 400, c.dim);
        }
    }

    // What can be done with it. Only web addresses are ever opened from a calendar.
    let mut keys = vec![];
    if let Some(link) = known.map(|k| k.link.clone()).filter(|l| l.starts_with("https://")) {
        keys.push((g::LINK, tr("Join or open link"), Act::Url(link)));
    }
    if !place.is_empty() && place != title {
        let map = if place.starts_with("https://") { place.clone() } else { format!("https://www.google.com/maps/search/?api=1&query={}", smooth_core::search::encode(place)) };
        keys.push((g::PLACE, tr("Show on a map"), Act::Url(map)));
    }
    keys.push((g::WINDOW, tr("Open calendar"), Act::Url(address(st))));
    for (gl, label, act) in keys {
        if paint {
            ui.button(rect(area.x + 40.0, y, wide.min(220.0), 32.0), Some(gl), label, Kind::Normal, act);
        }
        y += 38.0;
    }
    y - area.y + 8.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_that_overlap_stay_readable() {
        let h = 3600;
        // Alone, then two that begin together.
        assert_eq!(arrange(&[(0, h), (2 * h, 3 * h), (2 * h, 3 * h)]), [(0.0, 1.0, 0), (0.0, 0.5, 0), (0.5, 1.0, 0)]);
        // One that begins well into a longer one lies on it, a step in.
        let a = arrange(&[(19 * h, 22 * h), (20 * h + 1800, 21 * h + 1800)]);
        assert_eq!((a[0], a[1].1, a[1].2), ((0.0, 1.0, 0), 1.0, 1));
        assert!(a[1].0 > 0.0);
    }
}
