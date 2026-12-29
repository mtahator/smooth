//! The conversation with Claude in the search bar: asked only when the user says so, and nothing
//! made from it until they say "Build".
use crate::app::App;
use crate::jobs::Msg;
use crate::state::*;
use crate::views::topic;
use smooth_core::ai::{self, Turn};
use smooth_core::command::{self, Command};
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_platform::{secret, util, web};

/// Under this name Windows keeps the key for the service at this address. Each has its own, so
/// that no service is ever given another's.
pub fn key_name(url: &str) -> String {
    let url = ai::endpoint(url);
    if ai::official(&url) {
        "Smooth/anthropic-api-key".into()
    } else {
        format!("Smooth/api-key/{}", ai::host(&url))
    }
}

/// The models chosen: for hard work and for simple questions.
pub fn models(cfg: &smooth_core::config::Ai) -> (String, String) {
    let or = |own: &str, ours: &str| if own.trim().is_empty() { ours.to_string() } else { own.trim().to_string() };
    (or(&cfg.strong, ai::OPUS), or(&cfg.simple, ai::HAIKU))
}
/// More than this is not sent along.
const LARGEST: u64 = 20 << 20;

/// What a refusal of the service means, in words.
fn reason(why: &str) -> String {
    let why = why.trim();
    let known = match why.split(':').next().unwrap_or(why) {
        "HTTP 401" | "HTTP 403" => tr("The key was not accepted"),
        "HTTP 402" | "HTTP 429" => tr("No credit left, or too many requests"),
        "HTTP 404" => tr("No such address or model"),
        _ => return why.to_string(),
    };
    format!("{known} ({why})")
}

/// The commands of a reply that only make something: nothing else is done on its word.
pub fn commands(d: &ai::Draft) -> Vec<Command> {
    d.commands
        .iter()
        .filter_map(|c| command::parse(c))
        .filter(|c| matches!(c, Command::Project(_) | Command::Task(_) | Command::Reminder(_) | Command::Note(_) | Command::Timer { .. }))
        .collect()
}

#[derive(Default)]
pub struct Chat {
    pub turns: Vec<Turn>,
    pub files: Vec<String>,
    pub planning: bool,
    /// A sentence being turned into commands; it is `planning` too, being shown before it is done.
    pub acting: bool,
    pub busy: bool,
    pub draft: Option<ai::Draft>,
    pub error: Option<String>,
    /// Which question is being waited for.
    pub waiting: u64,
    pub model: String,
}

impl Chat {
    /// The last thing Claude said, when it was words.
    pub fn answer(&self) -> Option<&str> {
        self.turns.last().filter(|t| !t.mine && !self.planning).map(|t| t.text.as_str())
    }
}

impl App {
    /// Begin a conversation in the search bar.
    pub fn ask(&mut self, question: String, planning: bool) {
        self.ask_for(question, planning, false);
    }

    /// Have a sentence turned into commands, to be looked over before they are done.
    pub fn ask_to_do(&mut self, sentence: String) {
        self.ask_for(sentence, true, true);
    }

    fn ask_for(&mut self, question: String, planning: bool, acting: bool) {
        if !self.st.ai_key {
            self.close(true);
            self.say(tr("Assistant"), tr("Add your API key in Settings"));
            return;
        }
        let files = self.st.attached.clone();
        if self.panel() != Some(&What::Spotlight) {
            self.open(What::Spotlight, Some(self.here()), None);
        }
        let (strong, simple) = models(&self.st.cfg.ai);
        let model = if planning || !self.st.cfg.ai.quick { strong } else { simple };
        self.st.chat = Some(Chat { files, planning, acting, model, ..Default::default() });
        self.st.attached.clear();
        self.say_on(question);
    }

