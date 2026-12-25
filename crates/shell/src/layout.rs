//! Where the islands of one screen go.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::bar;
use smooth_compose::painter::Shared;
use smooth_core::config::{Edge, Island, Zone};
use smooth_core::layout::{fit_apps, grow, row, Item, Placed};
use smooth_core::{rect, Rect};
use std::cmp::Ordering;

pub const GAP: f32 = 8.0;
pub const MARGIN: f32 = 8.0;
/// The strip kept free for the bar.
pub const STRIP: f32 = bar::PILL_H + MARGIN * 2.0 - 4.0;

/// The strip with the room the user wants below the bar.
pub fn strip(st: &State, edge: Edge) -> f32 {
    STRIP + st.cfg.bar.gap_at(edge)
}

/// Places in units of the interface, on a screen of `w`×`h` such units. Fills in `ctx.apps`.
/// `grown`: an island that has turned into a panel of that size; the others make room for it.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    let groups = st.cfg.bar.groups();
    // A panel grows from the island as a whole.
    let grown = grown.map(|(i, s)| (groups.iter().find(|g| g.contains(&i)).map_or(i, |g| g[0]), s));
    [Edge::Bottom, Edge::Top].into_iter().flat_map(|edge| {
        let order: Vec<Island> = groups.iter().map(|g| g[0]).filter(|i| st.cfg.bar.side(*i) == edge).collect();
        row_at(st, sh, ctx, edge, &order, grown)
    }).collect()
}

/// The row of one edge.
fn row_at(st: &State, sh: &Shared, ctx: &mut Ctx, edge: Edge, order: &[Island], grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    if order.is_empty() {
        return vec![];
    }
    let mid = order.iter().position(|i| *i == Island::Pill).unwrap_or(order.len() / 2);
    let mut items: Vec<_> = order.iter().map(|i| Item { kind: *i, w: if *i == Island::Apps { 0.0 } else { bar::size(st, sh, *ctx, *i).0 } }).collect();
    // The apps take what the others leave.
    if order.contains(&Island::Apps) {
        let n = st.tasks.len();
        loop {
            let others: f32 = items.iter().filter(|i| i.kind != Island::Apps).map(|i| i.w + GAP).sum();
            // The ends and the middle keep apart.
            let apart = if order.iter().any(|i| st.cfg.bar.zone(*i) != Zone::Middle) { GAP * 2.0 + st.cfg.bar.side_gap * 2.0 } else { 0.0 };
            let (least, room) = (10.0 + bar::SLOT, ctx.w - MARGIN * 2.0 - others - apart);            ctx.apps = fit_apps(n, bar::SLOT, least, room);
            if ctx.apps >= n.min(4) && room >= least {
                break;
            }
            // Too tight: apps matter more than the widgets, and those furthest from the pill go first.
            let far = |i: &Item<Island>| order.iter().position(|o| *o == i.kind).unwrap_or(mid).abs_diff(mid);
            let Some(out) = items.iter().filter(|i| !st.cfg.bar.group_of(i.kind).iter().any(|k| k.fixed())).max_by_key(|i| far(i)).map(|i| i.kind) else { break };
            items.retain(|i| i.kind != out);
        }
        for i in items.iter_mut().filter(|i| i.kind == Island::Apps) {
            i.w = bar::size(st, sh, *ctx, Island::Apps).0;
        }
    }
    let placed = spread(st, ctx.w, &items, grown.filter(|g| order.contains(&g.0)), order, mid);    let bottom = edge == Edge::Bottom;
    let off = MARGIN + st.cfg.bar.gap_at(edge);
    let line = if bottom { ctx.h - off - bar::PILL_H / 2.0 } else { off + bar::PILL_H / 2.0 };
    let place = |p: Placed<Island>| {
        let rest = if p.kind == Island::Pill { bar::PILL_H } else { bar::H };
        let h = match grown {
            Some((i, s)) if i == p.kind => s.1,
            _ if p.kind == Island::Pill => bar::size(st, sh, *ctx, Island::Pill).1,
            _ => bar::H,
        };
        // Panels grow away from the edge.
        (p.kind, rect(p.x, if bottom { line + rest / 2.0 - h } else { line - rest / 2.0 }, p.w, h))
    };
    placed.into_iter().map(place).collect()
}

