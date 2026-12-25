//! Formulas written as in LaTeX, read into boxes that can be laid out: the part of it that notes
//! are likely to need.

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// Signs side by side.
    Row(Vec<Node>),
    Text(String),
    Frac(Box<Node>, Box<Node>),
    Root(Box<Node>),
    /// Something with what is written above and below to its right.
    Script(Box<Node>, Option<Box<Node>>, Option<Box<Node>>),
    /// A sum, an integral and the like, with its limits above and below it.
    Big(char, Option<Box<Node>>, Option<Box<Node>>),
}

const SIGNS: &[(&str, &str)] = &[
    ("alpha", "α"), ("beta", "β"), ("gamma", "γ"), ("delta", "δ"), ("epsilon", "ε"), ("zeta", "ζ"), ("eta", "η"), ("theta", "θ"), ("iota", "ι"), ("kappa", "κ"), ("lambda", "λ"), ("mu", "μ"), ("nu", "ν"), ("xi", "ξ"), ("pi", "π"), ("rho", "ρ"), ("sigma", "σ"), ("tau", "τ"), ("phi", "φ"), ("chi", "χ"), ("psi", "ψ"), ("omega", "ω"),
    ("Gamma", "Γ"), ("Delta", "Δ"), ("Theta", "Θ"), ("Lambda", "Λ"), ("Xi", "Ξ"), ("Pi", "Π"), ("Sigma", "Σ"), ("Phi", "Φ"), ("Psi", "Ψ"), ("Omega", "Ω"),
    ("times", " × "), ("cdot", " · "), ("div", " ÷ "), ("pm", " ± "), ("mp", " ∓ "), ("le", " ≤ "), ("leq", " ≤ "), ("ge", " ≥ "), ("geq", " ≥ "), ("ne", " ≠ "), ("neq", " ≠ "), ("approx", " ≈ "), ("equiv", " ≡ "), ("propto", " ∝ "),
    ("to", " → "), ("rightarrow", " → "), ("leftarrow", " ← "), ("Rightarrow", " ⇒ "), ("Leftrightarrow", " ⇔ "), ("in", " ∈ "), ("notin", " ∉ "), ("subset", " ⊂ "), ("cup", " ∪ "), ("cap", " ∩ "), ("forall", "∀"), ("exists", "∃"),
    ("infty", "∞"), ("partial", "∂"), ("nabla", "∇"), ("degree", "°"), ("ldots", "…"), ("cdots", "⋯"), ("quad", "    "), (",", " "), (";", "  "), (" ", " "), ("{", "{"), ("}", "}"), ("\\", "  "),
    ("sin", "sin "), ("cos", "cos "), ("tan", "tan "), ("log", "log "), ("ln", "ln "), ("lim", "lim "), ("max", "max "), ("min", "min "), ("exp", "exp "),
    ("left", ""), ("right", ""),
];
const BIG: &[(&str, char)] = &[("sum", '∑'), ("prod", '∏'), ("int", '∫'), ("oint", '∮')];
/// A formula deeper than this is shown as it is written.
const DEPTH: usize = 24;

struct Reader {
    c: Vec<char>,
    at: usize,
}