    /// Send each of the two models the shortest of questions, to see that they can be reached.
    pub fn test_key(&mut self) {
        // What is typed and not yet entered counts too. The address first: the key belongs to it.
        for f in [Field::ApiUrl, Field::ApiKey, Field::StrongModel, Field::SimpleModel] {
            if !self.st.draft(f).trim().is_empty() {
                self.st.field = Some(f);
                self.submit(f);
            }
        }
        self.set_field(None);
        self.dirty |= topic::VIEW;
        // An address that was not taken is still in its field; the old one must not pass for it.
        if !self.st.draft(Field::ApiUrl).trim().is_empty() {
            self.st.probe = Probe::Done(false, tr("The address has to begin with https://").to_string());
            return;
        }
        if !self.st.ai_key {
            self.st.probe = Probe::Done(false, tr("Type the key first").to_string());
            return;
        }
        self.st.asked += 1;
        let n = self.st.asked;
        self.st.probe = Probe::Busy(n);
        if self.run.hands_off {
            return;
        }
        let (strong, simple) = models(&self.st.cfg.ai);
        let url = ai::endpoint(&self.st.cfg.ai.url);
        let name = key_name(&url);
        let today = self.st.today();
        let link = self.link.clone();
        util::thread("claude", move || {
            let found = (|| {
                let key = secret::read(&name).ok_or_else(|| tr("Type the key first").to_string())?;
                let mut all = vec![strong];
                if simple != all[0] {
                    all.push(simple);
                }
                let turns = [Turn { mine: true, text: "Reply with OK".into() }];
                for model in &all {
                    let body = ai::body(&ai::Ask { url: &url, model, about: "", today, turns: &turns, files: &[], planning: false, acting: false });
                    let fail = |why: String| format!("{model}: {why}");
                    let text = web::ask_within(&url, &ai::headers(&key, &url, model), &body, 30_000).map_err(|e| fail(reason(&e.message())))?;
                    if matches!(ai::read(&text), Err(ai::Refused::Unreadable)) {
                        return Err(fail(tr("The reply could not be read").to_string()));
                    }
                }
                Ok(all.join(", "))
            })();
            link.send(Msg::Probed(n, found));
        });
    }

    pub fn probed(&mut self, n: u64, found: Result<String, String>) {
        if self.st.probe != Probe::Busy(n) {
            return;
        }
        self.st.probe = match found {
            Ok(models) => Probe::Done(true, models),
            Err(why) => Probe::Done(false, why),
        };
        self.dirty |= topic::VIEW;
    }

    /// Say one more thing and wait for the reply.
    pub fn say_on(&mut self, text: String) {
        let turn = self.st.asked + 1;
        let Some(chat) = self.st.chat.as_mut().filter(|c| !c.busy) else { return };
        self.st.asked = turn;
        chat.turns.push(Turn { mine: true, text });
        (chat.busy, chat.error, chat.waiting) = (true, None, turn);
        self.st.drafts.insert(Field::Search, TextBox::default());
        (self.st.results, self.st.selected) = (vec![], 0);
        self.dirty |= topic::VIEW | topic::SEARCH | topic::EDIT;
        if self.run.hands_off {
            return;
        }
        let (turns, files, planning, model) = (chat.turns.clone(), chat.files.clone(), chat.planning, chat.model.clone());
        let acting = chat.acting;
        let url = ai::endpoint(&self.st.cfg.ai.url);
        let name = key_name(&url);
        let (about, today) = (self.st.cfg.ai.about.clone(), self.st.today());
        let link = self.link.clone();
        util::thread("claude", move || {
            let reply = (|| {
                let key = secret::read(&name).ok_or_else(|| tr("Add your API key in Settings").to_string())?;
                let mut read = vec![];
                let mut size = 0;
                for path in &files {
                    let unreadable = || format!("{}: {path}", tr("This file cannot be sent"));
                    size += std::fs::metadata(path).map_err(|_| unreadable())?.len();
                    if size > LARGEST {
                        return Err(unreadable());
                    }
                    let name = path.rsplit('\\').next().unwrap_or(path);
                    read.push(ai::attached(name, std::fs::read(path).map_err(|_| unreadable())?).ok_or_else(unreadable)?);
                }
                let body = ai::body(&ai::Ask { url: &url, model: &model, about: &about, today, turns: &turns, files: &read, planning, acting });
                let text = web::ask_slowly(&url, &ai::headers(&key, &url, &model), &body).map_err(|e| format!("{}: {}", tr("The AI could not be asked"), e.message()))?;
                ai::read(&text).map_err(|e| match e {
                    ai::Refused::Declined => tr("The AI declined to answer this").to_string(),
                    ai::Refused::Unreadable => tr("The reply could not be read").to_string(),
                })
            })();
            link.send(Msg::Claude(turn, reply));
        });
    }

