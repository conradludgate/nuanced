use super::*;
use kasuari::{
    Solver, Strength, Variable,
    WeightedRelation::{EQ, GE},
};

fn axis(p: Point, x: bool) -> f32 {
    if x { p.x } else { p.y }
}
fn separation(a: Rect, b: Rect, clearance: f32) -> (bool, f32) {
    let d = (b.pos + b.size * 0.5) - (a.pos + a.size * 0.5);
    let penetration = (a.size + b.size) * 0.5 + pt(clearance, clearance) - pt(d.x.abs(), d.y.abs());
    let x = penetration.x < penetration.y;
    (
        x,
        axis(penetration, x) * if axis(d, x) < 0. { -1. } else { 1. },
    )
}

// r[impl layout.physics]
// Damped springs generate suggestions only. Cassowary gets the final say.
fn settle(boxes: &mut [(&String, Rect)], l: &Layout, rules: &[(&String, &Rule)]) {
    let indices: BTreeMap<_, _> = boxes
        .iter()
        .enumerate()
        .map(|(i, (id, _))| (*id, i))
        .collect();
    let mut fixed: Vec<_> = boxes
        .iter()
        .map(|(id, _)| l.places.contains_key(*id))
        .collect();
    let mut springs = vec![];
    for (_, rule) in rules {
        let i = indices[&rule.a];
        let j = indices[&rule.b];
        if rule.kind == Relation::Pin {
            if rule.weight == Weight::Required {
                boxes[i].1.pos = rule.pin;
                fixed[i] = true;
            }
        } else {
            let k = match rule.weight {
                Weight::Required => 0.18,
                Weight::Strong => 0.1,
                Weight::Preferred => 0.05,
            };
            springs.push((
                i,
                j,
                rule.kind.horizontal(),
                rule.offset(boxes[j].1.size),
                k,
            ));
        }
    }
    let starts: Vec<_> = boxes.iter().map(|(_, r)| r.pos).collect();
    let mut velocity = vec![Point::default(); boxes.len()];
    for _ in 0..48 {
        for &(i, j, x, rest, k) in &springs {
            let d = axis(boxes[i].1.pos - boxes[j].1.pos, x) - rest;
            let force = if x { pt(d * k, 0.) } else { pt(0., d * k) };
            velocity[i] = velocity[i] - force;
            velocity[j] = velocity[j] + force;
        }
        for i in 0..boxes.len() {
            let a = boxes[i].1;
            velocity[i] = velocity[i] + (starts[i] - a.pos) * 0.035;
            for j in i + 1..boxes.len() {
                let b = boxes[j].1;
                let halo = Rect {
                    pos: a.pos - pt(12., 12.),
                    size: a.size + pt(24., 24.),
                };
                if !halo.conflicts(b) {
                    continue;
                }
                let (x, d) = separation(a, b, 24.);
                let impulse = if x { pt(d, 0.) } else { pt(0., d) } * 0.24;
                velocity[i] = velocity[i] - impulse;
                velocity[j] = velocity[j] + impulse;
            }
        }
        for (i, (_, r)) in boxes.iter_mut().enumerate() {
            velocity[i] = velocity[i] * 0.68;
            if !fixed[i] {
                velocity[i].x = velocity[i].x.clamp(-32., 32.);
                velocity[i].y = velocity[i].y.clamp(-32., 32.);
                r.pos = r.pos + velocity[i]
            } else {
                velocity[i] = Point::default();
            }
        }
    }
}

