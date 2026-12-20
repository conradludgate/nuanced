use nuanced_core::*;
use nuanced_kdl::Project;
use std::fs;
use tempfile::{TempDir, tempdir};

fn study() -> TempDir {
    let d = tempdir().unwrap();
    for file in fs::read_dir("../../example/neon/format").unwrap() {
        let file = file.unwrap();
        if file.path().extension().is_some_and(|e| e == "kdl") {
            fs::copy(file.path(), d.path().join(file.file_name())).unwrap();
        }
    }
    d
}

// r[verify component.interfaces]
// r[verify component.definition]
// r[verify component.instances]
// r[verify component.sharing]
// r[verify component.ports.wiring]
// r[verify repository.composition]
// r[verify view.expand.multiple]
// r[verify view.detail]
#[test]
fn connections() {
    let d = study();
    let sub = d.path().join("nested");
    fs::create_dir(&sub).unwrap();
    fs::rename(d.path().join("proxy.kdl"), sub.join("renamed.kdl")).unwrap();
    let p = Project::open(d.path()).unwrap();
    let m = &p.model;
    let s = Layered.arrange(m, &p.layout);
    assert_eq!(s.boxes.len(), 11);
    assert!(!s.boxes.contains_key("proxy-b.connector"));
    assert!(m.nodes.contains_key("proxy-b.connector"));
    assert!(m.nodes["proxy-a"].persistent_id.is_some());
    for (name, start, end) in [
        ("session-a", "proxy-a.pooled", "db.pooled"),
        ("session-b", "proxy-b.direct", "db.direct"),
        ("db.assign", "db.pool.backend", "db.pg.session"),
    ] {
        let e = s
            .links
            .iter()
            .map(|i| &m.links[*i])
            .find(|e| e.name == name)
            .unwrap();
        assert_eq!(child(&e.from.node, &e.from.name), start);
        assert_eq!(child(&e.to.node, &e.to.name), end);
    }
    for (from, to) in [
        ("proxy-a.connector.pooled", "proxy-a.pooled"),
        ("db.pooled", "db.pool.pooled"),
        ("db.direct", "db.pg.session"),
    ] {
        assert!(
            s.links
                .iter()
                .map(|i| &m.links[*i])
                .any(|e| child(&e.from.node, &e.from.name) == from
                    && child(&e.to.node, &e.to.name) == to)
        );
    }
    for &i in &s.links {
        let e = &m.links[i];
        let route = s.route(m, e);
        assert_eq!(route[0], s.anchor(m, &e.from));
        assert_eq!(*route.last().unwrap(), s.anchor(m, &e.to));
        assert!(
            route
                .windows(2)
                .all(|p| p[0].x == p[1].x || p[0].y == p[1].y)
        );
    }
}

// r[verify layout.collapse.restore]
// r[verify layout.collapse.placement]
// r[verify layout.collapse.reflow]
// r[verify view.collapse]
// r[verify view.expand]
// r[verify layout.seed]
// r[verify layout.expansion.initial]
#[test]
fn collapse_order() {
    let p = Project::open(study().path()).unwrap();
    let mut l = Layout::default();
    let arrange = |l: &Layout| Layered.arrange(&p.model, l);
    let cold = arrange(&l);
    assert_eq!(cold.boxes.len(), 5);
    assert_eq!(cold.links.len(), 4);
    l.toggle("proxy-a");
    let a = arrange(&l);
    l.toggle("db");
    let both = arrange(&l);
    l.toggle("db");
    assert_eq!(a, arrange(&l));
    l.toggle("db");
    assert_eq!(both, arrange(&l));
    l.places.insert("proxy-a.connector".into(), pt(410., 100.));
    l.toggle("proxy-a");
    assert!(arrange(&l).boxes.contains_key("db.pool"));
    assert!(!arrange(&l).boxes.contains_key("proxy-a.connector"));
    l.toggle("proxy-a");
    assert_eq!(arrange(&l).local("proxy-a.connector"), pt(410., 100.));
    l.toggle("proxy-a");
    l.toggle("db");
    assert_eq!(cold, arrange(&l));
}

