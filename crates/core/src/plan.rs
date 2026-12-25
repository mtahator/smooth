//! Projects: goals broken into steps, some of which wait for others, and how far along they are.
use crate::date::Date;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Task {
    pub id: u64,
    pub title: String,
    pub done_on: Option<Date>,
    pub doing: bool,
    pub due: Option<Date>,
    /// The steps that have to be done before this one.
    pub after: Vec<u64>,
    /// The step this one is a part of.
    pub parent: Option<u64>,
    pub notes: String,
    /// The day set for it to begin, and how many days it takes; none and 0 when never said.
    pub start: Option<Date>,
    pub days: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub id: u64,
    pub name: String,
    pub due: Option<Date>,
    pub tasks: Vec<Task>,
    pub notes: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Plan {
    pub projects: Vec<Project>,
    /// The last number given to a project or a step; none is given twice.
    pub last: u64,
}

/// Where a project stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Empty,
    Done,
    /// Past its date by so many days.
    Late(i64),
    /// At the pace of the last two weeks it ends on this day, after its date.
    Behind(Option<Date>),
    /// It ends on this day, in time.
    OnTrack(Date),
    /// Nothing to judge by yet.
    Open,
}

/// How far back the pace is measured.
const PACE: i64 = 14;

impl Project {
    pub fn task(&self, id: u64) -> Option<&Task> {
        self.tasks.iter().find(|t| t.id == id)
    }
    pub fn has_parts(&self, id: u64) -> bool {
        self.tasks.iter().any(|t| t.parent == Some(id))
    }
    /// The steps that are not broken down further: the actual work, and what is counted.
    pub fn leaves(&self) -> impl Iterator<Item = &Task> {
        self.tasks.iter().filter(|t| !self.has_parts(t.id))
    }
    pub fn count(&self) -> usize {
        self.leaves().count()
    }
    pub fn done(&self) -> usize {
        self.leaves().filter(|t| t.done_on.is_some()).count()
    }
    pub fn progress(&self) -> f32 {
        match self.count() {
            0 => 0.0,
            n => self.done() as f32 / n as f32,
        }
    }
    /// The steps `id` is a part of, the nearest first.
    pub fn above(&self, id: u64) -> Vec<u64> {
        let mut up = vec![];
        let mut at = id;
        // A file may say anything, even that a step is part of itself.
        while let Some(p) = self.task(at).and_then(|t| t.parent).filter(|p| self.task(*p).is_some()) {
            if p == id || up.contains(&p) {
                break;
            }
            up.push(p);
            at = p;
        }
        up
    }
    /// How far one step is along: how much of what is under it is done, and of how much.
    pub fn part(&self, id: u64) -> (usize, usize) {
        self.leaves().filter(|t| t.id == id || self.above(t.id).contains(&id)).fold((0, 0), |(d, n), t| (d + t.done_on.is_some() as usize, n + 1))
    }
    /// The tree in reading order with each step's depth; what is in `closed` keeps its parts to itself.
    pub fn tree(&self, closed: &dyn Fn(u64) -> bool) -> Vec<(usize, usize)> {
        let mut out = vec![];
        let top = |i: &usize| self.tasks[*i].parent.and_then(|p| self.task(p)).is_none();
        let mut left: Vec<(usize, usize)> = (0..self.tasks.len()).rev().filter(top).map(|i| (i, 0)).collect();
        while let Some((i, depth)) = left.pop() {
            if out.len() >= self.tasks.len() {
                break;
            }
            out.push((i, depth));
            let id = self.tasks[i].id;
            if !closed(id) {
                left.extend((0..self.tasks.len()).rev().filter(|&j| self.tasks[j].parent == Some(id)).map(|j| (j, depth + 1)));
            }
        }
        out
    }
    /// What a step still waits for, itself or as a part of something that waits.
    pub fn waits(&self, t: &Task) -> Vec<&Task> {
        std::iter::once(t.id).chain(self.above(t.id)).filter_map(|i| self.task(i)).flat_map(|t| &t.after).filter_map(|i| self.task(*i)).filter(|t| t.done_on.is_none()).collect()
    }
    /// The step to take now: one under way, else the one that others wait for the most.
    pub fn next(&self) -> Option<&Task> {
        let free = |t: &&Task| t.done_on.is_none() && self.waits(t).is_empty();
        let held = |id: u64| self.tasks.iter().filter(|t| t.done_on.is_none() && self.needs(t.id, id)).count();
        self.leaves().filter(free).enumerate().min_by_key(|(i, t)| (!t.doing, t.due.map_or(i64::MAX, |d| d.days()), usize::MAX - held(t.id), *i)).map(|x| x.1)
    }
    /// Whether finishing `a` takes finishing `b` first.
    pub fn needs(&self, a: u64, b: u64) -> bool {
        a != b && self.depends((a, true), (b, true))
    }
    /// Each step has a start and an end. It starts after what it waits for has ended and after what
    /// it is part of has started; it ends after it has started and its parts have ended.
    fn depends(&self, from: (u64, bool), on: (u64, bool)) -> bool {
        let mut seen = vec![];
        let mut left = vec![from];
        while let Some((i, end)) = left.pop() {
            let Some(t) = self.task(i) else { continue };
            let next: Vec<(u64, bool)> = if end {
                std::iter::once((i, false)).chain(self.tasks.iter().filter(|c| c.parent == Some(i)).map(|c| (c.id, true))).collect()
            } else {
                t.after.iter().map(|&a| (a, true)).chain(t.parent.map(|p| (p, false))).collect()
            };
            for n in next {
                if n == on {
                    return true;
                }
                if !seen.contains(&n) {
                    seen.push(n);
                    left.push(n);
                }
            }
        }
        false
    }
    /// When each step can begin and when it ends, counted in steps of work: the waterfall.
    pub fn schedule(&self) -> Vec<(usize, usize)> {
        let n = self.tasks.len();
        let at = |id: u64| self.tasks.iter().position(|t| t.id == id);
        let mut s: Vec<(usize, usize)> = vec![(0, 1); n];
        for _ in 0..n {
            for (i, t) in self.tasks.iter().enumerate() {
                let waited = t.after.iter().filter_map(|a| at(*a)).map(|j| s[j].1).max().unwrap_or(0);
                let start = waited.max(t.parent.and_then(at).map_or(0, |p| s[p].0)).min(n - 1);
                let parts = self.tasks.iter().enumerate().filter(|(_, c)| c.parent == Some(t.id)).map(|(j, _)| s[j].1).max();
                s[i] = (start, parts.unwrap_or(start + 1).max(start + 1).min(n));
            }
        }
        s
    }
    /// The first and the last day of every step, for the chart. What is done ends on the day it was
    /// done. The rest begins on the day set for it, or today, but never before what it waits for has
    /// ended, and takes the days given to it: up to its date when none were, else one day.
    pub fn timeline(&self, today: Date) -> Vec<(Date, Date)> {
        let n = self.tasks.len();
        let at = |id: u64| self.tasks.iter().position(|t| t.id == id);
        let later = |a: Date, b: Date| if a.days() >= b.days() { a } else { b };
        let sooner = |a: Date, b: Date| if a.days() <= b.days() { a } else { b };
        let mut s: Vec<(Date, Date)> = vec![(today, today); n];
        // No chain is longer than the list, so so many rounds settle it.
        for _ in 0..=n {
            for (i, t) in self.tasks.iter().enumerate() {
                let parts = (0..n).filter(|&j| self.tasks[j].parent == Some(t.id));
                if let Some(whole) = parts.map(|j| s[j]).reduce(|a, b| (sooner(a.0, b.0), later(a.1, b.1))) {
                    s[i] = whole;
                    continue;
                }
                let long = t.days.max(1) as i64;
                if let Some(end) = t.done_on {
                    s[i] = (t.start.map_or(end.add(1 - long), |d| sooner(d, end)), end);
                    continue;
                }
                let waited = std::iter::once(t.id).chain(self.above(t.id)).filter_map(|x| self.task(x)).flat_map(|t| &t.after).filter_map(|a| at(*a)).map(|j| s[j].1.add(1)).reduce(later);
                let wanted = t.start.unwrap_or(today);
                let start = waited.map_or(wanted, |w| later(w, wanted));
                let by_date = t.due.filter(|d| t.days == 0 && d.days() >= start.days());
                s[i] = (start, by_date.unwrap_or_else(|| start.add(long - 1)));
            }
        }
        s
    }
    /// Move a step in time, or make it take more or fewer days. `false` for what is done or has parts.
    pub fn retime(&mut self, id: u64, shift: i64, stretch: i64, today: Date) -> bool {
        let Some(i) = self.tasks.iter().position(|t| t.id == id) else { return false };
        if self.tasks[i].done_on.is_some() || self.has_parts(id) {
            return false;
        }
        let (from, to) = self.timeline(today)[i];
        let t = &mut self.tasks[i];
        if shift != 0 {
            t.start = Some(from.add(shift));
        }
        if stretch != 0 || shift != 0 {
            t.days = (to.days() - from.days() + 1 + stretch).clamp(1, 3650) as u32;
        }
        true
    }
    /// Put a step on these days.
    pub fn set_span(&mut self, id: u64, start: Date, days: i64) {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == id && t.done_on.is_none()) {
            (t.start, t.days) = (Some(start), days.clamp(1, 3650) as u32);
        }
    }
    /// How deep each step lies in the flowchart: below what it waits for and what it is part of.
    pub fn depths(&self) -> Vec<usize> {
        let mut d = vec![0; self.tasks.len()];
        let at = |id: u64| self.tasks.iter().position(|t| t.id == id);
        // What waits for a step with parts lies below the lowest of those too.
        let lowest = |d: &[usize], id: u64| (0..self.tasks.len()).filter(|&j| self.tasks[j].id == id || self.above(self.tasks[j].id).contains(&id)).map(|j| d[j]).max();
        for _ in 0..self.tasks.len() {
            for (i, t) in self.tasks.iter().enumerate() {
                let waited = t.after.iter().filter_map(|a| lowest(&d, *a)).max();
                let under = waited.max(t.parent.and_then(at).map(|p| d[p])).map(|x| x + 1);
                d[i] = under.unwrap_or(0).min(self.tasks.len() - 1);
            }
        }
        d
    }
    /// A step with parts is done exactly when they all are.
    fn settle(&mut self, today: Date) {
        for _ in 0..self.tasks.len() {
            let mut changed = false;
            for i in 0..self.tasks.len() {
                let id = self.tasks[i].id;
                let mut parts = self.tasks.iter().filter(|c| c.parent == Some(id)).peekable();
                if parts.peek().is_none() {
                    continue;
                }
                let done = parts.all(|c| c.done_on.is_some());
                let t = &mut self.tasks[i];
                if t.done_on.is_some() != done {
                    t.done_on = done.then_some(today);
                    t.doing = false;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
    }
    pub fn status(&self, today: Date) -> Status {
        let left = (self.count() - self.done()) as i64;
        if self.tasks.is_empty() {
            return match self.due {
                Some(d) if d < today => Status::Late(today.days() - d.days()),
                _ => Status::Empty,
            };
        }
        if left == 0 {
            return Status::Done;
        }
        if let Some(d) = self.due.filter(|d| *d < today) {
            return Status::Late(today.days() - d.days());
        }
        let lately = self.leaves().filter(|t| t.done_on.is_some_and(|d| today.days() - d.days() < PACE)).count() as i64;
        let ends = (lately > 0).then(|| today.add((left * PACE + lately - 1) / lately));
        match (self.due, ends) {
            (Some(due), Some(end)) if end > due => Status::Behind(Some(end)),
            // Not a single step lately, and more steps than days.
            (Some(due), None) if left > due.days() - today.days() + 1 => Status::Behind(None),
            (_, Some(end)) => Status::OnTrack(end),
            _ => Status::Open,
        }
    }
}

impl Plan {
    fn number(&mut self) -> u64 {
        self.last += 1;
        self.last
    }
    pub fn project(&self, id: u64) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }
    pub fn project_mut(&mut self, id: u64) -> Option<&mut Project> {
        self.projects.iter_mut().find(|p| p.id == id)
    }
    pub fn add_project(&mut self, name: &str, due: Option<Date>) -> u64 {
        let id = self.number();
        self.projects.push(Project { id, name: name.into(), due, ..Default::default() });
        id
    }
    pub fn add_task(&mut self, project: u64, title: &str, due: Option<Date>, after: Option<u64>) -> Option<u64> {
        let p = self.project(project)?;
        let after: Vec<u64> = after.filter(|a| p.task(*a).is_some()).into_iter().collect();
        let id = self.number();
        self.project_mut(project)?.tasks.push(Task { id, title: title.into(), due, after, ..Default::default() });
        Some(id)
    }
    /// A step that is part of another.
    pub fn add_part(&mut self, project: u64, parent: Option<u64>, title: &str, due: Option<Date>, today: Date) -> Option<u64> {
        let p = self.project(project)?;
        let parent = parent.filter(|a| p.task(*a).is_some());
        let id = self.number();
        let p = self.project_mut(project)?;
        p.tasks.push(Task { id, title: title.into(), due, parent, ..Default::default() });
        p.settle(today);
        Some(id)
    }
    /// Let `then` wait for `first`, or wait no more. Refused when it would go round in a circle.
    pub fn link(&mut self, project: u64, first: u64, then: u64) -> bool {
        let Some(p) = self.project_mut(project) else { return false };
        if first == then || p.task(first).is_none() {
            return false;
        }
        let circle = p.depends((first, true), (then, false));
        let Some(t) = p.tasks.iter_mut().find(|t| t.id == then) else { return false };
        if let Some(i) = t.after.iter().position(|a| *a == first) {
            t.after.remove(i);
        } else if circle {
            return false;
        } else {
            t.after.push(first);
        }
        true
    }
    /// Take a step and its parts out; those that waited for it now wait for what it waited for.
    pub fn remove_task(&mut self, project: u64, task: u64, today: Date) -> bool {
        let Some(p) = self.project_mut(project) else { return false };
        let Some(first) = p.task(task).map(|t| t.after.clone()) else { return false };
        let gone: Vec<u64> = p.tasks.iter().map(|t| t.id).filter(|&i| i == task || p.above(i).contains(&task)).collect();
        p.tasks.retain(|t| !gone.contains(&t.id));
        for t in &mut p.tasks {
            if t.after.iter().any(|a| gone.contains(a)) {
                t.after.retain(|a| !gone.contains(a));
                for a in first.iter().filter(|a| !gone.contains(a)) {
                    if !t.after.contains(a) {
                        t.after.push(*a);
                    }
                }
            }
        }
        p.settle(today);
        true
    }
    /// Done, or not after all: with everything that is part of it.
    pub fn finish(&mut self, project: u64, task: u64, done: bool, today: Date) -> bool {
        let Some(p) = self.project_mut(project) else { return false };
        if p.task(task).is_none() {
            return false;
        }
        let all: Vec<u64> = p.tasks.iter().map(|t| t.id).filter(|&i| i == task || p.above(i).contains(&task)).collect();
        for t in p.tasks.iter_mut().filter(|t| all.contains(&t.id)) {
            t.done_on = done.then(|| t.done_on.unwrap_or(today));
            t.doing &= !done;
        }
        p.settle(today);
        true
    }
    /// The notes on a project, or on one of its steps.
    pub fn note(&self, project: u64, task: Option<u64>) -> Option<&str> {
        let p = self.project(project)?;
        match task {
            Some(t) => p.task(t).map(|t| t.notes.as_str()),
            None => Some(&p.notes),
        }
    }
    /// `true` when that changed them.
    pub fn set_note(&mut self, project: u64, task: Option<u64>, text: &str) -> bool {
        let Some(p) = self.project_mut(project) else { return false };
        let to = match task {
            Some(id) => p.tasks.iter_mut().find(|t| t.id == id).map(|t| &mut t.notes),
            None => Some(&mut p.notes),
        };
        let Some(to) = to.filter(|to| *to != text) else { return false };
        *to = text.into();
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn three() -> (Plan, u64, [u64; 3]) {
        let mut p = Plan::default();
        let id = p.add_project("Ship it", None);
        let a = p.add_task(id, "a", None, None).unwrap();
        let b = p.add_task(id, "b", None, Some(a)).unwrap();
        let c = p.add_task(id, "c", None, Some(b)).unwrap();
        (p, id, [a, b, c])
    }

    #[test]
    fn steps_wait_for_each_other_but_never_in_a_circle() {
        let (mut p, id, [a, b, c]) = three();
        assert!(!p.link(id, c, a) && !p.link(id, a, a));
        let q = p.project(id).unwrap();
        assert_eq!((q.depths(), q.next().unwrap().id, q.needs(c, a)), (vec![0, 1, 2], a, true));
        // Without the middle one the last still comes after the first.
        assert!(p.remove_task(id, b, Date::new(2026, 12, 25)));
        assert_eq!(p.project(id).unwrap().task(c).unwrap().after, [a]);
    }

    #[test]
    fn how_it_stands() {
        let (mut p, id, [a, b, c]) = three();
        let today = Date::new(2026, 12, 1);
        let status = |p: &Plan| p.project(id).unwrap().status(today);
        assert_eq!(status(&p), Status::Open);
        p.project_mut(id).unwrap().due = Some(today.add(1));
        assert_eq!(status(&p), Status::Behind(None));
        p.finish(id, a, true, today);
        // One in two weeks: the two that are left take four.
        assert_eq!(status(&p), Status::Behind(Some(today.add(28))));
        p.project_mut(id).unwrap().due = Some(today.add(40));
        assert_eq!(status(&p), Status::OnTrack(today.add(28)));
        p.project_mut(id).unwrap().due = Some(today.add(-3));
        assert_eq!(status(&p), Status::Late(3));
        p.finish(id, b, true, today);
        p.finish(id, c, true, today);
        assert_eq!((status(&p), p.project(id).unwrap().progress()), (Status::Done, 1.0));
    }

    #[test]
    fn days_follow_each_other() {
        let today = Date::new(2026, 12, 25);
        let mut p = Plan::default();
        let id = p.add_project("x", None);
        let a = p.add_task(id, "a", None, None).unwrap();
        let b = p.add_task(id, "b", Some(today.add(9)), Some(a)).unwrap();
        let q = p.project_mut(id).unwrap();
        assert_eq!(q.timeline(today), vec![(today, today), (today.add(1), today.add(9))]);
        q.retime(a, 0, 2, today);
        q.retime(b, 0, -5, today);
        assert_eq!(q.timeline(today), vec![(today, today.add(2)), (today.add(3), today.add(4))]);
        // It cannot be moved to before what it waits for.
        q.retime(b, -9, 0, today);
        assert_eq!(q.timeline(today)[1], (today.add(3), today.add(4)));
    }
    #[test]
    fn parts_add_up() {
        let today = Date::new(2026, 12, 25);
        let mut p = Plan::default();
        let id = p.add_project("x", None);
        let big = p.add_task(id, "big", None, None).unwrap();
        let after = p.add_task(id, "after", None, Some(big)).unwrap();
        let a = p.add_part(id, Some(big), "a", None, today).unwrap();
        let b = p.add_part(id, Some(big), "b", None, today).unwrap();
        // A part cannot wait for the whole it belongs to, nor for what comes after that.
        assert!(!p.link(id, big, a) && !p.link(id, after, a) && p.link(id, a, b));
        let q = p.project(id).unwrap();
        assert_eq!((q.count(), q.part(big), q.next().map(|t| t.id)), (3, (0, 2), Some(a)));
        assert_eq!(q.schedule(), vec![(0, 2), (2, 3), (0, 1), (1, 2)]);
        p.finish(id, big, true, today);
        assert_eq!(p.project(id).unwrap().done(), 2);
        p.finish(id, a, false, today);
        assert!(p.project(id).unwrap().task(big).unwrap().done_on.is_none());
        p.remove_task(id, big, today);
        let q = p.project(id).unwrap();
        assert_eq!((q.tasks.len(), q.task(after).unwrap().after.len()), (1, 0));
    }
}