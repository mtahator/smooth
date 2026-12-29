//! `y = a*sin(x)`, `x^2 + y^2 = 25`: an equation in x and y, drawn. Other letters are numbers the user can slide.
use crate::persian;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
#[allow(unpredictable_function_pointer_comparisons)]
enum Node {
    Num(f64),
    Var(char),
    Neg(Box<Node>),
    Op(char, Box<Node>, Box<Node>),
    Call(fn(f64) -> f64, Box<Node>),
}

impl Node {
    fn value(&self, x: f64, y: f64, p: &BTreeMap<char, f64>) -> f64 {
        match self {
            Node::Num(v) => *v,
            Node::Var('x') => x,
            Node::Var('y') => y,
            Node::Var(c) => *p.get(c).unwrap_or(&1.0),
            Node::Neg(a) => -a.value(x, y, p),
            Node::Call(f, a) => f(a.value(x, y, p)),
            Node::Op(o, a, b) => {
                let (a, b) = (a.value(x, y, p), b.value(x, y, p));
                match o {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    '/' => a / b,
                    _ => a.powf(b),
                }
            }
        }
    }
    fn letters(&self, out: &mut Vec<char>) {
        match self {
            Node::Var(c) => {
                if !out.contains(c) {
                    out.push(*c)
                }
            }
            Node::Neg(a) | Node::Call(_, a) => a.letters(out),
            Node::Op(_, a, b) => {
                a.letters(out);
                b.letters(out);
            }
            Node::Num(_) => {}
        }
    }
}

fn function(name: &str) -> Option<fn(f64) -> f64> {
    Some(match name {
        "sin" => f64::sin,
        "cos" => f64::cos,
        "tan" => f64::tan,
        "asin" => f64::asin,
        "acos" => f64::acos,
        "atan" => f64::atan,
        "sinh" => f64::sinh,
        "cosh" => f64::cosh,
        "tanh" => f64::tanh,
        "sqrt" => f64::sqrt,
        "cbrt" => f64::cbrt,
        "abs" => f64::abs,
        "ln" => f64::ln,
        "log" => f64::log10,
        "exp" => f64::exp,
        "floor" => f64::floor,
        "ceil" => f64::ceil,
        "round" => f64::round,
        _ => return None,
    })
}

struct P {
    c: Vec<char>,
    i: usize,
    depth: u32,
}

