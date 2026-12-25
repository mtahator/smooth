//! What the user is doing and for how long: one thing at a time, started, paused and stopped, and
//! what that adds up to by day and by tag. Times are local, in seconds.
use crate::date::{clock, minutes, Date, DAY};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Work {
    pub id: u64,
    pub name: String,
    pub tag: String,
    /// When it was worked on; the last one has no end while it runs.
    pub spans: Vec<(i64, Option<i64>)>,
    pub done: bool,
    pub notes: Vec<(i64, String)>,
}

impl Work {
    pub fn running(&self) -> bool {
        self.spans.last().is_some_and(|s| s.1.is_none())
    }
    /// The seconds of it that lie in `from..to`.
    pub fn within(&self, from: i64, to: i64, now: i64) -> i64 {
        self.spans.iter().map(|&(a, b)| (b.unwrap_or(now).min(to) - a.max(from)).max(0)).sum()
    }
    pub fn seconds(&self, now: i64) -> i64 {
        self.within(i64::MIN / 2, i64::MAX / 2, now)
    }
    pub fn started(&self) -> i64 {
        self.spans.first().map_or(0, |s| s.0)
    }
    pub fn last(&self, now: i64) -> i64 {
        self.spans.last().map_or(0, |s| s.1.unwrap_or(now))
    }
}

/// What happens by itself when a set time comes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Then {
    /// The break is over.
    Resume,
    Stop,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    pub works: Vec<Work>,
    pub until: Option<(i64, Then)>,
}

impl Track {
    /// The one that is running or paused.
    pub fn active(&self) -> Option<&Work> {
        self.works.iter().find(|w| !w.done)
    }
    fn active_mut(&mut self) -> Option<&mut Work> {
        self.works.iter_mut().find(|w| !w.done)
    }
    pub fn work(&self, id: u64) -> Option<&Work> {
        self.works.iter().find(|w| w.id == id)
    }
    /// Start something new, `name #tag`, ending what went on before. `None` if there is no name.
    pub fn start(&mut self, text: &str, now: i64) -> Option<u64> {
        let (tags, words): (Vec<&str>, Vec<&str>) = text.split_whitespace().partition(|w| w.len() > 1 && w.starts_with('#'));
        let tag = tags.first().map(|t| t[1..].to_string()).unwrap_or_default();
        let name = if words.is_empty() { tag.clone() } else { words.join(" ") };
        if name.is_empty() {
            return None;
        }
        self.stop(now);
        let id = self.works.iter().map(|w| w.id).max().unwrap_or(0) + 1;
        self.works.push(Work { id, name, tag, spans: vec![(now, None)], ..Default::default() });
        Some(id)
    }
    pub fn pause(&mut self, now: i64) -> bool {
        self.until = None;
        match self.active_mut().and_then(|w| w.spans.last_mut()).filter(|s| s.1.is_none()) {
            Some(s) => {
                s.1 = Some(now.max(s.0));
                true
            }
            None => false,
        }
    }
    pub fn resume(&mut self, now: i64) -> bool {
        self.until = None;
        match self.active_mut().filter(|w| !w.running()) {
            Some(w) => {
                w.spans.push((now, None));
                true
            }
            None => false,
        }
    }
    pub fn stop(&mut self, now: i64) -> bool {
        self.pause(now);
        match self.active_mut() {
            Some(w) => {
                w.done = true;
                true
            }
            None => false,
        }
    }
    /// Go on with something that was stopped.
    pub fn again(&mut self, id: u64, now: i64) -> bool {
        if self.active().is_some_and(|w| w.id == id) {
            return self.resume(now);
        }
        if self.work(id).is_none() {
            return false;
        }
        self.stop(now);
        let Some(w) = self.works.iter_mut().find(|w| w.id == id) else { return false };
        w.done = false;
        w.spans.push((now, None));
        true
    }
    pub fn delete(&mut self, id: u64) {
        if self.active().is_some_and(|w| w.id == id) {
            self.until = None;
        }
        self.works.retain(|w| w.id != id);
    }
    pub fn note(&mut self, text: &str, now: i64) -> bool {
        match self.active_mut().filter(|_| !text.trim().is_empty()) {
            Some(w) => {
                w.notes.push((now, text.trim().to_string()));
                true
            }
            None => false,
        }
    }
    /// What was due by `now` is done; the answer says whether anything changed.
    pub fn tick(&mut self, now: i64) -> bool {
        let Some((at, then)) = self.until.filter(|u| now >= u.0) else { return false };
        self.until = None;
        match then {
            // Waking up long after, the break did not end in work that was never done.
            Then::Resume => self.resume(if now - at < 300 { at } else { now }),
            Then::Stop => self.stop(at),
        }
    }
    pub fn total(&self, from: Date, days: i64, now: i64) -> i64 {
        let a = from.days() * DAY;
        self.works.iter().map(|w| w.within(a, a + days * DAY, now)).sum()
    }
    /// The time of every tag in these days, the most first.
    pub fn tags(&self, from: Date, days: i64, now: i64) -> Vec<(&str, i64)> {
        let a = from.days() * DAY;
        let mut all: Vec<(&str, i64)> = vec![];
        for w in &self.works {
            let s = w.within(a, a + days * DAY, now);
            if s == 0 {
                continue;
            }
            match all.iter_mut().find(|x| x.0 == w.tag) {
                Some(x) => x.1 += s,
                None => all.push((&w.tag, s)),
            }
        }
        all.sort_by_key(|x| -x.1);
        all
    }
    /// The stretches of one day, in seconds since it began, and whose they are.
    pub fn day(&self, day: Date, now: i64) -> Vec<(i64, i64, &Work)> {
        let a = day.days() * DAY;
        let mut all: Vec<_> = self
            .works
            .iter()
            .flat_map(|w| w.spans.iter().map(move |&(x, y)| ((x - a).max(0), (y.unwrap_or(now) - a).min(DAY), w)))
            .filter(|s| s.1 > s.0)
            .collect();
        all.sort_by_key(|s| s.0);
        all
    }
    /// A table of everything, a line per stretch, with both calendars.
    pub fn csv(&self, now: i64) -> String {
        let quoted = |s: &str| {
            // A cell that starts like a formula would be run by a spreadsheet.
            let safe = if s.starts_with(['=', '+', '-', '@']) { "'" } else { "" };
            format!("\"{safe}{}\"", s.replace('"', "\"\""))
        };
        let mut out = String::from("\u{feff}id,task,tag,date,solar_hijri,start,end,minutes\r\n");
        for w in &self.works {
            for &(a, b) in &w.spans {
                let day = Date::of(a);
                let (jy, jm, jd) = solar_hijri(day);
                let end = b.unwrap_or(now);
                out += &format!("{},{},{},{},{jy:04}-{jm:02}-{jd:02},{},{},{}\r\n", w.id, quoted(&w.name), quoted(&w.tag), day.key(), clock(minutes(a), true), clock(minutes(end), true), (end - a) / 60);
            }
        }
        out
    }
}