// r[verify authoring.diff]
// r[verify authoring.roundtrip]
// r[verify layout.git]
// r[verify layout.persistence]
// r[verify desktop.offline]
// r[verify repository.ownership]
#[test]
fn save() {
    let d = study();
    let file = d.path().join("layouts.kdl");
    let original = fs::read_to_string(&file)
        .unwrap()
        .replace("// Coordinates", "// Δ Coordinates")
        .replace('\n', "\r\n");
    fs::write(&file, &original).unwrap();
    let mut p = Project::open(d.path()).unwrap();
    p.layout.places.get_mut("proxy-a.connector").unwrap().x = 410.;
    p.save().unwrap();
    let edited = original.replace("462", "410");
    assert_eq!(fs::read_to_string(&file).unwrap(), edited);
    let mut p = Project::open(d.path()).unwrap();
    p.save().unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), edited);
    p.layout.toggle("db");
    p.save().unwrap();
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        edited.replace("    expand db\r\n", "")
    );
    p.layout.toggle("proxy-b");
    p.layout.places.insert("proxy-b".into(), pt(234., 560.));
    p.save().unwrap();
    assert_eq!(Project::open(d.path()).unwrap().layout, p.layout);
    p.layout.toggle("db");
    fs::write(&file, "// external").unwrap();
    assert!(p.save().is_err() && p.dirty());
    assert_eq!(fs::read_to_string(file).unwrap(), "// external");
}

#[test]
fn invalid_inputs_and_cycles() {
    let d = tempdir().unwrap();
    let path = d.path().join("bad.kdl");
    for input in [
        "component a\ncomponent a",
        "component a { in x; component b { in y }; wire self.x b.y; wire self.x b.y }",
        "component a id=1234",
        "component a template=t\ntemplate t { component b template=t }",
        "component a { in x }\nedge e a.x a.x",
        "component a\nlayout l { place z 1 2 }",
    ] {
        fs::write(&path, format!("nuanced \"draft-1\"\n{input}\n")).unwrap();
        assert!(format!("{:#}", Project::open(d.path()).unwrap_err()).contains("bad.kdl"));
    }
    fs::write(
        &path,
        "nuanced draft-1\ncomponent a { in x; out y }\nedge e a.y a.x\n",
    )
    .unwrap();
    let mut p = Project::open(d.path()).unwrap();
    assert_eq!(Layered.arrange(&p.model, &p.layout).boxes.len(), 1);
    p.layout.places.insert("a".into(), pt(-5., 20.));
    p.save().unwrap();
    assert_eq!(Project::open(d.path()).unwrap().layout, p.layout);
}

// r[verify layout.collapse.placement]
#[test]
fn routes_clear_unrelated_components_after_drag() {
    let mut p = Project::open(study().path()).unwrap();
    for x in [462., 410.] {
        p.layout.places.get_mut("proxy-a.connector").unwrap().x = x;
        let s = Layered.arrange(&p.model, &p.layout);
        for (id, r) in &s.boxes {
            if let Some(container) = s.boxes.get(parent(id)) {
                assert!(
                    container.contains(r.pos) && container.contains(r.end()),
                    "{id}"
                );
            }
        }
        for &i in &s.links {
            let link = &p.model.links[i];
            let smooth = s.can_smooth(&p.model, link, &s.route(&p.model, link));
            if link.name == "socket-a" {
                assert!(smooth)
            }
            if link.name == "session-b" || link.from.node == "db" && link.from.name == "direct" {
                assert!(!smooth)
            }
            for pair in s.route(&p.model, link).windows(2) {
                let (a, b) = (pair[0], pair[1]);
                for (id, r) in &s.boxes {
                    if id == &link.scope {
                        continue;
                    }
                    let intersects = a.x.min(b.x) < r.end().x
                        && a.x.max(b.x) > r.pos.x
                        && a.y.min(b.y) < r.end().y
                        && a.y.max(b.y) > r.pos.y;
                    assert!(!intersects, "{} crosses {id} at {pair:?}", link.name);
                }
            }
        }
    }
}

