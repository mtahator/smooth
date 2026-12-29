//! The outline of drops of water that are near one another.
//!
//! Each shape is a rounded box, and `d(p)` is how far the point `p` is from its edge, negative
//! inside. The shapes are added with a smooth minimum,
//!
//! `m(a, b) = min(a, b) - k/4 * max(1 - |a - b| / k, 0)^2`
//!
//! which is the plain union where one is much nearer than the other, and swells where they are about
//! as near: two shapes `gap` apart are one while `gap < k / 2`. The outline is the line `m = 0`.
//!
//! Only shapes that near are worked out so; one on its own is its plain round box, so that drops at
//! their usual distance do not reach for one another and cost nothing.

use std::collections::HashMap;

/// `(x, y, width, height)`; the ends are as round as the lesser side allows.
pub type Shape = (f32, f32, f32, f32);

fn distance((x, y, w, h): Shape, px: f32, py: f32) -> f32 {
    let r = w.min(h) / 2.0;
    let dx = (px - (x + w / 2.0)).abs() - (w / 2.0 - r);
    let dy = (py - (y + h / 2.0)).abs() - (h / 2.0 - r);
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r
}

fn field(shapes: &[Shape], k: f32, x: f32, y: f32) -> f32 {
    shapes.iter().fold(f32::MAX, |a, s| {
        let b = distance(*s, x, y);
        let near = (1.0 - (a - b).abs() / k).max(0.0);
        a.min(b) - near * near * k / 4.0
    })
}

/// The closed outlines, sampled every `step`; `k` is how far the water reaches.
pub fn outline(shapes: &[Shape], k: f32, step: f32) -> Vec<Vec<(f32, f32)>> {
    clusters(shapes, k / 2.0).iter().flat_map(|c| if let [s] = c[..] { vec![alone(s)] } else { one(c, k, step) }).collect()
}

/// A round box as it is, its four corners in turn.
fn alone((x, y, w, h): Shape) -> Vec<(f32, f32)> {
    const PARTS: usize = 16;
    let r = w.min(h) / 2.0;
    let corners = [(x + w - r, y + r), (x + w - r, y + h - r), (x + r, y + h - r), (x + r, y + r)];
    let mut out = Vec::with_capacity(4 * (PARTS + 1));
    for (n, (cx, cy)) in corners.into_iter().enumerate() {
        for part in 0..=PARTS {
            let angle = (n as f32 - 1.0 + part as f32 / PARTS as f32) * std::f32::consts::FRAC_PI_2;
            out.push((cx + r * angle.cos(), cy + r * angle.sin()));
        }
    }
    out
}

/// Shapes less than `touch` apart, and those near any of them.
fn clusters(shapes: &[Shape], touch: f32) -> Vec<Vec<Shape>> {
    let near = |a: &Shape, b: &Shape| a.0 < b.0 + b.2 + touch && b.0 < a.0 + a.2 + touch && a.1 < b.1 + b.3 + touch && b.1 < a.1 + a.3 + touch;
    let mut out: Vec<Vec<Shape>> = vec![];
    for &s in shapes {
        let (with, apart): (Vec<_>, Vec<_>) = out.into_iter().partition(|c| c.iter().any(|o| near(o, &s)));
        out = apart;
        out.push(with.into_iter().flatten().chain([s]).collect());
    }
    out
}