impl Reader {
    fn row(&mut self, close: Option<char>, depth: usize) -> Node {
        let mut out = vec![];
        while let Some(&ch) = self.c.get(self.at) {
            if Some(ch) == close {
                self.at += 1;
                break;
            }
            if ch == '^' || ch == '_' {
                self.at += 1;
                let what = Some(Box::new(self.one(depth)));
                let last = out.pop().unwrap_or(Node::Text(String::new()));
                out.push(match (last, ch) {
                    (Node::Big(g, _, b), '^') => Node::Big(g, what, b),
                    (Node::Big(g, a, _), _) => Node::Big(g, a, what),
                    (Node::Script(x, None, b), '^') => Node::Script(x, what, b),
                    (Node::Script(x, a, None), '_') => Node::Script(x, a, what),
                    (x, '^') => Node::Script(Box::new(x), what, None),
                    (x, _) => Node::Script(Box::new(x), None, what),
                });
                continue;
            }
            out.push(self.one(depth));
        }
        Node::Row(out)
    }
    /// One sign, group or command.
    fn one(&mut self, depth: usize) -> Node {
        let Some(&ch) = self.c.get(self.at) else { return Node::Text(String::new()) };
        self.at += 1;
        if depth >= DEPTH {
            return Node::Text(ch.to_string());
        }
        match ch {
            '{' => self.row(Some('}'), depth + 1),
            '\\' => {
                let mut name: String = self.c[self.at..].iter().take_while(|c| c.is_ascii_alphabetic()).collect();
                self.at += name.len();
                if name.is_empty() {
                    name = self.c.get(self.at).map(|c| c.to_string()).unwrap_or_default();
                    self.at += name.len().min(1);
                }
                match name.as_str() {
                    "frac" => Node::Frac(Box::new(self.one(depth + 1)), Box::new(self.one(depth + 1))),
                    "sqrt" => Node::Root(Box::new(self.one(depth + 1))),
                    "text" | "mathrm" | "mathbf" => self.one(depth + 1),
                    _ => match (BIG.iter().find(|b| b.0 == name), SIGNS.iter().find(|s| s.0 == name)) {
                        (Some(b), _) => Node::Big(b.1, None, None),
                        (_, Some(s)) => Node::Text(s.1.into()),
                        _ => Node::Text(format!("\\{name}")),
                    },
                }
            }
            '=' | '+' | '<' | '>' => Node::Text(format!(" {ch} ")),
            '-' => Node::Text(" − ".into()),
            ' ' | '\n' => Node::Text(String::new()),
            _ => Node::Text(ch.to_string()),
        }
    }
}

pub fn parse(s: &str) -> Node {
    Reader { c: s.chars().collect(), at: 0 }.row(None, 0)
}

/// The same on one line, for a formula in the middle of a sentence.
pub fn plain(s: &str) -> String {
    fn raised(s: &str, up: bool) -> Option<String> {
        let (from, to) = if up { ("0123456789+-=()ni ", "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ⁿⁱ ") } else { ("0123456789+-=() ", "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ ") };
        s.replace('−', "-").trim().chars().map(|c| from.chars().position(|f| f == c).and_then(|i| to.chars().nth(i))).collect()
    }
    fn write(n: &Node, out: &mut String) {
        let inner = |n: &Node| {
            let mut s = String::new();
            write(n, &mut s);
            s
        };
        let wrap = |s: String| if s.trim().chars().count() > 1 { format!("({})", s.trim()) } else { s };
        let limit = |out: &mut String, n: &Option<Box<Node>>, up: bool| {
            if let Some(n) = n {
                let s = inner(n);
                match raised(&s, up) {
                    Some(r) => out.push_str(&r),
                    None => {
                        out.push(if up { '^' } else { '_' });
                        out.push_str(&wrap(s));
                    }
                }
            }
        };
        match n {
            Node::Row(r) => r.iter().for_each(|n| write(n, out)),
            Node::Text(t) => out.push_str(t),
            Node::Frac(a, b) => {
                out.push_str(&wrap(inner(a)));
                out.push('/');
                out.push_str(&wrap(inner(b)));
            }
            Node::Root(x) => {
                out.push('√');
                out.push_str(&wrap(inner(x)));
            }
            Node::Script(x, up, down) => {
                write(x, out);
                limit(out, down, false);
                limit(out, up, true);
            }
            Node::Big(g, up, down) => {
                out.push(*g);
                limit(out, down, false);
                limit(out, up, true);
                out.push(' ');
            }
        }
    }
    let mut out = String::new();
    write(&parse(s), &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_are_read() {
        assert_eq!(plain("a^2 + b_1 = \\sqrt{c}"), "a² + b₁ = √c");
        assert_eq!(plain("\\frac{1}{x+1} \\le \\alpha"), "1/(x + 1) ≤ α");
        assert!(matches!(parse("\\sum_{i=1}^n"), Node::Row(r) if matches!(r[0], Node::Big('∑', Some(_), Some(_)))));
        // Whatever is typed, reading it ends.
        parse(&"{".repeat(5000));
        parse("\\frac{");
        parse("\\");
    }
}
