//! Smooth under the control of other programs, an AI assistant above all. Off until switched on.
//!
//! The running copy listens on this computer only and writes the port and a key to `api.json` in its
//! data folder. One line of JSON asks, one line answers. `smooth --api` asks from a command line and
//! `smooth --mcp` offers the same as a Model Context Protocol server.
use crate::app::{App, Tick};
use crate::jobs::{Link, Msg};
use crate::state::*;
use serde_json::{json, Map, Value};
use smooth_core::date::{clock, minutes, Date};
use smooth_core::plan::Status;
use smooth_core::store::{OwnEvent, Todo};
use smooth_platform as os;
use smooth_platform::{audio, power, util};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::Arc;
use std::time::Duration;

/// Longest question that is listened to.
const LIMIT: u64 = 64 * 1024;
const WAIT: Duration = Duration::from_secs(10);

/// Name, what it does, and its parameters as `name:type`, with `!` for those that must be there.
pub const METHODS: &[(&str, &str, &[&str])] = &[
    ("status", "Time, sound, brightness, power, timer, what plays and the AI limits", &[]),
    ("agenda", "Events of the coming days, today first", &["days:integer"]),
    ("event.add", "Add an event of one's own; date is YYYY-MM-DD, time is HH:MM", &["title:string!", "date:string!", "time:string!"]),
    ("event.remove", "Remove an event that was added here", &["title:string!", "date:string!"]),
    ("todo.list", "The to-dos, each with its index", &[]),
    ("todo.add", "Add a to-do", &["text:string!"]),
    ("todo.done", "Tick a to-do off, or back on with done false", &["index:integer!", "done:boolean"]),
    ("todo.remove", "Delete a to-do", &["index:integer!"]),
    ("project.list", "Projects with their steps, progress and whether they will be in time", &[]),
    ("project.add", "Start a project; due is YYYY-MM-DD", &["name:string!", "due:string"]),
    ("project.remove", "Delete a project and its steps", &["id:integer!"]),
    ("task.add", "Add a step to a project; parent is the id of a step it is a part of, after of one it waits for", &["project:integer!", "title:string!", "due:string", "after:integer", "parent:integer", "notes:string", "start:string", "days:integer"]),
    ("task.update", "Mark a step done or under way, or write its notes", &["project:integer!", "task:integer!", "done:boolean", "doing:boolean", "notes:string", "start:string", "days:integer", "title:string"]),
    ("note.set", "Write the notes of a project, or of a step if task is given; replaces what was there", &["project:integer!", "text:string!", "task:integer"]),
    ("task.link", "Let step `then` wait for step `first`, or no more if it already does", &["project:integer!", "first:integer!", "then:integer!"]),
    ("task.remove", "Delete a step", &["project:integer!", "task:integer!"]),
    ("view.open", "Open a panel: home, calendar, projects, settings, start, quick or weather", &["view:string!"]),
    ("view.close", "Close the open panel", &[]),
    ("timer.start", "Start a countdown", &["minutes:number!"]),
    ("timer.stop", "Stop the countdown", &[]),
    ("awake", "Keep the PC awake: on false lets it sleep again, minutes limits how long", &["on:boolean!", "minutes:integer"]),
    ("volume", "Set the volume, 0-100, or mute", &["level:number", "muted:boolean"]),
    ("brightness", "Set the brightness of the screens, 0-100", &["level:number!"]),
    ("power_mode", "efficiency, balanced or performance", &["mode:string!"]),
    ("settings.get", "Appearance, bar and general settings that may be changed", &[]),
    ("settings.set", "Change some of them, in the shape settings.get gives", &["look:object", "bar:object", "general:object"]),
];

pub struct Asked {
    pub method: String,
    pub params: Value,
    pub answer: SyncSender<Result<Value, String>>,
}

fn file() -> PathBuf {
    util::data_dir().join("api.json")
}

/// Listens while it lives.
pub struct Server {
    stop: Arc<AtomicBool>,
    port: u16,
}

