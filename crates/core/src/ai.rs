//! Talking to the assistant: what is sent and what comes back, in the form of Claude's Messages
//! API or of the chat completions that other services offer. The wire is elsewhere; nothing
//! here reads a key or a file.
use crate::date::Date;
use crate::plan::Plan;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const OPUS: &str = "claude-opus-5-6";
pub const HAIKU: &str = "claude-haiku-5-5";
pub const URL: &str = "https://api.anthropic.com/v1/messages";
const VERSION: &str = "2026-10-21";

/// Where to ask: the whole address as given, or the one under the base address given.
pub fn endpoint(url: &str) -> String {
    let u = url.trim().trim_end_matches('/');
    if u.is_empty() {
        URL.into()
    } else if u.ends_with("/messages") || u.ends_with("/chat/completions") {
        u.into()
    } else if host(u) == "api.anthropic.com" {
        URL.into()
    } else {
        format!("{u}/chat/completions")
    }
}

pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |x| x.1);
    rest.split('/').next().unwrap_or("")
}

/// Anthropic itself, which has what others in its form may not.
pub fn official(endpoint: &str) -> bool {
    endpoint.starts_with("https://") && host(endpoint) == "api.anthropic.com"
}

/// Nothing travels unencrypted, unless it never leaves this computer.
pub fn allowed(url: &str) -> bool {
    let u = url.trim();
    (u.starts_with("https://") || u.starts_with("http://127.0.0.1:")) && !host(u).is_empty() && !host(u).contains('@')
}

fn claude_form(endpoint: &str) -> bool {
    endpoint.ends_with("/messages")
}