fn one(shapes: &[Shape], k: f32, step: f32) -> Vec<Vec<(f32, f32)>> {
    if shapes.is_empty() {
        return vec![];
    }
    let pad = k / 4.0 + step * 2.0;
    let left = shapes.iter().fold(f32::MAX, |a, s| a.min(s.0)) - pad;
    let top = shapes.iter().fold(f32::MAX, |a, s| a.min(s.1)) - pad;
    let right = shapes.iter().fold(f32::MIN, |a, s| a.max(s.0 + s.2)) + pad;
    let bottom = shapes.iter().fold(f32::MIN, |a, s| a.max(s.1 + s.3)) + pad;
    let (wide, high) = (((right - left) / step).ceil() as usize + 1, ((bottom - top) / step).ceil() as usize + 1);
    // Far from a shape it can add nothing; only the near ones are asked.
    let mut values = vec![0.0; wide * high];
    let mut near = Vec::with_capacity(shapes.len());
    for j in 0..high {
        let y = top + j as f32 * step;
        near.clear();
        near.extend(shapes.iter().copied().filter(|s| y > s.1 - pad - k && y < s.1 + s.3 + pad + k));
        for i in 0..wide {
            values[j * wide + i] = field(&near, k, left + i as f32 * step, y).min(k);
        }
    }
    // An edge of the grid is numbered by its first corner, twice that for one going right.
    let crossing = |edge: usize| {
        let (at, down) = (edge / 2, edge % 2);
        let next = at + if down == 1 { wide } else { 1 };
        let (a, b) = (values[at], values[next]);
        let t = a / (a - b);
        let (x, y) = (left + (at % wide) as f32 * step, top + (at / wide) as f32 * step);
        if down == 1 {
            (x, y + t * step)
        } else {
            (x + t * step, y)
        }
    };
    // From each crossed edge to the next, with the inside on the right hand.
    let mut to: HashMap<usize, usize> = HashMap::new();
    for j in 0..high - 1 {
        for i in 0..wide - 1 {
            let at = j * wide + i;
            let corners = [values[at], values[at + 1], values[at + wide + 1], values[at + wide]];
            let edges = [at * 2, (at + 1) * 2 + 1, (at + wide) * 2, at * 2 + 1];
            let inside = corners.map(|v| v < 0.0);
            // Going round the cell, the line enters where the inside ends and leaves where it starts.
            let starts: Vec<usize> = (0..4).filter(|n| !inside[*n] && inside[(n + 1) % 4]).collect();
            let ends: Vec<usize> = (0..4).filter(|n| inside[*n] && !inside[(n + 1) % 4]).collect();
            for &s in &starts {
                if let Some(&e) = (1..4).map(|d| (s + d) % 4).find(|e| ends.contains(e)).as_ref() {
                    to.insert(edges[s], edges[e]);
                }
            }
        }
    }
    let mut out = vec![];
    let mut keys: Vec<usize> = to.keys().copied().collect();
    keys.sort_unstable();
    for start in keys {
        let mut line = vec![];
        let mut at = start;
        while let Some(next) = to.remove(&at) {
            line.push(crossing(at));
            at = next;
        }
        if line.len() > 2 {
            out.push(line);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_drops_are_one_and_far_ones_two() {
        let pair = |gap: f32| outline(&[(0.0, 0.0, 36.0, 36.0), (36.0 + gap, 0.0, 90.0, 36.0)], 10.0, 1.0);
        assert_eq!(pair(-5.0).len(), 1);
        assert_eq!(pair(3.0).len(), 1);
        assert_eq!(pair(8.0).len(), 2);
    }

    #[test]
    fn at_their_usual_distance_drops_keep_their_shape() {
        let lines = outline(&[(0.0, 0.0, 36.0, 36.0), (44.0, 0.0, 36.0, 36.0)], 10.0, 1.0);
        assert_eq!(lines.len(), 2);
        for (x, y) in &lines[0] {
            assert!(distance((0.0, 0.0, 36.0, 36.0), *x, *y).abs() < 0.01);
        }
    }

    #[test]
    fn the_outline_lies_on_the_edge() {
        let shapes = [(0.0, 0.0, 36.0, 36.0), (30.0, 20.0, 36.0, 36.0)];
        let lines = outline(&shapes, 15.0, 1.0);
        assert_eq!(lines.len(), 1);
        for (x, y) in &lines[0] {
            assert!(field(&shapes, 15.0, *x, *y).abs() < 0.1);
        }
        // Closed, with no jumps.
        let line = &lines[0];
        assert!((0..line.len()).all(|n| {
            let (a, b) = (line[n], line[(n + 1) % line.len()]);
            (a.0 - b.0).hypot(a.1 - b.1) < 1.5
        }));
    }
}
