use super::*;
use std::{cmp::Reverse, collections::BinaryHeap};

fn clear(a: Point, b: Point, blocks: &[Rect]) -> bool {
    blocks.iter().all(|r| {
        a.x.max(b.x) <= r.pos.x
            || a.x.min(b.x) >= r.end().x
            || a.y.max(b.y) <= r.pos.y
            || a.y.min(b.y) >= r.end().y
    })
}
fn compact(path: Vec<Point>) -> Vec<Point> {
    let mut out = Vec::new();
    for p in path {
        if out.last() == Some(&p) {
            continue;
        }
        if let [.., a, b] = out.as_slice() {
            let u: Point = *b - *a;
            let v = p - *b;
            if u.x * v.x + u.y * v.y > 0. {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

// Search the grid induced by obstacle boundaries only on a detour. The cost
// includes a small turn penalty so equal-length paths favour long segments.
fn search(a: Point, b: Point, blocks: &[Rect]) -> Option<Vec<Point>> {
    let (mut xs, mut ys) = (vec![a.x, b.x], vec![a.y, b.y]);
    for r in blocks {
        xs.extend([r.pos.x - 6., r.end().x + 6.]);
        ys.extend([r.pos.y - 6., r.end().y + 6.]);
    }
    for v in [&mut xs, &mut ys] {
        v.sort_by(f32::total_cmp);
        v.dedup();
    }
    let index = |p: Point| {
        (
            xs.iter().position(|x| *x == p.x).unwrap(),
            ys.iter().position(|y| *y == p.y).unwrap(),
        )
    };
    let start = index(a);
    let end = index(b);
    let point = |(x, y): (usize, usize)| pt(xs[x], ys[y]);
    let mut cost = BTreeMap::from([(start, 0u64)]);
    let mut prev = BTreeMap::new();
    let mut queue = BinaryHeap::from([Reverse((0u64, start))]);
    while let Some(Reverse((distance, at))) = queue.pop() {
        if cost[&at] != distance {
            continue;
        }
        if at == end {
            let mut path = vec![b];
            let mut cursor = at;
            while let Some(&next) = prev.get(&cursor) {
                path.push(point(next));
                cursor = next;
            }
            path.reverse();
            return Some(path);
        }
        let (x, y) = at;
        for next in [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ] {
            if next.0 >= xs.len() || next.1 >= ys.len() {
                continue;
            }
            let (p, q) = (point(at), point(next));
            if !clear(p, q, blocks) {
                continue;
            }
            let bend = prev
                .get(&at)
                .is_some_and(|&(i, _)| (i == x) != (next.0 == x));
            let d = distance
                + (((p.x - q.x).abs() + (p.y - q.y).abs()) * 16.).ceil() as u64
                + if bend { 160 } else { 0 };
            if cost.get(&next).is_none_or(|old| d < *old) {
                cost.insert(next, d);
                prev.insert(next, at);
                queue.push(Reverse((d, next)));
            }
        }
    }
    None
}
impl Scene {
    pub fn waypoint(&self, m: &Model, key: &str) -> Option<Point> {
        let guide = self.guides.get(key)?;
        let r = *self.boxes.get(&guide.obstacle)?;
        let e = self
            .links
            .iter()
            .map(|i| &m.links[*i])
            .find(|e| e.name == key)?;
        let mid = (self.anchor(m, &e.from) + self.anchor(m, &e.to)) * 0.5;
        // On a long detour the projected midpoint can fall beyond the
        // obstacle. Allow a gutter so we don't trace its border or ports.
        let center = pt(
            mid.x.clamp(r.pos.x - 12., r.end().x + 12.),
            mid.y.clamp(r.pos.y - 12., r.end().y + 12.),
        );
        let g = guide.gap as f32;
        Some(match guide.side {
            Side::Below => pt(center.x, r.end().y + g),
            Side::Above => pt(center.x, r.pos.y - g),
            Side::Right => pt(r.end().x + g, center.y),
            Side::Left => pt(r.pos.x - g, center.y),
        })
    }
}
impl Scene {
    /// Include return lanes and detours when fitting a view to the window.
    pub fn routed_bounds(&self, m: &Model) -> Rect {
        let bounds = self.bounds();
        let (mut lo, mut hi) = (bounds.pos, bounds.end());
        for &i in &self.links {
            for point in self.route(m, &m.links[i]) {
                lo = pt(lo.x.min(point.x), lo.y.min(point.y));
                hi = pt(hi.x.max(point.x), hi.y.max(point.y));
            }
        }
        Rect {
            pos: lo,
            size: hi - lo,
        }
    }

    // r[impl layout.routing]
    pub fn route(&self, m: &Model, e: &Link) -> Vec<Point> {
        let base = self.basic_route(m, e);
        let blocks: Vec<_> = m.nodes[&e.scope]
            .children
            .iter()
            .map(|id| self.boxes[id])
            .collect();
        let guide = self.waypoint(m, &e.name);
        let a = base[0];
        let b = *base.last().unwrap();
        let backwards = b.x <= a.x && e.from.node != e.scope && e.to.node != e.scope;
        if guide.is_none() {
            if backwards {
                if let Some(path) = return_lane(a, b, &blocks, self.boxes.get(&e.scope)) {
                    return path;
                }
            } else if base.windows(2).all(|p| clear(p[0], p[1], &blocks)) {
                return base;
            }
        }
        let start = a + pt(6., 0.);
        let end = b - pt(6., 0.);
        let mut path = vec![a];
        if let Some(via) = guide
            && let (Some(first), Some(second)) =
                (search(start, via, &blocks), search(via, end, &blocks))
        {
            path.extend(first);
            path.extend(second);
            path.push(b);
            return compact(path);
        }
        if let Some(route) = search(start, end, &blocks) {
            path.extend(route);
            path.push(b);
            return compact(path);
        }
        if backwards {
            // Even overlapping boxes need outward leads on the fallback path.
            let y = self.boxes[&e.from.node]
                .end()
                .y
                .max(self.boxes[&e.to.node].end().y)
                + 14.;
            return vec![a, start, pt(start.x, y), pt(end.x, y), end, b];
        }
        base
    }
}

// Try a clear gap between rows first, then the shorter of the outer
// lanes. Leave a straight approach at each end for the port and arrow.
fn return_lane(
    a: Point,
    b: Point,
    blocks: &[Rect],
    container: Option<&Rect>,
) -> Option<Vec<Point>> {
    let gap = if container.is_some() { 16. } else { 30. };
    let (right, left) = (a.x + gap, b.x - gap);
    let mut above = a.y.min(b.y);
    let mut below = a.y.max(b.y);
    for r in blocks
        .iter()
        .filter(|r| r.pos.x < right && r.end().x > left)
    {
        above = above.min(r.pos.y);
        below = below.max(r.end().y);
    }
    let mid = (a.y + b.y) * 0.5;
    let mut lanes = [above - gap, below + gap];
    if mid - lanes[0] > lanes[1] - mid {
        lanes.swap(0, 1);
    }
    for y in [mid, lanes[0], lanes[1]] {
        if (a.y - y).abs() < gap || (b.y - y).abs() < gap {
            continue;
        }
        let path = vec![
            a,
            pt(right, a.y),
            pt(right, y),
            pt(left, y),
            pt(left, b.y),
            b,
        ];
        if container.is_some_and(|r| path.iter().any(|p| !r.contains(*p))) {
            continue;
        }
        if path.windows(2).all(|p| clear(p[0], p[1], blocks)) {
            return Some(path);
        }
    }
    None
}