impl Server {
    pub fn start(link: Link) -> Option<Server> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
        let port = listener.local_addr().ok()?.port();
        let key = util::secret()?;
        smooth_core::store::write_atomic(&file(), json!({ "port": port, "key": key }).to_string().as_bytes()).ok()?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        std::thread::Builder::new()
            .name("api".into())
            .spawn(move || {
                for c in listener.incoming() {
                    if stopped.load(SeqCst) {
                        break;
                    }
                    let Ok(c) = c else { continue };
                    let (link, key) = (link.clone(), key.clone());
                    let _ = std::thread::Builder::new().name("api call".into()).spawn(move || serve(c, &key, &link));
                }
            })
            .ok()?;
        Some(Server { stop, port })
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        // Wakes the listener so that it can leave.
        let _ = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port));
        let _ = std::fs::remove_file(file());
    }
}

fn line(c: &TcpStream) -> Option<String> {
    let mut s = String::new();
    BufReader::new(c.take(LIMIT)).read_line(&mut s).ok()?;
    Some(s)
}

fn serve(mut c: TcpStream, key: &str, link: &Link) {
    let _ = c.set_read_timeout(Some(WAIT));
    let _ = c.set_write_timeout(Some(WAIT));
    // Anything else than a question with the key gets no word back, a web page poking at ports least of all.
    let Some(q) = line(&c).and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return };
    if q["key"].as_str() != Some(key) {
        return;
    }
    let (tx, rx) = sync_channel(1);
    link.send(Msg::Api(Asked { method: q["method"].as_str().unwrap_or_default().into(), params: q["params"].clone(), answer: tx }));
    let answer = match rx.recv_timeout(WAIT) {
        Ok(Ok(v)) => json!({ "ok": true, "result": v }),
        Ok(Err(e)) => json!({ "ok": false, "error": e }),
        Err(_) => json!({ "ok": false, "error": "Smooth did not answer" }),
    };
    let _ = writeln!(c, "{answer}");
}

/// Ask the running copy.
pub fn call(method: &str, params: Value) -> Result<Value, String> {
    let off = || "Smooth is not running, or control by other programs is switched off (Settings, General)".to_string();
    let at: Value = std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok()).ok_or_else(off)?;
    let port = at["port"].as_u64().and_then(|p| u16::try_from(p).ok()).ok_or_else(off)?;
    let mut c = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), WAIT).map_err(|_| off())?;
    let _ = c.set_read_timeout(Some(WAIT));
    writeln!(c, "{}", json!({ "key": at["key"], "method": method, "params": params })).map_err(|_| off())?;
    let mut s = String::new();
    BufReader::new(c).read_line(&mut s).map_err(|_| off())?;
    let a: Value = serde_json::from_str(&s).map_err(|_| off())?;
    match a["ok"].as_bool() {
        Some(true) => Ok(a["result"].clone()),
        _ => Err(a["error"].as_str().unwrap_or("refused").into()),
    }
}

/// `name=value` words, or one JSON object.
fn words(args: &[String]) -> Result<Value, String> {
    if let [one] = args {
        if one.starts_with('{') {
            return serde_json::from_str(one).map_err(|e| e.to_string());
        }
    }
    let mut m = Map::new();
    for a in args {
        let (k, v) = a.split_once('=').ok_or_else(|| format!("expected name=value: {a}"))?;
        m.insert(k.into(), serde_json::from_str(v).unwrap_or_else(|_| v.into()));
    }
    Ok(m.into())
}

