//! The one small language of the commands. After the word of a command comes a title, and after it,
//! in any order, each begun by its mark: `- ` what it is, `>` when, `^` the project it belongs to.
//! Files are named with `#` in the search bar itself.
//!
//! `/np Essay - two thousand words on TCP > 1 feb to 20 feb`
//! `/nt Buy cable - the short one > friday ^Essay`
//! `/r Call Sam > tomorrow 5pm every week`
use crate::date::Date;
use crate::remind::{self, Repeat, Wish};
use crate::{persian, quickadd};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub title: String,
    pub about: String,
    pub when: String,
    pub project: String,
}

/// `timed` for the commands that have a time: elsewhere a `>` is only a sign.
pub fn line(text: &str, timed: bool) -> Line {
    let mut out = Line::default();
    let mut part = 0;
    for word in text.split_whitespace() {
        let word = match word {
            "-" | "–" | "—" if part != 1 => {
                part = 1;
                continue;
            }
            w if timed && w.starts_with('>') => {
                part = 2;
                &w[1..]
            }
            w if w.len() > 1 && w.starts_with('^') => {
                part = 3;
                &w[1..]
            }
            w => w,
        };
        if word.is_empty() {
            continue;
        }
        let to = match part {
            0 => &mut out.title,
            1 => &mut out.about,
            2 => &mut out.when,
            _ => &mut out.project,
        };
        if !to.is_empty() {
            to.push(' ');
        }
        to.push_str(word);
    }
    out
}

/// What follows a `>`: one day, or from a day to a day, maybe with a time of day.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct When {
    pub start: Option<Date>,
    pub end: Option<Date>,
    /// Minutes after midnight.
    pub minutes: Option<i64>,
}

const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

fn month(word: &str) -> Option<u32> {
    let w = word.get(..3)?;
    let full = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    MONTHS.iter().position(|m| *m == w).filter(|i| full[*i].starts_with(word) || word == "sept").map(|i| i as u32 + 1)
}

/// "3w", "10 days", "2 months": so many days.
fn length(words: &[&str]) -> Option<i64> {
    let joined = words.join("");
    let cut = joined.find(|c: char| !c.is_ascii_digit())?;
    let n: i64 = joined[..cut].parse().ok()?;
    let days = match &joined[cut..] {
        "d" | "day" | "days" => 1,
        "w" | "week" | "weeks" => 7,
        "mo" | "month" | "months" => 30,
        _ => return None,
    };
    (1..=1000).contains(&n).then(|| n * days)
}

/// One side of a range: a day and maybe a time. `None` where a word is not understood.
fn point(words: &[&str], today: Date) -> Option<(Option<Date>, Option<i64>)> {
    let (mut day, mut minutes) = (None, None);
    let mut i = 0;
    while i < words.len() {
        let w = words[i];
        i += 1;
        let number = |s: &str| s.trim_end_matches(|c: char| c.is_alphabetic()).parse::<u32>().ok().filter(|d| (1..=31).contains(d));
        // A day of a month, in this year or, when that has passed, the next.
        let of = |d: u32, m: u32| {
            let y = if (m, d) < (u32::from(today.m), u32::from(today.d)) { today.y + 1 } else { today.y };
            Date::parse(&format!("{y}-{m:02}-{d:02}"))
        };
        let next = words.get(i).copied().unwrap_or("");
        if let Some(d) = Date::parse(w).filter(|_| w.len() == 10) {
            day = Some(d);
        } else if let Some((d, m)) = number(w).zip(month(next)) {
            day = Some(of(d, m)?);
            i += 1;
        } else if let Some((m, d)) = month(w).zip(number(next)) {
            day = Some(of(d, m)?);
            i += 1;
        } else if matches!(w, "at" | "on" | "the") {
        } else {
            // Words of days and times as anywhere else.
            let next = if matches!(next, "am" | "pm") {
                i += 1;
                next
            } else {
                ""
            };
            let e = quickadd::parse(&format!("x {w}{next}"), today)?;
            if e.title != "x" {
                return None;
            }
            if e.minutes.is_some() {
                minutes = e.minutes;
            } else {
                day = Some(e.day);
            }
        }
    }
    Some((day, minutes))
}

