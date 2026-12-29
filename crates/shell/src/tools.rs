//! What the reminders, the notes and the commands of the search do.
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::state::*;
use crate::views::topic;
use smooth_core::command::Command;
use smooth_core::date::DAY;
use smooth_core::edit::TextBox;
use smooth_core::store::Todo;
use smooth_core::i18n::tr;
use smooth_core::lang;
use smooth_core::memo::Memos;
use smooth_core::quickadd;
use smooth_platform::{notify, util};

/// Notifications of reminders are numbered from here, out of the way of those of Windows.
const RING: u32 = 0x7000_0000;

impl App {
    pub fn reminders_changed(&mut self) {
        self.unsaved.reminders = true;
        self.after(Tick::Save, 500);
        self.ring();
        self.dirty |= topic::LISTS | topic::VIEW;
    }

    pub fn memos_changed(&mut self) {
        self.unsaved.memos = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS | topic::VIEW;
    }

    /// Tell what has come due, and wake again for the next one.
    pub fn ring(&mut self) {
        if self.run.hands_off {
            return;
        }
        let now = util::local_now();
        let due = self.st.reminders.due(now);
        if !due.is_empty() {
            self.unsaved.reminders = true;
            self.after(Tick::Save, 500);
            for (id, title) in due {
                self.remind(id, &title);
            }
            self.dirty |= topic::LISTS | topic::VIEW | topic::NOTES | topic::PILL;
        }
        self.cancel(Tick::Remind);
        if let Some(at) = self.st.reminders.items.iter().filter(|r| !r.done && !r.rang).map(|r| r.at).min() {
            // Looked at again within the hour, so that a changed clock or a long sleep is noticed.
            self.after(Tick::Remind, (at - now).clamp(1, 3600) as u64 * 1000);
        }
    }

    fn remind(&mut self, id: u64, title: &str) {
        let n = notify::Note {
            id: RING + id as u32 % 0x0FFF_FFFF,
            app: tr("Reminder").to_string(),
            aumid: String::new(),
            title: title.to_string(),
            body: self.st.clock(smooth_core::date::minutes(util::local_now())),
            at: util::now(),
            face: None,
            link: Some("smooth:reminders".into()),
        };
        util::chime();
        self.st.notes.retain(|x| x.id != n.id);
        self.st.notes.insert(0, n.clone());
        self.keep_notes();
        // Asked for by the user: told also while others are to keep quiet.
        crate::uia::announce(self, title);
        self.toast_now(n);
    }

    /// Show a page of the window of the projects.
    pub fn show_page(&mut self, page: u64) {
        if self.panel() != Some(&What::Plan) {
            self.open(What::Plan, Some(self.here()), None);
        }
        self.act(Act::PlanOpen(Some(page)), self.keyboard());
    }

    pub fn memo_new(&mut self, text: &str) -> u64 {
        // An empty one is taken up again rather than another added.
        let empty = self.st.memos.items.iter().find(|m| m.text.trim().is_empty()).map(|m| m.id);
        let id = match empty {
            Some(id) if text.is_empty() => id,
            _ => self.st.memos.add(text, util::local_now()),
        };
        self.memos_changed();
        id
    }

    /// The folders of the settings, listed again and watched; and the names of all files, for the search.
    pub fn index_folders(&self) {
        if self.st.cfg.search.files && !self.run.hands_off {
            smooth_platform::names::refresh();
        }
        let link = self.link.clone();
        smooth_platform::folders::watch(self.st.cfg.search.folders.clone(), move |i| link.send(Msg::Index(i)));
    }

    /// Put this into the search, ready to be typed on.
    fn fill(&mut self, text: &str) {
        self.st.drafts.insert(Field::Search, TextBox::new(text));
        self.set_field(Some(Field::Search));
        self.dirty |= topic::EDIT;
        self.edited(Field::Search);
    }

