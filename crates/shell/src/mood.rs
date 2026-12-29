//! What the person is doing, told from the window in front. It decides how much the island at the
//! top shows itself.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mood {
    /// Nothing in the way: the island stays out.
    Desktop,
    /// It comes when the pointer goes to the top, and stays while something runs.
    #[default]
    Plain,
    /// Work that wants attention: it comes only when asked.
    Focus,
    /// A film: the same.
    Watching,
}

impl Mood {
    /// Whether the island is to keep out of the way, whatever is running.
    pub fn hushed(self) -> bool {
        matches!(self, Mood::Focus | Mood::Watching)
    }
}

/// Editors, terminals, office and design programs.
const FOCUS: [&str; 33] = [
    "code", "cursor", "devenv", "idea64", "pycharm64", "clion64", "rustrover64", "webstorm64", "rider64", "studio64", "zed", "sublime_text", "notepad++", "windowsterminal", "powershell", "pwsh", "cmd",
    "alacritty", "wezterm-gui", "claude", "codex", "antigravity", "winword", "excel", "powerpnt", "onenote", "obsidian", "figma", "photoshop", "illustrator", "blender", "resolve", "afterfx",
];
const PLAYERS: [&str; 8] = ["vlc", "mpv", "mpc-hc64", "mpc-be64", "potplayermini64", "wmplayer", "microsoft.media.player", "video.ui"];
const BROWSERS: [&str; 7] = ["chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "zen"];
/// What a browser's title says while a film is on.
const SITES: [&str; 8] = [" - youtube", "netflix", "prime video", "twitch", "vimeo", "filimo", "فیلیمو", "نماوا"];

/// The mood a program in front calls for, by the path of its file and the title of its window.
pub fn of(exe: &str, title: &str) -> Mood {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    let name = name.strip_suffix(".exe").unwrap_or(&name);
    let title = title.to_lowercase();
    if PLAYERS.contains(&name) || BROWSERS.contains(&name) && SITES.iter().any(|s| title.contains(s)) {
        Mood::Watching
    } else if FOCUS.contains(&name) {
        Mood::Focus
    } else {
        Mood::Plain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_in_front_sets_the_mood() {
        assert_eq!(of(r"C:\Program Files\Microsoft VS Code\Code.exe", "main.rs"), Mood::Focus);
        assert_eq!(of(r"C:\Apps\vlc.exe", "a film"), Mood::Watching);
        assert_eq!(of(r"C:\x\chrome.exe", "Cats - YouTube - Google Chrome"), Mood::Watching);
        assert_eq!(of(r"C:\x\chrome.exe", "Inbox - Google Chrome"), Mood::Plain);
        assert_eq!(of(r"C:\Windows\explorer.exe", "Downloads"), Mood::Plain);
    }
}
