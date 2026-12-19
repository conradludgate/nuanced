use super::*;

#[derive(Default, Debug, PartialEq)]
pub struct Scene {
    pub boxes: BTreeMap<String, Rect>,
    pub order: Vec<String>,
    pub links: Vec<usize>,
}
impl Scene {
    pub fn bounds(&self) -> Rect {
        let mut lo = pt(f32::INFINITY, f32::INFINITY);
        let mut hi = pt(f32::NEG_INFINITY, f32::NEG_INFINITY);
        for r in self.boxes.values() {
            lo = pt(lo.x.min(r.pos.x), lo.y.min(r.pos.y));
            hi = pt(hi.x.max(r.end().x), hi.y.max(r.end().y));
        }
        if self.boxes.is_empty() {
            return Rect {
                pos: pt(0., 0.),
                size: pt(1., 1.),
            };
        }
        Rect {
            pos: lo,
            size: hi - lo,
        }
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
    pub fn translate(&mut self, id: &str, delta: Point) {
        let prefix = format!("{id}.");
        for (key, r) in &mut self.boxes {
            if key == id || key.starts_with(&prefix) {
                r.pos = r.pos + delta
            }
        }
    }
    pub fn anchor(&self, m: &Model, p: &Port) -> Point {
        let r = self.boxes[&p.node];
        let n = &m.nodes[&p.node];
        let ports = if p.output { &n.outputs } else { &n.inputs };
        let i = ports.iter().position(|s| s == &p.name).unwrap();
        let fraction = (i + 1) as f32 / (ports.len() + 1) as f32;
        r.pos + pt(if p.output { r.size.x } else { 0. }, r.size.y * fraction)
    }
    pub fn route(&self, m: &Model, e: &Link) -> Vec<Point> {
        let a = self.anchor(m, &e.from);
        let b = self.anchor(m, &e.to);
        // Approach the destination near its column, leaving the source lane
        // clear for a label and avoiding taller siblings in that column.
        let mid = if e.scope.is_empty() && b.x - a.x > 40. {
            b.x - 18.
        } else {
            (a.x + b.x) * 0.5
        };
        let mut points = vec![a, pt(mid, a.y), pt(mid, b.y), b];
        if b.x <= a.x && e.from.node != e.scope && e.to.node != e.scope {
            let source = self.boxes[&e.from.node];
            let dest = self.boxes[&e.to.node];
            let lane = if dest.end().y < source.pos.y {
                (source.pos.y + dest.end().y) / 2.
            } else if source.end().y < dest.pos.y {
                (dest.pos.y + source.end().y) / 2.
            } else {
                source.end().y.max(dest.end().y) + 14.
            };
            return vec![
                a,
                pt(a.x + 10., a.y),
                pt(a.x + 10., lane),
                pt(b.x - 10., lane),
                pt(b.x - 10., b.y),
                b,
            ];
        }
        // Bypass intervening siblings on a wire to a deeper column.
        if !e.scope.is_empty() && e.from.node == e.scope {
            let mut floor = a.y;
            for id in &m.nodes[&e.scope].children {
                let r = self.boxes[id];
                if id != &e.to.node && r.pos.x < b.x && r.end().y > floor - 8. {
                    floor = r.end().y + 12.;
                }
            }
            if floor > a.y {
                points = vec![
                    a,
                    pt(a.x + 10., a.y),
                    pt(a.x + 10., floor),
                    pt(b.x - 12., floor),
                    pt(b.x - 12., b.y),
                    b,
                ]
            }
        }
        points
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
        let mut s = Scene::default();
        place(self, m, l, "", &mut s);
        for id in &s.order {
            if let Some(p) = s.boxes.get(parent(id)).copied() {
                let r = s.boxes.get_mut(id).unwrap();
                r.pos = r.pos + p.pos;
            }
        }
        s.links = m
            .links
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                e.scope.is_empty()
                    || (s.boxes.contains_key(&e.scope) && l.expanded.contains(&e.scope))
            })
            .map(|(i, _)| i)
            .collect();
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
) -> Point {
    let children = &m.nodes[scope].children;
    let mut sizes = vec![];
    for id in children {
        s.order.push(id.clone());
        let n = &m.nodes[id];
        let size = if !n.children.is_empty() && l.expanded.contains(id) {
            place(engine, m, l, id, s)
        } else {
            pt(if scope.is_empty() { 164. } else { 120. }, 64.)
        };
        sizes.push(size);
    }
    let indices: BTreeMap<_, _> = children.iter().enumerate().map(|(i, id)| (id, i)).collect();
    let edges = m
        .links
        .iter()
        .filter(|e| e.scope == scope)
        .filter_map(|e| Some((*indices.get(&e.from.node)?, *indices.get(&e.to.node)?)))
        .collect();
    let level = Level {
        ids: children,
        sizes,
        edges,
        root: scope.is_empty(),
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
    // Authored coordinates win over generated ones. Displacements stay in the scene.
    candidates.sort_by_key(|(id, _)| !l.places.contains_key(*id));
    let mut taken: Vec<Rect> = vec![];
    let mut extent = pt(0., 0.);
    for (id, mut r) in candidates {
        // A small horizontal correction keeps a generated neighbour on
        // the same row when an authored offset narrows its gap.
        if !l.places.contains_key(id) {
            for other in &taken {
                let dx = other.end().x + 16. - r.pos.x;
                if r.conflicts(*other) && dx > 0. && dx <= 24. {
                    r.pos.x += dx
                }
            }
        }
        while let Some(other) = taken.iter().find(|b| r.conflicts(**b)) {
            r.pos.y = other.end().y + 32.;
        }
        extent = pt(extent.x.max(r.end().x), extent.y.max(r.end().y));
        taken.push(r);
        s.boxes.insert(id.clone(), r);
    }
    extent + pt(24., 32.)
}
