//! What can be told to the search bar: `/np name friday - what it is`, `/t 25 tea`,
//! `/r call Sam tomorrow`, `/ask question`. A command begins with `/`, so plain text is always
//! a search or a sum. The commands are English; Persian words are understood too.
use crate::{persian, quickadd};

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// A new project: its name, maybe with a day.
    Project(String),
    /// A project to be planned from a description, by the assistant.
    Plan(String),
    Timer { secs: i64, label: String },
    TimerStop,
    TimerPause,
    Task(String),
    Reminder(String),
    Note(String),
    Ask(String),
    /// A plain sentence, for the assistant to turn into commands.
    Do(String),
    /// The locked folder, and what to find in it.
    Vault(String),
    Help,
}

const PROJECT: &[&str] = &["np", "project", "پروژه"];
const PLAN: &[&str] = &["plan", "برنامه", "طرح"];
const TIMER: &[&str] = &["t", "timer", "تایمر", "minutnik"];
const TASK: &[&str] = &["nt", "task", "todo", "تسک", "کار"];
const REMIND: &[&str] = &["r", "remind", "reminder", "یادآور", "یاداور"];
const NOTE: &[&str] = &["n", "note", "نوت", "یادداشت"];
const ASK: &[&str] = &["ask", "?", "؟", "بپرس"];
const DO: &[&str] = &["do", "ai", "بکن"];
const VAULT: &[&str] = &["v", "vault", "گاوصندوق"];

/// A name, and what was written about it after a dash.
pub fn described(text: &str) -> (&str, &str) {
    let cut = [" - ", " – ", " — "].iter().filter_map(|d| text.find(d).map(|i| (i, d.len()))).min();
    cut.map_or((text.trim(), ""), |(i, n)| (text[..i].trim(), text[i + n..].trim()))
}

/// The words of a duration as letters: "۱ ساعت و ۳۰ دقیقه" is "1h 30m".
fn span(word: &str) -> &str {
    match word {
        "ساعت" => "h",
        "دقیقه" => "m",
        "ثانیه" => "s",
        "و" | "and" => "",
        w => w,
    }
}

/// The longest beginning that reads as a length of time, and what is left as its name.
fn timer(rest: &str) -> Option<Command> {
    // `/t Study > 25m` as in the other commands.
    let l = crate::lang::line(rest, true);
    if !l.when.is_empty() {
        return quickadd::duration(&l.when).map(|secs| Command::Timer { secs, label: l.title });
    }
    let words: Vec<&str> = rest.split_whitespace().collect();
    let plain: Vec<String> = words.iter().map(|w| persian::fold(w)).collect();
    for n in (1..=words.len()).rev() {
        let time: Vec<&str> = plain[..n].iter().map(|w| span(w)).filter(|w| !w.is_empty()).collect();
        // "25 دقیقه" is one length, and so is "1h 30m".
        let time = time.join(" ");
        if let Some(secs) = quickadd::duration(&time) {
            if n > 0 && !matches!(plain[n - 1].as_str(), "و" | "and") {
                return Some(Command::Timer { secs, label: words[n..].join(" ") });
            }
        }
    }
    None
}

pub fn parse(query: &str) -> Option<Command> {
    let q = query.trim();
    let q = q.strip_prefix('/')?;
    if q.is_empty() {
        return Some(Command::Help);
    }
    let (word, rest) = q.split_once(char::is_whitespace).unwrap_or((q, ""));
    // Opened by its word alone, too.
    if VAULT.contains(&persian::fold(word).to_lowercase().as_str()) {
        return Some(Command::Vault(rest.trim().to_string()));
    }
    let (first, rest) = q.split_once(char::is_whitespace)?;
    let (mut first, mut rest) = (persian::fold(first).to_lowercase(), rest.trim());
    // "یادم بنداز …"
    if first == "یادم" {
        if let Some((w, after)) = rest.split_once(char::is_whitespace) {
            if ["بنداز", "بینداز", "باشه"].contains(&w) {
                (first, rest) = ("r".into(), after.trim());
            }
        }
    }
    if rest.is_empty() {
        return None;
    }
    let is = |list: &[&str]| list.contains(&first.as_str());
    let text = rest.to_string();
    if is(PROJECT) {
        Some(Command::Project(text))
    } else if is(PLAN) {
        Some(Command::Plan(text))
    } else if is(TIMER) {
        match persian::fold(rest).to_lowercase().as_str() {
            "stop" | "cancel" | "توقف" | "لغو" | "قطع" => Some(Command::TimerStop),
            "pause" | "resume" | "مکث" | "ادامه" => Some(Command::TimerPause),
            _ => timer(rest),
        }
    } else if is(TASK) {
        Some(Command::Task(text))
    } else if is(REMIND) {
        Some(Command::Reminder(text))
    } else if is(NOTE) {
        Some(Command::Note(text))
    } else if is(ASK) {
        Some(Command::Ask(text))
    } else if is(DO) {
        Some(Command::Do(text))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_commands() {
        let t = |secs, label: &str| Some(Command::Timer { secs, label: label.into() });
        assert_eq!(parse("/t 25"), t(1500, ""));
        assert_eq!(parse("/t 25 مطالعه"), t(1500, "مطالعه"));
        assert_eq!(parse("/t 1h 30m deep work"), t(5400, "deep work"));
        assert_eq!(parse("/t 1:30"), t(90, ""));
        assert_eq!(parse("/تایمر ۱ ساعت و ۳۰ دقیقه"), t(5400, ""));
        assert_eq!(parse("/timer 90s"), t(90, ""));
        assert_eq!(parse("/t stop"), Some(Command::TimerStop));
        assert_eq!(parse("/تایمر توقف"), Some(Command::TimerStop));
        assert_eq!(parse("/np بازار تا جمعه"), Some(Command::Project("بازار تا جمعه".into())));
        assert_eq!(parse("/تسک خرید نان"), Some(Command::Task("خرید نان".into())));
        assert_eq!(parse("/یادم بنداز فردا زنگ بزنم"), Some(Command::Reminder("فردا زنگ بزنم".into())));
        assert_eq!(parse("/n ایده"), Some(Command::Note("ایده".into())));
        assert_eq!(parse("/؟ هوا چطوره"), Some(Command::Ask("هوا چطوره".into())));
        assert_eq!(parse("/"), Some(Command::Help));
        for plain in ["notepad", "/t", "/task manager x", "r2d2", "/t abc"] {
            assert!(!matches!(parse(plain), Some(Command::Timer { .. } | Command::Note(_) | Command::Reminder(_))), "{plain}");
        }
        assert_eq!(parse("/v"), Some(Command::Vault(String::new())));
        assert_eq!(parse("/vault open ai"), Some(Command::Vault("open ai".into())));
        // Without the sign it is only something to search for.
        for plain in ["t 25", "np bazar", "n idea", "? why", "why??"] {
            assert_eq!(parse(plain), None, "{plain}");
        }
        assert_eq!(described("Coursework friday - essay and slides"), ("Coursework friday", "essay and slides"));
        assert_eq!(described("well-known"), ("well-known", ""));
    }
}
