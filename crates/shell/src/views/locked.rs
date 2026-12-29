//! The locked folder, a window of its own. Nothing kept in it is drawn until it is open.
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

pub const W: f32 = 640.0;
const ROW: f32 = 56.0;

/// The whole window: what it is and the key that closes it, over the folder.
pub fn window(ui: &mut Ui) {
    let c = ui.c;
    let mut a = ui.p.area().inset(26.0, 16.0);
    let mut head = a.cut_top(42.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    ui.text(tr("Locked folder"), head, 20.0, 600, c.text);
    a.cut_top(8.0);
    page(ui, a);
}

fn page(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(open) = &st.vault else { return door(ui, a) };
    let mut head = a.cut_top(32.0);
    ui.button(head.cut_right(88.0).center(88.0, 30.0), None, tr("Lock"), Kind::Normal, Act::Tool(Tool::VaultLock));
    head.cut_right(8.0);
    if !open.changing {
        ui.button(head.cut_right(150.0).center(150.0, 30.0), None, tr("Change password"), Kind::Normal, Act::Tool(Tool::VaultChange));
    }
    ui.text(tr("Open. Locks by itself after 5 minutes"), head, 12.5, 400, c.dim);
    a.cut_top(10.0);
    if open.changing {
        return change(ui, a);
    }
    let hint = a.cut_bottom(18.0);
    ui.text(tr("Copy stays on the clipboard for 45 seconds. From the search: /v and a name"), hint, 11.5, 400, c.faint);
    a.cut_bottom(10.0);
    let mut add = a.cut_bottom(40.0);
    ui.button(add.cut_right(84.0), None, tr("Save"), Kind::Primary, Act::Tool(Tool::VaultAdd));
    add.cut_right(8.0);
    ui.field(add.cut_left((add.w * 0.34).round()), Field::VaultName, tr("Name"), Some(g::ADD), 13.0);
    add.cut_left(8.0);
    ui.field(add, Field::VaultValue, tr("Password, key or text"), Some(g::KEY), 13.0);
    a.cut_bottom(8.0);
    ui.text(tr("Add a new item"), a.cut_bottom(20.0), 12.5, 600, c.text);
    a.cut_bottom(8.0);
    if open.items.is_empty() {
        ui.empty(a, g::KEY, tr("Nothing kept yet"), tr("Give it a name below, paste the secret and press Save"));
    } else {
        ui.out.body = Some((a, open.items.len() as f32 * ROW));
    }
}

/// A new master password for what is already kept.
fn change(ui: &mut Ui, mut a: Rect) {
    let c = ui.c;
    let narrow = |r: Rect| rect(r.x, r.y, r.w.min(360.0), r.h);
    ui.text(tr("Change the master password"), a.cut_top(24.0), 17.0, 600, c.text);
    a.cut_top(14.0);
    for (label, field, place) in [
        (tr("Current password"), Field::VaultPass, tr("Master password")),
        (tr("New password of 8 characters or more"), Field::VaultNew, tr("New password")),
        (tr("The new one again"), Field::VaultAgain, tr("The same again")),
    ] {
        ui.text(label, a.cut_top(20.0), 12.5, 600, c.text);
        a.cut_top(6.0);
        ui.field(narrow(a.cut_top(40.0)), field, place, Some(g::KEY), 13.0);
        a.cut_top(12.0);
    }
    let mut row = narrow(a.cut_top(38.0));
    ui.button(row.cut_right(100.0), None, tr("Cancel"), Kind::Normal, Act::Tool(Tool::VaultChange));
    row.cut_right(8.0);
    ui.button(row, None, tr("Change password"), Kind::Primary, Act::Tool(Tool::VaultRekey));
}

/// Before it is open: how to make it the first time, how to open it after that.
fn door(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let new = !st.vault_there;
    let narrow = |r: Rect| rect(r.x, r.y, r.w.min(360.0), r.h);
    ui.text(if new { tr("Set up your locked folder") } else { tr("This folder is locked") }, a.cut_top(24.0), 17.0, 600, c.text);
    a.cut_top(4.0);
    let says = if new { tr("For passwords, API keys and private text, encrypted on this PC") } else { tr("Type your master password to open it") };
    ui.text(says, a.cut_top(20.0), 12.5, 400, c.dim);
    a.cut_top(18.0);
    if new {
        ui.text(tr("1. Choose a master password of 8 characters or more"), a.cut_top(20.0), 12.5, 600, c.text);
        a.cut_top(6.0);
    }
    ui.field(narrow(a.cut_top(40.0)), Field::VaultPass, tr("Master password"), Some(g::KEY), 13.0);
    if new {
        a.cut_top(14.0);
        ui.text(tr("2. Type it again"), a.cut_top(20.0), 12.5, 600, c.text);
        a.cut_top(6.0);
        ui.field(narrow(a.cut_top(40.0)), Field::VaultAgain, tr("The same again"), Some(g::KEY), 13.0);
    }
    a.cut_top(14.0);
    ui.button(narrow(a.cut_top(38.0)), None, if new { tr("Create the folder") } else { tr("Unlock") }, Kind::Primary, Act::Tool(Tool::VaultEnter));
    if new {
        a.cut_top(14.0);
        ui.text(tr("3. Add your first item: a name and the secret"), a.cut_top(20.0), 12.5, 600, c.text);
        a.cut_top(14.0);
        ui.text(tr("Keep the password safe: it cannot be recovered"), a.cut_top(18.0), 12.0, 400, c.dim);
    }
}

pub fn rows(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(open) = &st.vault else { return };
    let mut a = ui.p.area();
    for (i, item) in open.items.iter().enumerate() {
        let mut r = a.cut_top(ROW).inset(0.0, 3.0);
        ui.p.fill(r, 12.0, c.card);
        r.cut_left(14.0);
        let mut end = r.cut_right(8.0);
        end = r.cut_right(if open.sure == Some(i) { 112.0 } else { 36.0 }).center(end.w.max(if open.sure == Some(i) { 108.0 } else { 32.0 }), 30.0);
        if open.sure == Some(i) {
            ui.button(end, None, tr("Delete for good"), Kind::Normal, Act::Tool(Tool::VaultDelete(i)));
        } else {
            ui.icon_button(end, g::DELETE, tr("Delete"), Act::Tool(Tool::VaultDelete(i)));
        }
        let shown = open.shown == Some(i);
        let see = r.cut_right(64.0).center(60.0, 30.0);
        ui.button(see, None, if shown { tr("Hide") } else { tr("Show") }, Kind::Normal, Act::Tool(Tool::VaultShow(i)));
        r.cut_right(6.0);
        let copy = r.cut_right(68.0).center(64.0, 30.0);
        ui.button(copy, None, tr("Copy"), Kind::Primary, Act::Tool(Tool::VaultCopy(i)));
        r.cut_right(8.0);
        ui.text(&item.name, rect(r.x, r.y + 6.0, r.w, 20.0), 13.5, 600, c.text);
        let line = if shown { item.text.replace(['\r', '\n'], " ") } else { "••••••••".to_string() };
        ui.text(&line, rect(r.x, r.y + 27.0, r.w, 18.0), 12.0, 400, c.dim);
    }
}
