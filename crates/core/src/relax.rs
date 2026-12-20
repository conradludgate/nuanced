use super::*;

// r[impl layout.physics]
// Speeds and rest positions belong to one gesture. A selected container
// carries its contents. With no selection, every level can settle independently.
pub struct Relaxation {
    bodies: BTreeMap<String, Body>,
}
struct Body {
    start: Point,
    speed: Point,
    lock_x: bool,
    lock_y: bool,
}

fn magnet(delta: f32, size_delta: f32) -> f32 {
    let mut d = delta;
    for other in [delta + size_delta, delta + size_delta * 0.5] {
        if other.abs() < d.abs() {
            d = other;
        }
    }
    d * (1. - (d / 86.).powi(2)).max(0.) * 0.014
}

impl Relaxation {
    pub fn new(scene: &Scene, selection: &BTreeSet<String>) -> Self {
        let mut bodies = BTreeMap::new();
        for id in &scene.order {
            if !selection.is_empty() && !selection.contains(id) {
                continue;
            }
            let mut body = Body {
                start: scene.local(id),
                speed: Point::default(),
                lock_x: false,
                lock_y: false,
            };
            // Leave constrained axes to the normal solver. In particular,
            // don't propagate motion through a constraint beyond the selection.
            for rule in scene
                .rules
                .values()
                .filter(|r| !r.disabled && r.touches(id) && r.weight != Weight::Preferred)
            {
                match rule.kind {
                    Relation::Pin => {
                        body.lock_x = true;
                        body.lock_y = true;
                    }
                    k if k.horizontal() => body.lock_x = true,
                    _ => body.lock_y = true,
                }
            }
            bodies.insert(id.clone(), body);
        }
        Self { bodies }
    }

    pub fn step(&mut self, scene: &mut Scene, model: &Model) {
        for (id, body) in &mut self.bodies {
            let a = scene.boxes[id];
            let mut force = (body.start - scene.local(id)) * 0.001;
            for other in &model.nodes[parent(id)].children {
                if id == other {
                    continue;
                }
                let Some(&b) = scene.boxes.get(other) else {
                    continue;
                };
                let d = b.pos - a.pos;
                let size = b.size - a.size;
                let center = d + size * 0.5;
                let gap = pt(center.x.abs(), center.y.abs()) - (a.size + b.size) * 0.5;
                if gap.x.max(gap.y) > 220. {
                    continue;
                }
                force = force + pt(magnet(d.x, size.x), magnet(d.y, size.y));
                if gap.x.max(gap.y) < 44. {
                    if gap.x > gap.y {
                        force.x -= center.x.signum() * (44. - gap.x) * 0.032;
                    } else {
                        force.y -= center.y.signum() * (44. - gap.y) * 0.032;
                    }
                }
            }
            body.speed = body.speed + force;
        }
        for &index in &scene.links {
            let e = &model.links[index];
            if e.from.node == e.to.node || parent(&e.from.node) != parent(&e.to.node) {
                continue;
            }
            let d = scene.anchor(model, &e.to) - scene.anchor(model, &e.from);
            let f = pt(
                (d.x - 76.).clamp(-120., 120.) * 0.0006,
                magnet(d.y, 0.) * 0.65,
            );
            if let Some(a) = self.bodies.get_mut(&e.from.node) {
                a.speed = a.speed + f
            }
            if let Some(b) = self.bodies.get_mut(&e.to.node) {
                b.speed = b.speed - f
            }
        }
        // Project one axis at a time so a contact can slide. Work in
        // sibling coordinates, then carry parent motion down in tree order.
        for (id, body) in &mut self.bodies {
            let scope = parent(id);
            let mut a = scene.boxes[id];
            let start = a.pos;
            let valid = |r: Rect| {
                if scope.is_empty()
                    && model.nodes[""].template.is_some()
                    && (r.pos.x < 12. || r.pos.y < 48.)
                {
                    return false;
                }
                if let Some(p) = scene.boxes.get(scope) {
                    let min = p.pos + pt(12., 48.);
                    let max = p.end() - pt(24., 32.);
                    if r.pos.x < min.x
                        || r.pos.y < min.y
                        || r.end().x > max.x + 0.01
                        || r.end().y > max.y + 0.01
                    {
                        return false;
                    }
                }
                !model.nodes[scope]
                    .children
                    .iter()
                    .any(|k| k != id && scene.boxes.get(k).is_some_and(|b| r.conflicts(*b)))
            };
            let v = body.speed * 0.86;
            if !body.lock_x {
                a.pos.x += v.x.clamp(-4., 4.);
                if !valid(a) {
                    a.pos.x = start.x
                }
            }
            if !body.lock_y {
                a.pos.y += v.y.clamp(-4., 4.);
                if !valid(a) {
                    a.pos.y = start.y
                }
            }
            body.speed = a.pos - start;
            scene.boxes.insert(id.clone(), a);
        }
        let mut inherited = BTreeMap::new();
        for id in &scene.order {
            let delta = inherited.get(parent(id)).copied().unwrap_or_default();
            let r = scene.boxes.get_mut(id).unwrap();
            r.pos = r.pos + delta;
            inherited.insert(
                id.as_str(),
                delta + self.bodies.get(id).map_or(Point::default(), |b| b.speed),
            );
        }
        scene.align_boundaries(model);
    }

    pub fn changes(&self, scene: &Scene) -> Vec<(String, Point, Point)> {
        self.bodies
            .iter()
            .filter_map(|(id, b)| {
                let p = scene.local(id);
                let end = pt(p.x.round(), p.y.round());
                ((end.x - b.start.x).abs() >= 0.5 || (end.y - b.start.y).abs() >= 0.5)
                    .then(|| (id.clone(), b.start, end))
            })
            .collect()
    }
}
