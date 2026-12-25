//! Limits that have to be asked for, with a key the tool itself has left on this PC. Only when
//! switched on. A key is read for the one question, goes to its own service and nowhere else, and
//! is never written down or renewed here: renewing it would sign the tool out.
use smooth_core::store::write_atomic;
use smooth_core::usage::{self, Plan};
use smooth_platform as os;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Instant, SystemTime};

/// Services answer this only so often; asking more gets nothing at all for a while.
const EVERY: u64 = 290;
/// What is found wanting on this PC costs no question to anybody, so it is looked at again soon.
const SOON: u64 = 20;
const SIGN_IN: &str = "Not signed in. Press Connect";
const NO_ANSWER: &str = "No answer yet";
const NOT_RUNNING: &str = "Antigravity is not running";

/// The plan as last answered, and what stands in the way of a newer answer (empty when nothing).
pub type Reading = (Option<Plan>, &'static str);

fn home() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("USERPROFILE")?))
}

/// Keeps the last good answer in `file`, so that it is still there when nobody answers.
fn kept(file: &str, asked: &Mutex<Option<(Instant, &'static str)>>, parse: fn(&str, i64) -> Option<Plan>, ask: impl FnOnce() -> Result<String, &'static str>) -> Reading {
    let file = os::util::data_dir().join(file);
    let mut asked = asked.lock().unwrap();
    let says = match *asked {
        Some((at, says)) if at.elapsed().as_secs() < if matches!(says, NOT_RUNNING | SIGN_IN) { SOON } else { EVERY } => says,
        _ => {
            let says = match ask() {
                Ok(answer) if parse(&answer, 0).is_some() => {
                    let _ = write_atomic(&file, answer.as_bytes());
                    ""
                }
                Ok(_) => NO_ANSWER,
                Err(why) => why,
            };
            *asked = Some((Instant::now(), says));
            says
        }
    };
    let seen = file.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok());
    let plan = seen.and_then(|t| parse(&std::fs::read_to_string(&file).ok()?, t.as_secs() as i64));
    (plan, says)
}

/// Asked again at once after a new sign-in, however lately the last question was.
static CLAUDE: Mutex<Option<(Instant, &str)>> = Mutex::new(None);

pub fn claude() -> Reading {
    kept("claude-account.json", &CLAUDE, usage::claude_account, || account().and_then(|key| {
        let headers = format!("Authorization: Bearer {key}\r\nanthropic-beta: oauth-2025-04-20\r\nAccept: application/json");
        os::web::ask("https://api.anthropic.com/api/oauth/usage", &headers, None).map_err(|_| NO_ANSWER)
    }))
}

/// The key Claude Code is signed in with, while it is still good.
fn account() -> Result<String, &'static str> {
    let text = home().and_then(|h| std::fs::read_to_string(h.join(r".claude\.credentials.json")).ok()).ok_or(SIGN_IN)?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|_| SIGN_IN)?;
    let key = v.pointer("/claudeAiOauth/accessToken").and_then(|k| k.as_str()).filter(|k| plain(k)).ok_or(SIGN_IN)?;
    let until = v.pointer("/claudeAiOauth/expiresAt").and_then(|t| t.as_i64()).unwrap_or(0);
    if until / 1000 <= os::util::now() {
        return Err(SIGN_IN);
    }
    Ok(key.into())
}

/// Opens Claude Code's own sign-in, in a console of its own; the rest happens in the browser.
/// Nothing to do when the sign-in there is still good.
pub fn claude_sign_in() -> Result<(), &'static str> {
    *CLAUDE.lock().unwrap() = None;
    if account().is_ok() {
        return Ok(());
    }
    let program = claude_program().ok_or("Claude Code was not found on this computer")?;
    let started = os::util::run(&program.to_string_lossy(), "auth login --claudeai", false);
    started.then_some(()).ok_or("Claude Code did not start")
}

/// The newest Claude Code on this PC: installed by itself, through npm, or brought by the desktop app.
fn claude_program() -> Option<PathBuf> {
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let alone = [home().map(|h| h.join(r".local\bin\claude.exe")), var("APPDATA").map(|a| a.join(r"npm\claude.cmd"))];
    if let Some(p) = alone.into_iter().flatten().find(|p| p.is_file()) {
        return Some(p);
    }
    let folders = |p: PathBuf| std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path());
    let mut roots: Vec<PathBuf> = var("APPDATA").map(|a| a.join(r"Claude\claude-code")).into_iter().collect();
    roots.extend(var("LOCALAPPDATA").into_iter().flat_map(|l| folders(l.join("Claude-Data"))).map(|d| d.join("claude-code")));
    // By version, and under it sometimes one folder more.
    let mut found: Vec<PathBuf> = vec![];
    for dir in roots.into_iter().flat_map(folders) {
        found.extend(std::iter::once(dir.clone()).chain(folders(dir)).map(|d| d.join("claude.exe")).filter(|p| p.is_file()));
    }
    found.into_iter().max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
}
pub fn antigravity() -> Reading {
    static ASKED: Mutex<Option<(Instant, &str)>> = Mutex::new(None);
    kept("antigravity.json", &ASKED, usage::antigravity, || {
        let dir = home().ok_or(NOT_RUNNING)?.join(r".gemini\antigravity\daemon");
        let mut answered = NOT_RUNNING;
        // Each running server leaves a note; notes of ones long gone stay behind.
        for note in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
            if !note.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("hub_") && n.ends_with(".json")) {
                continue;
            }
            let Some(v) = std::fs::read_to_string(&note).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) else { continue };
            let number = |k: &str| v.get(k).and_then(|x| x.as_u64()).filter(|x| *x > 0);
            let running = number("pid").and_then(|p| os::util::process_path(p as u32)).is_some_and(|p| p.to_ascii_lowercase().contains("language_server"));
            let Some(key) = v.get("csrfToken").and_then(|k| k.as_str()).filter(|k| running && plain(k)) else { continue };
            answered = NO_ANSWER;
            let headers = format!("Content-Type: application/json\r\nConnect-Protocol-Version: 1\r\nX-Codeium-Csrf-Token: {key}");
            let ports = [("https", number("httpsPort")), ("http", number("httpPort"))];
            for (scheme, port) in ports.into_iter().filter_map(|(s, p)| Some((s, p.filter(|p| *p <= 65535)?))) {
                for method in ["RetrieveUserQuotaSummary", "GetUserStatus"] {
                    let url = format!("{scheme}://127.0.0.1:{port}/exa.language_server_pb.LanguageServerService/{method}");
                    let body = r#"{"metadata":{"ideName":"antigravity","extensionName":"antigravity","locale":"en"}}"#;
                    if let Ok(answer) = os::web::ask(&url, &headers, Some(body)) {
                        if usage::antigravity(&answer, 0).is_some() {
                            return Ok(answer);
                        }
                    }
                }
            }
        }
        Err(answered)
    })
}

/// A key that cannot smuggle another header line in.
fn plain(key: &str) -> bool {
    !key.is_empty() && key.bytes().all(|b| b.is_ascii_graphic())
}