impl Scene {
    // r[impl layout.constraints]
    pub(crate) fn solve_level(
        &mut self,
        scope: &str,
        l: &Layout,
        boxes: &mut [(&String, Rect)],
        drag: Option<(&str, Point)>,
    ) {
        let rules: Vec<_> = self
            .rules
            .iter()
            .filter(|(_, r)| parent(&r.a) == scope && !r.disabled)
            .collect();
        let mut solver = Solver::new();
        let vars: BTreeMap<_, _> = boxes
            .iter()
            .map(|(id, r)| ((*id).clone(), ([Variable::new(), Variable::new()], r.size)))
            .collect();
        let gap = if scope.is_empty() {
            None
        } else {
            Some(pt(12., 48.))
        };
        if let Some(min) = gap {
            for ([x, y], _) in vars.values().copied() {
                solver
                    .add_constraints([
                        x | GE(Strength::REQUIRED) | min.x as f64,
                        y | GE(Strength::REQUIRED) | min.y as f64,
                    ])
                    .unwrap();
            }
        }
        self.issues
            .retain(|key, _| !rules.iter().any(|(k, _)| *k == key));
        for (key, r) in &rules {
            let strength = match r.weight {
                Weight::Required => Strength::REQUIRED,
                Weight::Strong => Strength::new(10000.),
                Weight::Preferred => Strength::new(100.),
            };
            let a = vars[&r.a].0;
            let (b, size) = vars[&r.b];
            let i = usize::from(!r.kind.horizontal());
            let constraints = if r.kind == Relation::Pin {
                vec![
                    a[0] | EQ(strength) | r.pin.x as f64,
                    a[1] | EQ(strength) | r.pin.y as f64,
                ]
            } else {
                vec![a[i] - b[i] | EQ(strength) | r.offset(size) as f64]
            };
            // A rejected pin must not leave just one axis fixed.
            let mut accepted = vec![];
            for c in constraints {
                if solver.add_constraint(c.clone()).is_err() {
                    for prev in accepted {
                        let _ = solver.remove_constraint(&prev);
                    }
                    self.issues.insert((*key).clone(), r.weight);
                    break;
                }
                accepted.push(c);
            }
        }
        if self.physics && drag.is_none() {
            settle(boxes, l, &rules)
        }
        for (index, (id, r)) in boxes.iter().enumerate() {
            for (axis, var) in vars[*id].0.iter().copied().enumerate() {
                let mut target = r.pos;
                let mut weight = if l.places.contains_key(*id) { 300. } else { 1. };
                if let Some(rank) = l.priority.get(*id) {
                    weight = if rank[axis] == 0 {
                        2.
                    } else {
                        1000. + l.priority.values().filter(|v| v[axis] < rank[axis]).count() as f64
                    };
                }
                if let Some((active, position)) = drag
                    && active == *id
                {
                    target = position;
                    weight = 1_000_000.;
                }
                let strength = Strength::new(weight + 0.1 / (index + 1) as f64);
                solver
                    .add_constraint(
                        var | EQ(strength)
                            | if axis == 0 {
                                target.x as f64
                            } else {
                                target.y as f64
                            },
                    )
                    .unwrap();
            }
        }
        let apply = |solver: &Solver, boxes: &mut [(&String, Rect)]| {
            for (id, r) in boxes {
                let [x, y] = vars[*id].0;
                r.pos = pt(solver.get_value(x) as f32, solver.get_value(y) as f32);
            }
        };
        apply(&solver, boxes);
        // Pick a separating axis from geometry, then let the linear solver
        // distribute the correction among neighbours in the same group.
        if drag.is_none() {
            let mut separated = BTreeSet::new();
            for _ in 0..4 {
                let mut changed = false;
                for (i, (id, a)) in boxes.iter().enumerate() {
                    for (other, b) in &boxes[i + 1..] {
                        if !a.conflicts(*b) || !separated.insert((*id, *other)) {
                            continue;
                        }
                        let (x, d) = separation(*a, *b, 12.);
                        let (first, last) = if d < 0. { (other, id) } else { (id, other) };
                        let k = usize::from(!x);
                        let length = axis(vars[*first].1, x) + 12.;
                        let _ = solver.add_constraint(
                            vars[*last].0[k] - vars[*first].0[k]
                                | GE(Strength::new(5000.))
                                | length as f64,
                        );
                        changed = true;
                    }
                }
                if !changed {
                    break;
                }
                apply(&solver, boxes);
            }
        }
        let positions: BTreeMap<_, _> = boxes.iter().map(|(id, r)| (*id, *r)).collect();
        for (key, r) in rules {
            let a = positions[&r.a];
            let b = positions[&r.b];
            let err = if r.kind == Relation::Pin {
                let d = a.pos - r.pin;
                d.x.abs() + d.y.abs()
            } else {
                (axis(a.pos - b.pos, r.kind.horizontal()) - r.offset(b.size)).abs()
            };
            if err > 0.1 {
                self.issues.insert(key.clone(), r.weight);
            }
        }
    }

    // r[impl layout.drag]
    pub fn drag(&mut self, m: &Model, l: &Layout, id: &str, target: Point) {
        if !self.rules.values().any(|r| r.touches(id) && !r.disabled) {
            return self.translate(m, id, target - self.boxes[id].pos);
        }
        let scope = parent(id);
        let origin = self.boxes.get(scope).map_or(Point::default(), |r| r.pos);
        let mut siblings: Vec<_> = m.nodes[scope]
            .children
            .iter()
            .map(|key| {
                let mut r = self.boxes[key];
                r.pos = r.pos - origin;
                (key, r)
            })
            .collect();
        self.solve_level(scope, l, &mut siblings, Some((id, target - origin)));
        for (key, r) in siblings {
            let delta = r.pos + origin - self.boxes[key].pos;
            if delta != Point::default() {
                self.translate(m, key, delta)
            }
        }
    }

    // r[impl layout.motion]
    pub fn between(&self, previous: &Scene, m: &Model, progress: f32) -> Scene {
        let mut frame = self.clone();
        let t = progress.clamp(0., 1.);
        let t = t * t * (3. - 2. * t);
        for id in &self.order {
            let r = frame.boxes.get_mut(id).unwrap();
            if let Some(old) = previous.boxes.get(id) {
                r.pos = old.pos + (r.pos - old.pos) * t;
                r.size = old.size + (r.size - old.size) * t;
            } else if let Some(old) = previous.boxes.get(parent(id)) {
                r.pos = old.pos + (r.pos - old.pos) * t;
            }
        }
        frame.align_boundaries(m);
        frame
    }
}
