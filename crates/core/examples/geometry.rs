//! Dependency-free, deterministic workload for profiling editor geometry.
use nuanced_core::*;
use std::{hint::black_box, time::Instant};

fn fixture(n: usize, group: usize) -> (Model, Layout) {
    let mut model = Model::default();
    let mut layout = Layout::default();
    model.nodes.insert(String::new(), Node::default());
    for i in 0..n {
        let scope = i
            .checked_div(group)
            .map(|index| format!("group{index}"))
            .unwrap_or_default();
        if !model.nodes.contains_key(&scope) {
            model
                .nodes
                .get_mut("")
                .unwrap()
                .children
                .push(scope.clone());
            model.nodes.insert(scope.clone(), Node::default());
            layout.expanded.insert(scope.clone());
        }
        let id = child(&scope, &format!("node{i}"));
        let siblings = &mut model.nodes.get_mut(&scope).unwrap().children;
        if let Some(previous) = siblings.last() {
            model.links.push(Link {
                name: format!("edge{i}"),
                scope: scope.clone(),
                from: Port {
                    node: previous.clone(),
                    output: true,
                    name: "out".into(),
                },
                to: Port {
                    node: id.clone(),
                    output: false,
                    name: "in".into(),
                },
            });
        }
        siblings.push(id.clone());
        model.nodes.insert(
            id,
            Node {
                inputs: vec!["in".into()],
                outputs: vec!["out".into()],
                ..Default::default()
            },
        );
    }
    (model, layout)
}

fn measure<T>(label: &str, mut work: impl FnMut() -> T) {
    black_box(work());
    let mut samples = Vec::new();
    for _ in 0..21 {
        let start = Instant::now();
        black_box(work());
        samples.push(start.elapsed().as_secs_f64() * 1000.);
    }
    samples.sort_by(f64::total_cmp);
    println!("{label:14} {:9.5} {:9.5}", samples[10], samples[19]);
}

fn main() {
    let size: usize = std::env::args()
        .nth(1)
        .map_or(500, |s| s.parse().expect("positive node count"));
    assert!(size > 0);
    for group in [0, 5] {
        let (m, l) = fixture(size, group);
        let scene = Layered.arrange(&m, &l);
        println!(
            "{} boxes, {} links, group size {group} (0 = flat)",
            scene.boxes.len(),
            scene.links.len()
        );
        println!("operation         p50 ms    p95 ms");
        measure("arrange", || Layered.arrange(&m, &l));
        measure("route", || scene.routed_bounds(&m));
        let routes = scene.routes(&m);
        let mut camera = Camera {
            origin: pt(0., 0.),
            scale: 1.,
        };
        measure("pan geometry", || {
            camera.origin.x -= 1.;
            for path in &routes.links {
                for &point in &path.points {
                    black_box(camera.screen(point));
                }
            }
        });
        if group == 0 && size > 3 {
            let mut m = m.clone();
            m.links[0].to = m.links.last().unwrap().to.clone();
            let mut guided = scene.clone();
            guided.guides.insert(
                "edge1".into(),
                Guide {
                    side: Side::Above,
                    obstacle: format!("node{}", size / 2),
                    gap: 32,
                },
            );
            measure("guided detour", || guided.route(&m, &m.links[0]));
        }
        if group == 0 && size > 1 && std::env::var_os("NUANCED_SOLVER").is_some() {
            let mut constrained = l.clone();
            constrained.rules.insert(
                "anchor".into(),
                Rule {
                    a: "node0".into(),
                    b: "node0".into(),
                    kind: Relation::Pin,
                    pin: pt(0., 80.),
                    gap: 0,
                    weight: Weight::Required,
                    disabled: false,
                },
            );
            for (i, id) in scene.order.iter().enumerate() {
                constrained.places.insert(id.clone(), scene.boxes[id].pos);
                constrained.priority.insert(id.clone(), [i as i64, 0]);
            }
            measure("constraints", || Layered.arrange(&m, &constrained));
            let mut springs = l.clone();
            springs.rules.insert(
                "pair".into(),
                Rule {
                    a: "node1".into(),
                    b: "node0".into(),
                    kind: Relation::RightOf,
                    pin: pt(0., 0.),
                    gap: 56,
                    weight: Weight::Required,
                    disabled: false,
                },
            );
            measure("physics", || Layered.arrange_with(&m, &springs, true));
        }
        let id = scene.order.last().unwrap();
        let target = scene.boxes[id].pos + pt(0., 20.);
        let mut preview = scene.clone();
        measure("drag", || preview.preview_drag(&scene, &m, &l, id, target));
    }
}