/// A file the user attached.
#[derive(Clone, Debug, PartialEq)]
pub enum Attached {
    Text { name: String, text: String },
    Pdf { name: String, data: Vec<u8> },
    Image { kind: &'static str, data: Vec<u8> },
}

/// What may be attached, told by the ending of the name.
pub fn attached(name: &str, data: Vec<u8>) -> Option<Attached> {
    let end = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let kind = match end.as_str() {
        "pdf" => return Some(Attached::Pdf { name: name.into(), data }),
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        // Anything else is read as text, if it is text.
        _ => {
            let text = String::from_utf8(data).ok().filter(|t| !t.contains('\0'))?;
            return Some(Attached::Text { name: name.into(), text });
        }
    };
    Some(Attached::Image { kind, data })
}

pub fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = c.iter().enumerate().fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= c.len() { ABC[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

fn block(a: &Attached) -> Value {
    match a {
        Attached::Text { name, text } => json!({"type": "text", "text": format!("<file name=\"{name}\">\n{text}\n</file>")}),
        Attached::Pdf { name, data } => json!({"type": "document", "title": name, "source": {"type": "base64", "media_type": "application/pdf", "data": base64(data)}}),
        Attached::Image { kind, data } => json!({"type": "image", "source": {"type": "base64", "media_type": kind, "data": base64(data)}}),
    }
}

/// One side said one thing.
#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    pub mine: bool,
    pub text: String,
}

pub struct Ask<'a> {
    /// As `endpoint` gives it.
    pub url: &'a str,
    pub model: &'a str,
    /// What the user wrote about themselves.
    pub about: &'a str,
    pub today: Date,
    pub turns: &'a [Turn],
    /// Sent with the first turn.
    pub files: &'a [Attached],
    /// A project is wanted, not an answer.
    pub planning: bool,
    /// What is said is to be turned into commands.
    pub acting: bool,
}

/// The header lines of a request with this key.
pub fn headers(key: &str, endpoint: &str, model: &str) -> String {
    if !claude_form(endpoint) {
        return format!("content-type: application/json\r\nauthorization: Bearer {key}");
    }
    let beta = if official(endpoint) && model == OPUS { "\r\nanthropic-beta: server-side-fallback-2026-07-01" } else { "" };
    format!("content-type: application/json\r\nx-api-key: {key}\r\nanthropic-version: {VERSION}{beta}")
}

fn system(a: &Ask) -> String {
    let d = a.today;
    let mut s = format!("You are the assistant built into the search bar of the user's Windows desktop. Today is {}-{:02}-{:02}. Answer in the language the user writes in. ", d.y, d.m, d.d);
    if a.acting {
        s.push_str("Turn what the user says into commands of this app, one string for each thing to be made: `/nt Title - details > day ^Project` (a to-do; `^Project` puts it into that project), `/r Title > time` (a reminder), `/n text ^Project` (a note), `/t Title > 25m` (a timer), `/np Name - description > start to end` (a new project, which will be planned afterwards). Every part but the title is optional. A time is `today`, `tomorrow`, a weekday, `20 jan`, `2027-01-20`, `17:00`, `tomorrow 17:00`, `in 2 hours`, a range `1 feb to 20 feb` or a length `3 weeks`; a reminder may end in `every day`, `every week` or `every month`. Titles and texts stay in the user's language; the times and marks are written as shown. If something needed is unclear, return up to three short questions and no commands. When the user asks for a change, return all the commands again.");
    } else if a.planning {
        s.push_str("The command may read `name - description > time`, where the time is a range, a length or a last day; the plan has to fit in it: set `start` and `due` from it. ");
        s.push_str("The user describes a project, often with files such as a brief. Read the files closely and plan from what they actually say. If something you need to plan it well is unclear, return up to three short questions and no phases. Otherwise return a plan: `about`, a Markdown overview of the aim, the deliverables, the requirements and marking criteria, and the risks; then phases that cover every part of the work, each with small concrete steps, how many days each step takes, after which steps (by their exact titles) it can begin, and in `note` a few Markdown lines on how to do it and when it is done. When the user asks for a change, return the whole changed plan. Set `due` only to a date the user named or a file states, else leave it empty.");
    } else {
        s.push_str("Be brief and direct. The answer is shown as plain text in a small panel, so write no Markdown.");
    }
    if !a.about.trim().is_empty() {
        s.push_str("\n\nWhat the user wrote about themselves:\n");
        s.push_str(a.about.trim());
    }
    s
}

fn schema(acting: bool) -> Value {
    let text = json!({"type": "string"});
    let object = |props: Value| {
        let names: Vec<String> = props.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
        json!({"type": "object", "properties": props, "required": names, "additionalProperties": false})
    };
    if acting {
        let list = json!({"type": "array", "items": text});
        return object(json!({"questions": list, "commands": list}));
    }
    let step = object(json!({"title": text, "days": {"type": "integer"}, "after": {"type": "array", "items": text}, "note": text}));
    let phase = object(json!({"title": text, "steps": {"type": "array", "items": step}}));
    object(json!({"questions": {"type": "array", "items": text}, "name": text, "start": {"type": "string", "description": "YYYY-MM-DD, or empty"}, "due": {"type": "string", "description": "YYYY-MM-DD, or empty"}, "about": text, "phases": {"type": "array", "items": phase}}))
}

fn part(a: &Attached) -> Value {
    match a {
        Attached::Text { .. } => block(a),
        Attached::Pdf { name, data } => json!({"type": "file", "file": {"filename": name, "file_data": format!("data:application/pdf;base64,{}", base64(data))}}),
        Attached::Image { kind, data } => json!({"type": "image_url", "image_url": {"url": format!("data:{kind};base64,{}", base64(data))}}),
    }
}

pub fn body(a: &Ask) -> String {
    let claude = claude_form(a.url);
    let mut messages: Vec<Value> = a
        .turns
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let files = if i == 0 { a.files } else { &[] };
            let content = if !claude && files.is_empty() {
                // The plainest form, which every service reads.
                json!(t.text)
            } else {
                let mut all: Vec<Value> = files.iter().map(if claude { block } else { part }).collect();
                all.push(json!({"type": "text", "text": t.text}));
                json!(all)
            };
            json!({"role": if t.mine { "user" } else { "assistant" }, "content": content})
        })
        .collect();
    let mut system = system(a);
    // Elsewhere the shape of a plan is asked for in words, as not every service takes a schema.
    if a.planning && !official(a.url) {
        system.push_str("\n\nReply with nothing but JSON that matches this schema:\n");
        system.push_str(&schema(a.acting).to_string());
    }
    if !claude {
        messages.insert(0, json!({"role": "system", "content": system}));
        return json!({"model": a.model, "messages": messages}).to_string();
    }
    let mut v = json!({"model": a.model, "max_tokens": 16000, "system": system, "messages": messages});
    if official(a.url) {
        if a.planning {
            v["output_config"] = json!({"format": {"type": "json_schema", "schema": schema(a.acting)}});
        }
        if a.model == OPUS {
            v["fallbacks"] = json!("default");
        }
    }
    v.to_string()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub text: String,
    /// The answer was cut off at its longest.
    pub cut: bool,
    pub input: u64,
    pub output: u64,
}

