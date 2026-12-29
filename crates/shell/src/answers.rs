//! What the search answers by itself: sums, units, money, times, equations, commands, and what
//! the user has written down. Also the files offered after a `#`.
use crate::state::*;
use crate::ui::g;
use smooth_core::command::{self, Command};
use smooth_core::date::{exact, Date};
use smooth_core::i18n::tr;
use smooth_core::lang;
use smooth_core::{city, graph, money, quickadd, search, units};
use smooth_platform::folders;

pub fn hit(title: &str, sub: &str, glyph: char, kind: &'static str, act: Act, score: i32) -> Hit {
    Hit { title: title.into(), sub: sub.into(), icon: IconRef::Glyph(glyph), act, kind, more: vec![], score }
}

/// The file being named after a `#`, and what was typed before it. `@` is kept for agents.
pub fn attaching(query: &str) -> Option<(&str, &str)> {
    let i = query.rfind('#')?;
    let before = &query[..i];
    // Not the `#` of "C#".
    (before.is_empty() || before.ends_with(' ')).then(|| (before, &query[i + 1..]))
}

/// Whether files are being offered: a `#` with no file by that name, as before a tag, is only text.
pub fn offering(st: &State, query: &str) -> bool {
    attaching(query).is_some_and(|(_, f)| f.trim().is_empty() || !files_for(st, f).is_empty())
}

fn file_name(path: &str) -> &str {
    path.trim_end_matches('\\').rsplit('\\').next().unwrap_or(path)
}

fn offered(path: &str, score: i32) -> Hit {
    let mut h = hit(file_name(path), path, g::FILE, tr("Attach"), Act::Tool(Tool::Attach(path.to_string())), score);
    h.icon = IconRef::File(path.to_string());
    h.more = vec![(g::FULL, tr("Open"), Act::Url(path.to_string())), (g::FOLDER, tr("Show in folder"), Act::Reveal(path.to_string()))];
    h
}

/// What is typed after the `#` as a path: the folder, ending in `\`, and the beginning of the name in it.
/// `~` is the user's own folder, from which one that begins with no disk is meant too.
fn typed_path(f: &str, home: &str) -> Option<(String, String)> {
    let mut f = f.replace('/', "\\");
    let disk = f.get(1..2) == Some(":");
    if f == "~" || (disk && f.len() == 2) {
        f.push('\\');
    }
    let (dir, rest) = f.rsplit_once('\\')?;
    let dir = match dir.strip_prefix('~') {
        Some(under) => format!("{home}{under}\\"),
        None if disk || dir.starts_with('\\') => format!("{dir}\\"),
        None => format!("{home}\\{dir}\\"),
    };
    Some((dir, rest.to_string()))
}

/// A folder to go on into.
fn folder(path: &str, score: i32) -> Hit {
    let dir = format!("{}\\", path.trim_end_matches('\\'));
    let mut h = hit(&format!("{}\\", file_name(path)), &dir, g::FOLDER, tr("Folder"), Act::Tool(Tool::Complete(dir.clone())), score);
    h.more = vec![(g::FOLDER, tr("Show in folder"), Act::Reveal(path.to_string()))];
    h
}

/// The folders of `dir` and then its files, those beginning with `rest` before those only holding it.
fn listing(dir: &str, rest: &str, max: usize) -> Vec<Hit> {
    let rest = rest.to_lowercase();
    let mut found: Vec<(bool, bool, String, String)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            let name = f.file_name().to_string_lossy().to_lowercase();
            let hidden = (name.starts_with('.') || name.starts_with('$')) && !rest.starts_with(['.', '$']);
            (!hidden && name.contains(&rest)).then(|| {
                let path = f.path();
                (!path.is_dir(), !name.starts_with(&rest), name, path.to_string_lossy().into_owned())
            })
        })
        .collect();
    found.sort();
    let found = found.into_iter().take(max).enumerate();
    found.map(|(i, (file, _, _, path))| if file { offered(&path, 2000 - i as i32) } else { folder(&path, 2000 - i as i32) }).collect()
}

