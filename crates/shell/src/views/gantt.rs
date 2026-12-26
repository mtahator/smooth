//! The Gantt chart of a project: its steps as bars over the days, each after what it waits for.
use crate::state::*;
use crate::ui::*;
use smooth_core::color::Color;
use smooth_core::date::Date;
use smooth_core::i18n::{month, tr};
use smooth_core::plan::{Project, Task};
use smooth_core::{rect, Rect};

pub const ROW: f32 = 34.0;
pub const HEAD: f32 = 34.0;
/// The widest one day gets, when a project is short.
const DAY: f32 = 44.0;

fn names(w: f32) -> f32 {
    (w * 0.3).clamp(150.0, 300.0)
}

/// How the days lie across the chart.
struct Scale {
    first: Date,
    days: i64,
    x: f32,
    day: f32,
}

impl Scale {
    fn new(st: &State, p: &Project, when: &[(Date, Date)], area: Rect) -> Self {
        let w = area.w - names(area.w) - 8.0;
        let (first, days) = st.gantt_hold.unwrap_or_else(|| range(p, when, st.today()));
        Self { first, days, x: area.x + names(area.w), day: (w / days as f32).min(DAY) }
    }
    /// The left edge of a day.
    fn at(&self, d: Date) -> f32 {
        self.x + (d.days() - self.first.days()) as f32 * self.day
    }
    /// The days that get a number: every one, every few, or Mondays when they are narrow.
    fn marks(&self) -> Vec<Date> {
        let step = (22.0 / self.day).ceil().max(1.0) as i64;
        let all = (0..self.days).map(|i| self.first.add(i));
        if step <= 2 {
            all.step_by(step as usize).collect()
        } else {
            let weeks = (step + 6) / 7;
            all.filter(|d| d.weekday() == 0).step_by(weeks as usize).collect()
        }
    }
}

/// The first day the chart shows and how many.
fn range(p: &Project, when: &[(Date, Date)], today: Date) -> (Date, i64) {
    let first = when.iter().map(|w| w.0).chain([today]).min_by_key(|d| d.days()).unwrap_or(today).add(-1);
    let dates = p.tasks.iter().filter_map(|t| t.due).chain(p.due);
    let last = when.iter().map(|w| w.1).chain(dates).chain([today]).max_by_key(|d| d.days()).unwrap_or(today);
    // Room after the last one, to drag into.
    (first, (last.days() - first.days() + 5).max(14))
}

/// A bar held by the pointer.
pub struct Held {
    project: u64,
    pub task: u64,
    part: BarPart,
    x: f32,
    day: f32,
    /// The steps that move, with where each began and how many days it took.
    from: Vec<(u64, Date, i64)>,
    by: i64,
    pub moved: bool,
}

impl Held {
    /// Take hold of a step's bar at `x`, where a day is `day` wide.
    pub fn new(st: &mut State, task: u64, part: BarPart, x: f32, day: f32) -> Option<Self> {
        let today = st.today();
        let p = st.plan.project(st.plan_at?)?;
        p.task(task)?;
        let when = p.timeline(today);
        // A step with parts takes all of them along.
        let from = p.tasks.iter().zip(&when).filter(|(t, _)| t.done_on.is_none() && !p.has_parts(t.id) && (t.id == task || p.above(t.id).contains(&task)));
        let from = from.map(|(t, w)| (t.id, w.0, w.1.days() - w.0.days() + 1)).collect();
        st.gantt_hold = Some(range(p, &when, today));
        Some(Self { project: p.id, task, part, x, day: day.max(1.0), from, by: 0, moved: false })
    }
    /// The pointer is at `x` now; `true` when a step changed.
    pub fn to(&mut self, st: &mut State, x: f32) -> bool {
        self.moved |= (x - self.x).abs() > 4.0;
        let by = ((x - self.x) / self.day).round() as i64;
        if !self.moved || by == self.by {
            return false;
        }
        self.by = by;
        let Some(p) = st.plan.project_mut(self.project) else { return false };
        for &(id, start, days) in &self.from {
            let (start, days) = match self.part {
                BarPart::Whole => (start.add(by), days),
                BarPart::End => (start, days + by),
                BarPart::Start => (start.add(by.min(days - 1)), days - by),
            };
            p.set_span(id, start, days);
        }
        true
    }
    /// Let go: a step stays where it is seen, not where the pointer went past what it waits for.
    pub fn end(&self, st: &mut State) {
        let today = st.today();
        st.gantt_hold = None;
        if self.by == 0 {
            return;
        }
        let Some(p) = st.plan.project_mut(self.project) else { return };
        let when = p.timeline(today);
        for (t, w) in p.tasks.iter_mut().zip(when) {
            if self.from.iter().any(|f| f.0 == t.id) {
                t.start = Some(w.0);
            }
        }
    }
}