#[derive(Debug, PartialEq)]
pub enum Refused {
    Declined,
    Unreadable,
}

pub fn read(response: &str) -> Result<Reply, Refused> {
    let v: Value = serde_json::from_str(response).map_err(|_| Refused::Unreadable)?;
    let chat = &v["choices"][0];
    let (stop, text) = if chat.is_object() {
        let stop = chat["finish_reason"].as_str().unwrap_or("");
        if stop == "content_filter" || chat["message"]["refusal"].is_string() {
            return Err(Refused::Declined);
        }
        (stop, chat["message"]["content"].as_str().ok_or(Refused::Unreadable)?.to_string())
    } else {
        let stop = v["stop_reason"].as_str().unwrap_or("");
        if stop == "refusal" {
            return Err(Refused::Declined);
        }
        let blocks = v["content"].as_array().ok_or(Refused::Unreadable)?;
        (stop, blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect())
    };
    if text.trim().is_empty() {
        return Err(Refused::Unreadable);
    }
    let n = |k: &str| v["usage"][k].as_u64().unwrap_or(0);
    Ok(Reply {
        text: text.trim().into(),
        cut: stop == "max_tokens" || stop == "length",
        input: n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens") + n("prompt_tokens"),
        output: n("output_tokens") + n("completion_tokens"),
    })
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Step {
    pub title: String,
    pub days: u32,
    pub after: Vec<String>,
    /// What is to be done in it, in Markdown.
    pub note: String,
}
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Phase {
    pub title: String,
    pub steps: Vec<Step>,
}
/// A project proposed, or what has to be asked first.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Draft {
    pub questions: Vec<String>,
    pub name: String,
    pub start: String,
    pub due: String,
    /// What the commands are, when a sentence was to be turned into them.
    pub commands: Vec<String>,
    /// What the project is about, in Markdown: the aim, what is to be handed in, what to watch.
    pub about: String,
    pub phases: Vec<Phase>,
}

pub fn draft(text: &str) -> Option<Draft> {
    // A plan asked for in words may come inside a fence or after a sentence.
    let json = &text[text.find('{')?..=text.rfind('}')?];
    let d: Draft = serde_json::from_str(json).ok()?;
    (!d.phases.is_empty() || !d.questions.is_empty() || !d.commands.is_empty()).then_some(d)
}

fn date(s: &str) -> Option<Date> {
    let mut n = s.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (n.next()??, n.next()??, n.next()??);
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| Date { y: y as _, m: m as _, d: d as _ })
}

/// Put the draft among the projects, and say which number it got.
pub fn build(plan: &mut Plan, d: &Draft, today: Date) -> u64 {
    let id = plan.add_project(if d.name.is_empty() { "Project" } else { &d.name }, date(&d.due));
    plan.set_note(id, None, d.about.trim());
    let mut named: Vec<(&str, u64)> = vec![];
    for phase in &d.phases {
        let Some(parent) = plan.add_part(id, None, &phase.title, None, today) else { continue };
        for step in &phase.steps {
            let Some(t) = plan.add_part(id, Some(parent), &step.title, None, today) else { continue };
            if let Some(task) = plan.project_mut(id).and_then(|p| p.tasks.iter_mut().find(|x| x.id == t)) {
                task.days = step.days.clamp(1, 365);
                task.notes = step.note.trim().into();
            }
            named.push((&step.title, t));
        }
    }
    // What waits for nothing begins with the project.
    if let (Some(day), Some(p)) = (date(&d.start), plan.project_mut(id)) {
        for t in p.tasks.iter_mut().filter(|t| named.iter().any(|n| n.1 == t.id)) {
            if d.phases.iter().flat_map(|x| &x.steps).any(|s| s.title == t.title && s.after.is_empty()) {
                t.start = Some(day);
            }
        }
    }
    for step in d.phases.iter().flat_map(|p| &p.steps) {
        let find = |title: &str| named.iter().find(|n| n.0 == title).map(|n| n.1);
        let Some(then) = find(&step.title) else { continue };
        for first in step.after.iter().filter_map(|a| find(a)) {
            let has = plan.project(id).and_then(|p| p.task(then)).is_some_and(|t| t.after.contains(&first));
            if !has {
                plan.link(id, first, then);
            }
        }
    }
    id
}

