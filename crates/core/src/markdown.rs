//! The little of Markdown that notes understand: what each line is, and what is marked inside it.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Head(u8),
    Bullet,
    Number(u32),
    Check(bool),
    Quote,
    Rule,
    /// The ``` that opens or closes code.
    Fence,
    Code,
    /// A line of a formula between `$$`, the fences included.
    Math,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub kind: Kind,
    /// Where it starts and ends in the whole text, in characters.
    pub from: usize,
    pub to: usize,
    /// How many characters at its start are the marker, the indent included.
    pub marker: usize,
    /// How deep a list item is, from 0.
    pub indent: usize,
}

/// What a line is, seen on its own: its kind, the length of its marker and its depth.
fn kind(line: &str) -> (Kind, usize, usize) {
    let spaces = line.chars().take_while(|c| *c == ' ').count();
    let t = &line[spaces..];
    let indent = (spaces / 2).min(5);
    let checked = |rest: &str| ["[ ] ", "[x] ", "[X] "].iter().find(|b| rest.starts_with(**b) || rest == b.trim_end()).map(|b| !b.contains(' ') || b.as_bytes()[1] != b' ');
    if let Some(rest) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
        return match checked(rest) {
            Some(done) => (Kind::Check(done), spaces + 2 + rest.len().min(4), indent),
            None => (Kind::Bullet, spaces + 2, indent),
        };
    }
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    if (1..=4).contains(&digits) && t[digits..].starts_with(". ") {
        return (Kind::Number(t[..digits].parse().unwrap_or(1)), spaces + digits + 2, indent);
    }
    let hashes = t.chars().take_while(|c| *c == '#').count();
    if (1..=3).contains(&hashes) && t[hashes..].starts_with(' ') {
        return (Kind::Head(hashes as u8), spaces + hashes + 1, 0);
    }
    if let Some(rest) = t.strip_prefix('>') {
        return (Kind::Quote, spaces + 1 + rest.starts_with(' ') as usize, 0);
    }
    if t.len() >= 3 && t.chars().all(|c| c == '-') {
        return (Kind::Rule, line.chars().count(), 0);
    }
    (Kind::Text, 0, 0)
}