pub fn when(text: &str, today: Date) -> Option<When> {
    let text = persian::dates(text).to_lowercase().replace("..", " to ").replace(',', " ");
    let mut words: Vec<&str> = text.split_whitespace().collect();
    if matches!(words.first(), Some(&"from" | &"in" | &"for" | &"until" | &"by")) {
        words.remove(0);
    }
    if words.is_empty() {
        return None;
    }
    if let Some(n) = length(&words) {
        return Some(When { start: Some(today), end: Some(today.add(n)), minutes: None });
    }
    if let Some(i) = words.iter().position(|w| matches!(*w, "to" | "until" | "-")) {
        let (from, _) = point(&words[..i], today)?;
        let from = from?;
        // "1 feb to 3 weeks" is that long from the first day; a second day is counted from it too.
        let end = match length(&words[i + 1..]) {
            Some(n) => from.add(n),
            None => point(&words[i + 1..], from)?.0?,
        };
        return Some(When { start: Some(from), end: Some(end), minutes: None });
    }
    let (day, minutes) = point(&words, today)?;
    Some(When { start: None, end: day, minutes })
}

/// The reminder a line asks for. Without a `>` the time is looked for among its words.
pub fn reminder(text: &str, now: i64) -> Option<Wish> {
    let l = line(text, true);
    let about = if l.about.is_empty() { String::new() } else { format!(" - {}", l.about) };
    if l.when.is_empty() {
        return remind::wish(text, now);
    }
    let mut when_words = l.when.to_lowercase();
    let mut repeat = Repeat::Never;
    for (word, r) in [("every day", Repeat::Daily), ("every week", Repeat::Weekly), ("every month", Repeat::Monthly), ("daily", Repeat::Daily), ("weekly", Repeat::Weekly), ("monthly", Repeat::Monthly)] {
        if when_words.contains(word) {
            (when_words, repeat) = (when_words.replace(word, ""), r);
        }
    }
    let title = format!("{}{about}", l.title);
    if title.is_empty() {
        return None;
    }
    let today = Date::of(now);
    match when(&when_words, today) {
        Some(When { end: Some(d), minutes, start: None }) if d != today => Some(Wish { title, at: d.at(minutes.unwrap_or(9 * 60)), repeat }),
        // "in 2 hours", "5pm", or nothing but how often: as the reminders read it.
        _ => remind::wish(&format!("x {when_words}"), now).map(|w| Wish { title, at: w.at, repeat }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_lines() {
        let l = line("Essay - two pages > 1 feb to 20 feb ^My work", true);
        assert_eq!((l.title.as_str(), l.about.as_str(), l.when.as_str(), l.project.as_str()), ("Essay", "two pages", "1 feb to 20 feb", "My work"));
        let l = line("Essay > friday - two pages", true);
        assert_eq!((l.about.as_str(), l.when.as_str()), ("two pages", "friday"));
        assert_eq!(line("if a > b - then", false).title, "if a > b");
        assert_eq!(line("self-made", true).title, "self-made");
    }
    #[test]
    fn reads_times() {
        let t = Date::new(2026, 12, 24); // Thursday
        let w = |s: &str| when(s, t).map(|w| (w.start, w.end, w.minutes));
        let jan = |d| Some(Date::new(2027, 1, d));
        assert_eq!(w("3 weeks"), Some((Some(t), Some(t.add(21)), None)));
        assert_eq!(w("3w"), w("3 weeks"));
        assert_eq!(w("2 jan to 20 jan"), Some((jan(2), jan(20), None)));
        assert_eq!(w("jan 2..jan 20"), w("2 jan to 20 jan"));
        assert_eq!(w("2027-01-05"), Some((None, jan(5), None)));
        assert_eq!(w("tomorrow 5pm"), Some((None, Some(t.add(1)), Some(17 * 60))));
        assert_eq!(w("today to 10 days"), Some((Some(t), Some(t.add(10)), None)));
        assert_eq!(w("sometime"), None);
        assert_eq!(w("market"), None);
    }
    #[test]
    fn reminds() {
        let now = Date::new(2026, 12, 24).at(10 * 60);
        let r = |s: &str| reminder(s, now).map(|w| (w.title, w.at - now, w.repeat));
        assert_eq!(r("Call Sam > in 2 hours"), Some(("Call Sam".into(), 7200, Repeat::Never)));
        assert_eq!(r("Call Sam > 11:00 every day"), Some(("Call Sam".into(), 3600, Repeat::Daily)));
        assert_eq!(r("Pay - rent > 2 jan").map(|x| x.0), Some("Pay - rent".into()));
    }
}
