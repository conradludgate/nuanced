use super::*;

#[derive(Default, Debug, PartialEq, Clone)]
pub struct Scene {
    pub boxes: BTreeMap<String, Rect>,
    pub order: Vec<String>,
    pub links: Vec<usize>,
    boundary_y: BTreeMap<Port, f32>,
    pub rules: BTreeMap<String, Rule>,
    pub issues: BTreeMap<String, Weight>,
    pub anchors: BTreeMap<Port, f32>,
    pub guides: BTreeMap<String, Guide>,
    pub physics: bool,
    // Outputs feeding both a sibling and the enclosing component.
    pub(crate) branches: BTreeMap<String, Vec<(Port, String)>>,
}
fn enclosing<'a>(rects: impl IntoIterator<Item = &'a Rect>) -> Option<Rect> {
    let mut iter = rects.into_iter();
    let first = iter.next()?;
    let (mut lo, mut hi) = (first.pos, first.end());
    for r in iter {
        lo = pt(lo.x.min(r.pos.x), lo.y.min(r.pos.y));
        hi = pt(hi.x.max(r.end().x), hi.y.max(r.end().y));
    }
    Some(Rect {
        pos: lo,
        size: hi - lo,
    })
}

impl Scene {
    pub fn bounds(&self) -> Rect {
        enclosing(self.boxes.values()).unwrap_or(Rect {
            pos: pt(0., 0.),
            size: pt(1., 1.),
        })
    }