fn span(from: Date, to: Date) -> String {
    format!("{} {} – {} {}", from.d, month(from.m), to.d, month(to.m))
}

/// What the bar of a step says with its colour.
fn ink(st: &State, p: &Project, t: &Task, end: Date, next: Option<u64>) -> Color {
    let c = st.pal;
    let today = st.today();
    if t.done_on.is_some() {
        c.good
    } else if t.due.or(p.due).is_some_and(|d| end > d || d < today) {
        c.bad
    } else if t.doing || next == Some(t.id) {
        c.accent
    } else {
        c.faint
    }
}

/// The months and days above the chart; it stays while the rows scroll.
pub fn header(ui: &mut Ui, p: &Project, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let today = st.today();
    let s = Scale::new(st, p, &p.timeline(today), r);
    let right = r.right() - 2.0;
    let mut month_from = r.x;
    let mut shown = 0;
    for d in s.marks() {
        let x = s.at(d);
        if x + 14.0 > right {
            break;
        }
        ui.center(&d.d.to_string(), rect(x + s.day / 2.0 - 14.0, r.y + 17.0, 28.0, 15.0), 10.5, 400, if d == today { c.accent } else { c.dim });
        if d.m != shown && x >= month_from {
            ui.text(month(d.m), rect(x, r.y, 90.0, 16.0), 11.0, 600, c.text);
            (month_from, shown) = (x + 64.0, d.m);
        }
    }
    ui.text(tr("Step"), rect(r.x + 8.0, r.y + 8.0, 100.0, 18.0), 11.5, 600, c.dim);
}

pub fn height(st: &State, p: &Project) -> f32 {
    p.tree(&|i| st.plan_closed.contains(&i)).len() as f32 * ROW
}