    /// The panel makes way for the window of Windows, and comes back with what was chosen.
    fn browse(&mut self) {
        if self.run.hands_off || self.st.browsing.is_some() {
            return;
        }
        let typed = self.st.draft(Field::Search).to_string();
        let before = crate::answers::attaching(&typed).map_or(typed.as_str(), |x| x.0).to_string();
        self.st.browsing = Some((before, self.st.attached.clone()));
        self.close(false);
        let link = self.link.clone();
        smooth_platform::util::thread("files to attach", move || link.send(crate::jobs::Msg::Browsed(crate::pick::files())));
    }

    pub fn browsed(&mut self, files: Vec<String>) {
        let Some((typed, mut attached)) = self.st.browsing.take() else { return };
        self.open(What::Spotlight, Some(self.here()), None);
        for f in files {
            if !attached.contains(&f) {
                attached.push(f);
            }
        }
        self.st.attached = attached;
        self.fill(&typed);
    }

    /// The project meant by a name, or by the beginning of one.
    fn project_named(&self, name: &str) -> Option<u64> {
        let fold = |s: &str| smooth_core::persian::fold(s).to_lowercase();
        let name = fold(name);
        let all = &self.st.plan.projects;
        all.iter().find(|p| fold(&p.name) == name).or_else(|| all.iter().find(|p| fold(&p.name).contains(&name))).map(|p| p.id)
    }

    /// Do what was told to the search, and leave.
    pub(crate) fn command(&mut self, c: Command) {
        let files = self.st.attached.clone();
        let linked: String = files.iter().map(|p| format!("\n- {p}")).collect();
        let today = self.st.today();
        match c {
            // With a key the assistant plans it: it asks what is unclear and shows the plan first.
            Command::Project(t) if self.st.ai_key => self.ask(t, true),
            Command::Project(t) => {
                let l = lang::line(&t, true);
                let Some(e) = quickadd::parse(&l.title, today) else { return };
                let due = lang::when(&l.when, today).and_then(|w| w.end).or((e.day != today).then_some(e.day));
                let id = self.st.plan.add_project(&e.title, due);
                let note = format!("{}{linked}", l.about);
                if !note.is_empty() {
                    self.st.plan.set_note(id, None, note.trim_start());
                }
                self.plan_changed();
                self.show_page(id);
            }
            Command::Task(t) => {
                let l = lang::line(&t, true);
                let Some(e) = quickadd::parse(&l.title, today) else { return };
                let day = lang::when(&l.when, today).and_then(|w| w.end);
                let about = if l.about.is_empty() { String::new() } else { format!(" - {}", l.about) };
                let title = format!("{}{about}{}", e.title, files.iter().map(|p| format!("  {p}")).collect::<String>());
                // Into a project it is a step of it rather than a to-do of its own.
                if !l.project.is_empty() {
                    let Some(id) = self.project_named(&l.project) else { return self.say(tr("No such project"), &l.project) };
                    let due = day.or((e.day != today).then_some(e.day));
                    self.st.plan.add_part(id, None, &title, due, today);
                    self.plan_changed();
                    self.close(true);
                    return self.say(tr("Added to do"), &e.title);
                }
                self.st.todos.push(Todo { text: title, done: false, day: day.unwrap_or(e.day) });
                self.todos_changed();
                self.close(true);
                self.say(tr("Added to do"), &e.title);
            }
            Command::Reminder(t) => {
                if self.add_reminder(&t) {
                    self.close(true);
                }
            }
            Command::Note(t) => {
                let l = lang::line(&t, false);
                if !l.project.is_empty() {
                    let Some(id) = self.project_named(&l.project) else { return self.say(tr("No such project"), &l.project) };
                    let old = self.st.plan.project(id).map(|p| p.notes.clone()).unwrap_or_default();
                    let about = if l.about.is_empty() { String::new() } else { format!(" - {}", l.about) };
                    let note = format!("{old}\n{}{about}{linked}", l.title);
                    self.st.plan.set_note(id, None, note.trim_start());
                    self.plan_changed();
                    self.close(true);
                    return self.say(tr("Note saved"), &l.title);
                }
                self.memo_new(&format!("{t}{linked}"));
                self.close(true);
                self.say(tr("Note saved"), &t);
            }
            Command::Timer { secs, .. } => self.timer(secs, false),
            Command::TimerStop => {
                self.act(Act::TimerStop, self.keyboard());
                self.close(true);
            }
            Command::TimerPause => {
                self.act(Act::TimerPause, self.keyboard());
                self.close(true);
            }
            Command::Ask(t) => self.ask(t, false),
            Command::Plan(t) => self.ask(t, true),
            Command::Do(t) => self.ask_to_do(t),
            Command::Vault(_) => self.open_window(What::Vault),
            Command::Help => {}
        }
    }

