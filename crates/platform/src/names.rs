//! The name of every file on every fixed disk, kept in a text file rather than in memory. The index of
//! Windows sees only the folders it was told about; this finds the rest.
use crate::files::Hit;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

/// A list this long is cut off.
const MOST: usize = 3_000_000;
/// An older list is made again the next time something is looked for.
const STALE: u64 = 15 * 60;

static BUSY: AtomicBool = AtomicBool::new(false);

fn list() -> PathBuf {
    crate::util::data_dir().join("files.txt")
}

/// Make the list again in the background, if it is missing or old.
pub fn refresh() {
    let age = std::fs::metadata(list()).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
    if age.is_some_and(|a| a.as_secs() < STALE) || BUSY.swap(true, SeqCst) {
        return;
    }
    crate::util::thread("every file", || {
        let disks: Vec<PathBuf> = crate::stats::fixed().into_iter().map(|d| format!("{d}:\\").into()).collect();
        let new = list().with_extension("new");
        let done = std::fs::File::create(&new).and_then(|f| write(&disks, &mut BufWriter::new(f)));
        if done.is_ok() {
            let _ = std::fs::rename(&new, list());
        }
        BUSY.store(false, SeqCst);
    });
}

/// What belongs to Windows and to programs, and what tools make by the thousand.
fn of_no_use(name: &str, top: bool) -> bool {
    const ANYWHERE: [&str; 5] = ["AppData", "node_modules", "__pycache__", "target", "System Volume Information"];
    const AT_THE_TOP: [&str; 6] = ["Windows", "Program Files", "Program Files (x86)", "ProgramData", "Recovery", "PerfLogs"];
    name.starts_with('.') || name.starts_with('$') || ANYWHERE.contains(&name) || (top && AT_THE_TOP.contains(&name))
}

/// One path a line, folders with a `\` after them. Level by level, so what is near the top comes first.
fn write(roots: &[PathBuf], out: &mut impl Write) -> std::io::Result<()> {
    let mut left: std::collections::VecDeque<(PathBuf, bool)> = roots.iter().map(|r| (r.clone(), true)).collect();
    let mut n = 0;
    while let Some((dir, top)) = left.pop_front() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for f in entries.flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            // Links are not followed, so that nothing is read twice or for ever.
            let Ok(kind) = f.file_type() else { continue };
            if of_no_use(&name, top) || kind.is_symlink() {
                continue;
            }
            let path = f.path();
            if kind.is_dir() {
                writeln!(out, "{}\\", path.to_string_lossy())?;
                left.push_back((path, false));
            } else {
                writeln!(out, "{}", path.to_string_lossy())?;
            }
            n += 1;
            if n >= MOST {
                return out.flush();
            }
        }
    }
    out.flush()
}

/// How well a name answers: the whole of it, its beginning, or somewhere inside.
pub fn rank(name: &str, query: &str) -> u8 {
    let (name, query) = (name.to_lowercase(), query.trim().to_lowercase());
    let stem = name.rsplit_once('.').map_or(name.as_str(), |s| s.0);
    if name == query || stem == query {
        0
    } else if name.starts_with(&query) {
        1
    } else {
        2
    }
}

/// Files and folders whose name holds every word of `query`, the best first. `current` says whether
/// the answer is still wanted.
pub fn find(query: &str, max: usize, current: impl Fn() -> bool) -> Vec<Hit> {
    let Ok(f) = std::fs::File::open(list()) else { return vec![] };
    look(BufReader::new(f), query, max, current)
}

fn look(from: impl BufRead, query: &str, max: usize, current: impl Fn() -> bool) -> Vec<Hit> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return vec![];
    }
    let mut found: Vec<(u8, usize, Hit)> = vec![];
    for (n, line) in from.lines().map_while(std::result::Result::ok).enumerate() {
        if n % 20_000 == 0 && !current() {
            return vec![];
        }
        let folder = line.ends_with('\\');
        let path = line.trim_end_matches('\\');
        let name = Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let low = name.to_lowercase();
        if words.iter().all(|w| low.contains(w)) {
            found.push((rank(name, query), path.len(), Hit { name: name.into(), path: path.into(), folder }));
            // Now and then only the best are kept, so that one letter does not fill the memory.
            if found.len() >= 4096 {
                found.sort_by_key(|f| (f.0, f.1));
                found.truncate(max);
            }
        }
    }
    found.sort_by_key(|f| (f.0, f.1));
    found.into_iter().take(max).map(|f| f.2).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lists_and_finds_by_name() {
        let root = std::env::temp_dir().join(format!("smooth-every-{}", std::process::id()));
        for d in [r"deep\er", "node_modules"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        for f in [r"deep\er\Bazar.pdf", r"deep\old bazar list.txt", r"node_modules\bazar.js"] {
            std::fs::write(root.join(f), "").unwrap();
        }
        let mut out = vec![];
        write(std::slice::from_ref(&root), &mut out).unwrap();
        let _ = std::fs::remove_dir_all(&root);
        let names: Vec<_> = look(&out[..], "bazar", 8, || true).into_iter().map(|h| h.name).collect();
        assert_eq!(names, ["Bazar.pdf", "old bazar list.txt"]);
        let folder = look(&out[..], "deep", 8, || true);
        assert!(folder[0].folder && folder[0].name == "deep");
    }
}
