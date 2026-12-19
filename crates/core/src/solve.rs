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

// Sweep along the less crowded axis. Preserve declaration order for
// constraint insertion and spring impulses, even when boxes cross.
fn overlaps(boxes: &[(&String, Rect)], halo: f32, mut visit: impl FnMut(usize, usize)) {
    let n = boxes.len();
    let collides = |i: usize, j: usize| {
        let a = boxes[i].1;
        Rect {
            pos: a.pos - pt(halo, halo),
            size: a.size + pt(2. * halo, 2. * halo),
        }
        .conflicts(boxes[j].1)
    };
    let mut direct = || {
        for i in 0..n {
            for j in i + 1..n {
                if collides(i, j) {
                    visit(i, j);
                }
            }
        }
    };
    if n < 32 {
        return direct();
    }
    let density = |x| {
        let (mut min, mut max, mut length) = (f32::INFINITY, f32::NEG_INFINITY, 0.);
        for (_, r) in boxes {
            min = min.min(axis(r.pos, x));
            max = max.max(axis(r.end(), x));
            length += axis(r.size, x) + 12. + halo;
        }
        length / (max - min).max(1.)
    };
    let x = density(true) < density(false);
    let start = |i: usize| axis(boxes[i].1.pos, x);
    let mut order: Vec<_> = (0..n).collect();
    order.sort_unstable_by(|&i, &j| start(i).total_cmp(&start(j)));
    let mut pairs = vec![];
    for (index, &i) in order.iter().enumerate() {
        let end = axis(boxes[i].1.end(), x) + 12. + halo;
        for &j in &order[index + 1..] {
            if start(j) >= end {
                break;
            }
            let (a, b) = (i.min(j), i.max(j));
            if collides(a, b) {
                // Dense inputs should not require quadratic scratch space.
                if pairs.len() >= 8 * n {
                    return direct();
                }
                pairs.push((a, b));
            }
        }
    }
    pairs.sort_unstable();
    for (i, j) in pairs {
        visit(i, j);
    }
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
        }
        overlaps(boxes, 12., |i, j| {
            let (x, d) = separation(boxes[i].1, boxes[j].1, 24.);
            let impulse = if x { pt(d, 0.) } else { pt(0., d) } * 0.24;
            velocity[i] = velocity[i] - impulse;
            velocity[j] = velocity[j] + impulse;
        });
        if velocity.iter().all(|v| *v == Point::default()) {
            break;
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
        let mut rules: Vec<_> = self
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
        let contain = |solver: &mut Solver, id: &String| {
            if let Some(min) = gap {
                let [x, y] = vars[id].0;
                solver
                    .add_constraints([
                        x | GE(Strength::REQUIRED) | min.x as f64,
                        y | GE(Strength::REQUIRED) | min.y as f64,
                    ])
                    .unwrap();
            }
        };
        self.issues
            .retain(|key, _| !rules.iter().any(|(k, _)| *k == key));
        // A malformed or stale external layout must not crash rendering.
        rules.retain(|(key, rule)| {
            let valid = vars.contains_key(&rule.a) && vars.contains_key(&rule.b);
            if !valid {
                self.issues.insert((*key).clone(), rule.weight);
            }
            valid
        });
        if self.physics && drag.is_none() {
            settle(boxes, l, &rules)
        }
        // An independent box is already at its preferred position. Bring
        // it into the solver only when a rule, drag, bound or collision
        // connects it to the rest of this level.
        let mut involved: BTreeSet<&str> = rules
            .iter()
            .flat_map(|(_, r)| [r.a.as_str(), r.b.as_str()])
            .collect();
        if let Some(edges) = self.branches.get(scope) {
            for (source, dest) in edges {
                involved.insert(&source.node);
                involved.insert(dest);
            }
        }
        let mut active: Vec<_> = boxes
            .iter()
            .map(|(id, r)| {
                let required = boxes.len() < 16
                    || involved.contains(id.as_str())
                    || drag.is_some_and(|(key, _)| key == *id)
                    || gap.is_some_and(|min| r.pos.x < min.x || r.pos.y < min.y);
                if required {
                    contain(&mut solver, id);
                }
                required
            })
            .collect();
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
                vec![(a[i] - b[i]) | EQ(strength) | r.offset(size) as f64]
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
        // Prefer space for the junction, below the weight of authored edits.
        if let Some(edges) = self.branches.get(scope) {
            for (source, dest) in edges {
                if !l.places.contains_key(dest) && source.node != *dest {
                    let (from, size) = vars[&source.node];
                    let (to, _) = vars[dest];
                    solver
                        .add_constraint(
                            (to[0] - from[0]) | GE(Strength::new(5.)) | (size.x + 56.) as f64,
                        )
                        .unwrap();
                }
            }
        }
        let priorities: [std::cell::OnceCell<Vec<i64>>; 2] = Default::default();
        let suggest = |solver: &mut Solver, index: usize, (id, r): &(&String, Rect)| {
            for (axis, var) in vars[*id].0.iter().copied().enumerate() {
                let mut target = r.pos;
                let mut weight = if l.places.contains_key(*id) { 300. } else { 1. };
                if let Some(rank) = l.priority.get(*id) {
                    weight = if rank[axis] == 0 {
                        2.
                    } else {
                        let sorted = priorities[axis].get_or_init(|| {
                            let mut values: Vec<_> = l.priority.values().map(|v| v[axis]).collect();
                            values.sort_unstable();
                            values
                        });
                        1000. + sorted.partition_point(|v| *v < rank[axis]) as f64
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
        };
        for (i, entry) in boxes.iter().enumerate() {
            if active[i] {
                suggest(&mut solver, i, entry);
            }
        }
        let apply = |solver: &Solver, boxes: &mut [(&String, Rect)], active: &[bool]| {
            for (i, (id, r)) in boxes.iter_mut().enumerate() {
                if !active[i] {
                    continue;
                }
                let [x, y] = vars[*id].0;
                r.pos = pt(solver.get_value(x) as f32, solver.get_value(y) as f32);
            }
        };
        apply(&solver, boxes, &active);
        // Pick a separating axis from geometry, then let the linear solver
        // distribute the correction among neighbours in the same group.
        {
            let mut separated = BTreeSet::new();
            for _ in 0..4 {
                let mut changed = false;
                overlaps(boxes, 0., |i, j| {
                    let (id, a) = &boxes[i];
                    let (other, b) = &boxes[j];
                    if !separated.insert((*id, *other)) {
                        return;
                    }
                    for index in [i, j] {
                        if !active[index] {
                            contain(&mut solver, boxes[index].0);
                            suggest(&mut solver, index, &boxes[index]);
                            active[index] = true;
                        }
                    }
                    let (x, d) = separation(*a, *b, 12.);
                    let (first, last) = if d < 0. { (other, id) } else { (id, other) };
                    let k = usize::from(!x);
                    let length = axis(vars[*first].1, x) + 12.;
                    let _ = solver.add_constraint(
                        (vars[*last].0[k] - vars[*first].0[k])
                            | GE(Strength::new(5000.))
                            | length as f64,
                    );
                    changed = true;
                });
                if !changed {
                    break;
                }
                apply(&solver, boxes, &active);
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

    pub fn drag(&mut self, m: &Model, l: &Layout, id: &str, target: Point) {
        self.preview_drag(&self.clone(), m, l, id, target);
    }

    /// Reuse the scene captured on pointer down for every sample of a gesture.
    /// This allows displaced siblings to return as the container shrinks.
    // r[impl layout.drag]
    // r[impl layout.drag.reflow]
    pub fn preview_drag(&mut self, base: &Scene, m: &Model, l: &Layout, id: &str, target: Point) {
        self.boxes.clone_from(&base.boxes);
        self.issues.clone_from(&base.issues);
        if target != base.boxes[id].pos {
            // Propagate new extents up the tree until a group stops resizing.
            let mut branch = id;
            loop {
                let scope = parent(branch);
                let origin = base.boxes.get(scope).map_or(Point::default(), |r| r.pos);
                let mut siblings: Vec<_> = m.nodes[scope]
                    .children
                    .iter()
                    .filter(|key| base.boxes.contains_key(*key))
                    .map(|key| {
                        (
                            key,
                            Rect {
                                pos: base.boxes[key].pos - origin,
                                size: self.boxes[key].size,
                            },
                        )
                    })
                    .collect();
                let pos = if branch == id {
                    target
                } else {
                    base.boxes[branch].pos
                };
                self.position_level(scope, l, &mut siblings, Some((branch, pos - origin)));
                let size = container_size(&siblings);
                for (key, rect) in siblings {
                    self.boxes.get_mut(key).unwrap().pos = origin + rect.pos;
                }
                let Some(container) = self.boxes.get_mut(scope) else {
                    break;
                };
                if container.size == size {
                    break;
                }
                container.size = size;
                branch = scope;
            }
            // Each solved position is still relative to its original parent.
            // Carry parent motion down once, including through untouched groups.
            for key in &self.order {
                let scope = parent(key);
                if let Some(old) = base.boxes.get(scope) {
                    let delta = self.boxes[scope].pos - old.pos;
                    let r = self.boxes.get_mut(key).unwrap();
                    r.pos = r.pos + delta;
                }
            }
        }
        self.align_boundaries(m);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sweep_matches_direct_overlap_checks_in_order() {
        let key = String::new();
        for (dx, dy) in [(160, 80), (0, 0), (0, 80), (160, 0)] {
            let boxes: Vec<_> = (0..150)
                .map(|i| {
                    (
                        &key,
                        Rect {
                            pos: pt(
                                ((i * 7 % 17) - 5) as f32 * dx as f32,
                                ((i * 29 % 23) - 12) as f32 * dy as f32,
                            ),
                            size: pt(126. + (i % 5) as f32 * 8., 60. + (i % 7) as f32 * 6.),
                        },
                    )
                })
                .collect();
            for h in [0., 12.] {
                let mut expected = vec![];
                for (i, (_, r)) in boxes.iter().enumerate() {
                    let padded = Rect {
                        pos: r.pos - pt(h, h),
                        size: r.size + pt(h * 2., h * 2.),
                    };
                    for (j, (_, other)) in boxes.iter().enumerate().skip(i + 1) {
                        if padded.conflicts(*other) {
                            expected.push((i, j));
                        }
                    }
                }
                let mut actual = vec![];
                overlaps(&boxes, h, |i, j| actual.push((i, j)));
                assert_eq!(actual, expected);
            }
        }
    }

    // r[verify layout.constraints]
    // r[verify layout.drag.reflow]
    #[test]
    fn sparse_solving_activates_contacts_and_respects_container_bounds() {
        let ids: Vec<_> = (0..100).map(|i| format!("group.n{i}")).collect();
        let mut l = Layout::default();
        l.rules.insert(
            "fixed".into(),
            Rule {
                a: ids[0].clone(),
                b: ids[0].clone(),
                kind: Relation::Pin,
                pin: pt(24., 64.),
                gap: 0,
                weight: Weight::Required,
                disabled: false,
            },
        );
        let solve = |count, drag, release| {
            let mut boxes: Vec<_> = ids
                .iter()
                .take(count)
                .enumerate()
                .map(|(i, id)| {
                    let pos = if i == 3 {
                        pt(800., 0.)
                    } else {
                        pt(24. + i as f32 * 180., 64.)
                    };
                    (
                        id,
                        Rect {
                            pos,
                            size: pt(120., 64.),
                        },
                    )
                })
                .collect();
            let mut s = Scene::default();
            s.rules = l.effective();
            s.solve_level("group", &l, &mut boxes, drag);
            if release {
                s.solve_level("group", &l, &mut boxes, None);
            }
            assert!(s.issues.is_empty());
            boxes
        };
        for drag in [
            None,
            Some((ids[1].as_str(), pt(384., 64.))),
            Some((ids[1].as_str(), pt(24., 64.))),
        ] {
            // The live pointer may temporarily overlap an immovable
            // pin. Release relaxes the drag suggestion and separates it.
            if let Some((_, target)) = drag {
                assert_eq!(solve(100, drag, false)[1].1.pos, target);
            }
            let small = solve(4, drag, true);
            let large = solve(100, drag, true);
            assert_eq!(small, large[..4]);
            assert_eq!(large[0].1.pos, pt(24., 64.));
            assert_eq!(large[3].1.pos.y, 48.);
            for (i, (_, r)) in large.iter().enumerate() {
                for (_, other) in &large[i + 1..] {
                    assert!(!r.conflicts(*other), "{drag:?} {r:?} {other:?}");
                }
            }
        }
    }
}