/// The three parts of a row: one against each end and one in the middle of the screen.
fn spread(st: &State, w: f32, items: &[Item<Island>], grown: Option<(Island, (f32, f32))>, order: &[Island], mid: usize) -> Vec<Placed<Island>> {
    // How far the ends stand from the sides of the screen.
    let side = MARGIN + st.cfg.bar.side_gap;
    let part = |zone: Zone| -> Vec<Placed<Island>> {
        let mine: Vec<_> = items.iter().filter(|i| st.cfg.bar.zone(i.kind) == zone).copied().collect();
        if mine.is_empty() {
            return vec![];
        }
        let mut placed = row(&mine, w, GAP);
        let shift = match zone {
            Zone::Left => side - placed[0].x,
            Zone::Right => w - side - placed.last().map_or(0.0, |p| p.x + p.w),
            Zone::Middle => 0.0,
        };
        placed.iter_mut().for_each(|p| p.x += shift);
        placed
    };
    let (mut left, mut middle, mut right) = (part(Zone::Left), part(Zone::Middle), part(Zone::Right));
    // A full end pushes the middle aside.
    if let (Some(first), Some(last)) = (middle.first().copied(), middle.last().copied()) {
        let low = left.last().map_or(MARGIN, |p| p.x + p.w + GAP);
        let high = right.first().map_or(w - MARGIN, |p| p.x - GAP);
        let shift = if first.x < low {
            low - first.x
        } else if last.x + last.w > high {
            high - last.x - last.w
        } else {
            0.0
        };
        middle.iter_mut().for_each(|p| p.x += shift.round());
    }
    if let Some((i, s)) = grown {
        // A panel stays over its island: from an end it opens inwards, in the middle away from the pill.
        let zone = st.cfg.bar.zone(i);
        let at = order.iter().position(|o| *o == i).unwrap_or(mid);
        let hold = match zone {
            Zone::Left => 0.0,
            Zone::Right => 1.0,
            Zone::Middle => match at.cmp(&mid) {
                Ordering::Less => 1.0,
                Ordering::Equal => 0.5,
                Ordering::Greater => 0.0,
            },
        };
        let row = match zone {
            Zone::Left => &mut left,
            Zone::Middle => &mut middle,
            Zone::Right => &mut right,
        };
        let margin = if zone == Zone::Middle { MARGIN } else { side.min(((w - s.0) / 2.0).max(MARGIN)) };
        *row = grow(row, i, s.0, hold, w, GAP, margin);
        // What the others would now lie under steps out.
        if let (Some(a), Some(b)) = (row.first().copied(), row.last().copied()) {
            let clear = |p: &Placed<Island>| p.x + p.w + GAP <= a.x || p.x >= b.x + b.w + GAP;
            for (other, rows) in [(Zone::Left, &mut left), (Zone::Middle, &mut middle), (Zone::Right, &mut right)] {
                if other != zone {
                    rows.retain(clear);
                }
            }
        }
    }
    [left, middle, right].concat()
}
/// Is what is at `y` by the lower bar?
pub fn low(st: &State, ctx: Ctx, y: f32) -> bool {
    if st.cfg.bar.second {
        y > ctx.h / 2.0
    } else {
        st.cfg.bar.edge == Edge::Bottom
    }
}

/// A panel of size `s` that floats next to `from`, away from the edge.
pub fn above(st: &State, ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let x = (from.cx() - s.0 / 2.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    let low = low(st, ctx, from.cy());
    let edge = MARGIN + st.cfg.bar.gap_at(if low { Edge::Bottom } else { Edge::Top });
    let bottom = ctx.h - edge - bar::PILL_H;
    let y = if low { from.y.min(bottom + 3.0) - gap - s.1 } else { from.bottom().max(edge + bar::PILL_H - 3.0) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let bottom = low(st, ctx, y);
    let strip = strip(st, if bottom { Edge::Bottom } else { Edge::Top });
    if if bottom { y > ctx.h - strip } else { y < strip } {
        return above(st, ctx, rect(x, if bottom { ctx.h - strip } else { strip }, 0.0, 0.0), s, 4.0);
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}
#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false };
        (Ctx { apps: 0, monitor: 0, w, h }, State::new(Default::default(), look))
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
    }
    #[test]
    fn neighbours_make_room_for_an_open_panel() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for grown in [None, Some((Island::Pill, (456.0, 700.0))), Some((Island::Status, (384.0, 500.0)))] {
                let (mut ctx, st) = screen(w, h);
                let v = islands(&st, &sh, &mut ctx, grown);
                assert!(v.iter().any(|i| i.0 == Island::Pill));
                if let Some((i, s)) = grown {
                    let r = v.iter().find(|x| x.0 == i).unwrap().1;
                    assert_eq!((r.w, r.h), s);
                }
                for (i, r) in &v {
                    assert!(r.x >= 0.0 && r.right() <= w && r.y >= 0.0 && r.bottom() <= h, "{i:?} {r:?} on {w}x{h}");
                }
            }
        }
    }
    #[test]
    fn a_full_bar_gives_up_widgets_before_apps() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        st.cfg.bar.order = Island::ALL.to_vec();
        for w in [1920.0, 1366.0, 1080.0, 800.0] {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(&st, &sh, &mut ctx, None);
            for must in [Island::Pill, Island::Status, Island::Apps] {
                assert!(v.iter().any(|i| i.0 == must), "{must:?} on {w}");
            }
            let (first, last) = (v[0].1, v[v.len() - 1].1);
            assert!(first.x >= MARGIN && (first.x - (w - last.right())).abs() <= 1.0, "{first:?} {last:?} on {w}");
        }
    }
    #[test]
    fn the_ends_hold_what_is_put_there() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.stand(Island::Status, Zone::Right);
        st.cfg.bar.stand(Island::Disk, Zone::Left);
        st.cfg.bar.side_gap = 40.0;
        for grown in [None, Some((Island::Status, (384.0, 500.0)))] {
            let v = islands(&st, &sh, &mut ctx, grown);
            let at = |i: Island| v.iter().find(|x| x.0 == i).unwrap().1;
            assert_eq!((at(Island::Status).right(), at(Island::Disk).x), (1920.0 - MARGIN - 40.0, MARGIN + 40.0));
            for (n, a) in v.iter().enumerate() {
                assert!(v[n + 1..].iter().all(|b| a.1.right() <= b.1.x || b.1.right() <= a.1.x), "{v:?}");
            }
        }
    }
    #[test]
    fn panels_and_menus_stay_on_the_screen() {
        let (ctx, st) = screen(1366.0, 768.0);
        for x in [0.0, 700.0, 1366.0] {
            let r = above(&st, ctx, rect(x, 720.0, 40.0, 40.0), (400.0, 600.0), 10.0);
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() < 720.0);
            let r = at(&st, ctx, x, 767.0, (200.0, 300.0));
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() <= ctx.h);
        }
    }
}