    /// A collapsed ancestor stands in for its children. Explicitly hidden
    /// targets never cause a component to be shown or expanded.
    pub fn focus_bounds(&self, l: &Layout) -> Option<Rect> {
        enclosing(l.focus.iter().filter_map(|id| {
            let mut scope = id.as_str();
            while !scope.is_empty() {
                if l.hidden.contains(scope) {
                    return None;
                }
                if let Some(r) = self.boxes.get(scope) {
                    return Some(r);
                }
                scope = parent(scope);
            }
            None
        }))
    }
    pub fn hit(&self, p: Point) -> Option<&str> {
        self.order
            .iter()
            .rev()
            .find(|id| self.boxes[*id].contains(p))
            .map(String::as_str)
    }
    pub fn local(&self, id: &str) -> Point {
        self.boxes[id].pos
            - self
                .boxes
                .get(parent(id))
                .map_or(Point::default(), |r| r.pos)
    }
    // r[impl layout.responsiveness]
    pub fn translate(&mut self, model: &Model, id: &str, delta: Point) {
        let prefix = format!("{id}.");
        for (key, r) in &mut self.boxes {
            if key == id || key.starts_with(&prefix) {
                r.pos = r.pos + delta
            }
        }
        self.align_boundaries(model);
    }
    // r[impl component.ports.wiring]
    // Resolve inner wires first, so a nested chain inherits its leaf's height.
    // Both halves of a connection then read the same boundary anchor.
    /// Recompute inherited boundary lanes before painting each anchor drag frame.
    pub fn preview_anchor(&mut self, m: &Model, port: &Port, value: Option<f32>) {
        if let Some(f) = value {
            self.anchors.insert(port.clone(), f);
        } else {
            self.anchors.remove(port);
        }
        self.align_boundaries(m);
    }
    pub(crate) fn align_boundaries(&mut self, m: &Model) {
        self.boundary_y.clear();
        let mut wires: BTreeMap<&Port, Vec<&Port>> = BTreeMap::new();
        for &i in &self.links {
            let e = &m.links[i];
            if e.scope == e.from.node {
                wires.entry(&e.from).or_default().push(&e.to)
            }
            if e.scope == e.to.node {
                wires.entry(&e.to).or_default().push(&e.from)
            }
        }
        for id in self.order.iter().rev() {
            let node = &m.nodes[id];
            if node.children.is_empty() {
                continue;
            }
            let bounds = self.boxes[id];
            for (output, names) in [(false, &node.inputs), (true, &node.outputs)] {
                // Reserve fixed lanes first, even when their declaration comes last.
                let mut occupied = Vec::new();
                let mut automatic = Vec::new();
                for name in names {
                    let port = Port {
                        node: id.clone(),
                        output,
                        name: name.clone(),
                    };
                    if let Some(ends) = wires.get(&port) {
                        if !self.anchors.contains_key(&port) {
                            automatic.push((port, ends));
                            continue;
                        }
                        self.boundary_y
                            .insert(port.clone(), self.anchor(m, &port).y);
                    }
                    occupied.push(self.anchor(m, &port).y);
                }
                for (port, ends) in automatic {
                    let target =
                        ends.iter().map(|p| self.anchor(m, p).y).sum::<f32>() / ends.len() as f32;
                    let mut y = target;
                    // A wire to a deeper column needs a free horizontal lane.
                    // Keep the detour on the boundary, then turn near the child.
                    for child in &node.children {
                        let Some(r) = self.boxes.get(child) else {
                            continue;
                        };
                        if ends.iter().any(|p| {
                            let dest = self.boxes[&p.node];
                            if output {
                                r.pos.x >= dest.end().x
                            } else {
                                r.end().x <= dest.pos.x
                            }
                        }) && target >= r.pos.y - 8.
                            && target <= r.end().y + 8.
                        {
                            y = y.max(r.end().y + 12.);
                        }
                    }
                    let gap = 12f32.min(bounds.size.y / (names.len() + 1) as f32);
                    let low = bounds.pos.y + gap;
                    let high = bounds.end().y - gap;
                    y = y.clamp(low, high);
                    let clear = |v: &f32| {
                        *v >= low && *v <= high && occupied.iter().all(|o| (*o - *v).abs() >= gap)
                    };
                    let free = std::iter::once(y)
                        .chain(occupied.iter().flat_map(|o| [o + gap, o - gap]))
                        .filter(clear)
                        .min_by(|a, b| (a - y).abs().total_cmp(&(b - y).abs()))
                        .unwrap_or(y);
                    occupied.push(free);
                    self.boundary_y.insert(port, free);
                }
            }
        }
    }
    pub fn boundary(&self, p: &Port) -> bool {
        self.boundary_y.contains_key(p)
    }
    pub fn anchor(&self, m: &Model, p: &Port) -> Point {
        let r = self.boxes[&p.node];
        if let Some(f) = self.anchors.get(p) {
            return r.pos + pt(if p.output { r.size.x } else { 0. }, r.size.y * *f);
        }
        if let Some(&y) = self.boundary_y.get(p) {
            return pt(if p.output { r.end().x } else { r.pos.x }, y);
        }
        let n = &m.nodes[&p.node];
        let ports = if p.output { &n.outputs } else { &n.inputs };
        let i = ports.iter().position(|s| s == &p.name).unwrap();
        let fraction = (i + 1) as f32 / (ports.len() + 1) as f32;
        r.pos + pt(if p.output { r.size.x } else { 0. }, r.size.y * fraction)
    }
    /// Only round a whole dogleg into a curve when its swept area is clear.
    /// Otherwise the bend is needed to bypass a sibling.
    pub fn can_smooth(&self, m: &Model, e: &Link, route: &[Point]) -> bool {
        if self.guides.contains_key(&e.name) {
            return false;
        }
        let [a, _, _, b] = route else { return false };
        let span = b.x - a.x;
        span > 0.
            && (a.y - b.y).abs() < span * 0.5
            && m.nodes[&e.scope].children.iter().all(|id| {
                let Some(r) = self.boxes.get(id) else {
                    return true;
                };
                r.end().x <= a.x
                    || r.pos.x >= b.x
                    || r.end().y <= a.y.min(b.y)
                    || r.pos.y >= a.y.max(b.y)
            })
    }
    pub(crate) fn basic_route(&self, m: &Model, e: &Link) -> Vec<Point> {
        let a = self.anchor(m, &e.from);
        let b = self.anchor(m, &e.to);
        if a.y == b.y && b.x > a.x {
            return vec![a, b];
        }
        // Approach the destination near its column, leaving the source lane
        // clear for a label and avoiding taller siblings in that column.
        let mid = if e.from.node == e.scope {
            b.x - 12.
        } else if e.to.node == e.scope {
            a.x + if self
                .branches
                .get(&e.scope)
                .is_some_and(|edges| edges.iter().any(|(p, _)| p == &e.from))
            {
                20.
            } else {
                12.
            }
        } else if e.scope.is_empty() && b.x - a.x > 40. {
            // Give steep runs room to bend without hugging the destination.
            let span = b.x - a.x;
            let height = b.y - a.y;
            let mut lane = (height.abs() * 0.35).clamp(18., span * 0.5);
            // Parallel steep routes from distinct logical ports would
            // otherwise share the centre line and look like a junction.
            let outputs = &m.nodes[&e.from.node].outputs;
            // Base the offset on the source port alone. Small horizontal
            // changes at the destination must not switch the lane abruptly.
            if outputs.len() > 1
                && height.abs() > span
                && !self.anchors.contains_key(&e.from)
                && let Some(i) = outputs.iter().position(|name| *name == e.from.name)
            {
                let centre = (outputs.len() - 1) as f32 * 0.5;
                let pitch = 12f32.min((span * 0.5 - 12.) / centre);
                let taper = ((height.abs() / span - 1.) * 2.).min(1.);
                lane = (lane + height.signum() * (i as f32 - centre) * pitch * taper)
                    .clamp(12., span - 12.);
            }
            b.x - lane
        } else {
            (a.x + b.x) * 0.5
        };
        vec![a, pt(mid, a.y), pt(mid, b.y), b]
    }
}

