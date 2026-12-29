//! Reminders: something to be told at a time, once or again and again. Times are local seconds.
use crate::date::{Date, DAY};
use crate::{persian, quickadd};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Repeat {
    #[default]
    Never,
    Daily,
    Weekly,
    Monthly,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reminder {
    pub id: u64,
    pub title: String,
    pub at: i64,
    pub repeat: Repeat,
    pub done: bool,
    /// It has rung and waits to be ticked or put off.
    pub rang: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reminders {
    pub items: Vec<Reminder>,
    pub last: u64,
}

/// What a sentence asks for: "call Sam in 10 minutes", "دندانپزشک فردا ساعت ۵".
#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    pub title: String,
    pub at: i64,
    pub repeat: Repeat,
}

fn seconds_of(word: &str) -> Option<i64> {
    Some(match word {
        "s" | "sec" | "seconds" | "second" | "ثانیه" => 1,
        "m" | "min" | "mins" | "minute" | "minutes" | "دقیقه" => 60,
        "h" | "hr" | "hour" | "hours" | "ساعت" => 3600,
        "day" | "days" | "روز" => DAY,
        "week" | "weeks" | "هفته" => 7 * DAY,
        _ => return None,
    })
}

/// "in 10 minutes", "۲ ساعت دیگه", "بعد از نیم ساعت": how long from now, and the words that said it.
fn after(words: &[String]) -> Option<(i64, std::ops::Range<usize>)> {
    let at = |i: usize| words.get(i).map_or("", String::as_str);
    for i in 0..words.len() {
        // Where the number stands, and the word before it that belongs to the phrase.
        let (start, lead) = match at(i) {
            "in" | "after" => (i, 1),
            "بعد" if at(i + 1) == "از" => (i, 2),
            _ => (i, 0),
        };
        let j = i + lead;
        let (n, unit_at) = match at(j) {
            "نیم" => (0.5, j + 1),
            "یک" | "یه" => (1.0, j + 1),
            w => match w.parse::<f64>() {
                Ok(n) => (n, j + 1),
                // "10m" in one word.
                Err(_) => {
                    let cut = w.find(|c: char| !c.is_ascii_digit()).unwrap_or(0);
                    match (w[..cut].parse::<f64>(), seconds_of(&w[cut..])) {
                        (Ok(n), Some(k)) if lead > 0 => return Some(((n * k as f64) as i64, start..j + 1)),
                        _ => continue,
                    }
                }
            },
        };
        let Some(k) = seconds_of(at(unit_at)) else { continue };
        let mut end = unit_at + 1;
        let trail = matches!(at(end), "دیگه" | "دیگر" | "بعد" | "later");
        if trail {
            end += 1;
        }
        if lead == 0 && !trail {
            continue;
        }
        let secs = (n * k as f64) as i64;
        if !(1..=DAY * 366).contains(&secs) {
            continue;
        }
        return Some((secs, start..end));
    }
    None
}

pub fn wish(text: &str, now: i64) -> Option<Wish> {
    let mut words: Vec<String> = text.split_whitespace().map(str::to_string).collect();
    let mut repeat = Repeat::Never;
    let mut i = 0;
    while i + 1 < words.len() {
        let (a, b) = (persian::fold(&words[i]).to_lowercase(), persian::fold(&words[i + 1]).to_lowercase());
        let found = match (a.as_str(), b.as_str()) {
            ("every", "day") | ("هر", "روز") => Some(Repeat::Daily),
            ("every", "week") | ("هر", "هفته") => Some(Repeat::Weekly),
            ("every", "month") | ("هر", "ماه") => Some(Repeat::Monthly),
            _ => None,
        };
        match found {
            Some(r) => {
                repeat = r;
                words.drain(i..i + 2);
            }
            None => i += 1,
        }
    }
    let plain: Vec<String> = words.iter().map(|w| persian::fold(w).to_lowercase()).collect();
    if let Some((secs, range)) = after(&plain) {
        words.drain(range);
        let title = words.join(" ");
        return (!title.is_empty()).then_some(Wish { title, at: now + secs, repeat });
    }
    let today = Date::of(now);
    let e = quickadd::parse(&words.join(" "), today)?;
    let at = match e.minutes {
        Some(m) => {
            let mut at = e.day.at(m);
            if e.day == today && at <= now {
                // "at 5" said in the afternoon is five o'clock still to come, else tomorrow's.
                at = if m < 12 * 60 && at + DAY / 2 > now { at + DAY / 2 } else { at + DAY };
            }
            at
        }
        None if e.day != today => e.day.at(9 * 60),
        None => now + 3600,
    };
    Some(Wish { title: e.title, at, repeat })
}

impl Reminders {
    pub fn add(&mut self, w: Wish) -> u64 {
        self.last += 1;
        self.items.push(Reminder { id: self.last, title: w.title, at: w.at, repeat: w.repeat, done: false, rang: false });
        self.last
    }
    fn get(&mut self, id: u64) -> Option<&mut Reminder> {
        self.items.iter_mut().find(|r| r.id == id)
    }
    pub fn remove(&mut self, id: u64) {
        self.items.retain(|r| r.id != id);
    }
    pub fn toggle(&mut self, id: u64) {
        if let Some(r) = self.get(id) {
            r.done = !r.done;
        }
    }
    /// Again in so many seconds.
    pub fn snooze(&mut self, id: u64, secs: i64, now: i64) {
        if let Some(r) = self.get(id) {
            (r.at, r.done, r.rang) = (now + secs, false, false);
        }
    }
    /// Those whose time has come: each is told once. One that repeats moves on to its next time.
    pub fn due(&mut self, now: i64) -> Vec<(u64, String)> {
        let mut out = vec![];
        for r in &mut self.items {
            if r.done || r.rang || r.at > now {
                continue;
            }
            out.push((r.id, r.title.clone()));
            match r.repeat {
                Repeat::Never => r.rang = true,
                Repeat::Daily => r.at += ((now - r.at) / DAY + 1) * DAY,
                Repeat::Weekly => r.at += ((now - r.at) / (7 * DAY) + 1) * 7 * DAY,
                Repeat::Monthly => {
                    let (first, time) = (Date::of(r.at), r.at.rem_euclid(DAY));
                    let mut n = 1;
                    while first.add_months(n).days() * DAY + time <= now {
                        n += 1;
                    }
                    r.at = first.add_months(n).days() * DAY + time;
                }
            }
        }
        out
    }
    /// Still to be done first, by time; the done ones after them, the latest first.
    pub fn listed(&self) -> Vec<&Reminder> {
        let mut v: Vec<&Reminder> = self.items.iter().collect();
        v.sort_by_key(|r| (r.done, if r.done { -r.at } else { r.at }, r.id));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn now() -> i64 {
        Date::new(2026, 12, 24).at(14 * 60)
    }
    #[test]
    fn understands_when() {
        let n = now();
        let w = |s: &str| wish(s, n).map(|w| (w.title, w.at - n));
        assert_eq!(w("call Sam in 10 minutes"), Some(("call Sam".into(), 600)));
        assert_eq!(w("چای ۵ دقیقه دیگه"), Some(("چای".into(), 300)));
        assert_eq!(w("بعد از نیم ساعت استراحت"), Some(("استراحت".into(), 1800)));
        assert_eq!(w("stretch in 2h"), Some(("stretch".into(), 7200)));
        assert_eq!(w("جلسه ساعت ۵"), Some(("جلسه".into(), 3 * 3600)));
        assert_eq!(w("دندانپزشک فردا ساعت ۵ عصر"), Some(("دندانپزشک".into(), 27 * 3600)));
        assert_eq!(w("pay rent friday"), Some(("pay rent".into(), 19 * 3600)));
        assert_eq!(w("water"), Some(("water".into(), 3600)));
        assert_eq!(wish("هر روز ساعت ۹ صبح ورزش", n).map(|w| (w.title, w.repeat)), Some(("ورزش".into(), Repeat::Daily)));
    }
    #[test]
    fn rings_once_and_repeats() {
        let n = now();
        let mut r = Reminders::default();
        let once = r.add(Wish { title: "a".into(), at: n, repeat: Repeat::Never });
        r.add(Wish { title: "b".into(), at: n - 3 * DAY, repeat: Repeat::Daily });
        assert_eq!(r.due(n).len(), 2);
        assert!(r.due(n + 60).is_empty());
        assert_eq!(r.items[1].at, n + DAY);
        r.snooze(once, 600, n);
        assert_eq!(r.due(n + 600), [(once, "a".to_string())]);
    }
}