    pub fn tool(&mut self, t: Tool) {
        match t {
            Tool::Attach(path) => {
                if !self.st.attached.contains(&path) {
                    self.st.attached.push(path);
                }
                let typed = self.st.draft(Field::Search).to_string();
                let before = crate::answers::attaching(&typed).map_or(typed.as_str(), |x| x.0).to_string();
                self.fill(&before);
            }
            Tool::Browse => self.browse(),
            Tool::Complete(dir) => {
                let typed = self.st.draft(Field::Search).to_string();
                let before = crate::answers::attaching(&typed).map_or(typed.as_str(), |x| x.0).to_string();
                self.fill(&format!("{before}#{dir}"));
            }
            Tool::Unattach(i) => {
                if i < self.st.attached.len() {
                    self.st.attached.remove(i);
                }
                self.dirty |= topic::VIEW | topic::SEARCH;
            }
            Tool::Build => self.build_draft(),
            Tool::Unbuild => self.unbuild(),
            Tool::EndChat => {
                self.st.chat = None;
                self.fill("");
                self.dirty |= topic::VIEW;
            }
            Tool::TestKey => self.test_key(),
            Tool::ForgetKey => {
                self.st.probe = Probe::Never;
                smooth_platform::secret::delete(&crate::assist::key_name(&self.st.cfg.ai.url));
                self.st.ai_key = false;
                self.dirty |= topic::VIEW;
            }
            Tool::RemoveFolder(i) => {
                if i < self.st.cfg.search.folders.len() {
                    self.set(|c| {
                        c.search.folders.remove(i);
                    });
                    self.index_folders();
                    self.dirty |= topic::VIEW;
                }
            }
            Tool::AddFolder(dir) => {
                if !self.st.cfg.search.folders.contains(&dir) {
                    self.set(|c| c.search.folders.push(dir.clone()));
                }
                self.index_folders();
                self.say(tr("Folder added"), &dir);
            }
            Tool::Cmd(c) => self.command(c),
            Tool::Fill(text) => self.fill(&text),
            Tool::Page(p) => self.show_page(p),
            Tool::VaultEnter => self.vault_enter(),
            Tool::VaultChange => {
                for f in [Field::VaultPass, Field::VaultNew, Field::VaultAgain] {
                    self.st.drafts.remove(&f);
                }
                if let Some(v) = self.st.vault.as_mut() {
                    (v.changing, v.shown, v.sure) = (!v.changing, None, None);
                    let first = v.changing.then_some(Field::VaultPass);
                    self.set_field(first);
                    self.vault_used();
                }
            }
            Tool::VaultRekey => self.vault_rekey(),
            Tool::VaultAdd => self.vault_add(),
            Tool::VaultLock => self.vault_lock(),
            Tool::VaultShow(i) => {
                if let Some(v) = self.st.vault.as_mut() {
                    v.shown = (v.shown != Some(i)).then_some(i);
                    v.sure = None;
                    self.vault_used();
                }
            }
            Tool::VaultCopy(i) => self.vault_copy(i),
            Tool::VaultDelete(i) => {
                let Some(v) = self.st.vault.as_mut().filter(|v| i < v.items.len()) else { return };
                // Gone for good, so it takes a second click.
                if v.sure != Some(i) {
                    v.sure = Some(i);
                } else {
                    let gone = v.items.remove(i);
                    (v.sure, v.shown) = (None, None);
                    if !self.vault_save() {
                        if let Some(v) = self.st.vault.as_mut() {
                            v.items.insert(i, gone);
                        }
                    }
                }
                self.vault_used();
            }
            Tool::Memo(id) => {
                self.show_page(MEMOS);
                self.tool(Tool::MemoOpen(id));
            }
            Tool::RemindDone(id) => {
                self.st.reminders.toggle(id);
                self.reminders_changed();
            }
            Tool::RemindDelete(id) => {
                self.st.reminders.remove(id);
                self.reminders_changed();
            }
            Tool::RemindSnooze(id, secs) => {
                self.st.reminders.snooze(id, secs, util::local_now());
                self.reminders_changed();
            }
            Tool::MemoNew => {
                let id = self.memo_new("");
                self.st.memo_at = Some(id);
                self.load_note();
                self.set_field(Some(Field::Notes));
            }
            Tool::MemoOpen(id) => {
                self.st.memo_at = Some(id);
                self.load_note();
                self.set_field(Some(Field::Notes));
                self.dirty |= topic::VIEW;
            }
            Tool::MemoDelete(id) => {
                self.st.memos.remove(id);
                self.st.memo_at = self.st.memos.listed().first().map(|m| m.id);
                self.load_note();
                self.memos_changed();
            }
        }
    }