    pub fn claude_said(&mut self, turn: u64, reply: Result<ai::Reply, String>) {
        let today = self.st.today();
        if let (Ok(r), Some(model)) = (&reply, self.st.chat.as_ref().map(|c| c.model.clone())) {
            let listed = ai::official(&ai::endpoint(&self.st.cfg.ai.url));
            self.st.ai_used.add(today, &model, listed, r);
            let _ = smooth_core::store::save(&util::data_dir().join("assistant.json"), &self.st.ai_used);
        }
        // What was asked and then left is no longer wanted.
        let Some(chat) = self.st.chat.as_mut().filter(|c| c.busy && c.waiting == turn) else { return };
        chat.busy = false;
        match reply {
            Ok(r) => {
                if chat.planning {
                    match ai::draft(&r.text) {
                        Some(d) => chat.draft = Some(d),
                        None => chat.error = Some(tr("The reply could not be read").to_string()),
                    }
                }
                if r.cut {
                    chat.error = Some(tr("The answer was cut off").to_string());
                }
                chat.turns.push(Turn { mine: false, text: r.text });
            }
            Err(e) => {
                chat.error = Some(e);
                // The question stays in the field, to be sent again.
                if let Some(t) = chat.turns.pop() {
                    self.st.drafts.insert(Field::Search, TextBox::new(&t.text));
                }
            }
        }
        self.dirty |= topic::VIEW | topic::SEARCH | topic::EDIT;
        if self.panel() != Some(&What::Spotlight) && self.st.chat.as_ref().is_some_and(|c| c.planning) {
            self.say(tr("Assistant"), tr("The plan is waiting in the search bar"));
        }
    }

    /// Make the proposed project.
    pub fn build_draft(&mut self) {
        let today = self.st.today();
        if self.st.chat.as_ref().is_some_and(|c| c.acting) {
            return self.do_draft();
        }
        let Some(d) = self.st.chat.as_ref().and_then(|c| c.draft.clone()).filter(|d| !d.phases.is_empty()) else { return };
        let files = self.st.chat.as_ref().map(|c| c.files.clone()).unwrap_or_default();
        let id = ai::build(&mut self.st.plan, &d, today);
        if let Some(p) = self.st.plan.project_mut(id) {
            for f in &files {
                p.notes.push_str(&format!("\n- {f}"));
            }
            // The day before it is due, a word of it at nine in the morning.
            if let Some(at) = p.due.map(|d| d.add(-1).at(9 * 60)).filter(|at| *at > util::local_now()) {
                let title = format!("{}: {}", tr("Due tomorrow"), p.name);
                self.st.reminders.add(smooth_core::remind::Wish { title, at, repeat: Default::default() });
                self.reminders_changed();
            }
        }
        self.st.built = Some(id);
        self.st.chat = None;
        self.plan_changed();
        self.show_page(id);
    }

    /// Do the commands that were shown. A project comes last, as planning it opens the bar again.
    fn do_draft(&mut self) {
        let Some(chat) = self.st.chat.as_ref().filter(|c| !c.busy) else { return };
        let mut all = chat.draft.as_ref().map(commands).unwrap_or_default();
        if all.is_empty() {
            return;
        }
        let files = chat.files.clone();
        all.sort_by_key(|c| matches!(c, Command::Project(_)));
        let n = all.len();
        self.st.chat = None;
        for c in all {
            if matches!(c, Command::Project(_)) {
                self.st.attached = files.clone();
                return self.command(c);
            }
            self.command(c);
        }
        self.close(true);
        self.say(tr("Assistant"), &format!("{}: {n}", tr("Done")));
    }

    /// Take back the project that was just built.
    pub fn unbuild(&mut self) {
        let Some(id) = self.st.built.take() else { return };
        self.st.plan.projects.retain(|p| p.id != id);
        self.st.plan_at = Some(BOARD);
        self.st.plan_pick = None;
        self.load_note();
        self.plan_changed();
    }
}