// r[impl view.expand]
// r[impl view.expand.multiple]
// r[impl view.collapse]
// r[impl view.detail]
// r[impl layout.collapse.restore]
pub trait LayoutEngine {
    fn name(&self) -> &'static str;
    /// Return one top-left corner per sibling in input order.
    fn seed(&self, level: &Level) -> Vec<Point>;
    fn arrange(&self, m: &Model, l: &Layout) -> Scene {
        self.arrange_with(m, l, false)
    }
    fn arrange_with(&self, m: &Model, l: &Layout, physics: bool) -> Scene {
        let mut s = Scene {
            physics,
            rules: l.effective(),
            anchors: l.anchors.clone(),
            guides: l.routes.clone(),
            ..Default::default()
        };
        // Suppress constraints while their targets are hidden. Preserve
        // the authored rules so revealing the nodes restores the layout.
        s.rules
            .retain(|_, r| !l.hidden.contains(&r.a) && !l.hidden.contains(&r.b));
        // Only index visible scopes. Preserve declaration order even if
        // links from multiple nested containers are interleaved.
        let mut by_scope = BTreeMap::<&str, Vec<&Link>>::new();
        for (i, e) in m.links.iter().enumerate() {
            if (e.scope.is_empty() || l.expanded.contains(&e.scope))
                && !l.hidden.contains(&e.from.node)
                && !l.hidden.contains(&e.to.node)
                && (l.hidden_links.is_empty() || !l.hidden_links.contains(&e.id()))
            {
                by_scope.entry(&e.scope).or_default().push(e);
                s.links.push(i);
            }
        }
        place(self, m, l, "", &mut s, &by_scope);
        for id in &s.order {
            if let Some(p) = s.boxes.get(parent(id)).copied() {
                let r = s.boxes.get_mut(id).unwrap();
                r.pos = r.pos + p.pos;
            }
        }
        s.links.retain(|&i| {
            let scope = &m.links[i].scope;
            scope.is_empty() || s.boxes.contains_key(scope)
        });
        s.guides.retain(|key, g| {
            s.boxes.contains_key(&g.obstacle) && s.links.iter().any(|&i| m.links[i].name == *key)
        });
        s.align_boundaries(m);
        s
    }
}