/// The text line by line.
pub fn lines(text: &str) -> Vec<Line> {
    let (mut code, mut math) = (false, false);
    let mut from = 0;
    text.split('\n')
        .map(|l| {
            let len = l.chars().count();
            let t = l.trim();
            let (k, marker, indent) = if code {
                code = !t.starts_with("```");
                (if code { Kind::Code } else { Kind::Fence }, 0, 0)
            } else if math {
                math = !t.ends_with("$$");
                (Kind::Math, 0, 0)
            } else if t.starts_with("```") {
                code = true;
                (Kind::Fence, 0, 0)
            } else if t.starts_with("$$") {
                math = !(t.len() >= 4 && t.ends_with("$$"));
                (Kind::Math, 0, 0)
            } else {
                kind(l)
            };
            let line = Line { kind: k, from, to: from + len, marker: marker.min(len), indent };
            from += len + 1;
            line
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Bold,
    Italic,
    Code,
    Strike,
    High,
    Tag,
    Math,
}

/// A line as it is read: without the markers, and where each character of it stands in the source.
#[derive(Debug, Default, PartialEq)]
pub struct Shown {
    pub text: String,
    /// The source position of each character shown, and one more for the end.
    pub map: Vec<usize>,
    pub marks: Vec<(usize, usize, Mark)>,
}

const PAIRS: [(&str, Mark); 8] = [("**", Mark::Bold), ("__", Mark::Bold), ("~~", Mark::Strike), ("==", Mark::High), ("`", Mark::Code), ("$", Mark::Math), ("*", Mark::Italic), ("_", Mark::Italic)];

fn starts(c: &[char], at: usize, what: &str) -> bool {
    what.chars().enumerate().all(|(i, w)| c.get(at + i) == Some(&w))
}

fn scan(c: &[char], from: usize, to: usize, out: &mut Shown) {
    let mut i = from;
    'next: while i < to {
        for (pair, mark) in PAIRS {
            let n = pair.len();
            if !starts(c, i, pair) || i + n >= to || c[i + n] == ' ' {
                continue;
            }
            // An underscore inside a word is part of the word.
            if pair.starts_with('_') && i > 0 && c[i - 1].is_alphanumeric() {
                continue;
            }
            let Some(end) = (i + n + 1..=to.saturating_sub(n)).find(|&e| starts(c, e, pair) && c[e - 1] != ' ') else { continue };
            let at = out.map.len();
            if matches!(mark, Mark::Code | Mark::Math) {
                for (j, &ch) in c.iter().enumerate().take(end).skip(i + n) {
                    out.text.push(ch);
                    out.map.push(j);
                }
            } else {
                scan(c, i + n, end, out);
            }
            out.marks.push((at, out.map.len(), mark));
            i = end + n;
            continue 'next;
        }
        if c[i] == '#' && (i == 0 || c[i - 1].is_whitespace()) {
            let end = (i + 1..to).find(|&e| !(c[e].is_alphanumeric() || matches!(c[e], '_' | '-' | '/' | '\u{200c}'))).unwrap_or(to);
            if end > i + 1 {
                let at = out.map.len();
                for (j, &ch) in c.iter().enumerate().take(end).skip(i) {
                    out.text.push(ch);
                    out.map.push(j);
                }
                out.marks.push((at, out.map.len(), Mark::Tag));
                i = end;
                continue;
            }
        }
        out.text.push(c[i]);
        out.map.push(i);
        i += 1;
    }
}

/// `line` without its first `marker` characters and without the signs of what is marked.
pub fn shown(line: &str, marker: usize) -> Shown {
    let c: Vec<char> = line.chars().collect();
    let mut out = Shown::default();
    scan(&c, marker.min(c.len()), c.len(), &mut out);
    out.map.push(c.len());
    out
}

/// Whether a line reads from the right: its first letter says so.
pub fn rtl(s: &str) -> bool {
    s.chars().find(|c| c.is_alphabetic()).is_some_and(|c| matches!(c as u32, 0x590..=0x8FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF))
}

/// The boxes to tick in a note: the line each is on, whether it is ticked, and what it says.
pub fn checks(text: &str) -> Vec<(usize, bool, String)> {
    let all: Vec<&str> = text.split('\n').collect();
    lines(text).iter().enumerate().filter_map(|(n, l)| match l.kind {
        Kind::Check(done) => Some((n, done, shown(all[n], l.marker).text.trim().to_string())).filter(|x| !x.2.is_empty()),
        _ => None,
    }).collect()
}

/// Tick the box on line `n`, or take the tick away.
pub fn toggle(text: &str, n: usize) -> String {
    let mut all: Vec<String> = text.split('\n').map(str::to_string).collect();
    let Some(Line { kind: Kind::Check(done), .. }) = lines(text).get(n).copied() else { return text.into() };
    if let Some(i) = all[n].find('[') {
        all[n].replace_range(i + 1..i + 2, if done { " " } else { "x" });
    }
    all.join("\n")
}

/// What typing a character or pressing Enter does besides: the characters before the caret to
/// take away, and what to put there.
pub fn after_typing(before: &str, typed: char) -> Option<(usize, String)> {
    let line = before.rsplit('\n').next().unwrap_or("");
    let t = line.trim_start_matches(' ');
    let indent = line.len() - t.len();
    match typed {
        // `[]` at the start of a line is a box to tick.
        ']' if t == "[]" || t == "[ ]" => Some((t.len(), "- [ ] ".into())),
        ' ' if t == "- [] " || t == "[] " => Some((t.len(), "- [ ] ".into())),
        // Enter goes on with the list, and an empty item ends it.
        '\n' => {
            let (k, marker, _) = kind(line);
            let next = match k {
                Kind::Bullet => "- ".to_string(),
                Kind::Check(_) => "- [ ] ".to_string(),
                Kind::Number(n) => format!("{}. ", n + 1),
                _ => return None,
            };
            if line.chars().count() <= marker {
                return Some((line.chars().count(), String::new()));
            }
            Some((0, format!("\n{}{next}", " ".repeat(indent))))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_know_what_they_are() {
        let k: Vec<Kind> = lines("# A\n- b\n  - [x] c\n3. d\n> e\n---\n```\n# f\n```\n$$\nx\n$$\n$$y$$\n#tag").iter().map(|l| l.kind).collect();
        use Kind::*;
        assert_eq!(k, [Head(1), Bullet, Check(true), Number(3), Quote, Rule, Fence, Code, Fence, Math, Math, Math, Math, Text]);
    }
    #[test]
    fn marks_leave_their_signs_out() {
        let s = shown("- a **bold _it_** `x*y` #to/do", 2);
        assert_eq!(s.text, "a bold it x*y #to/do");
        assert_eq!(s.marks, vec![(7, 9, Mark::Italic), (2, 9, Mark::Bold), (10, 13, Mark::Code), (14, 20, Mark::Tag)]);
        assert_eq!((s.map[0], s.map[2], s.map[s.text.chars().count()]), (2, 6, 30));
        assert_eq!(shown("2 * 3 * 4 and a_b_c", 0).text, "2 * 3 * 4 and a_b_c");
    }
    #[test]
    fn boxes_are_ticked_in_the_text() {
        let t = "x\n- [ ] سلام\n- [x] two";
        assert_eq!(checks(t), vec![(1, false, "سلام".to_string()), (2, true, "two".to_string())]);
        assert_eq!(toggle(t, 1), "x\n- [x] سلام\n- [x] two");
        assert!(rtl("- **سلام** hi") && !rtl("123 hi سلام"));
    }
    #[test]
    fn lists_go_on() {
        assert_eq!(after_typing("a\n[]", ']'), Some((2, "- [ ] ".into())));
        assert_eq!(after_typing("2. two", '\n'), Some((0, "\n3. ".into())));
        assert_eq!(after_typing("- [ ] ", '\n'), Some((6, String::new())));
        assert_eq!(after_typing("plain", '\n'), None);
    }
}
