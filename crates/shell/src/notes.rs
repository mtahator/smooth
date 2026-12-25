//! Notes as they are shown: every line as Markdown means it, except the one with the caret, which
//! shows what is typed. Drawing, clicking and the arrow keys all go by the same layout.
use smooth_compose::painter::Shared;
use smooth_compose::rich::{Para, Span};
use smooth_core::color::Palette;
use smooth_core::markdown::{self, Kind, Line, Mark};
use smooth_core::math::{self, Node};
use smooth_core::{rect, Rect};

pub const SIZE: f32 = 13.5;
const MATH: f32 = 16.0;
/// The room for the dot, number or box of an item, and how much deeper each level is.
pub const GUTTER: f32 = 22.0;
const STEP: f32 = 18.0;

pub enum Draw {
    /// Text with its baseline at `y`.
    Text { x: f32, y: f32, s: String, size: f32 },
    Line(Rect),
}

/// A formula laid out: how wide it is, how far it reaches up and down from its baseline.
#[derive(Default)]
pub struct MathBox {
    pub w: f32,
    pub up: f32,
    pub down: f32,
    pub parts: Vec<Draw>,
}

impl MathBox {
    fn put(&mut self, other: MathBox, dx: f32, dy: f32) {
        self.up = self.up.max(other.up - dy);
        self.down = self.down.max(other.down + dy);
        self.parts.extend(other.parts.into_iter().map(|d| match d {
            Draw::Text { x, y, s, size } => Draw::Text { x: x + dx, y: y + dy, s, size },
            Draw::Line(r) => Draw::Line(r.offset(dx, dy)),
        }));
    }
}

fn sign(sh: &Shared, s: &str, size: f32) -> MathBox {
    let w = sh.measure(s, size, 400, None).0;
    MathBox { w, up: size * 0.8, down: size * 0.3, parts: vec![Draw::Text { x: 0.0, y: 0.0, s: s.to_string(), size }] }
}

fn formula(sh: &Shared, n: &Node, size: f32) -> MathBox {
    let small = (size * 0.72).max(9.0);
    // Fraction bars and the middle of signs sit this high above the baseline.
    let axis = -size * 0.3;
    let mut out = MathBox::default();
    match n {
        Node::Row(all) => {
            for n in all {
                let b = formula(sh, n, size);
                let w = b.w;
                out.put(b, out.w, 0.0);
                out.w += w;
            }
        }
        Node::Text(t) => return if t.is_empty() { out } else { sign(sh, t, size) },
        Node::Frac(a, b) => {
            let (a, b) = (formula(sh, a, size * 0.9), formula(sh, b, size * 0.9));
            let w = a.w.max(b.w) + 8.0;
            let (ax, bx, ay, by) = ((w - a.w) / 2.0, (w - b.w) / 2.0, axis - 3.0 - a.down, axis + 3.0 + b.up);
            out.put(a, ax + 2.0, ay);
            out.put(b, bx + 2.0, by);
            out.parts.push(Draw::Line(rect(2.0, axis - 0.6, w, 1.2)));
            out.w = w + 4.0;
        }
        Node::Root(x) => {
            let x = formula(sh, x, size);
            let tall = x.up + x.down + 2.0;
            let mark = sign(sh, "√", tall.max(size));
            let (mw, up, w) = (mark.w, x.up + 3.0, x.w);
            out.put(mark, 0.0, x.down - tall.max(size) * 0.2);
            out.put(x, mw, 0.0);
            out.parts.push(Draw::Line(rect(mw - 1.0, -up + 1.0, w + 3.0, 1.2)));
            out.up = out.up.max(up);
            out.w = mw + w + 3.0;
        }
        Node::Script(x, up, down) => {
            let x = formula(sh, x, size);
            let (w, x_up, x_down) = (x.w, x.up, x.down);
            out.put(x, 0.0, 0.0);
            let mut wide: f32 = 0.0;
            if let Some(n) = up {
                let b = formula(sh, n, small);
                wide = wide.max(b.w);
                out.put(b, w + 1.0, -(x_up * 0.55).max(size * 0.4));
            }
            if let Some(n) = down {
                let b = formula(sh, n, small);
                wide = wide.max(b.w);
                out.put(b, w + 1.0, (x_down * 0.7).max(size * 0.22));
            }
            out.w = w + wide + 2.0;
        }
        Node::Big(g, up, down) => {
            let mid = sign(sh, &g.to_string(), size * 1.5);
            let above = up.as_ref().map(|n| formula(sh, n, small));
            let below = down.as_ref().map(|n| formula(sh, n, small));
            let w = [above.as_ref(), below.as_ref()].into_iter().flatten().map(|b| b.w).fold(mid.w, f32::max);
            let (top, bottom, mx) = (-mid.up, mid.down, (w - mid.w) / 2.0);
            out.put(mid, mx, 0.0);
            if let Some(b) = above {
                let (x, y) = ((w - b.w) / 2.0, top - b.down + 2.0);
                out.put(b, x, y);
            }
            if let Some(b) = below {
                let (x, y) = ((w - b.w) / 2.0, bottom + b.up - 1.0);
                out.put(b, x, y);
            }
            out.w = w + 4.0;
        }
    }
    out
}