    /// A reminder written in a field or in the search.
    pub fn add_reminder(&mut self, text: &str) -> bool {
        let Some(w) = smooth_core::lang::reminder(text, util::local_now()) else { return false };
        let when = crate::views::keep::when(&self.st, w.at, w.repeat);
        let title = w.title.clone();
        self.st.reminders.add(w);
        self.reminders_changed();
        self.say(tr("Reminder set"), &format!("{title}  ·  {when}"));
        true
    }
}

/// Old notes that were never written in are let go.
pub fn tidy(m: &mut Memos, now: i64) {
    m.items.retain(|x| !x.text.trim().is_empty() || now - x.at < DAY);
}

/// How long the locked folder stays open when nothing is done with it, and a copied secret
/// stays on the clipboard.
const LOCK_AFTER: u64 = 5 * 60_000;
const FORGET_AFTER: u64 = 45_000;

impl App {
    fn vault_path() -> std::path::PathBuf {
        util::data_dir().join("vault.bin")
    }

    /// Start counting the minutes again, and draw what changed.
    fn vault_used(&mut self) {
        self.cancel(Tick::Vault);
        if self.st.vault.is_some() {
            self.after(Tick::Vault, LOCK_AFTER);
        }
        self.dirty |= topic::VIEW | topic::SEARCH | topic::EDIT;
    }

    pub fn vault_lock(&mut self) {
        self.st.vault = None;
        for f in [Field::VaultPass, Field::VaultNew, Field::VaultAgain, Field::VaultName, Field::VaultValue] {
            self.st.drafts.remove(&f);
        }
        // What was found in it is not to be left in the list.
        self.st.results.retain(|h| !matches!(h.act, Act::Tool(Tool::VaultCopy(_))));
        self.st.selected = 0;
        self.vault_used();
    }

    /// Seal everything again under a new password. The old one must be given: an open folder
    /// left alone must not be enough to take it over.
    pub fn vault_rekey(&mut self) {
        let [old, new, again] = [Field::VaultPass, Field::VaultNew, Field::VaultAgain].map(|f| self.st.draft(f).to_string());
        // Enter goes on to the first field still empty.
        for (f, t) in [(Field::VaultPass, &old), (Field::VaultNew, &new), (Field::VaultAgain, &again)] {
            if t.is_empty() {
                return self.set_field(Some(f));
            }
        }
        if new != again {
            return self.say(tr("Locked folder"), tr("The two passwords differ"));
        }
        if new.chars().count() < 8 {
            return self.say(tr("Locked folder"), tr("Use at least 8 characters"));
        }
        if std::fs::read(Self::vault_path()).ok().and_then(|file| smooth_platform::vault::open(&old, &file)).is_none() {
            return self.say(tr("Locked folder"), tr("The current password is not right"));
        }
        let Some(key) = smooth_platform::vault::create(&new) else { return self.say(tr("Locked folder"), tr("It could not be saved")) };
        let Some(v) = self.st.vault.as_mut() else { return };
        let was = std::mem::replace(&mut v.key, key);
        if !self.vault_save() {
            // The file still opens with the old one.
            if let Some(v) = self.st.vault.as_mut() {
                v.key = was;
            }
            return;
        }
        if let Some(v) = self.st.vault.as_mut() {
            v.changing = false;
        }
        self.set_field(None);
        for f in [Field::VaultPass, Field::VaultNew, Field::VaultAgain] {
            self.st.drafts.remove(&f);
        }
        self.say(tr("Locked folder"), tr("The password was changed"));
        self.vault_used();
    }