pub fn rows(ui: &mut Ui, p: &Project) {
    let (st, c) = (ui.st, ui.c);
    let area = ui.p.area();
    let today = st.today();
    let when = p.timeline(today);
    let s = Scale::new(st, p, &when, area);
    let s_day = s.day;
    let shown = p.tree(&|i| st.plan_closed.contains(&i));
    let total = shown.len() as f32 * ROW;
    let next = p.next().map(|t| t.id);

    for d in s.marks() {
        let x = s.at(d);
        if x < area.right() {
            ui.p.fill(rect(x, area.y, 1.0, total), 0.0, c.well);
        }
    }
    // Today, and the day the project has to be done by.
    let line = |ui: &mut Ui, x: f32, col: Color| ui.p.fill(rect(x - 1.0, area.y, 2.0, total), 1.0, col);
    line(ui, s.at(today) + s.day / 2.0, c.accent.alpha(0.55));
    if let Some(d) = p.due {
        line(ui, s.at(d) + s.day, c.bad.alpha(0.55));
    }

    // The bar of each step shown, by its place in the list of steps.
    let mut bars: Vec<Option<Rect>> = vec![None; p.tasks.len()];
    for (row, &(i, _)) in shown.iter().enumerate() {
        let (from, to) = when[i];
        let y = area.y + row as f32 * ROW + ROW / 2.0;
        let h = if p.has_parts(p.tasks[i].id) { 7.0 } else { 14.0 };
        let w = (s.at(to) + s.day - s.at(from) - 2.0).max(5.0);
        bars[i] = Some(rect(s.at(from) + 1.0, y - h / 2.0, w, h));
    }

    // What waits for what, under the bars.
    for (i, t) in p.tasks.iter().enumerate() {
        let Some(to) = bars[i] else { continue };
        for a in &t.after {
            let Some(from) = p.tasks.iter().position(|x| x.id == *a).and_then(|j| bars[j]) else { continue };
            let lit = st.plan_pick == Some(t.id) || st.plan_pick == Some(*a);
            let col = if lit { c.accent } else { c.faint.alpha(0.6) };
            let x = from.right() + 3.0;
            let (y1, y2) = (from.cy(), to.cy());
            ui.p.fill(rect(from.right(), y1 - 0.75, 3.5, 1.5), 0.0, col);
            ui.p.fill(rect(x, y1.min(y2), 1.5, (y2 - y1).abs()), 0.0, col);
            ui.p.fill(rect(x.min(to.x), y2 - 0.75, (to.x - x).abs() + 1.0, 1.5), 0.0, col);
            ui.p.circle(to.x - 1.0, y2, 2.8, col);
        }
    }

    for (row, &(i, depth)) in shown.iter().enumerate() {
        let t = &p.tasks[i];
        let (from, to) = when[i];
        let r = rect(area.x, area.y + row as f32 * ROW, area.w, ROW);
        let on = st.plan_pick == Some(t.id);
        if on {
            ui.p.fill(r.inset(0.0, 1.0), 9.0, c.card);
        }
        let label = format!("{}, {}", t.title, span(from, to));
        let spot = ui.spot(r, &label, 9.0, Act::PlanPick((!on).then_some(t.id)));
        spot.role = Role::Radio(on);
        spot.tip = Some(span(from, to));

        let done = t.done_on.is_some();
        let parts = p.has_parts(t.id);
        let mut x = rect(r.x, r.y, names(area.w) - 8.0, r.h);
        x.cut_left(depth.min(6) as f32 * 14.0);
        let fold = x.cut_left(18.0);
        if parts {
            let closed = st.plan_closed.contains(&t.id);
            let (glyph, label) = if closed { (g::RIGHT, tr("Unfold")) } else { (g::DOWN, tr("Fold")) };
            ui.icon_button(fold.center(18.0, 22.0), glyph, &format!("{label}: {}", t.title), Act::PlanFold(t.id));
        }
        let b = x.cut_left(22.0);
        super::plan::check(ui, b, done);
        ui.spot(b.center(22.0, 22.0), &format!("{}: {}", tr("Done"), t.title), 11.0, Act::TaskDone(t.id)).role = Role::Toggle(done);
        x.cut_left(5.0);
        ui.text(&t.title, x, 12.5, if parts { 600 } else { 400 }, if done { c.faint } else { c.text });

        let Some(bar) = bars[i] else { continue };
        let col = ink(st, p, t, to, next);
        ui.p.fill(bar, if parts { 2.0 } else { 5.0 }, if parts { col.alpha(0.75) } else { col });
        if parts {
            // Ends turned down show how far what is under it reaches.
            ui.p.fill(rect(bar.x, bar.y, 3.0, 12.0), 1.0, col);
            ui.p.fill(rect(bar.right() - 3.0, bar.y, 3.0, 12.0), 1.0, col);
        }
        if !done {
            let grip = rect(bar.x - 3.0, r.y + 3.0, bar.w + 6.0, r.h - 6.0);
            let edge = 9.0;
            let handle = |ui: &mut Ui, r: Rect, part: BarPart, what: &str| {
                let s = ui.spot(r, &format!("{what}: {}", t.title), 5.0, Act::PlanBar(t.id, part));
                (s.value, s.glow, s.tip) = (s_day, None, Some(format!("{}  ·  {what}", span(from, to))));
            };
            handle(ui, grip, BarPart::Whole, tr("Drag to move"));
            if !parts {
                if grip.w > 3.0 * edge {
                    handle(ui, rect(grip.x, grip.y, edge, grip.h), BarPart::Start, tr("Drag to change the start"));
                    ui.p.fill(rect(bar.x + 3.0, bar.cy() - 4.0, 1.5, 8.0), 0.0, c.on_accent.alpha(0.7));
                }
                handle(ui, rect(grip.right() - edge.min(grip.w / 2.0), grip.y, edge.min(grip.w / 2.0), grip.h), BarPart::End, tr("Drag to change the length"));
                ui.p.fill(rect(bar.right() - 4.5, bar.cy() - 4.0, 1.5, 8.0), 0.0, c.on_accent.alpha(0.7));
            }
        }
        if let Some(d) = t.due {
            ui.p.fill(rect(s.at(d) + s.day - 1.5, bar.cy() - 10.0, 3.0, 20.0), 1.5, c.warn);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_are_dragged_by_days() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false, accent: None };
        let mut st = State::new(Default::default(), look);
        let today = st.today();
        let id = st.plan.add_project("x", None);
        let a = st.plan.add_task(id, "a", None, None).unwrap();
        let b = st.plan.add_task(id, "b", None, Some(a)).unwrap();
        st.plan_at = Some(id);
        let drag = |st: &mut State, task, part, by: f32| {
            let mut h = Held::new(st, task, part, 100.0, 10.0).unwrap();
            h.to(st, 100.0 + by);
            h.end(st);
            st.plan.project(id).unwrap().timeline(today)
        };
        // A shake of the hand is still a click.
        assert_eq!(drag(&mut st, a, BarPart::Whole, 3.0)[0], (today, today));
        assert_eq!(drag(&mut st, a, BarPart::End, 20.0), vec![(today, today.add(2)), (today.add(3), today.add(3))]);
        assert_eq!(drag(&mut st, b, BarPart::Whole, 40.0)[1], (today.add(7), today.add(7)));
        // Pulled before what it waits for, it stops behind it and stays there.
        assert_eq!(drag(&mut st, b, BarPart::Whole, -200.0)[1], (today.add(3), today.add(3)));
        assert_eq!(drag(&mut st, a, BarPart::Start, 10.0)[0], (today.add(1), today.add(2)));
        assert!(st.gantt_hold.is_none());
    }
}