#[test]
fn engines_share_the_layout_contract() {
    let p = Project::open(study().path()).unwrap();
    let cold = Layout::default();
    let baseline = Layered.arrange(&p.model, &cold);
    assert_ne!(baseline.boxes, Graphlay.arrange(&p.model, &cold).boxes);
    for engine in [&Layered as &dyn LayoutEngine, &Graphlay] {
        for l in [&cold, &p.layout] {
            let scene = engine.arrange(&p.model, l);
            assert_eq!(scene, engine.arrange(&p.model, l));
            assert_eq!(scene.links, Layered.arrange(&p.model, l).links);
            for (id, r) in &scene.boxes {
                assert!(r.pos.x.is_finite() && r.pos.y.is_finite());
                if let Some(container) = scene.boxes.get(parent(id)) {
                    assert!(container.contains(r.pos) && container.contains(r.end()));
                }
                if let Some(offset) = l.places.get(id) {
                    assert_eq!(*offset, scene.local(id), "{} {id}", engine.name());
                }
            }
        }
    }
}

// r[verify component.ports.wiring]
// r[verify layout.responsiveness]
#[test]
fn boundary_ports_follow_children_through_drag_and_collapse() {
    let p = Project::open(study().path()).unwrap();
    let m = &p.model;
    let socket = m.links.iter().find(|e| e.name == "socket-a").unwrap();
    let pooled = m.links.iter().find(|e| e.name == "session-a").unwrap();
    for engine in [&Layered as &dyn LayoutEngine, &Graphlay] {
        let mut scene = engine.arrange(m, &p.layout);
        for (port, child) in [
            (&socket.to, "proxy-a.upgrade"),
            (&pooled.from, "proxy-a.connector"),
            (&pooled.to, "db.pool"),
        ] {
            let wire = m
                .links
                .iter()
                .find(|e| &e.from == port || &e.to == port)
                .unwrap();
            let before = scene.anchor(m, port);
            scene.translate(m, child, pt(0., 8.));
            let after = scene.anchor(m, port);
            assert_eq!(after, before + pt(0., 8.));
            let segment = scene.route(m, wire);
            assert_eq!(segment.len(), 2);
            assert_eq!(segment[0].y, segment[1].y);
        }
        let mut layout = p.layout.clone();
        layout.toggle("proxy-a");
        let collapsed = engine.arrange(m, &layout);
        assert!(!collapsed.boundary(&socket.to));
        let r = collapsed.boxes["proxy-a"];
        assert_eq!(collapsed.anchor(m, &socket.to).y, r.pos.y + r.size.y * 0.5);
    }
}

// r[verify layout.expansion.stability]
#[test]
fn expansion_uses_small_adjacent_gap_and_collapse_restores_positions() {
    let dir = tempdir().unwrap();
    // Expanded width is 168. At x=176 the neighbour lacks only four
    // units of clearance. Moving it down a full row loses the reading order.
    fs::write(dir.path().join("scene.kdl"),
    "nuanced draft-1\ncomponent group { component child }\ncomponent neighbour\ncomponent third\nlayout demo { place group 0 80; place neighbour 176 80; place third 450 80 }\n").unwrap();
    let mut p = Project::open(dir.path()).unwrap();
    let base = Layered.arrange(&p.model, &p.layout);
    p.layout.toggle("group");
    let next = Layered.arrange(&p.model, &p.layout);
    assert_eq!(next.boxes["third"], base.boxes["third"]);
    assert_eq!(next.boxes["group"].pos, base.boxes["group"].pos);
    let start = base.boxes["neighbour"].pos;
    let end = next.boxes["neighbour"].pos;
    assert_eq!(end.y, start.y);
    assert!(end.x > start.x && end.x - start.x <= 8.);
    assert!(!next.boxes["neighbour"].conflicts(next.boxes["group"]));
    let middle = next.between(&base, &p.model, 0.5);
    assert_eq!(middle.boxes["neighbour"].pos, (start + end) * 0.5);
    assert_eq!(p.layout.places["neighbour"], start);
    p.layout.toggle("group");
    assert_eq!(Layered.arrange(&p.model, &p.layout), base);
}