    /// Enter on a password field: make the folder, or open it.
    pub fn vault_enter(&mut self) {
        let pass = self.st.draft(Field::VaultPass).to_string();
        if pass.is_empty() {
            return self.set_field(Some(Field::VaultPass));
        }
        let path = Self::vault_path();
        self.st.vault_there = path.exists();
        let made = if self.st.vault_there {
            std::fs::read(&path).ok().and_then(|file| smooth_platform::vault::open(&pass, &file)).and_then(|(key, plain)| Some((key, serde_json::from_slice(&plain).ok()?)))
        } else if self.st.draft(Field::VaultAgain).is_empty() {
            return self.set_field(Some(Field::VaultAgain));
        } else if self.st.draft(Field::VaultAgain) != pass {
            return self.say(tr("Locked folder"), tr("The two passwords differ"));
        } else if pass.chars().count() < 8 {
            return self.say(tr("Locked folder"), tr("Use at least 8 characters"));
        } else {
            smooth_platform::vault::create(&pass).map(|key| (key, vec![]))
        };
        let Some((key, items)) = made else {
            return self.say(tr("Locked folder"), tr("That password does not open it"));
        };
        self.st.vault = Some(Vault { key, items, shown: None, sure: None, changing: false });
        if !self.st.vault_there && !self.vault_save() {
            self.st.vault = None;
            return;
        }
        self.st.vault_there = true;
        for f in [Field::VaultPass, Field::VaultAgain] {
            self.st.drafts.remove(&f);
        }
        self.set_field(None);
        self.vault_used();
    }

    pub fn vault_add(&mut self) {
        let name = self.st.draft(Field::VaultName).trim().to_string();
        let text = self.st.draft(Field::VaultValue).to_string();
        if name.is_empty() {
            return self.set_field(Some(Field::VaultName));
        }
        if text.is_empty() {
            return self.set_field(Some(Field::VaultValue));
        }
        let Some(v) = self.st.vault.as_mut() else { return };
        v.items.push(smooth_core::vault::Item { name, text });
        if self.vault_save() {
            for f in [Field::VaultName, Field::VaultValue] {
                self.st.drafts.remove(&f);
            }
            self.set_field(Some(Field::VaultName));
        } else if let Some(v) = self.st.vault.as_mut() {
            v.items.pop();
        }
        self.vault_used();
    }

    fn vault_save(&mut self) -> bool {
        let done = self.st.vault.as_ref().is_some_and(|v| {
            let file = serde_json::to_vec(&v.items).ok().and_then(|plain| smooth_platform::vault::seal(&v.key, &plain));
            file.is_some_and(|f| smooth_core::store::write_atomic(&Self::vault_path(), &f).is_ok())
        });
        if !done {
            self.say(tr("Locked folder"), tr("It could not be saved"));
        }
        done
    }

    fn vault_copy(&mut self, i: usize) {
        let Some((name, text)) = self.st.vault.as_ref().and_then(|v| v.items.get(i)).map(|x| (x.name.clone(), x.text.clone())) else { return };
        if !self.run.hands_off && smooth_platform::clipboard::write_secret(self.link_host(), &text) {
            self.close(true);
            // The name alone: the secret is never shown in a message.
            self.say(tr("Copied"), &name);
            self.st.secret_copied = Some(text);
            self.cancel(Tick::Forget);
            self.after(Tick::Forget, FORGET_AFTER);
        }
        self.vault_used();
    }

    pub fn vault_forget(&mut self) {
        if let Some(text) = self.st.secret_copied.take() {
            smooth_platform::clipboard::forget(self.link_host(), &text);
        }
    }
}