/// The folders one is likely to mean when only a name has been begun.
fn begun(f: &str, home: &str) -> Vec<Hit> {
    let f = f.to_lowercase();
    let mut dirs = folders::usual();
    dirs.extend(std::fs::read_dir(home).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).map(|e| e.path().to_string_lossy().into_owned()));
    dirs.retain(|d| file_name(d).to_lowercase().starts_with(&f));
    // The one Windows uses goes before another of the same name.
    let mut seen = std::collections::HashSet::new();
    dirs.retain(|d| seen.insert(file_name(d).to_lowercase()));
    dirs.iter().take(3).enumerate().map(|(i, d)| folder(d, 2100 - i as i32)).collect()
}

/// What can be attached: from a folder typed by its path, or else by name from the chosen folders.
pub fn files_for(st: &State, fragment: &str) -> Vec<Hit> {
    let f = fragment.trim();
    let mut v = vec![];
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    if let Some((dir, rest)) = typed_path(f, &home) {
        if !std::path::Path::new(&dir).is_dir() {
            return v;
        }
        v = listing(&dir, &rest, 40);
        if rest.is_empty() && !st.cfg.search.folders.contains(&dir) {
            v.push(hit(tr("Search in this folder from now on"), &dir, g::FOLDER, tr("Folder"), Act::Tool(Tool::AddFolder(dir.clone())), 900));
        }
        return v;
    }
    if f.is_empty() {
        v.extend(st.recent.iter().take(8).map(|(_, p)| offered(p, 2000)));
    } else {
        let mut paths: Vec<String> = folders::find(&st.index, f, 12).into_iter().map(|e| e.path.clone()).collect();
        // Tests answer the same on every computer.
        if !cfg!(test) {
            let near = folders::at_hand();
            for e in folders::find(&near, f, 12) {
                if paths.len() < 12 && !paths.contains(&e.path) {
                    paths.push(e.path.clone());
                }
            }
            v = begun(f, &home);
        }
        v.extend(paths.iter().map(|p| offered(p, 2000)));
    }
    v
}

/// Files of the chosen folders that match, among everything else.
pub fn indexed(st: &State, q: &str) -> Vec<Hit> {
    if q.chars().count() < 2 {
        return vec![];
    }
    let found = folders::find(&st.index, q, 6);
    found.into_iter().map(|e| crate::search::file_hit(&smooth_platform::files::Hit { name: file_name(&e.path).to_string(), path: e.path.clone(), folder: false })).collect()
}

/// The commands that begin like what is typed; after a bare `/`, everything that can be told.
fn help(q: &str, v: &mut Vec<Hit>) {
    for (i, (word, what, glyph)) in [
        ("/np ", tr("New project: /np Name - what it is > 3 weeks"), g::TODO),
        ("/do ", tr("Say it in a sentence, AI makes it"), g::BOLT),
        ("/nt ", tr("New to-do: /nt Name > friday ^Project"), g::CHECK),
        ("/t ", tr("Timer: /t 25, /t Study > 1h 30m, /t stop"), g::TIMER),
        ("/r ", tr("Reminder: /r Call Sam > tomorrow 5pm"), g::BELL),
        ("/n ", tr("New note: /n Text ^Project"), g::FILE),
        ("/ask ", tr("Ask AI"), g::BOLT),
        ("/v ", tr("Locked folder"), g::KEY),
        ("#", tr("Attach a file"), g::ADD),
        ("y = ", tr("Draw an equation"), g::CALC),
    ]
    .into_iter()
    .enumerate()
    {
        if q == "/" || word.starts_with(q) {
            let whole = if word.trim() == q { 100 } else { 0 };
            v.push(hit(what, word.trim(), glyph, tr("Command"), Act::Tool(Tool::Fill(word.to_string())), 3000 + whole - i as i32));
        }
    }
}

/// What a command will make, laid out to be read before it is done.
pub struct Told {
    pub glyph: char,
    pub title: String,
    /// The word for what it is: a to-do, a reminder.
    pub what: &'static str,
    pub about: String,
    pub when: String,
    pub project: String,
}

