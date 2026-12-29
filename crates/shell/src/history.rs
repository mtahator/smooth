//! Notifications stay here until they are dismissed, as on a phone: also after the program that sent
//! them, a restart or Windows itself has taken them off its own list.
use serde_json::{json, Value};
use smooth_core::toast::Face;
use smooth_platform::notify::Note;
use std::path::Path;

/// Older ones than these many are let go.
const KEPT: usize = 100;

/// What Windows has now, together with what it no longer has. The newest come first.
pub fn merge(kept: &[Note], mut now: Vec<Note>) -> Vec<Note> {
    let gone: Vec<Note> = kept.iter().filter(|k| !now.iter().any(|n| n.id == k.id && n.at == k.at)).cloned().collect();
    now.extend(gone);
    now.sort_by_key(|n| std::cmp::Reverse(n.at));
    now.truncate(KEPT);
    now
}

/// What tells one program's notifications from another's.
pub fn key(n: &Note) -> &str {
    if n.aumid.is_empty() {
        &n.app
    } else {
        &n.aumid
    }
}

/// One line of the list, in which the notifications of a program stand together.
#[derive(Debug, PartialEq)]
pub struct Row {
    /// Which notification it shows.
    pub at: usize,
    /// How many more of the same program lie under it.
    pub under: usize,
    /// It is the first of several spread out, and can gather them again.
    pub fold: bool,
}

/// The programs in the order of their newest, each gathered into one line unless it is in `open`.
pub fn rows(notes: &[Note], open: &[String]) -> Vec<Row> {
    let mut groups: Vec<(&str, Vec<usize>)> = vec![];
    for (i, n) in notes.iter().enumerate() {
        match groups.iter_mut().find(|g| g.0 == key(n)) {
            Some(g) => g.1.push(i),
            None => groups.push((key(n), vec![i])),
        }
    }
    let mut out = vec![];
    for (app, all) in groups {
        if all.len() > 1 && open.iter().any(|o| o == app) {
            out.extend(all.iter().enumerate().map(|(n, at)| Row { at: *at, under: 0, fold: n == 0 }));
        } else {
            out.push(Row { at: all[0], under: all.len() - 1, fold: false });
        }
    }
    out
}

pub fn load(path: &Path) -> Vec<Note> {
    let Ok(text) = std::fs::read_to_string(path) else { return vec![] };
    let Ok(Value::Array(list)) = serde_json::from_str(&text) else { return vec![] };
    list.iter().filter_map(read).collect()
}

fn read(v: &Value) -> Option<Note> {
    let s = |k: &str| v[k].as_str().map(str::to_string);
    Some(Note {
        id: v["id"].as_u64()?.try_into().ok()?,
        app: s("app")?,
        aumid: s("aumid")?,
        title: s("title")?,
        body: s("body")?,
        at: v["at"].as_i64()?,
        face: s("face").map(|path| Face { path, round: v["round"].as_bool().unwrap_or(false) }),
        link: s("link"),
    })
}

pub fn save(path: &Path, notes: &[Note]) -> std::io::Result<()> {
    let list: Vec<Value> = notes
        .iter()
        .map(|n| json!({"id": n.id, "app": n.app, "aumid": n.aumid, "title": n.title, "body": n.body, "at": n.at, "face": n.face.as_ref().map(|f| &f.path), "round": n.face.as_ref().map(|f| f.round), "link": n.link}))
        .collect();
    std::fs::write(path, Value::Array(list).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn note(id: u32, at: i64) -> Note {
        Note { id, app: "Mail".into(), aumid: "mail".into(), title: "Hi".into(), body: "there".into(), at, face: Some(Face { path: "a.png".into(), round: true }), link: None }
    }
    #[test]
    fn what_windows_forgets_is_kept() {
        let kept = merge(&[note(1, 10), note(2, 20)], vec![note(2, 20), note(3, 30)]);
        assert_eq!(kept.iter().map(|n| n.id).collect::<Vec<_>>(), [3, 2, 1]);
        assert_eq!(merge(&[], (0..150).map(|i| note(i, i as i64)).collect()).len(), KEPT);
    }
    #[test]
    fn a_program_s_notifications_stand_together() {
        let chat = |id| Note { aumid: "chat".into(), ..note(id, 0) };
        let list = [chat(1), note(2, 0), chat(3)];
        let row = |at, under, fold| Row { at, under, fold };
        assert_eq!(rows(&list, &[]), [row(0, 1, false), row(1, 0, false)]);
        assert_eq!(rows(&list, &["chat".into()]), [row(0, 0, true), row(2, 0, false), row(1, 0, false)]);
    }
    #[test]
    fn comes_back_as_it_was() {
        let path = std::env::temp_dir().join(format!("smooth-history-{}.json", std::process::id()));
        save(&path, &[note(7, 70)]).unwrap();
        assert_eq!(load(&path), [note(7, 70)]);
        let _ = std::fs::remove_file(path);
    }
}