impl P {
    fn raw(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    /// The next sign, past any room before it.
    fn peek(&mut self) -> Option<char> {
        while self.raw() == Some(' ') {
            self.i += 1;
        }
        self.raw()
    }
    fn eat(&mut self, c: char) -> bool {
        let ok = self.peek() == Some(c);
        self.i += ok as usize;
        ok
    }
    fn sum(&mut self) -> Option<Node> {
        self.depth += 1;
        if self.depth > 48 {
            return None;
        }
        let mut v = self.product()?;
        while let Some(o @ ('+' | '-')) = self.peek() {
            self.i += 1;
            v = Node::Op(o, Box::new(v), Box::new(self.product()?));
        }
        self.depth -= 1;
        Some(v)
    }
    fn product(&mut self) -> Option<Node> {
        let mut v = self.unary()?;
        for _ in 0..200 {
            let o = match self.peek() {
                Some(o @ ('*' | '/')) => {
                    self.i += 1;
                    o
                }
                // Side by side means times: `2x`, `a sin(x)`, `x(x+1)`.
                Some(c) if c == '(' || c.is_ascii_alphanumeric() => '*',
                _ => return Some(v),
            };
            v = Node::Op(o, Box::new(v), Box::new(self.unary()?));
        }
        None
    }
    fn unary(&mut self) -> Option<Node> {
        if self.eat('-') {
            self.depth += 1;
            if self.depth > 48 {
                return None;
            }
            let v = self.unary()?;
            self.depth -= 1;
            return Some(Node::Neg(Box::new(v)));
        }
        let base = self.atom()?;
        if self.eat('^') {
            self.depth += 1;
            if self.depth > 48 {
                return None;
            }
            let e = self.unary()?;
            self.depth -= 1;
            return Some(Node::Op('^', Box::new(base), Box::new(e)));
        }
        Some(base)
    }
    fn atom(&mut self) -> Option<Node> {
        if self.eat('(') {
            let v = self.sum()?;
            return self.eat(')').then_some(v);
        }
        self.peek();
        let s = self.i;
        while self.raw().is_some_and(|c| c.is_ascii_digit() || c == '.') {
            self.i += 1;
        }
        if self.i > s {
            return self.c[s..self.i].iter().collect::<String>().parse().ok().map(Node::Num);
        }
        let mut end = self.i;
        while self.c.get(end).is_some_and(|c| c.is_ascii_alphabetic()) {
            end += 1;
        }
        // The longest name that means something; else one letter.
        for stop in (self.i + 2..=end).rev() {
            let name: String = self.c[self.i..stop].iter().collect();
            if name == "pi" {
                self.i = stop;
                return Some(Node::Num(std::f64::consts::PI));
            }
            if let Some(f) = function(&name) {
                self.i = stop;
                return Some(Node::Call(f, Box::new(self.unary()?)));
            }
        }
        let c = self.peek().filter(|c| c.is_ascii_alphabetic())?;
        self.i += 1;
        Some(if c == 'e' { Node::Num(std::f64::consts::E) } else { Node::Var(c) })
    }
}

fn parse_side(s: &str) -> Option<Node> {
    // Room between letters keeps `a sin(x)` from being an arcsine.
    let mut p = P { c: s.split_whitespace().collect::<Vec<_>>().join(" ").chars().collect(), i: 0, depth: 0 };
    if p.c.is_empty() || p.c.len() > 200 {
        return None;
    }
    let v = p.sum()?;
    (p.peek().is_none()).then_some(v)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Graph {
    /// Zero on the curve.
    f: Node,
    /// For `y = …`, the right side by itself.
    of_x: Option<Node>,
    /// The letters that are neither x nor y.
    pub params: Vec<char>,
}

pub fn parse(query: &str) -> Option<Graph> {
    let q = persian::digits(query).replace('×', "*").replace('÷', "/").replace('²', "^2").replace('³', "^3");
    let mut q = q.trim();
    let mut said = false;
    for word in ["graph ", "plot ", "نمودار ", "رسم "] {
        if let Some(rest) = q.strip_prefix(word) {
            (q, said) = (rest.trim(), true);
        }
    }
    let low = q.to_lowercase();
    let (left, right) = match low.split_once('=') {
        Some((l, r)) => (l.to_string(), r.to_string()),
        // `graph sin(x)` says enough without the `y =`.
        None if said => ("y".to_string(), low.clone()),
        None => return None,
    };
    let (l, r) = (parse_side(&left)?, parse_side(&right)?);
    let mut letters = vec![];
    l.letters(&mut letters);
    r.letters(&mut letters);
    if !letters.contains(&'x') && !letters.contains(&'y') {
        return None;
    }
    // A sentence with an equals sign is not an equation.
    let params: Vec<char> = letters.iter().copied().filter(|c| !matches!(c, 'x' | 'y')).collect();
    if params.len() > 4 {
        return None;
    }
    let mut in_right = vec![];
    r.letters(&mut in_right);
    let of_x = (l == Node::Var('y') && !in_right.contains(&'y')).then(|| r.clone());
    Some(Graph { f: Node::Op('-', Box::new(l), Box::new(r)), of_x, params })
}

impl Graph {
    /// The curve as lines in the plane, for x in `±wide` and y in `±high`.
    pub fn lines(&self, wide: f64, high: f64, params: &BTreeMap<char, f64>) -> Vec<Vec<(f32, f32)>> {
        match &self.of_x {
            Some(f) => explicit(f, wide, high, params),
            None => implicit(&self.f, wide, high, params),
        }
    }
}

fn explicit(f: &Node, wide: f64, high: f64, p: &BTreeMap<char, f64>) -> Vec<Vec<(f32, f32)>> {
    const N: usize = 600;
    let mut out = vec![];
    let mut line: Vec<(f32, f32)> = vec![];
    let mut last: Option<f64> = None;
    for i in 0..=N {
        let x = -wide + 2.0 * wide * i as f64 / N as f64;
        let y = f.value(x, 0.0, p);
        // Broken where there is no value, and where it leaps across the whole picture.
        let leap = last.is_some_and(|l| (y - l).abs() > high * 2.0);
        let inside = y.is_finite() && y.abs() <= high * 1.5;
        if (!inside || leap) && !line.is_empty() {
            out.push(std::mem::take(&mut line));
        }
        if inside {
            line.push((x as f32, y as f32));
        }
        last = y.is_finite().then_some(y);
    }
    out.push(line);
    out.retain(|l| l.len() > 1);
    out
}

/// Marching squares: in every cell of a grid, the piece of the curve that crosses it.
fn implicit(f: &Node, wide: f64, high: f64, p: &BTreeMap<char, f64>) -> Vec<Vec<(f32, f32)>> {
    const NX: usize = 160;
    const NY: usize = 100;
    let at = |i: usize, j: usize| (-wide + 2.0 * wide * i as f64 / NX as f64, -high + 2.0 * high * j as f64 / NY as f64);
    let v: Vec<f64> = (0..=NY)
        .flat_map(|j| (0..=NX).map(move |i| (i, j)))
        .map(|(i, j)| {
            let (x, y) = at(i, j);
            // Off the line where the grid and a curve through its corners would coincide.
            f.value(x + wide * 1e-7, y + high * 1.3e-7, p)
        })
        .collect();
    let mut out = vec![];
    for j in 0..NY {
        for i in 0..NX {
            let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let mut cross = vec![];
            for k in 0..4 {
                let (a, b) = (corners[k], corners[(k + 1) % 4]);
                let (va, vb) = (v[a.1 * (NX + 1) + a.0], v[b.1 * (NX + 1) + b.0]);
                if !va.is_finite() || !vb.is_finite() || (va > 0.0) == (vb > 0.0) {
                    continue;
                }
                let t = va / (va - vb);
                let (pa, pb) = (at(a.0, a.1), at(b.0, b.1));
                let (x, y) = (pa.0 + (pb.0 - pa.0) * t, pa.1 + (pb.1 - pa.1) * t);
                // A change of sign across a pole is not a crossing.
                if f.value(x, y, p).abs() <= va.abs().max(vb.abs()) {
                    cross.push((x as f32, y as f32));
                }
            }
            for pair in cross.chunks_exact(2) {
                out.push(pair.to_vec());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_equations() {
        let g = parse("y = a sin(2x) + b").expect("parses");
        assert_eq!(g.params, ['a', 'b']);
        assert!(g.of_x.is_some());
        assert!(parse("x^2 + y^2 = 25").is_some_and(|g| g.of_x.is_none()));
        assert!(parse("نمودار sin(x)").is_some());
        for bad in ["hello", "2 + 2 =", "a = 5", "time = money", "y =", "sin(x)"] {
            assert!(parse(bad).is_none(), "{bad}");
        }
    }
    #[test]
    fn a_circle_is_round() {
        let lines = parse("x^2+y^2=25").expect("parses").lines(10.0, 10.0, &Default::default());
        assert!(lines.len() > 50);
        assert!(lines.iter().flatten().all(|p| ((p.0 * p.0 + p.1 * p.1).sqrt() - 5.0).abs() < 0.05));
    }
    #[test]
    fn a_pole_breaks_the_line() {
        let lines = parse("y=1/x").expect("parses").lines(10.0, 10.0, &Default::default());
        assert_eq!(lines.len(), 2);
    }
}