/// The date in the Solar Hijri calendar.
pub fn solar_hijri(d: Date) -> (i32, u32, u32) {
    let before = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let (gy, gm) = (d.y as i64, d.m as usize);
    let y2 = if gm > 2 { gy + 1 } else { gy };
    let mut days = 355_666 + 365 * gy + (y2 + 3) / 4 - (y2 + 99) / 100 + (y2 + 399) / 400 + d.d as i64 + before[gm.clamp(1, 12) - 1];
    let mut jy = -1595 + 33 * (days / 12053);
    days %= 12053;
    jy += 4 * (days / 1461);
    days %= 1461;
    if days > 365 {
        jy += (days - 1) / 365;
        days = (days - 1) % 365;
    }
    let (m, day) = if days < 186 { (1 + days / 31, 1 + days % 31) } else { (7 + (days - 186) / 30, 1 + (days - 186) % 30) };
    (jy as i32, m as u32, day as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_is_counted() {
        let day = Date::new(2026, 5, 14);
        let t0 = day.at(9 * 60);
        let mut t = Track::default();
        assert_eq!(t.start("  ", t0), None);
        let a = t.start("Write the report #office", t0).unwrap();
        assert!(t.pause(t0 + 600) && !t.pause(t0 + 700) && t.resume(t0 + 900));
        let b = t.start("#home", t0 + 1200).unwrap();
        assert_eq!((t.work(a).unwrap().seconds(t0 + 5000), t.work(b).unwrap().name.as_str()), (900, "home"));
        assert_eq!(t.tags(day, 1, t0 + 1500), vec![("office", 900), ("home", 300)]);
        t.until = Some((t0 + 1800, Then::Stop));
        assert!(!t.tick(t0 + 1700) && t.tick(t0 + 9000));
        assert!(t.active().is_none());
        assert_eq!(t.total(day, 1, t0 + 9000), 1500);
        assert!(t.again(a, t0 + 9000) && t.active().unwrap().id == a);
        assert!(t.csv(t0 + 9060).contains("\"Write the report\",\"office\",2026-05-14,1405-02-24,9:00,9:10,10"));
    }
    #[test]
    fn the_other_calendar() {
        assert_eq!(solar_hijri(Date::new(2026, 3, 21)), (1405, 1, 1));
        assert_eq!(solar_hijri(Date::new(2025, 3, 20)), (1403, 12, 30));
    }
}