/// `smooth --api method name=value …`
pub fn command(args: &[String]) -> i32 {
    let Some((method, rest)) = args.split_first() else {
        for (name, what, params) in METHODS {
            println!("{name} {}\n    {what}", params.join(" "));
        }
        return 0;
    };
    match words(rest).and_then(|p| call(method, p)) {
        Ok(v) => {
            println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default());
            0
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

fn tools() -> Value {
    let tool = |(name, what, params): &(&str, &str, &[&str])| {
        let mut props = Map::new();
        let mut required = vec![];
        for p in *params {
            let Some((n, t)) = p.split_once(':') else { continue };
            if t.ends_with('!') {
                required.push(n);
            }
            props.insert(n.into(), json!({ "type": t.trim_end_matches('!') }));
        }
        json!({ "name": name.replace('.', "_"), "description": what, "inputSchema": { "type": "object", "properties": props, "required": required } })
    };
    METHODS.iter().map(tool).collect()
}

/// What to say to one message of the protocol; nothing to a notification.
fn reply(m: &Value, call: impl Fn(&str, Value) -> Result<Value, String>) -> Option<Value> {
    let id = m.get("id").filter(|i| !i.is_null())?;
    let result = match m["method"].as_str().unwrap_or_default() {
        "initialize" => json!({
            "protocolVersion": m["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "smooth", "version": env!("CARGO_PKG_VERSION") },
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => {
            let asked = m["params"]["name"].as_str().unwrap_or_default();
            let method = METHODS.iter().find(|x| x.0.replace('.', "_") == asked).map_or(asked, |x| x.0);
            let (text, bad) = match call(method, m["params"]["arguments"].clone()) {
                Ok(v) => (v.to_string(), false),
                Err(e) => (e, true),
            };
            json!({ "content": [{ "type": "text", "text": text }], "isError": bad })
        }
        _ => return Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": "unknown method" } })),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

/// `smooth --mcp`: until the other side hangs up.
pub fn mcp() {
    let mut out = std::io::stdout();
    for l in std::io::stdin().lock().lines() {
        let Ok(l) = l else { break };
        let Ok(m) = serde_json::from_str::<Value>(&l) else { continue };
        if let Some(a) = reply(&m, call) {
            if writeln!(out, "{a}").and_then(|_| out.flush()).is_err() {
                break;
            }
        }
    }
}

fn text<'a>(p: &'a Value, k: &str) -> Result<&'a str, String> {
    p[k].as_str().map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| format!("{k} is needed"))
}
fn number(p: &Value, k: &str) -> Result<u64, String> {
    p[k].as_u64().ok_or_else(|| format!("{k} must be a whole number"))
}
fn day(s: &str) -> Result<Date, String> {
    Date::parse(s).ok_or_else(|| format!("not a date (YYYY-MM-DD): {s}"))
}
/// A date that may be left out.
fn due(p: &Value) -> Result<Option<Date>, String> {
    p["due"].as_str().map(day).transpose()
}
fn percent(p: &Value) -> Result<f32, String> {
    p["level"].as_f64().map(|v| (v / 100.0).clamp(0.0, 1.0) as f32).ok_or_else(|| "level must be a number, 0-100".into())
}
fn whole(v: f32) -> u32 {
    (v * 100.0).round() as u32
}
fn moment(secs: i64) -> String {
    format!("{} {}", Date::of(secs).key(), clock(minutes(secs), true))
}

impl App {
    pub fn api(&mut self, method: &str, p: &Value) -> Result<Value, String> {
        if !self.st.cfg.general.api {
            return Err("control by other programs is switched off".into());
        }
        let today = Date::of(self.st.now);
        let done = || Ok(json!("done"));
        match method {
            "status" => Ok(self.api_status()),
            "agenda" => {
                let days = p["days"].as_i64().unwrap_or(1).clamp(1, 62);
                let (from, to) = (today.at(0), today.add(days).at(0));
                let mut all: Vec<(i64, Value)> = self
                    .st
                    .events
                    .iter()
                    .filter(|e| e.end > from && e.start < to)
                    .map(|e| (e.start, json!({ "title": e.title, "start": moment(e.start), "end": moment(e.end), "all_day": e.all_day, "place": e.place, "calendar": e.calendar })))
                    .chain(self.st.own.iter().filter(|e| e.start >= from && e.start < to).map(|e| (e.start, json!({ "title": e.title, "start": moment(e.start), "own": true }))))
                    .collect();
                all.sort_by_key(|x| x.0);
                Ok(all.into_iter().map(|x| x.1).collect())
            }
            "event.add" => {
                let (title, date, time) = (text(p, "title")?, day(text(p, "date")?)?, text(p, "time")?);
                let at = time.split_once(':').and_then(|(h, m)| Some((h.parse::<i64>().ok()?, m.parse::<i64>().ok()?)));
                let (h, m) = at.filter(|(h, m)| (0..24).contains(h) && (0..60).contains(m)).ok_or_else(|| format!("not a time (HH:MM): {time}"))?;
                self.st.own.push(OwnEvent { title: title.into(), start: date.at(h * 60 + m) });
                self.events_changed();
                done()
            }
            "event.remove" => {
                let (title, date) = (text(p, "title")?, day(text(p, "date")?)?);
                let before = self.st.own.len();
                self.st.own.retain(|e| !(e.title == title && Date::of(e.start) == date));
                if self.st.own.len() == before {
                    return Err("no event of that name was added here on that day".into());
                }
                self.events_changed();
                done()
            }
            "todo.list" => Ok(self.st.todos.iter().enumerate().map(|(i, t)| json!({ "index": i, "text": t.text, "done": t.done })).collect()),
            "todo.add" => {
                self.st.todos.push(Todo { text: text(p, "text")?.into(), done: false, day: today });
                self.todos_changed();
                Ok(json!({ "index": self.st.todos.len() - 1 }))
            }
            "todo.done" => {
                let i = number(p, "index")? as usize;
                self.st.todos.get_mut(i).ok_or("no to-do with that index")?.done = p["done"].as_bool().unwrap_or(true);
                self.todos_changed();
                done()
            }
            "todo.remove" => {
                let i = number(p, "index")? as usize;
                if i >= self.st.todos.len() {
                    return Err("no to-do with that index".into());
                }
                self.st.todos.remove(i);
                self.todos_changed();
                done()
            }
            "project.list" => Ok(self.st.plan.projects.iter().map(|pr| {
                let when = pr.timeline(today);
                let standing = match pr.status(today) {
                    Status::Empty => "no steps yet".to_string(),
                    Status::Done => "done".into(),
                    Status::Late(n) => format!("late by {n} days"),
                    Status::Behind(end) => end.map_or("behind".into(), |d| format!("behind: at this pace it ends on {}", d.key())),
                    Status::OnTrack(d) => format!("on track to end on {}", d.key()),
                    Status::Open => "under way".into(),
                };
                let tasks: Vec<Value> = pr.tasks.iter().zip(&when).map(|(t, w)| json!({ "start": w.0.key(), "end": w.1.key(), "id": t.id, "title": t.title, "done": t.done_on.is_some(), "doing": t.doing, "due": t.due.map(|d| d.key()), "after": t.after, "parent": t.parent, "notes": t.notes })).collect();
                json!({ "id": pr.id, "name": pr.name, "due": pr.due.map(|d| d.key()), "progress": whole(pr.progress()), "standing": standing, "next": pr.next().map(|t| t.id), "notes": pr.notes, "tasks": tasks })
            })
            .collect()),
            "project.add" => {
                let id = self.st.plan.add_project(text(p, "name")?, due(p)?);
                self.plan_changed();
                Ok(json!({ "id": id }))
            }
            "project.remove" => {
                let id = number(p, "id")?;
                let before = self.st.plan.projects.len();
                self.st.plan.projects.retain(|x| x.id != id);
                if self.st.plan.projects.len() == before {
                    return Err("no project with that id".into());
                }
                (self.st.plan_at, self.st.plan_pick) = (self.st.plan_at.filter(|x| *x != id), None);
                self.plan_changed();
                done()
            }
            "task.add" => {
                let (project, title) = (number(p, "project")?, text(p, "title")?);
                let parent = p["parent"].as_u64();
                if parent.is_some_and(|x| self.st.plan.project(project).and_then(|pr| pr.task(x)).is_none()) {
                    return Err("no such parent step".into());
                }
                let id = self.st.plan.add_part(project, parent, title, due(p)?, today).ok_or("no project with that id")?;
                if let Some(first) = p["after"].as_u64() {
                    self.st.plan.link(project, first, id);
                }
                if let Some(notes) = p["notes"].as_str() {
                    self.st.plan.set_note(project, Some(id), notes);
                }
                self.set_times(project, id, p)?;
                self.load_note();
                self.plan_changed();
                Ok(json!({ "id": id }))
            }
            "task.update" => {
                let (project, task) = (number(p, "project")?, number(p, "task")?);
                let found = self.st.plan.project_mut(project).and_then(|x| x.tasks.iter_mut().find(|t| t.id == task)).ok_or("no such step")?;
                if let Some(name) = p["title"].as_str().map(str::trim).filter(|x| !x.is_empty()) {
                    found.title = name.into();
                }
                if let Some(on) = p["doing"].as_bool() {
                    found.doing = on;
                }
                if let Some(on) = p["done"].as_bool() {
                    self.st.plan.finish(project, task, on, today);
                }
                if let Some(notes) = p["notes"].as_str() {
                    self.st.plan.set_note(project, Some(task), notes);
                }
                self.set_times(project, task, p)?;
                self.load_note();
                self.plan_changed();
                done()
            }
            "note.set" => {
                let (project, task) = (number(p, "project")?, p["task"].as_u64());
                let words = p["text"].as_str().ok_or("text is needed")?;
                if self.st.plan.note(project, task).is_none() {
                    return Err("no such project or step".into());
                }
                self.st.plan.set_note(project, task, words);
                self.load_note();
                self.plan_changed();
                done()
            }
            "task.link" => {
                if !self.st.plan.link(number(p, "project")?, number(p, "first")?, number(p, "then")?) {
                    return Err("no such steps, or they would wait for each other".into());
                }
                self.plan_changed();
                done()
            }
            "task.remove" => {
                if !self.st.plan.remove_task(number(p, "project")?, number(p, "task")?, today) {
                    return Err("no such step".into());
                }
                self.st.plan_pick = None;
                self.load_note();
                self.plan_changed();
                done()
            }
            "view.open" => {
                let what = match text(p, "view")? {
                    "home" => What::Home,
                    "calendar" => What::Clock,
                    "projects" => What::Plan,
                    "settings" => What::Settings(Page::General),
                    "start" => What::Start,
                    "spotlight" => What::Spotlight,
                    "quick" => What::Quick(Quick::Main),
                    "weather" => What::Weather,
                    other => return Err(format!("no such view: {other}")),
                };
                self.open(what, None, None);
                done()
            }
            "view.close" => {
                self.close(false);
                done()
            }
            "timer.start" => {
                let m = p["minutes"].as_f64().filter(|m| *m > 0.0 && *m <= 1440.0).ok_or("minutes must be between 0 and 1440")?;
                self.timer((m * 60.0).round() as i64, false);
                done()
            }
            "timer.stop" => {
                self.st.timer = None;
                self.cancel(Tick::Second);
                self.dirty |= crate::views::topic::TIMER;
                done()
            }
            "awake" => {
                let on = p["on"].as_bool().ok_or("on must be true or false")?;
                let m = p["minutes"].as_i64().filter(|m| (1..=10_080).contains(m));
                self.keep_awake(on.then(|| m.unwrap_or(0)));
                done()
            }
            "volume" => {
                let (level, muted) = (p["level"].is_number().then(|| percent(p)).transpose()?, p["muted"].as_bool());
                if level.is_none() && muted.is_none() {
                    return Err("level or muted is needed".into());
                }
                if muted.unwrap_or(level.is_some_and(|v| v == 0.0) && self.st.sound.muted) != self.st.sound.muted {
                    self.st.sound.muted ^= true;
                    let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                }
                if let Some(v) = level {
                    self.st.sound.volume = v;
                    let _ = self.to.audio.send(audio::Cmd::Volume(v));
                }
                self.dirty |= crate::views::topic::SOUND;
                done()
            }
            "brightness" => {
                let v = percent(p)?;
                if self.st.screens.is_empty() {
                    return Err("no screen here lets its brightness be set".into());
                }
                for s in &mut self.st.screens {
                    s.level = v;
                    let _ = self.to.light.send(power::Cmd::Set(s.monitor, v));
                }
                self.dirty |= crate::views::topic::SOUND;
                done()
            }
            "power_mode" => {
                let m = match text(p, "mode")? {
                    "efficiency" => power::Mode::Efficiency,
                    "balanced" => power::Mode::Balanced,
                    "performance" => power::Mode::Performance,
                    other => return Err(format!("no such mode: {other}")),
                };
                if !power::set_mode(m) {
                    return Err("Windows did not allow it".into());
                }
                self.st.mode = Some(m);
                self.dirty |= crate::views::topic::POWER;
                done()
            }
            "settings.get" => Ok(self.st.cfg.exposed()),
            "settings.set" => {
                let new = self.st.cfg.patched(p)?;
                self.set(|c| *c = new);
                Ok(self.st.cfg.exposed())
            }
            _ => Err(format!("no such method: {method}")),
        }
    }

    fn set_times(&mut self, project: u64, task: u64, p: &Value) -> Result<(), String> {
        let start = p["start"].as_str().map(day).transpose()?;
        let Some(t) = self.st.plan.project_mut(project).and_then(|x| x.tasks.iter_mut().find(|t| t.id == task)) else { return Ok(()) };
        t.start = start.or(t.start);
        if let Some(n) = p["days"].as_u64() {
            t.days = n.min(3650) as u32;
        }
        Ok(())
    }
    fn api_status(&self) -> Value {
        let st = &self.st;
        let mode = st.mode.map(|m| match m {
            power::Mode::Efficiency => "efficiency",
            power::Mode::Balanced => "balanced",
            power::Mode::Performance => "performance",
        });
        let limits: Vec<Value> = st
            .accounts
            .iter()
            .map(|a| {
                let windows: Vec<Value> = a.windows.iter().map(|w| json!({ "label": w.label, "hours": w.length / 3600, "used_percent": w.used.round(), "resets_in_seconds": (w.resets_at - os::util::now()).max(0) })).collect();
                json!({ "name": a.name, "windows": windows })
            })
            .collect();
        json!({
            "now": moment(st.now),
            "volume": whole(st.sound.volume),
            "muted": st.sound.muted,
            "brightness": st.screens.iter().map(|s| whole(s.level)).collect::<Vec<_>>(),
            "power_mode": mode,
            "battery_percent": st.battery.as_ref().map(|b| b.percent),
            "kept_awake": st.cfg.general.awake || st.awake_until.is_some(),
            "timer_seconds_left": st.timer.as_ref().map(|t| t.left().as_secs()),
            "playing": st.track.as_ref().filter(|t| t.playing).map(|t| json!({ "title": t.title, "artist": t.artist })),
            "ai_limits": limits,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speaks_the_protocol() {
        let ask = |m: Value| reply(&m, |method, _| if method == "todo.add" { Ok(json!(1)) } else { Err("no".into()) });
        assert!(ask(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
        let list = ask(json!({ "id": 1, "method": "tools/list" })).unwrap();
        assert_eq!(list["result"]["tools"].as_array().unwrap().len(), METHODS.len());
        let call = ask(json!({ "id": 2, "method": "tools/call", "params": { "name": "todo_add", "arguments": { "text": "x" } } })).unwrap();
        assert_eq!(call["result"]["isError"], false);
    }

    #[test]
    fn words_become_values() {
        let w = |a: &[&str]| words(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(w(&["text=Buy milk", "index=2", "done=true"]).unwrap(), json!({ "text": "Buy milk", "index": 2, "done": true }));
        assert_eq!(w(&["{\"a\":1}"]).unwrap(), json!({ "a": 1 }));
        assert!(w(&["oops"]).is_err());
    }
}