pub struct Block {
    pub line: Line,
    /// The last source character it stands for: a formula takes several lines.
    pub to: usize,
    pub y: f32,
    pub h: f32,
    /// Where the text starts, and how wide it may be.
    pub x: f32,
    pub w: f32,
    pub para: Option<Para>,
    /// The source position of every character of `para`, and one more for the end.
    pub map: Vec<usize>,
    pub formula: Option<MathBox>,
    /// What is typed is shown.
    pub raw: bool,
}

impl Block {
    pub fn rtl(&self) -> bool {
        self.para.as_ref().is_some_and(|p| p.rtl)
    }
    /// The character of `para` that stands for the source position `at`.
    fn shown(&self, at: usize) -> usize {
        self.map.iter().position(|&s| s >= at).unwrap_or(self.map.len().saturating_sub(1))
    }
}

pub struct Doc {
    pub blocks: Vec<Block>,
    pub h: f32,
}

fn styles(line: &str, marker: usize, c: &Palette) -> (String, Vec<usize>, Vec<Span>) {
    let s = markdown::shown(line, marker);
    let chars: Vec<char> = s.text.chars().collect();
    let (mut text, mut map, mut spans) = (String::new(), vec![], vec![]);
    let mut maths: Vec<_> = s.marks.iter().filter(|m| m.2 == Mark::Math).map(|m| (m.0, m.1)).collect();
    maths.sort_unstable();
    // Formulas in a sentence are written out in signs, which changes how long they are.
    let mut to_new = vec![0; chars.len() + 1];
    let (mut i, mut n) = (0, 0);
    while i < chars.len() {
        if let Some(&(from, to)) = maths.iter().find(|m| m.0 == i) {
            let written = math::plain(&chars[from..to].iter().collect::<String>());
            let len = written.chars().count();
            for k in from..to {
                to_new[k] = n;
            }
            map.extend((0..len).map(|k| s.map[from + k * (to - from) / len.max(1)]));
            text.push_str(&written);
            (i, n) = (to, n + len);
        } else {
            to_new[i] = n;
            map.push(s.map[i]);
            text.push(chars[i]);
            (i, n) = (i + 1, n + 1);
        }
    }
    to_new[chars.len()] = n;
    map.push(*s.map.last().unwrap_or(&0));
    for (from, to, mark) in s.marks {
        let mut p = Span { from: to_new[from], to: to_new[to], ..Default::default() };
        match mark {
            Mark::Bold => p.bold = true,
            Mark::Italic => p.italic = true,
            Mark::Strike => p.strike = true,
            Mark::Code => (p.mono, p.back) = (true, Some(c.track)),
            Mark::High => p.back = Some(c.accent.alpha(0.32)),
            Mark::Tag => (p.color, p.back) = (Some(c.accent), Some(c.accent.alpha(0.16))),
            Mark::Math => (p.italic, p.color) = (true, Some(c.text)),
        }
        spans.push(p);
    }
    (text, map, spans)
}