// r[impl layout.seed]
// r[impl layout.expansion.initial]
// r[impl layout.collapse.placement]
fn place(
    engine: &(impl LayoutEngine + ?Sized),
    m: &Model,
    l: &Layout,
    scope: &str,
    s: &mut Scene,
    by_scope: &BTreeMap<&str, Vec<&Link>>,
) -> Point {
    // r[impl layout.visibility.performance]
    // Filter before descending or asking the seed engine to do any work.
    let all = &m.nodes[scope].children;
    let filtered;
    let children = if l.hidden.is_empty() {
        all
    } else {
        filtered = all
            .iter()
            .filter(|id| !l.hidden.contains(*id))
            .cloned()
            .collect::<Vec<_>>();
        &filtered
    };
    if children.is_empty() {
        return pt(120., 64.);
    }
    let mut sizes = vec![];
    for id in children {
        s.order.push(id.clone());
        let n = &m.nodes[id];
        let size = if !n.children.is_empty() && l.expanded.contains(id) {
            place(engine, m, l, id, s, by_scope)
        } else {
            pt(
                if scope.is_empty() && m.nodes[""].template.is_none() {
                    164.
                } else {
                    120.
                },
                64.,
            )
        };
        sizes.push(size);
    }
    let indices: BTreeMap<_, _> = children.iter().enumerate().map(|(i, id)| (id, i)).collect();
    // A shared output needs room for a visible branch before the next input.
    let local = by_scope.get(scope).map(Vec::as_slice).unwrap_or_default();
    let boundary_sources: BTreeSet<_> = local
        .iter()
        .filter(|e| e.to.node == scope)
        .map(|e| &e.from)
        .collect();
    for e in local {
        if e.to.node != scope && boundary_sources.contains(&e.from) {
            s.branches
                .entry(scope.into())
                .or_default()
                .push((e.from.clone(), e.to.node.clone()));
        }
    }
    let edges = local
        .iter()
        .filter_map(|e| Some((*indices.get(&e.from.node)?, *indices.get(&e.to.node)?)))
        .collect();
    let level = Level {
        ids: children,
        sizes,
        edges,
        root: scope.is_empty() && m.nodes[""].template.is_none(),
    };
    let positions = engine.seed(&level);
    let origin = if level.root {
        pt(0., 80.)
    } else {
        pt(24., 100.)
    };
    let mut candidates: Vec<_> = children
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let pos = l.places.get(id).copied().unwrap_or(positions[i] + origin);
            (
                id,
                Rect {
                    pos,
                    size: level.sizes[i],
                },
            )
        })
        .collect();
    s.position_level(scope, l, &mut candidates, None);
    let size = container_size(&candidates);
    for (id, r) in candidates {
        s.boxes.insert(id.clone(), r);
    }
    size
}

pub(crate) fn container_size(children: &[(&String, Rect)]) -> Point {
    children.iter().fold(pt(0., 0.), |extent, (_, r)| {
        pt(extent.x.max(r.end().x), extent.y.max(r.end().y))
    }) + pt(24., 32.)
}

impl Scene {
    pub(crate) fn position_level(
        &mut self,
        scope: &str,
        l: &Layout,
        candidates: &mut [(&String, Rect)],
        drag: Option<(&str, Point)>,
    ) {
        if self.physics
            || self.branches.contains_key(scope)
            || self
                .rules
                .values()
                .any(|r| !r.disabled && parent(&r.a) == scope)
        {
            return self.solve_level(scope, l, candidates, drag);
        }
        let active = |id: &String| drag.is_some_and(|(key, _)| key == id);
        // Authored coordinates win over generated ones. Displacements stay in the scene.
        candidates.sort_by_key(|(id, _)| (!active(id), !l.places.contains_key(*id)));
        if let Some((_, target)) = drag {
            // Sorting puts the component under the pointer first.
            candidates[0].1.pos = target;
        }
        let mut taken = Vec::with_capacity(candidates.len());
        for (_, r) in candidates {
            *r = nearest_gap(*r, &taken, !scope.is_empty());
            taken.push(*r);
        }
    }
}

// r[impl layout.expansion.stability]
// Search in four directions from the authored or seeded location. Only
// the scene moves. Every trial advances past an obstacle, in one direction,
// so it cannot bounce back and forth between closely spaced siblings.
fn nearest_gap(requested: Rect, taken: &[Rect], nested: bool) -> Rect {
    let Some(first) = taken.iter().find(|r| requested.conflicts(**r)) else {
        return requested;
    };
    let mut best = requested;
    let mut distance = f32::INFINITY;
    for (horizontal, positive) in [(false, true), (true, true), (false, false), (true, false)] {
        let mut candidate = requested;
        let mut obstacle = first;
        loop {
            let pos = if horizontal {
                if positive {
                    obstacle.end().x + 16.
                } else {
                    obstacle.pos.x - requested.size.x - 16.
                }
            } else if positive {
                obstacle.end().y + 32.
            } else {
                obstacle.pos.y - requested.size.y - 32.
            };
            let start = if horizontal {
                requested.pos.x
            } else {
                requested.pos.y
            };
            let delta = (pos - start).abs();
            if delta >= distance || (nested && pos < if horizontal { 12. } else { 48. }) {
                break;
            }
            let axis = if horizontal {
                &mut candidate.pos.x
            } else {
                &mut candidate.pos.y
            };
            if *axis == pos {
                break;
            }
            *axis = pos;
            match taken.iter().find(|r| candidate.conflicts(**r)) {
                Some(next) => obstacle = next,
                None => {
                    best = candidate;
                    distance = delta;
                    break;
                }
            }
        }
    }
    best
}
