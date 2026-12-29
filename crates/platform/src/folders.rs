//! The names of all files in the folders the user chose, read again as soon as something changes there.
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::Arc;
use windows::core::HSTRING;
use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::Win32::UI::Shell::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The name in small letters, for looking through.
    pub low: String,
    pub path: String,
}

pub type Index = Arc<Vec<Entry>>;

/// A folder tree larger than this is cut off.
const MOST: usize = 200_000;

static TURN: AtomicU64 = AtomicU64::new(0);

/// Tell what is in `folders`, now and after every change, until called again.
pub fn watch(folders: Vec<String>, tell: impl Fn(Index) + Send + 'static) {
    let turn = TURN.fetch_add(1, SeqCst) + 1;
    if folders.is_empty() {
        return tell(Index::default());
    }
    crate::util::thread("folders", move || {
        let filter = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME;
        let watches: Vec<HANDLE> = folders.iter().filter_map(|f| unsafe { FindFirstChangeNotificationW(&HSTRING::from(f.as_str()), true, filter) }.ok()).collect();
        let current = || TURN.load(SeqCst) == turn;
        let mut changed = true;
        while current() {
            if std::mem::take(&mut changed) {
                let found = scan(&folders);
                if current() {
                    tell(Arc::new(found));
                }
            }
            if watches.is_empty() {
                break;
            }
            for &w in &watches {
                if unsafe { WaitForSingleObject(w, 1000 / watches.len() as u32) } == WAIT_OBJECT_0 {
                    changed = true;
                    let _ = unsafe { FindNextChangeNotification(w) };
                }
            }
            if changed {
                // Many files copied at once are read once.
                std::thread::sleep(std::time::Duration::from_millis(700));
            }
        }
        for w in watches {
            let _ = unsafe { FindCloseChangeNotification(w) };
        }
    });
}

pub fn scan(folders: &[String]) -> Vec<Entry> {
    let mut out = vec![];
    let mut left: Vec<std::path::PathBuf> = folders.iter().map(Into::into).collect();
    while let Some(dir) = left.pop() {
        let Ok(list) = std::fs::read_dir(&dir) else { continue };
        for f in list.flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name.starts_with('$') || name == "node_modules" || name == "target" {
                continue;
            }
            // Links are not followed, so that nothing is read twice or for ever.
            let Ok(kind) = f.file_type() else { continue };
            if kind.is_dir() {
                left.push(f.path());
            } else if kind.is_file() {
                out.push(entry(&f.path()));
                if out.len() >= MOST {
                    return out;
                }
            }
        }
    }
    out
}

/// The Desktop, Documents and Downloads folders, wherever Windows has put those.
pub fn usual() -> Vec<String> {
    [&FOLDERID_Desktop, &FOLDERID_Documents, &FOLDERID_Downloads]
        .into_iter()
        .filter_map(|id| unsafe {
            let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
            let path = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            path
        })
        .collect()
}

/// The files lying in those folders themselves. Few enough to be read each time one is looked for.
pub fn at_hand() -> Vec<Entry> {
    usual()
        .iter()
        .flat_map(|dir| std::fs::read_dir(dir).into_iter().flatten().flatten())
        .filter(|f| f.file_type().is_ok_and(|t| !t.is_dir()))
        .map(|f| entry(&f.path()))
        .collect()
}

pub fn entry(path: &Path) -> Entry {
    let low = path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    Entry { low, path: path.to_string_lossy().into_owned() }
}

/// Those whose name, or whose folder, holds every word: names first.
pub fn find<'a>(index: &'a [Entry], query: &str, max: usize) -> Vec<&'a Entry> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return vec![];
    }
    let mut out: Vec<&Entry> = index.iter().filter(|e| words.iter().all(|w| e.low.contains(w))).take(max).collect();
    if out.len() < max {
        for e in index {
            if out.len() >= max {
                break;
            }
            let path = e.path.to_lowercase();
            if !words.iter().all(|w| e.low.contains(w)) && words.iter().all(|w| path.contains(w)) {
                out.push(e);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_by_name_then_folder() {
        let index = [entry(Path::new(r"D:\Papers\bazar\a.pdf")), entry(Path::new(r"D:\Books\Bazar notes.pdf"))];
        let got: Vec<_> = find(&index, "bazar pdf", 8).iter().map(|e| e.path.as_str()).collect();
        assert_eq!(got, [r"D:\Books\Bazar notes.pdf", r"D:\Papers\bazar\a.pdf"]);
    }
}