/// Lay out `text` for a width. `caret` is where it stands while the notes are being typed in.
pub fn lay(sh: &Shared, text: &str, width: f32, caret: Option<usize>, c: &Palette) -> Doc {
    let all: Vec<&str> = text.split('\n').collect();
    let lines = markdown::lines(text);
    let mut blocks = vec![];
    let (mut y, mut n, mut rtl) = (0.0, 0, false);
    while n < lines.len() {
        let line = lines[n];
        let source = all[n];
        let here = caret.is_some_and(|at| at >= line.from && at <= line.to);
        // A formula is one block, from its `$$` to its `$$`.
        if line.kind == Kind::Math {
            let mut end = n;
            let t = source.trim();
            if !(t.len() >= 4 && t.ends_with("$$")) {
                while end + 1 < lines.len() && lines[end + 1].kind == Kind::Math {
                    end += 1;
                    if all[end].trim_end().ends_with("$$") {
                        break;
                    }
                }
            }
            let to = lines[end].to;
            if !caret.is_some_and(|at| at >= line.from && at <= to) {
                let inside = all[n..=end].join("\n");
                let inside = inside.trim().trim_start_matches("$$").trim_end_matches("$$");
                let f = formula(sh, &math::parse(inside), MATH);
                let h = (f.up + f.down + 12.0).round();
                blocks.push(Block { line, to, y, h, x: 0.0, w: width, para: None, map: vec![], formula: Some(f), raw: false });
                y += h;
                n = end + 1;
                continue;
            }
            // While it is typed, each line as it is.
            for k in n..=end {
                let l = lines[k];
                let span = Span { from: 0, to: l.to - l.from, mono: true, ..Default::default() };
                let para = sh.para(all[k], SIZE - 0.5, 400, width - 8.0, false, vec![span]);
                let h = para.as_ref().map_or(20.0, |p| p.h) + 2.0;
                let map = (l.from..=l.to).collect();
                blocks.push(Block { line: l, to: l.to, y, h, x: 4.0, w: width - 8.0, para, map, formula: None, raw: true });
                y += h;
            }
            n = end + 1;
            continue;
        }
        let code = matches!(line.kind, Kind::Code | Kind::Fence);
        let (size, weight) = match line.kind {
            Kind::Head(1) => (21.0, 700),
            Kind::Head(2) => (17.5, 700),
            Kind::Head(_) => (15.0, 600),
            _ if code => (SIZE - 0.5, 400),
            _ => (SIZE, 400),
        };
        let gutter = match line.kind {
            Kind::Bullet | Kind::Number(_) | Kind::Check(_) => GUTTER + STEP * line.indent as f32,
            Kind::Quote => 14.0,
            Kind::Code | Kind::Fence => 8.0,
            _ => 0.0,
        };
        let raw = here || code;
        let (shown, map, mut spans) = if raw {
            let len = line.to - line.from;
            let mut spans = vec![];
            if code {
                spans.push(Span { from: 0, to: len, mono: true, color: (line.kind == Kind::Fence).then_some(c.faint), ..Default::default() });
            } else if line.marker > 0 {
                spans.push(Span { from: 0, to: line.marker, color: Some(c.faint), ..Default::default() });
            }
            (source.to_string(), (line.from..=line.to).collect(), spans)
        } else {
            let (shown, map, spans) = styles(source, line.marker, c);
            (shown, map.into_iter().map(|i: usize| line.from + i).collect(), spans)
        };
        // A line without letters goes the way of the one before it.
        if source.chars().any(char::is_alphabetic) {
            rtl = !code && markdown::rtl(&source[source.char_indices().nth(line.marker).map_or(0, |x| x.0)..]);
        }
        if let (false, Kind::Check(true)) = (raw, line.kind) {
            spans.push(Span { from: 0, to: shown.chars().count(), strike: true, color: Some(c.faint), ..Default::default() });
        }
        if let (false, Kind::Quote) = (raw, line.kind) {
            spans.push(Span { from: 0, to: shown.chars().count(), color: Some(c.dim), ..Default::default() });
        }
        // Raw, the marker is in the text, so the text starts where the gutter would.
        let pad = if code { gutter } else if raw { STEP * 0.0 } else { gutter };
        let w = (width - pad - if code { 8.0 } else { 0.0 }).max(20.0);
        let para = if line.kind == Kind::Rule && !raw { None } else { sh.para(&shown, size, weight, w, rtl && !code, spans) };
        let above = match line.kind {
            Kind::Head(_) if n > 0 => 8.0,
            _ => 0.0,
        };
        let h = match &para {
            Some(p) => (p.h + if code { 0.0 } else { 4.0 }).round(),
            None => 16.0,
        };
        y += above;
        // The gutter is on the side the line starts from.
        let x = if rtl && !code { 0.0 } else { pad };
        blocks.push(Block { line, to: line.to, y, h, x, w, para, map, formula: None, raw });
        y += h;
        n += 1;
    }
    Doc { blocks, h: y }
}

impl Doc {
    fn at(&self, at: usize) -> Option<&Block> {
        self.blocks.iter().rev().find(|b| b.line.from <= at).or(self.blocks.first())
    }
    /// Where the caret stands, from the top left of the page.
    pub fn caret(&self, at: usize) -> Rect {
        let Some(b) = self.at(at) else { return rect(0.0, 0.0, 1.6, 18.0) };
        match &b.para {
            Some(p) => p.caret(b.shown(at)).offset(b.x, b.y + 2.0),
            None => rect(0.0, b.y, 1.6, b.h),
        }
    }
    /// The source position under a point of the page.
    pub fn hit(&self, x: f32, y: f32) -> usize {
        let Some(b) = self.blocks.iter().find(|b| y < b.y + b.h).or(self.blocks.last()) else { return 0 };
        match &b.para {
            Some(p) => b.map.get(p.hit(x - b.x, (y - b.y - 2.0).clamp(1.0, (p.h - 1.0).max(1.0)))).copied().unwrap_or(b.to),
            // Into a formula from above or below.
            None => {
                if y < b.y + b.h / 2.0 {
                    b.line.from
                } else {
                    b.to
                }
            }
        }
    }
    /// The boxes around the source characters `from..to`.
    pub fn marked(&self, from: usize, to: usize) -> Vec<Rect> {
        let mut out = vec![];
        for b in self.blocks.iter().filter(|b| b.line.from < to && b.to >= from) {
            match &b.para {
                Some(p) => out.extend(p.boxes(b.shown(from), b.shown(to)).into_iter().map(|r| r.offset(b.x, b.y + 2.0))),
                None => out.push(rect(0.0, b.y, b.x + b.w, b.h)),
            }
        }
        out
    }
    /// Whether the line at `at` reads from the right.
    pub fn rtl(&self, at: usize) -> bool {
        self.at(at).is_some_and(Block::rtl)
    }
}