impl Told {
    /// All of it but the title, in one line.
    pub fn line(&self) -> String {
        [self.when.as_str(), self.project.as_str(), self.about.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("  ·  ")
    }
}

/// `None` for what makes nothing: a command for the timer's buttons, a question.
pub fn told(st: &State, c: &Command) -> Option<Told> {
    let today = st.today();
    let day = |d: Date| match d.days() - today.days() {
        0 => tr("Today").to_string(),
        1 => tr("Tomorrow").to_string(),
        _ => format!("{} {}", d.d, smooth_core::i18n::month(d.m)),
    };
    let told = |glyph, what, l: lang::Line| {
        // A day may be said among the words of the title, or after the mark.
        let (mut title, mut said) = (l.title, None);
        if let Some(e) = quickadd::parse(&title, today).filter(|e| e.day != today) {
            (title, said) = (e.title, Some(e.day));
        }
        let when = match lang::when(&l.when, today) {
            Some(w) => {
                let time = w.minutes.map(|m| st.clock(m));
                match (w.start, w.end) {
                    (Some(a), Some(b)) => format!("{} → {}  ·  {} {}", day(a), day(b), b.days() - a.days(), tr("days")),
                    (_, end) => [end.or(said).map(day), time].into_iter().flatten().collect::<Vec<_>>().join(" "),
                }
            }
            // Not understood: shown as it was written, to be seen and corrected.
            None if !l.when.is_empty() => format!("{} ?", l.when),
            None => said.map(day).unwrap_or_default(),
        };
        Told { glyph, title, what, about: l.about, when, project: l.project }
    };
    Some(match c {
        Command::Project(t) | Command::Plan(t) => {
            let what = if st.ai_key { tr("Plan a project with AI") } else { tr("New project") };
            told(g::TODO, what, lang::line(t, true))
        }
        Command::Task(t) => told(g::CHECK, tr("New to-do"), lang::line(t, true)),
        Command::Note(t) => told(g::FILE, tr("New note"), lang::line(t, false)),
        Command::Reminder(t) => {
            let w = lang::reminder(t, st.now_secs())?;
            let when = crate::views::keep::when(st, w.at, w.repeat);
            Told { glyph: g::BELL, title: w.title, what: tr("Remind me"), about: String::new(), when, project: String::new() }
        }
        Command::Timer { secs, label } => Told { glyph: g::TIMER, title: format!("{} {}", tr("Timer"), exact(*secs)), what: tr("Timer"), about: label.clone(), when: String::new(), project: String::new() },
        _ => return None,
    })
}

fn command_hits(st: &State, c: &Command, v: &mut Vec<Hit>, score: i32) {
    let run = || Act::Tool(Tool::Cmd(c.clone()));
    if let Some(t) = told(st, c) {
        let title = if matches!(c, Command::Timer { .. }) { t.title.clone() } else { format!("{}: {}", t.what, t.title) };
        let score = if matches!(c, Command::Timer { .. }) { score.min(990) } else { score };
        v.push(hit(&title, &t.line(), t.glyph, tr("Command"), run(), score));
        return;
    }
    match c {
        Command::TimerStop => v.push(hit(tr("Stop the timer"), "", g::CLOSE, tr("Command"), run(), score)),
        Command::TimerPause => v.push(hit(tr("Pause or resume the timer"), "", g::PAUSE, tr("Command"), run(), score)),
        Command::Ask(t) => v.push(hit(&format!("{}: {t}", tr("Ask AI")), "", g::BOLT, tr("Assistant"), run(), score)),
        Command::Do(t) => v.push(hit(&format!("{}: {t}", tr("Do with AI")), tr("Shown to you before it is done"), g::BOLT, tr("Assistant"), run(), score)),
        Command::Vault(name) => {
            let folder = |title: &str, score| hit(title, "", g::KEY, tr("Command"), Act::Open(What::Vault), score);
            match &st.vault {
                None => v.push(folder(tr("Unlock the locked folder"), score)),
                Some(open) => {
                    // Only names are shown; what is secret stays where it is until asked for.
                    for (n, i) in smooth_core::vault::find(&open.items, name).into_iter().take(8).enumerate() {
                        v.push(hit(&open.items[i].name, tr("Copy"), g::KEY, tr("Locked folder"), Act::Tool(Tool::VaultCopy(i)), score - n as i32));
                    }
                    v.push(folder(tr("Open the locked folder"), score - 100));
                }
            }
        }
        Command::Help => help("/", v),
        // Laid out above.
        _ => {}
    }
}

/// Instant answers and commands, added to what `search` found in apps and settings.
pub fn add(st: &State, q: &str, v: &mut Vec<Hit>) {
    if let Some((from, to)) = units::convert(q) {
        v.push(hit(&to, &from, g::CALC, tr("Result"), Act::Copy(to.clone()), 1100));
    }
    if let Some(a) = money::parse(q) {
        let asked = format!("{} {}", units::show(a.amount), a.from);
        match st.rates.as_ref().and_then(|r| money::convert(&a, |c| r.map.get(c).copied())) {
            Some(x) => {
                let answer = format!("{} {}", money_text(x), a.to);
                let sub = format!("{asked}  ·  {}", tr("Official rate, open.er-api.com"));
                v.push(hit(&answer, &sub, g::CALC, tr("Result"), Act::Copy(money_text(x)), 1100));
            }
            None => v.push(hit(tr("Fetching today's rates…"), &asked, g::GLOBE, tr("Result"), Act::Nothing, 1100)),
        }
    }
    if let Some(c) = city::ask(q) {
        if let Some(t) = smooth_platform::util::zone_time(c.zone) {
            let day = Date::of(t);
            let sub = format!("{}  ·  {} {}", c.name, day.d, smooth_core::i18n::month(day.m));
            let at = st.clock(smooth_core::date::minutes(t));
            v.push(hit(&at, &sub, g::CLOCK, tr("Time"), Act::Copy(at.clone()), 1100));
        }
    }
    if graph::parse(q).is_some() {
        v.push(hit(q, tr("Graph"), g::CALC, tr("Graph"), Act::Nothing, 1200));
    }
    if q.starts_with('/') && !q.contains(char::is_whitespace) && !matches!(command::parse(q), Some(Command::Vault(_))) {
        help(q, v);
    } else if let Some(c) = command::parse(q) {
        // "task manager" is an app before it is a to-do called "manager".
        let long = q.split_whitespace().next().is_some_and(|w| w.len() > 2 && w.is_ascii());
        let score = if long && v.iter().any(|h| h.score > 40 && matches!(h.act, Act::Launch(_))) { 30 } else { 2000 };
        command_hits(st, &c, v, score);
    } else if q.ends_with(['?', '؟']) && q.split_whitespace().count() > 2 {
        v.push(hit(&format!("{}: {q}", tr("Ask AI")), "", g::BOLT, tr("Assistant"), Act::Tool(Tool::Cmd(Command::Ask(q.to_string()))), 45));
    } else if st.ai_key && q.split_whitespace().count() > 3 {
        command_hits(st, &Command::Do(q.to_string()), v, 45);
    }
    mine(st, q, v);
}

fn money_text(x: f64) -> String {
    let s = if x >= 100.0 { format!("{x:.0}") } else { format!("{x:.2}") };
    let (whole, part) = s.split_once('.').map_or((s.as_str(), ""), |(a, b)| (a, b));
    let mut out = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if !part.is_empty() {
        out.push('.');
        out.push_str(part);
    }
    out
}

/// Projects, steps, to-dos, reminders, notes and what was copied.
fn mine(st: &State, q: &str, v: &mut Vec<Hit>) {
    if q.chars().count() < 2 {
        return;
    }
    let low = smooth_core::persian::fold(q).to_lowercase();
    let words: Vec<&str> = low.split_whitespace().collect();
    let has = |text: &str| {
        let t = smooth_core::persian::fold(text).to_lowercase();
        words.iter().all(|w| t.contains(w))
    };
    let score = |name: &str| if search::score(q, name).is_some() { 120 } else { 80 };
    let mut n = 0;
    for p in &st.plan.projects {
        if has(&p.name) {
            v.push(hit(&p.name, "", g::TODO, tr("Project"), Act::Tool(Tool::Page(p.id)), score(&p.name)));
        }
        for t in p.tasks.iter().filter(|t| has(&t.title) || has(&t.notes)).take(4) {
            v.push(hit(&t.title, &p.name, g::CHECK, tr("Step"), Act::PlanShow(p.id, t.id), score(&t.title) - 5));
        }
    }
    for t in st.todos.iter().filter(|t| !t.done && has(&t.text)).take(4) {
        v.push(hit(&t.text, "", g::CHECK, tr("To do"), Act::Open(What::Plan), score(&t.text) - 5));
    }
    for r in st.reminders.items.iter().filter(|r| !r.done && has(&r.title)).take(4) {
        let when = crate::views::keep::when(st, r.at, r.repeat);
        v.push(hit(&r.title, &when, g::BELL, tr("Reminder"), Act::Tool(Tool::Page(REMINDERS)), score(&r.title)));
    }
    for m in st.memos.items.iter().filter(|m| has(&m.text)).take(4) {
        v.push(hit(m.title(), "", g::FILE, tr("Note"), Act::Tool(Tool::Memo(m.id)), score(m.title())));
    }
    for item in &st.stash.items {
        if n >= 4 {
            break;
        }
        let (text, kind) = match item.written() {
            Some(t) => (t.split_whitespace().collect::<Vec<_>>().join(" "), tr("In a picture")),
            None => (item.line(), tr("Copied")),
        };
        if text.is_empty() || !has(&text) {
            continue;
        }
        n += 1;
        let short: String = text.chars().take(90).collect();
        let mut h = hit(&short, "", g::STASH, kind, Act::StashCopy(item.id), 60);
        if let Some(p) = item.face() {
            h.icon = IconRef::File(p.to_string());
        }
        v.push(h);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> State {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false, accent: None };
        State::new(Default::default(), look)
    }
    #[test]
    fn answers_and_commands_come_first() {
        let st = state();
        let first = |q: &str| crate::search::results(&st, q)[0].title.clone();
        assert_eq!(first("12 km to mi"), "7.4565 mi");
        assert_eq!(first("/t 25"), "Timer 25m");
        assert_eq!(first("/n buy milk"), "New note: buy milk");
        assert_eq!(first("/"), "New project: /np Name - what it is > 3 weeks");
        assert_eq!(first("/t"), "Timer: /t 25, /t Study > 1h 30m, /t stop");
        assert_eq!(first("/np Essay - two pages"), "New project: Essay");
        assert_eq!(first("y = x^2"), "y = x^2");
    }
    #[test]
    fn a_hash_asks_for_a_file() {
        assert_eq!(attaching("/np x #baz"), Some(("/np x ", "baz")));
        assert_eq!(attaching("#"), Some(("", "")));
        assert_eq!(attaching("C#"), None);
        let mut st = state();
        st.index = std::sync::Arc::new(vec![folders::entry(std::path::Path::new(r"D:\p\bazar.pdf"))]);
        let v = crate::search::results(&st, "/np x #baz");
        assert!(matches!(&v[0].act, Act::Tool(Tool::Attach(p)) if p == r"D:\p\bazar.pdf"));
        assert!(!offering(&st, "/n idea #work"));
    }
    #[test]
    fn a_path_is_completed() {
        let at = |f| typed_path(f, r"C:\Users\me");
        let is = |d: &str, r: &str| Some((d.to_string(), r.to_string()));
        assert_eq!(at("E:"), is(r"E:\", ""));
        assert_eq!(at("E:/work/sm"), is(r"E:\work\", "sm"));
        assert_eq!(at("~"), is("C:\\Users\\me\\", ""));
        assert_eq!(at(r"Desktop\te"), is(r"C:\Users\me\Desktop\", "te"));
        assert_eq!(at("bazar pdf"), None);
    }
}