/// What the assistant has cost this month.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Used {
    pub month: (i64, u32),
    pub asked: u64,
    pub input: u64,
    pub output: u64,
    /// In millionths of a dollar, at list prices.
    pub cost: u64,
}

impl Used {
    /// `listed` when the prices are known: a model of ours asked of Anthropic.
    pub fn add(&mut self, today: Date, model: &str, listed: bool, r: &Reply) {
        let month = (today.y as i64, today.m as u32);
        if self.month != month {
            *self = Used { month, ..Default::default() };
        }
        // Dollars for a million tokens in and out.
        let (i, o) = match model {
            HAIKU if listed => (0.10, 0.50),
            OPUS if listed => (4.0, 20.0),
            _ => (0.0, 0.0),
        };
        self.asked += 1;
        self.input += r.input;
        self.output += r.output;
        self.cost += (r.input as f64 * i + r.output as f64 * o).round() as u64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DAY: Date = Date { y: 2026, m: 12, d: 26 };

    #[test]
    fn encodes() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
    }
    #[test]
    fn asks_and_reads() {
        let turns = [Turn { mine: true, text: "hi".into() }];
        let files = [attached("a.txt", b"note".to_vec()).unwrap()];
        let v: Value = serde_json::from_str(&body(&Ask { url: URL, model: OPUS, about: "", today: DAY, turns: &turns, files: &files, planning: true, acting: false })).unwrap();
        assert_eq!(v["messages"][0]["content"][1]["text"], "hi");
        assert_eq!(v["output_config"]["format"]["type"], "json_schema");
        let r = read(r#"{"stop_reason":"end_turn","content":[{"type":"thinking","thinking":""},{"type":"text","text":"yes"}],"usage":{"input_tokens":3,"output_tokens":2}}"#).unwrap();
        assert_eq!((r.text.as_str(), r.input, r.output), ("yes", 3, 2));
        assert_eq!(read(r#"{"stop_reason":"refusal","content":[]}"#), Err(Refused::Declined));
    }
    #[test]
    fn asks_another_service() {
        let url = endpoint("https://api.inferhub.dev/v1/");
        assert_eq!(url, "https://api.inferhub.dev/v1/chat/completions");
        assert_eq!(endpoint(""), URL);
        assert_eq!(endpoint("https://api.anthropic.com/v1"), URL);
        assert!(headers("k", &url, "m").ends_with("authorization: Bearer k"));
        assert!(!allowed("http://example.com/v1") && allowed("http://127.0.0.1:8080/v1"));
        let turns = [Turn { mine: true, text: "hi".into() }];
        let v: Value = serde_json::from_str(&body(&Ask { url: &url, model: "gpt-5.6-luna", about: "", today: DAY, turns: &turns, files: &[], planning: true, acting: false })).unwrap();
        assert_eq!((v["model"].as_str(), v["messages"][1]["content"].as_str()), (Some("gpt-5.6-luna"), Some("hi")));
        assert!(v.get("fallbacks").is_none());
        let r = read(r#"{"choices":[{"finish_reason":"stop","message":{"content":"yes"}}],"usage":{"prompt_tokens":3,"completion_tokens":2}}"#).unwrap();
        assert_eq!((r.text.as_str(), r.input, r.output), ("yes", 3, 2));
        assert!(draft("```json\n{\"questions\":[\"when?\"]}\n```").is_some());
    }
    #[test]
    fn builds_a_draft() {
        let d = draft(r#"{"questions":[],"name":"Shop","due":"2027-01-31","phases":[{"title":"Design","steps":[{"title":"Sketch","days":2,"after":[]},{"title":"Colours","days":1,"after":["Sketch"]}]}]}"#).unwrap();
        let mut plan = Plan::default();
        let id = build(&mut plan, &d, DAY);
        let p = plan.project(id).unwrap();
        assert_eq!(p.tasks.len(), 3);
        assert_eq!(p.tasks[2].after, [p.tasks[1].id]);
    }
}
