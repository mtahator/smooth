//! Doing what was asked for.
use crate::app::{App, Tick};
use crate::jobs::{self, Msg};
use crate::overlay::{grows_from, panel_owner, Slot, DIALOG, VAULT_WINDOW};
use crate::state::*;
use crate::surface::{Poke, STEP};
use crate::views::topic;
use smooth_core::edit::TextBox;
use smooth_core::i18n::tr;
use smooth_core::removal::Remove;
use smooth_core::stash::StashKind;
use smooth_core::store::{OwnEvent, Todo};
use smooth_core::config::Island;
use smooth_core::{quickadd, Rect};
use smooth_platform::{apps, audio, clipboard, keys, media, net, notify, power, taskbar, tray, util, wallpaper, wins};
use std::time::{Duration, Instant};

/// Where an action was started.
#[derive(Clone, Copy)]
pub struct At {
    pub monitor: isize,
    pub slot: Slot,
    pub from: Rect,
    pub x: f32,
    pub y: f32,
}

impl App {
    pub fn act(&mut self, a: Act, mut at: At) {
        let island = at.slot == Slot::Bar(Island::Pill) && self.st.cfg.bar.side(Island::Pill) == smooth_core::config::Edge::Top;
        // Something that leads elsewhere: the island has done its part and gathers itself up.
        let leaves = island
            && match &a {
                Act::Open(w) => !matches!(w, What::Menu(_)),
                Act::Toggle(_) | Act::Url(_) | Act::App(_) | Act::NewWindow(_) | Act::NoteOpen(_) | Act::NoteShow(_) | Act::Agent(_) | Act::PlanShow(..) => true,
                _ => false,
            };
        // What opens from it stands in the middle of the screen, not under the key that was pressed.
        if leaves {
            if let Some(w) = self.screen(at.monitor).map(|s| s.ctx.w) {
                at.from = Rect { x: w / 2.0, y: 0.0, w: 0.0, h: 0.0 };
            }
        }
        self.perform(a, at);
        if leaves {
            self.shut = true;
            self.cancel(Tick::Open);
            self.close_island();
            self.after(Tick::Look, 50);
        }
    }
    fn perform(&mut self, a: Act, at: At) {
        // A menu is gone once something was chosen from it.
        if at.slot == Slot::Menu {
            self.close_menu();
        }
        match a {
            Act::None | Act::Slide(_) => {}
            Act::Tool(t) => self.tool(t),
            Act::Open(What::Menu(m)) => {
                // A menu of the bar has nothing to do with the panel that is open next to it.
                if matches!(at.slot, Slot::Bar(i) if self.panel().is_some_and(|p| grows_from(&self.st, p) != Some(i))) {
                    self.close(false);
                }
                self.open_menu(What::Menu(m), at.monitor, at.x, at.y)
            }
            // It must not take the keyboard from whatever the screenshot is for.
            Act::Open(What::Shot) => self.open_soft(What::Shot, at.monitor, at.from),
            Act::Open(w) => {
                let from = matches!(w, What::Windows(_)).then_some(at.from);
                self.open(w, Some(at.monitor), from)
            }
            Act::Toggle(w) => {
                if self.is_open(&w, at.monitor) && !self.soft {
                    self.close(true)
                } else {
                    let from = (self.st.cfg.bar.floating_panels && panel_owner(&w).is_some() || matches!(w, What::Widget(smooth_core::config::Island::Apps) | What::Clock)).then_some(at.from);
                    self.open(w, Some(at.monitor), from)
                }
            }
            Act::Close if at.monitor == DIALOG || at.monitor == VAULT_WINDOW => self.close_window(at.monitor),
            Act::Close => self.close(true),
            Act::Island(card) => {
                // Looked at, they leave the island; the list of notifications still has them.
                if card == crate::state::Card::Notes {
                    self.st.notes_top = 0;
                    self.st.unfolded.clear();
                    let mut seen = std::mem::take(&mut self.st.unseen);
                    seen.append(&mut self.st.viewing);
                    self.st.viewing = seen;
                    if self.st.toast.as_ref().is_some_and(|t| t.to == To::Sender) {
                        self.st.toast = None;
                    }
                    self.dirty |= topic::PILL;
                }
                self.st.island = Some(card);
                self.dirty |= topic::VIEW;
            }
            Act::NextLanguage => {
                keys::next_language();
                self.after(Tick::Lang, 150);
            }
            Act::TimerAdd(more) => {
                if let Some(t) = &mut self.st.timer {
                    let d = Duration::from_secs(more as u64);
                    t.total += more;
                    match &mut t.paused {
                        Some(left) => *left += d,
                        None => t.ends += d,
                    }
                }
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER | topic::VIEW;
            }
            Act::Arrange(on) => {
                self.close(false);
                (self.st.arrange, self.st.peek) = (on, None);
                self.dirty |= topic::VIEW;
                self.aside();
            }

            Act::App(id) => self.app(&id, at.monitor),
            Act::Windows(id) => self.open(What::Windows(id), Some(at.monitor), Some(at.from)),
            Act::Launch(id) => self.launch(id, false),
            Act::Admin(id) => self.launch(id, true),
            Act::NewWindow(id) => self.launch(id, false),
            Act::Pin(id) => {
                let mut v = self.st.pins().to_vec();
                if !v.contains(&id) {
                    v.push(id);
                }
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::Unpin(id) => {
                let mut v = self.st.pins().to_vec();
                v.retain(|p| *p != id);
                self.set(|c| c.bar.pins = Some(v));
            }
            Act::StartPin(id, on) => {
                let mut v = crate::views::start::pinned(&self.st);
                v.retain(|p| *p != id);
                if on {
                    v.push(id);
                }
                self.set(|c| c.bar.start_pins = Some(v));
            }
            Act::Uninstall(id) => {
                self.expect();
                self.close(false);
                if let Some(a) = self.st.app(&id).cloned() {
                    if matches!(a.remove, Remove::Package(_)) {
                        self.say(&tr("Uninstalling {}").replace("{}", &a.name), "");
                    }
                    jobs::uninstall(&self.link, a);
                }
            }
            Act::HideApp(id) => self.set(|c| c.bar.hidden_apps.push(id)),
            Act::ChooseIcon(id) => {
                self.close(false);
                jobs::choose_icon(&self.link, id);
            }
            Act::ResetIcon(id) => self.set(|c| {
                c.bar.icons.remove(&id);
            }),
            Act::CloseApp(id) => {
                for h in self.windows_of(&id, at.monitor) {
                    wins::close(h);
                }
            }
            Act::EndTask(id) => {
                let mut pids: Vec<u32> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd) == Some(&id)).map(|w| w.pid).collect();
                pids.sort_unstable();
                pids.dedup();
                let failed = pids.into_iter().filter(|p| !wins::end_task(*p)).count();
                if failed > 0 {
                    self.say(tr("Windows did not allow it"), &self.st.app_name(&id));
                }
            }
            Act::EndProcess(pid) => {
                if !wins::end_task(pid) {
                    self.say(tr("Windows did not allow it"), "");
                }
            }
            Act::Window(h) => {
                self.close(false);
                wins::activate(h);
            }
            Act::CloseWindow(h) => {
                wins::close(h);
                self.after(Tick::Windows, 200);
            }

            Act::Media(c) => {
                if c == media::Cmd::Toggle {
                    // Do not wait for the player to answer.
                    if let Some(t) = &mut self.st.track {
                        (t.position, t.at, t.playing) = (t.now(), Instant::now(), !t.playing);
                        self.dirty |= topic::MEDIA;
                    }
                }
                let _ = self.to.media.send(c);
            }
            Act::Timer(s) => self.timer(s, false),
            Act::Focus => self.timer(self.st.cfg.home.focus_minutes * 60, true),
            Act::TimerPause => {
                if let Some(t) = &mut self.st.timer {
                    match t.paused.take() {
                        Some(left) => t.ends = Instant::now() + left,
                        None => t.paused = Some(t.left()),
                    }
                }
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }
            Act::TimerStop => {
                self.st.timer = None;
                self.cancel(Tick::Second);
                self.dirty |= topic::TIMER;
            }

            Act::Tab(t) => {
                self.set_field(None);
                self.st.tab = t;
                self.dirty |= topic::VIEW;
            }
            Act::Paste(id) => self.paste(id),
            Act::StashCopy(id) => self.copy_item(id),
            Act::Sort(s) => self.sort_clips(s),
            Act::Edit(p) => self.draw_on(p),
            Act::StashPin(id) => {
                if let Some(i) = self.st.stash.items.iter_mut().find(|i| i.id == id) {
                    i.pinned ^= true;
                }
                self.forget_pictures(vec![]);
            }
            Act::StashDelete(id) => {
                let gone = self.st.stash.remove(id);
                self.forget_pictures(gone);
            }
            Act::StashClear => {
                let gone = self.st.stash.clear();
                self.forget_pictures(gone);
            }
            Act::TodoDone(i) => {
                if let Some(t) = self.st.todos.get_mut(i) {
                    t.done ^= true;
                }
                self.todos_changed();
            }
            Act::TodoDelete(i) => {
                if i < self.st.todos.len() {
                    self.st.todos.remove(i);
                }
                self.todos_changed();
            }
            Act::Agent(id) => {
                if self.st.toast.as_ref().is_some_and(|t| t.to == To::Thread(id.clone())) {
                    self.st.toast = None;
                    self.dirty |= topic::NOTES;
                }
                if let Some(link) = smooth_platform::agents::root().and_then(|r| smooth_platform::agents::link(&r, &id)) {
                    self.act(Act::Url(link), at);
                }
            }
            Act::NoteOpen(id) => {
                let note = self.st.notes.iter().find(|n| n.id == id).or(self.st.toast.as_ref().map(|t| &t.note)).cloned();
                self.dismiss(id);
                match note {
                    Some(notify::Note { link: Some(l), .. }) => self.act(Act::Url(l), at),
                    Some(n) if !n.aumid.is_empty() => self.show(&self.st.sender(&n)),
                    _ => {}
                }
            }
            Act::NoteDismiss(id) => self.dismiss(id),
            Act::NoteShow(i) => {
                let Some(n) = self.take_note(i) else { return };
                match n {
                    notify::Note { link: Some(l), .. } => self.act(Act::Url(l), at),
                    n if !n.aumid.is_empty() => self.show(&self.st.sender(&n)),
                    _ => {}
                }
            }
            Act::NoteDrop(i) => {
                self.take_note(i);
            }
            Act::NoteFold(app) => {
                match self.st.unfolded.iter().position(|a| *a == app) {
                    Some(i) => {
                        self.st.unfolded.remove(i);
                    }
                    None => self.st.unfolded.push(app),
                }
                self.st.notes_top = 0;
                self.dirty |= topic::NOTES | topic::VIEW | topic::PILL;
            }
            Act::NoteDropApp(app) => {
                let ids: Vec<u32> = self.st.notes.iter().filter(|n| crate::history::key(n) == app).map(|n| n.id).collect();
                for id in ids {
                    self.dismiss(id);
                }
                if self.st.island == Some(crate::state::Card::Notes) && self.st.viewing.is_empty() {
                    self.close_island();
                }
                self.dirty |= topic::VIEW | topic::PILL;
            }
            Act::NoteMute(app) => {
                let k = app.clone();
                if self.st.cfg.alerts.muted.contains(&app) {
                    self.set(move |c| c.alerts.muted.retain(|x| *x != k));
                } else {
                    self.set(move |c| c.alerts.muted.push(k));
                    // It leaves the island; the list still has what it said.
                    self.st.unseen.retain(|n| n.aumid != app);
                    self.st.viewing.retain(|n| n.aumid != app);
                    if self.st.toast.as_ref().is_some_and(|t| t.note.aumid == app) {
                        self.st.toast = None;
                    }
                    if self.st.island == Some(crate::state::Card::Notes) && self.st.viewing.is_empty() {
                        self.close_island();
                    }
                }
                self.dirty |= topic::NOTES | topic::VIEW | topic::PILL;
            }
            Act::NotesClear => {
                let _ = self.to.notes.send(notify::Cmd::Clear);
                self.st.notes.clear();
                self.st.unseen.clear();
                self.st.viewing.clear();
                self.keep_notes();
                self.st.toast = None;
                self.dirty |= topic::NOTES;
            }
            Act::CopyCode => {
                if let Some(c) = self.st.code.clone() {
                    if self.copy(&c.digits) {
                        self.st.code = Some(Code { copied: true, until: Instant::now() + Duration::from_millis(1800), ..c });
                        self.dirty |= topic::PILL;
                    }
                }
            }

            Act::PlanOpen(p) => {
                self.set_field(None);
                (self.st.plan_at, self.st.plan_pick, self.st.plan_sure) = (p, None, false);
                if p == Some(MEMOS) && self.st.memo_at.and_then(|id| self.st.memos.get(id)).is_none() {
                    self.st.memo_at = self.st.memos.listed().first().map(|m| m.id);
                }
                self.load_note();
                // On the work page one can type at once.
                if p == Some(WORK) {
                    self.st.work_pick = None;
                    self.set_field(Some(Field::Work));
                }
                self.dirty |= topic::VIEW;
            }
            Act::PlanPick(t) => {
                self.set_field(None);
                (self.st.plan_pick, self.st.plan_sure) = (t, false);
                self.load_note();
                self.dirty |= topic::VIEW;
            }
            Act::PlanTab(t) => {
                self.set_field(None);
                (self.st.plan_tab, self.st.plan_sure) = (t, false);
                self.load_note();
                self.dirty |= topic::VIEW;
            }
            Act::PlanFull => {
                self.st.plan_full ^= true;
                self.dirty |= topic::VIEW;
            }
            Act::PlanShift(t, by) => self.retime(t, by.into(), 0),
            Act::PlanStretch(t, by) => self.retime(t, 0, by.into()),
            // Pressed with the keyboard it only opens the details.
            Act::PlanBar(t, _) => self.act(Act::PlanPick(Some(t)), at),
            Act::PlanShow(project, task) => {
                self.act(Act::Open(What::Plan), at);
                (self.st.plan_at, self.st.plan_pick) = (Some(project), Some(task));
                self.load_note();
                self.dirty |= topic::VIEW;
            }
            Act::StepDone(project, task) => {
                let today = self.st.today();
                if self.st.plan.finish(project, task, true, today) {
                    self.plan_changed();
                }
            }
            Act::NoteCheck(line) => {
                let t = self.st.drafts.entry(Field::Notes).or_default();
                t.text = smooth_core::markdown::toggle(&t.text, line);
                self.keep_note();
                self.dirty |= topic::EDIT | topic::VIEW;
            }
            Act::NoteTick(project, task, line) => {
                let Some(text) = self.st.plan.note(project, task).map(|t| smooth_core::markdown::toggle(t, line)) else { return };
                if self.st.plan.set_note(project, task, &text) {
                    if self.st.note_of == Some((project, task)) {
                        self.load_note();
                    }
                    self.plan_changed();
                }
            }
            Act::Nothing => {}
            Act::WorkPause => {
                if self.st.work.pause(smooth_platform::util::local_now()) {
                    self.work_changed();
                }
            }
            Act::WorkResume => {
                if self.st.work.resume(smooth_platform::util::local_now()) {
                    self.work_changed();
                }
            }
            Act::WorkStop => {
                if self.st.work.stop(smooth_platform::util::local_now()) {
                    self.work_changed();
                }
            }
            Act::WorkBreak(m) | Act::WorkStopIn(m) => {
                let now = smooth_platform::util::local_now();
                let then = if matches!(a, Act::WorkBreak(_)) {
                    self.st.work.pause(now);
                    smooth_core::track::Then::Resume
                } else {
                    smooth_core::track::Then::Stop
                };
                self.st.work.until = Some((now + m as i64 * 60, then));
                self.timer((m * 60) as _, false);
                self.work_changed();
            }
            Act::WorkPick(n) => {
                if let Some(i) = crate::views::work::ideas(&self.st).into_iter().nth(n) {
                    if self.st.work.begin(i.name, i.tag, smooth_platform::util::local_now()).is_some() {
                        self.st.drafts.insert(Field::Work, TextBox::default());
                        self.st.work_pick = None;
                        self.dirty |= topic::EDIT;
                        self.work_changed();
                    }
                }
            }
            Act::WorkAgain(id) => {
                if self.st.work.again(id, smooth_platform::util::local_now()) {
                    self.work_changed();
                }
            }
            Act::WorkDelete(id) => {
                self.st.work.delete(id);
                self.work_changed();
            }
            Act::WorkExport => {
                let path = crate::app::file("work.csv");
                let csv = self.st.work.csv(smooth_platform::util::local_now());
                if !self.run.hands_off && smooth_core::store::write_atomic(&path, csv.as_bytes()).is_ok() {
                    self.act(Act::Url(path.to_string_lossy().into_owned()), at);
                }
            }
            Act::PlanFold(t) => {
                if !self.st.plan_closed.remove(&t) {
                    self.st.plan_closed.insert(t);
                }
                self.dirty |= topic::VIEW;
            }
            Act::ProjectDelete => {
                if std::mem::replace(&mut self.st.plan_sure, true) {
                    if let Some(id) = self.st.plan_at.take() {
                        self.st.plan.projects.retain(|p| p.id != id);
                    }
                    (self.st.plan_pick, self.st.plan_sure) = (None, false);
                    self.plan_changed();
                } else {
                    self.dirty |= topic::VIEW;
                }
            }
            Act::TaskDone(t) => {
                if let Some(p) = self.st.plan_at {
                    let done = self.st.plan.project(p).and_then(|p| p.task(t)).is_some_and(|t| t.done_on.is_none());
                    let today = self.st.today();
                    self.st.plan.finish(p, t, done, today);
                    self.plan_changed();
                }
            }
            Act::TaskDoing(t) => {
                if let Some(x) = self.st.plan_at.and_then(|p| self.st.plan.project_mut(p)).and_then(|p| p.tasks.iter_mut().find(|x| x.id == t)) {
                    x.doing ^= true;
                    self.plan_changed();
                }
            }
            Act::TaskDelete(t) => {
                if let Some(p) = self.st.plan_at {
                    let today = self.st.today();
                    self.st.plan.remove_task(p, t, today);
                    self.st.plan_pick = self.st.plan_pick.filter(|x| self.st.plan.project(p).is_some_and(|p| p.task(*x).is_some()));
                    self.load_note();
                    self.plan_changed();
                }
            }
            Act::TaskLink(t) => {
                if let (Some(p), Some(first)) = (self.st.plan_at, self.st.plan_pick) {
                    self.st.plan.link(p, first, t);
                    self.plan_changed();
                }
            }
            Act::TodoToProject(i) => {
                if i < self.st.todos.len() {
                    let t = self.st.todos.remove(i);
                    self.st.plan_at = Some(self.st.plan.add_project(&t.text, None));
                    self.st.plan_pick = None;
                    self.todos_changed();
                    self.plan_changed();
                }
            }
            Act::Pick(day, start, title) => {
                self.st.picked = Some((day, start, title));
                self.dirty |= topic::VIEW;
            }
            Act::Unpick => {
                self.st.picked = None;
                self.dirty |= topic::VIEW;
            }
            Act::Day(d) => {
                self.st.picked = None;
                self.st.day = d;
                self.dirty |= topic::VIEW;
            }
            Act::Month => {
                self.st.month ^= true;
                self.dirty |= topic::VIEW;
            }
            Act::EventDelete(i) => {
                if i < self.st.own.len() {
                    self.st.own.remove(i);
                }
                self.events_changed();
            }
            Act::Field(f) => self.set_field(Some(f)),
            Act::Submit(f) => self.submit(f),
            Act::Result(i) => {
                if let Some(h) = self.st.results.get(i).cloned() {
                    self.act(h.act, at);
                }
            }

            Act::Session(s) => {
                self.close(false);
                self.save();
                match s {
                    Session::Lock => util::session::lock(),
                    Session::Sleep => util::session::sleep(),
                    Session::SignOut => util::session::sign_out(),
                    Session::Restart => util::session::restart(),
                    Session::ShutDown => util::session::shut_down(),
                }
            }

            Act::Wifi(on) => {
                self.st.net.wifi = Some(on);
                let _ = self.to.net.send(net::Cmd::WifiPower(on));
                self.dirty |= topic::NET;
            }
            Act::Bluetooth(on) => {
                self.st.net.bluetooth = Some(on);
                let _ = self.to.net.send(net::Cmd::BluetoothPower(on));
                self.dirty |= topic::NET;
            }
            Act::Connect(ssid, ask) => {
                if ask {
                    self.st.drafts.insert(Field::WifiPassword, TextBox::default());
                    self.st.wifi_ask = Some(ssid);
                    self.set_field(Some(Field::WifiPassword));
                    self.dirty |= topic::VIEW;
                } else {
                    self.st.wifi_ask = None;
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, None));
                }
            }
            Act::Disconnect => {
                let _ = self.to.net.send(net::Cmd::Disconnect);
            }
            Act::Output(id) => {
                self.st.sound.device.clone_from(&id);
                let _ = self.to.audio.send(audio::Cmd::Device(id));
                self.dirty |= topic::SOUND;
            }
            Act::Mixer => {
                self.st.mixer ^= true;
                let _ = self.to.audio.send(audio::Cmd::Watch(self.st.mixer));
                self.dirty |= topic::SOUND;
            }
            Act::Mute => {
                self.st.sound.muted ^= true;
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                self.dirty |= topic::SOUND;
            }
            Act::MuteApp(exe, on) => {
                for s in self.st.sound.sessions.iter_mut().filter(|s| s.exe == exe) {
                    s.muted = on;
                }
                let _ = self.to.audio.send(audio::Cmd::SessionMute(exe, on));
                self.dirty |= topic::SOUND;
            }
            Act::Mode(m) => {
                if power::set_mode(m) {
                    self.st.mode = Some(m);
                } else {
                    self.say(tr("Windows did not allow it"), "");
                    self.st.mode = power::mode();
                }
                self.dirty |= topic::POWER;
            }
            Act::Awake(minutes) => self.keep_awake(minutes),
            Act::Plan(id) => {
                power::set_plan(id);
                self.st.plans = power::plans();
                self.st.mode = power::mode();
                self.dirty |= topic::POWER;
            }

            Act::Tray(i) => {
                let again = self.tray_click.take().is_some_and(|(k, t)| k == i && t.elapsed() < tray::double_click_time());
                if !again {
                    self.tray_click = Some((i, Instant::now()));
                    self.later(Tick::TrayClick, tray::double_click_time().as_millis() as u64);
                }
                self.tray_icon(i, at, if again { tray::Click::Double } else { tray::Click::Left });
            }
            Act::TrayMenu(i) => {
                // Their menu must not open under our glass.
                self.close(false);
                if !self.run.hands_off {
                    util::earn_foreground();
                }
                self.tray_icon(i, at, tray::Click::Right);
            }

            Act::Wallpaper(p) => util::thread("set wallpaper", move || {
                wallpaper::set(&p);
            }),
            Act::ScreenDay(d) => {
                self.st.screen_day = d.clamp(-59, 0);
                self.dirty |= topic::VIEW | topic::SCREEN;
            }
            Act::Url(u) if u == "smooth:reminders" => self.show_page(REMINDERS),
            Act::Url(u) => {
                self.expect();
                self.close(false);
                let shot = u.starts_with("ms-screenclip:");
                util::thread("open", move || {
                    if shot {
                        // Our own panel should not be in the picture.
                        std::thread::sleep(Duration::from_millis(350));
                    }
                    util::open(&u);
                });
            }
            Act::Reveal(p) => {
                self.expect();
                self.close(false);
                util::thread("open", move || util::reveal(&p));
            }
            Act::Copy(t) => {
                if self.copy(&t) {
                    self.close(true);
                    self.say(tr("Copied"), &t);
                }
            }
            Act::Town(t) => {
                self.st.drafts.insert(Field::Town, TextBox::default());
                self.set_field(None);
                self.set(|c| c.weather.town = Some(t));
            }
            Act::Set(f) => self.set(|c| f(c)),
            Act::RecordKey(run) => {
                let again = self.st.recording != Some(run);
                self.st.recording = again.then_some(run);
                keys::RECORD.store(again, std::sync::atomic::Ordering::Relaxed);
                if again {
                    keys::start(self.link.post(Msg::Key));
                }
                self.dirty |= topic::VIEW;
            }
            Act::DropKey(run) => {
                self.set(|c| c.set_hotkey(run, None));
                self.dirty |= topic::VIEW;
            }
            Act::Autostart(on) => {
                if let Err(e) = crate::install::set_autostart(on) {
                    self.say(tr("That did not work"), &e.message());
                }
                self.st.autostart = crate::install::autostart();
                self.dirty |= topic::VIEW;
            }
            Act::ClaudeSetup => {
                match crate::install::claude_setup() {
                    Ok(()) => self.say("Claude Code", tr("Connected. The limits appear after its next answer.")),
                    Err(e) => self.say(tr("That did not work"), &e),
                }
                self.st.claude_ready = crate::install::claude_ready();
                self.dirty |= topic::VIEW | topic::LIMITS;
            }
            Act::ClaudeSignIn => {
                match crate::quota::claude_sign_in() {
                    Ok(()) => self.set(|c| c.ai.claude = true),
                    Err(e) => self.say(tr("That did not work"), tr(e)),
                }
                self.after(Tick::Limits, 0);
                self.dirty |= topic::VIEW | topic::LIMITS;
            }
            Act::LookForUpdate => self.look_for_update(),
            Act::Update => {
                if let (Some(r), false) = (self.st.update.newer().cloned(), self.st.update.busy()) {
                    self.st.update.stage = Stage::Fetching(0.0);
                    self.dirty |= topic::UPDATE;
                    crate::update::fetch(&self.link, r, self.run.trial);
                }
            }
            Act::Blackout => {
                self.close(true);
                smooth_platform::blackout::show();
            }
            Act::ColorPicker => {
                self.close(false);
                crate::pick::colour(&self.link);
            }
            Act::Quit => self.quit(),
            Act::RestartExplorer => util::thread("explorer", || {
                let mut pids: Vec<u32> = taskbar::explorer_bars().into_iter().map(wins::pid).collect();
                pids.dedup();
                for p in pids {
                    wins::end(p);
                }
                // Windows usually starts it again by itself.
                std::thread::sleep(Duration::from_secs(3));
                if taskbar::explorer_bars().is_empty() {
                    util::run("explorer.exe", "", false);
                }
            }),
        }
    }

    fn windows_of(&self, id: &str, monitor: isize) -> Vec<isize> {
        self.st.windows_on(id, monitor).iter().map(|w| w.hwnd).collect()
    }
    /// A click on an app: start it, bring it forward, put it away, or go to its next window.
    fn app(&mut self, id: &str, monitor: isize) {
        let w = self.windows_of(id, monitor);
        let front = w.iter().position(|h| *h == self.st.active);
        let away = front.is_some_and(|i| self.st.wins.iter().any(|x| x.hwnd == w[i] && x.minimized));
        let Some(first) = w.first().copied() else {
            return self.launch(id.to_string(), false);
        };
        match front.filter(|_| !away) {
            Some(i) if w.len() == 1 => {
                self.close(false);
                self.poke(id, Poke::Dip);
                wins::minimize(w[i]);
            }
            Some(_) => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                // The one at the very back comes next, so clicking again goes through all of them.
                wins::activate(*w.last().unwrap());
            }
            None => {
                self.close(false);
                self.poke(id, Poke::Hop(STEP));
                wins::activate(first);
            }
        }
    }
    /// A click on something an app said: bring it forward. Unlike a click on its icon, this never puts it away.
    fn show(&mut self, id: &str) {
        // On whatever screen it is.
        let all: Vec<isize> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd).is_some_and(|o| o == id)).map(|w| w.hwnd).collect();
        let Some(w) = smooth_core::tasks::to_show(&all, self.st.active) else {
            return self.launch(id.to_string(), false);
        };
        self.close(false);
        self.poke(id, Poke::Hop(STEP));
        wins::activate(w);
    }
    fn launch(&mut self, id: String, admin: bool) {
        self.expect();
        self.close(false);
        self.starts(&id);
        util::thread("launch", move || {
            apps::launch(&id, admin);
        });
    }
    /// For so many minutes, until told otherwise with 0, or no longer with none.
    pub fn keep_awake(&mut self, minutes: Option<i64>) {
        self.cancel(Tick::Awake);
        self.st.awake_until = None;
        if let Some(m) = minutes.filter(|m| *m > 0) {
            self.st.awake_until = Some(util::local_now() + m * 60);
            self.after(Tick::Awake, m as u64 * 60_000);
        }
        self.set(|c| c.general.awake = minutes == Some(0));
        self.stay_awake();
    }
    pub fn timer(&mut self, secs: i64, focus: bool) {
        self.st.timer = Some(Timer { total: secs, ends: Instant::now() + Duration::from_secs(secs.max(1) as u64), paused: None, focus });
        self.cancel(Tick::Second);
        self.dirty |= topic::TIMER;
        if matches!(self.panel(), Some(What::Start | What::Spotlight)) {
            self.close(true);
        }
    }
    /// Take one off the island's card, and off the list.
    fn take_note(&mut self, i: usize) -> Option<notify::Note> {
        if i >= self.st.viewing.len() {
            return None;
        }
        let n = self.st.viewing.remove(i);
        self.dismiss(n.id);
        if self.st.viewing.is_empty() {
            self.close_island();
        }
        self.dirty |= topic::VIEW;
        Some(n)
    }
    fn dismiss(&mut self, id: u32) {
        if id != 0 {
            let _ = self.to.notes.send(notify::Cmd::Remove(id));
            self.st.notes.retain(|n| n.id != id);
            self.st.unseen.retain(|n| n.id != id);
            self.st.viewing.retain(|n| n.id != id);
            self.keep_notes();
        }
        if self.st.toast.as_ref().is_some_and(|t| t.note.id == id) {
            self.st.toast = None;
        }
        self.dirty |= topic::NOTES;
    }
    fn tray_icon(&mut self, i: usize, at: At, c: tray::Click) {
        // Keyboard users can have their pointer on an entirely different monitor.
        if let (Some(t), Some(screen)) = (self.st.tray.get(i).cloned(), self.screen(at.monitor)) {
            let x = screen.m.x + (at.x * screen.scale).round() as i32;
            let y = screen.m.y + (at.y * screen.scale).round() as i32;
            // Some programs open their menu with the left button too.
            if c == tray::Click::Right || self.shown.panel.is_none() {
                self.begin_tray_menu(screen.input, t.hwnd, tray::owner_pid(&t));
            }
            tray::click(&t, c, x, y);
        }
    }
    pub fn copy(&self, t: &str) -> bool {
        // Automatic checks leave the user's clipboard alone.
        if self.run.hands_off {
            return true;
        }
        clipboard::write(self.link_host(), &clipboard::Clip::Text(t.into()))
    }
    pub fn plan_changed(&mut self) {
        self.unsaved.plan = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS | topic::VIEW;
    }
    pub fn work_shown(&self) -> bool {
        self.st.plan_at == Some(WORK) && self.panel() == Some(&What::Plan)
    }
    pub fn work_changed(&mut self) {
        self.st.work_now = smooth_platform::util::local_now();
        self.unsaved.work = true;
        self.after(Tick::Save, 500);
        self.cancel(Tick::Second);
        self.dirty |= topic::LISTS | topic::VIEW;
        // The note field of a finished work is gone with its card.
        if self.st.work.active().is_none() && self.st.island == Some(crate::state::Card::Work) {
            self.close_island();
        }
    }
    /// The clock moved: a break may be over, and what is shown counts on.
    pub fn work_tick(&mut self) {
        let now = smooth_platform::util::local_now();
        if self.run.hands_off {
            return;
        }
        self.st.work_now = now;
        if self.st.work.tick(now) {
            self.work_changed();
        } else if self.work_shown() {
            self.dirty |= topic::LISTS | topic::VIEW;
        }
    }
    pub fn todos_changed(&mut self) {
        self.unsaved.todos = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS;
    }
    pub fn events_changed(&mut self) {
        self.unsaved.own = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::AGENDA;
    }

    /// Put the notes of what is on show into the field.
    pub fn load_note(&mut self) {
        let of = self.st.plan_at.filter(|p| *p != BOARD).map(|p| (p, self.st.plan_pick));
        let text = of.and_then(|(p, t)| self.st.plan.note(p, t));
        self.st.note_of = of.filter(|_| text.is_some());
        // On the page of one's own notes the editor holds the picked one.
        let memo = self.st.memo_at.filter(|_| self.st.plan_at == Some(MEMOS)).and_then(|id| self.st.memos.get(id));
        let text = memo.map(|m| m.text.as_str()).or(text).unwrap_or("").to_string();
        self.st.drafts.insert(Field::Notes, TextBox::new(&text));
        let name = of.and_then(|(p, t)| Some(self.st.plan.project(p)?.task(t?)?.title.clone())).unwrap_or_default();
        self.st.drafts.insert(Field::Rename, TextBox::new(&name));
        self.st.note_top.set(0);
        self.st.note_seen.set(usize::MAX);
    }
    fn retime(&mut self, task: u64, shift: i64, stretch: i64) {
        let today = self.st.today();
        if let Some(p) = self.st.plan_at.and_then(|p| self.st.plan.project_mut(p)) {
            if p.retime(task, shift, stretch, today) {
                self.plan_changed();
            }
        }
    }
    /// A new name is kept as it is typed, as long as there is one.
    pub fn keep_name(&mut self) {
        let name = self.st.draft(Field::Rename).trim().to_string();
        let Some((p, Some(t))) = self.st.note_of else { return };
        let task = self.st.plan.project_mut(p).and_then(|p| p.tasks.iter_mut().find(|x| x.id == t));
        if let Some(task) = task.filter(|x| !name.is_empty() && x.title != name) {
            task.title = name;
            self.plan_changed();
        }
    }
    /// What is typed there is kept at once.
    pub fn keep_note(&mut self) {
        if self.st.plan_at == Some(MEMOS) {
            let text = self.st.draft(Field::Notes).to_string();
            if self.st.memo_at.is_some_and(|id| self.st.memos.set(id, &text, smooth_platform::util::local_now())) {
                self.memos_changed();
            }
            return;
        }
        let Some((p, t)) = self.st.note_of else { return };
        let text = self.st.draft(Field::Notes).to_string();
        if self.st.plan.set_note(p, t, &text) {
            self.plan_changed();
        }
    }
    /// Enter in a field, or the button next to it.
    pub fn submit(&mut self, f: Field) {
        let text = self.st.draft(f).trim().to_string();
        let clear = |a: &mut App| {
            a.st.drafts.insert(f, TextBox::default());
            a.dirty |= topic::EDIT;
        };
        match f {
            Field::Search | Field::Filter | Field::Clips => {}
            Field::Reminder => {
                if self.add_reminder(&text) {
                    clear(self);
                }
            }
            Field::Rename => self.set_field(None),
            Field::ApiKey => {
                self.st.probe = Probe::Never;
                if !text.is_empty() {
                    if smooth_platform::secret::write(&crate::assist::key_name(&self.st.cfg.ai.url), &text) {
                        self.st.ai_key = true;
                        clear(self);
                        self.set_field(None);
                        self.say(tr("Assistant"), tr("The key is saved"));
                    } else {
                        self.say(tr("Assistant"), tr("Windows did not keep the key"));
                    }
                    self.dirty |= topic::VIEW;
                }
            }
            Field::ApiUrl => {
                self.st.probe = Probe::Never;
                if text.is_empty() || smooth_core::ai::allowed(&text) {
                    self.set(|c| c.ai.url = text.clone());
                    self.st.ai_key = smooth_platform::secret::read(&crate::assist::key_name(&text)).is_some();
                    clear(self);
                    self.set_field(None);
                    self.say(tr("Assistant"), tr("Saved"));
                    self.dirty |= topic::VIEW;
                } else {
                    self.say(tr("Assistant"), tr("The address has to begin with https://"));
                }
            }
            Field::StrongModel | Field::SimpleModel => {
                self.st.probe = Probe::Never;
                self.set(|c| if f == Field::StrongModel { c.ai.strong = text.clone() } else { c.ai.simple = text.clone() });
                clear(self);
                self.set_field(None);
                self.say(tr("Assistant"), tr("Saved"));
                self.dirty |= topic::VIEW;
            }
            Field::VaultPass | Field::VaultAgain if self.st.vault.is_none() => self.vault_enter(),
            Field::VaultPass | Field::VaultNew | Field::VaultAgain => self.vault_rekey(),
            Field::VaultName | Field::VaultValue => self.vault_add(),
            Field::About => {
                self.set(|c| c.ai.about = text.clone());
                self.set_field(None);
                self.say(tr("Assistant"), tr("Saved"));
            }
            Field::Folder => {
                let mut dir = text.trim_matches('"').to_string();
                if !dir.ends_with('\\') {
                    dir.push('\\');
                }
                if std::path::Path::new(&dir).is_dir() {
                    clear(self);
                    self.tool(Tool::AddFolder(dir));
                    self.dirty |= topic::VIEW;
                } else {
                    self.say(tr("Folder"), tr("There is no such folder"));
                }
            }
            Field::Notes => {
                if !self.note_shorthand('\n') {
                    self.st.drafts.entry(f).or_default().insert_lines("\n");
                }
                self.dirty |= topic::EDIT;
                self.keep_note();
            }
            Field::Work => {
                // Enter on a name the arrows went to takes that one.
                if let Some(n) = self.st.work_pick {
                    return self.act(Act::WorkPick(n), self.keyboard());
                }
                if self.st.work.start_linked(&text, &self.st.plan, smooth_platform::util::local_now()).is_some() {
                    clear(self);
                    self.work_changed();
                }
            }
            Field::WorkNote => {
                if self.st.work.note(&text, smooth_platform::util::local_now()) {
                    clear(self);
                    self.work_changed();
                }
            }
            Field::Project | Field::Task => {
                let today = self.st.today();
                let Some(e) = quickadd::parse(&text, today) else { return };
                // Today goes without saying, so it is no date to hold anyone to.
                let due = (e.day != today).then_some(e.day);
                if f == Field::Project {
                    self.st.plan_at = Some(self.st.plan.add_project(&e.title, due));
                    self.st.plan_pick = None;
                } else if let Some(p) = self.st.plan_at {
                    let pick = self.st.plan_pick;
                    if self.st.plan_tab == PlanTab::Flow {
                        // In the chart a new step comes after the picked one, beside it in the tree.
                        let parent = pick.and_then(|i| self.st.plan.project(p)?.task(i)?.parent);
                        let new = self.st.plan.add_part(p, parent, &e.title, due, today);
                        if let (Some(first), Some(new)) = (pick, new) {
                            self.st.plan.link(p, first, new);
                            // One step after another is written down as a chain.
                            self.st.plan_pick = Some(new);
                        }
                    } else {
                        // In the tree it becomes a part of the picked one, which stays picked for the next.
                        self.st.plan.add_part(p, pick, &e.title, due, today);
                        if let Some(i) = pick {
                            self.st.plan_closed.remove(&i);
                        }
                    }
                }
                self.load_note();
                self.plan_changed();
                clear(self);
            }
            Field::Todo | Field::Agenda => {
                let today = self.st.today();
                let Some(e) = quickadd::parse(&text, today) else { return };
                // On another day's page a day has to be named only to mean a different one.
                let day = if f == Field::Agenda && e.day == today { self.st.day } else { e.day };
                match (f, e.minutes) {
                    (Field::Todo, None) => {
                        self.st.todos.push(Todo { text: e.title, done: false, day });
                        self.todos_changed();
                    }
                    (_, m) => {
                        self.st.own.push(OwnEvent { title: e.title, start: day.at(m.unwrap_or(0)) });
                        self.events_changed();
                        if f == Field::Todo {
                            self.st.day = day;
                        }
                    }
                }
                clear(self);
            }
            Field::Timer => {
                if let Some(s) = quickadd::duration(&text) {
                    clear(self);
                    self.set_field(None);
                    self.timer(s, false);
                }
            }
            Field::WifiPassword => {
                if let Some(ssid) = self.st.wifi_ask.take() {
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, Some(self.st.draft(f).to_string())));
                }
                clear(self);
                self.set_field(None);
                self.dirty |= topic::VIEW;
            }
            Field::Town => {
                if let Some(t) = self.st.towns.first().cloned() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| c.weather.town = Some(t));
                }
            }
            Field::Calendar => {
                let url = text.replacen("webcal://", "https://", 1);
                if url.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if url.starts_with("https://") {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.feeds.calendars.contains(&url) {
                            c.feeds.calendars.push(url)
                        }
                    });
                }
            }
            Field::Limits => {
                // Explorer copies paths in quotes.
                let from = text.trim().trim_matches('"').to_string();
                if from.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if from.starts_with("https://") || std::path::Path::new(&from).is_file() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.ai.sources.contains(&from) {
                            c.ai.sources.push(from)
                        }
                    });
                } else if !from.is_empty() {
                    self.say(tr("There is no such file"), &from);
                }
            }
            Field::Name | Field::Font | Field::Github => self.set_field(None),
        }
    }
    /// Fields that hold a setting take effect when they are left.
    pub fn commit_field(&mut self) {
        let Some(f) = self.st.field else { return };
        let t = self.st.draft(f).trim().to_string();
        match f {
            Field::Name => self.set(|c| c.general.name = t),
            Field::Font => self.set(|c| c.look.font = t),
            Field::Github => {
                // A pasted address of the profile is fine too.
                let name = t.trim_end_matches('/').rsplit(['/', '@']).next().unwrap_or("").to_string();
                self.set(|c| c.feeds.github = name)
            }
            _ => {}
        }
    }

    /// The colour under the pointer, and the click that takes it.
    pub fn picked(&mut self, p: Option<(smooth_core::color::Color, i32, i32, bool)>) {
        self.shown.picker = None;
        self.dirty |= topic::VIEW;
        let Some((c, x, y, taken)) = p else { return };
        let hex = c.hex();
        if taken {
            self.copy(&hex);
            self.keep(StashKind::Text(hex.clone()));
            self.say(tr("Copied"), &hex);
        } else {
            self.cursor_tip(hex, x, y);
        }
    }

    /// To-dos ticked off before today have done their duty.
    pub fn tidy(&mut self) {
        let today = self.st.today();
        self.st.todos.retain(|t| !(t.done && t.day < today));
        let old = self.st.now - 90 * 86400;
        self.st.own.retain(|e| e.start > old);
    }
}
