use nuanced_core::*;
use nuanced_kdl::Project;
use std::fs;

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for e in fs::read_dir("../../example/reactive").unwrap() {
        let e = e.unwrap();
        fs::copy(e.path(), dir.path().join(e.file_name())).unwrap();
    }
    dir
}

// r[verify layout.template]
// r[verify layout.instance]
// r[verify layout.composition]
// r[verify layout.multifile]
#[test]
fn compose_patch_and_reinherit() {
    let d = fixture();
    let root = d.path();
    let main = root.join("diagram.kdl");
    let shard = root.join("shard.kdl");
    let defaults = root.join("gateway.layout.kdl");
    let original = fs::read_to_string(&main).unwrap();
    let before = fs::read_to_string(&shard).unwrap();
    let shared = fs::read_to_string(&defaults).unwrap();
    let mut p = Project::open(root).unwrap();
    assert_eq!(p.name, "review");
    let rules = p.layout.effective();
    assert_eq!(rules["proxy-a.outbound"].gap, 36);
    assert_eq!(rules["proxy-b.outbound"].gap, 64);
    assert_eq!(rules["proxy-b.row"].a, "proxy-b.pool");
    p.layout.change(
        "proxy-b.outbound",
        Patch {
            gap: Some(72),
            ..Default::default()
        },
    );
    p.layout.toggle("proxy-a.auth");
    p.switch("overview").unwrap();
    assert_eq!(p.layout.effective()["proxy-b.outbound"].gap, 36);
    p.layout.places.get_mut("db").unwrap().x = 690.;
    fs::write(&shard, format!("{before}// changed")).unwrap();
    assert!(p.save().is_err() && p.dirty());
    assert_eq!(fs::read_to_string(&main).unwrap(), original);
    fs::write(&shard, &before).unwrap();
    p.save().unwrap();
    assert_eq!(
        fs::read_to_string(&main).unwrap(),
        original
            .replace("    expand proxy-a.auth\n", "")
            .replace("680", "690")
    );
    assert_eq!(
        fs::read_to_string(&shard).unwrap(),
        before.replace("64", "72")
    );
    assert_eq!(fs::read_to_string(&defaults).unwrap(), shared);
    fs::write(&defaults, shared.replace("36", "40")).unwrap();
    let mut p = Project::open(root).unwrap();
    assert_eq!(p.layout.effective()["proxy-a.outbound"].gap, 40);
    assert_eq!(p.layout.effective()["proxy-b.outbound"].gap, 72);
    p.layout.overrides.clear();
    p.save().unwrap();
    assert_eq!(
        Project::open(root).unwrap().layout.effective()["proxy-b.outbound"].gap,
        40
    );
    fs::write(&shard, "nuanced draft-1\nlayout review { place db 10 20 }").unwrap();
    assert!(format!("{:#}", Project::open(root).unwrap_err()).contains("duplicate placement"));
}

// r[verify layout.drag]
// r[verify layout.constraints]
// r[verify layout.motion]
#[test]
fn drag_follows_on_one_axis_and_respects_pins() {
    let d = fixture();
    let mut p = Project::open(d.path()).unwrap();
    let m = &p.model;
    let l = &mut p.layout;
    let mut s = Layered.arrange(m, l);
    assert!(s.issues.is_empty(), "{:?}", s.issues);
    let a = s.boxes["proxy-a"];
    let b = s.boxes["proxy-b"];
    assert_eq!(a.pos.x, b.pos.x);
    assert_eq!(a.end().y + 56., b.pos.y);
    for (id, gap) in [("proxy-a", 36.), ("proxy-b", 64.)] {
        assert_eq!(
            s.boxes[&child(id, "pool")].pos.x - s.boxes[&child(id, "auth")].end().x,
            gap
        );
    }
    let start = s.clone();
    s.drag(m, l, "proxy-b", b.pos + pt(55., 0.));
    assert_eq!(s.boxes["proxy-a"].pos, a.pos + pt(55., 0.));
    l.set_position("proxy-b".into(), b.pos, s.local("proxy-b"));
    let saved = Layered.arrange(m, l);
    assert_eq!(saved.boxes["proxy-a"].pos, s.boxes["proxy-a"].pos);
    l.toggle("proxy-a");
    let collapsed = Layered.arrange(m, l);
    assert_eq!(
        collapsed.boxes["proxy-b"].pos.y,
        collapsed.boxes["proxy-a"].end().y + 56.
    );
    let y = collapsed.between(&start, m, 0.5).boxes["proxy-b"].pos.y;
    assert!(y < b.pos.y && y > collapsed.boxes["proxy-b"].pos.y);
    assert_eq!(collapsed.between(&start, m, 1.), collapsed);
    l.toggle("proxy-a");
    assert_eq!(Layered.arrange(m, l), saved);
    let pin = Rule {
        kind: Relation::Pin,
        a: "proxy-a".into(),
        b: "proxy-a".into(),
        pin: a.pos,
        gap: 0,
        disabled: false,
        weight: Weight::Required,
    };
    l.rules.insert("fixed".into(), pin.clone());
    let mut s = Layered.arrange(m, l);
    s.drag(m, l, "proxy-b", b.pos + pt(100., 0.));
    assert_eq!(s.boxes["proxy-b"].pos, b.pos);
    l.rules.insert(
        "other".into(),
        Rule {
            pin: a.pos + pt(5., 0.),
            ..pin
        },
    );
    assert!(
        Layered
            .arrange(m, l)
            .issues
            .values()
            .any(|w| *w == Weight::Required)
    );
    l.rules.get_mut("other").unwrap().weight = Weight::Preferred;
    assert_eq!(Layered.arrange(m, l).issues["other"], Weight::Preferred);
}

// r[verify layout.physics]
#[test]
fn deterministic_collision_experiment() {
    let d = fixture();
    let mut p = Project::open(d.path()).unwrap();
    let l = &mut p.layout;
    l.places.remove("client");
    l.places.insert("proxy-a".into(), pt(180., 80.));
    let normal = Layered.arrange(&p.model, l);
    let physics = Layered.arrange_with(&p.model, l, true);
    assert_eq!(physics, Layered.arrange_with(&p.model, l, true));
    assert!(physics.boxes["client"].pos.x < normal.boxes["client"].pos.x);
    for s in [&normal, &physics] {
        assert!(s.issues.is_empty());
        assert_eq!(s.boxes["proxy-a"].pos.x, s.boxes["proxy-b"].pos.x);
        assert_eq!(s.boxes["proxy-a"].end().y + 56., s.boxes["proxy-b"].pos.y);
        eprintln!(
            "physics={} client {:?} proxy {:?}",
            s.physics, s.boxes["client"].pos, s.boxes["proxy-a"].pos
        );
    }
}

// r[verify layout.routing]
#[test]
fn route_tracks_obstacle_and_anchor() {
    let d = fixture();
    fs::write(d.path().join("guided.kdl"), include_str!("guided.kdl")).unwrap();
    let mut p = Project::open(d.path()).unwrap();
    let m = &p.model;
    let direct = m.links.iter().find(|e| e.name == "direct").unwrap();
    let mut scene = Layered.arrange(m, &p.layout);
    let old = scene.waypoint(m, "direct").unwrap();
    for step in [0., 12.] {
        scene.translate(m, "proxy-a", pt(0., step));
        let waypoint = scene.waypoint(m, "direct").unwrap();
        assert_eq!(waypoint.y, old.y + step);
        let path = scene.route(m, direct);
        assert_eq!(path.last().unwrap().y, scene.boxes["db"].pos.y + 48.);
        assert!(
            path.windows(2).any(|pair| {
                let a = pair[0];
                let b = pair[1];
                (a.x.min(b.x)..=a.x.max(b.x)).contains(&waypoint.x)
                    && (a.y.min(b.y)..=a.y.max(b.y)).contains(&waypoint.y)
            }),
            "{path:?} misses {waypoint:?}"
        );
        for pair in path.windows(2) {
            let a = pair[0];
            let b = pair[1];
            for id in &m.nodes[""].children {
                let r = scene.boxes[id];
                assert!(
                    a.x.max(b.x) <= r.pos.x
                        || a.x.min(b.x) >= r.end().x
                        || a.y.max(b.y) <= r.pos.y
                        || a.y.min(b.y) >= r.end().y,
                    "{pair:?} crosses {id}"
                );
            }
        }
    }
    p.layout.routes.get_mut("direct").unwrap().side = Side::Above;
    p.layout.anchors.insert(direct.to.clone(), 0.6);
    p.save().unwrap();
    assert_eq!(Project::open(d.path()).unwrap().layout, p.layout);
}

#[test]
fn sparse_overrides_and_axis_priority_round_trip() {
    let dir = fixture();
    let mut p = Project::open(dir.path()).unwrap();
    let b = Layered.arrange(&p.model, &p.layout).local("proxy-b");
    p.layout.set_position("proxy-b".into(), b, b + pt(32., 0.));
    p.layout.change(
        "proxy-b.outbound",
        Patch {
            weight: Some(Weight::Strong),
            ..Default::default()
        },
    );
    p.layout.change(
        "proxy-a.row",
        Patch {
            disabled: Some(true),
            ..Default::default()
        },
    );
    p.layout.change(
        "column",
        Patch {
            gap: Some(4),
            ..Default::default()
        },
    );
    p.save().unwrap();
    let text = fs::read_to_string(dir.path().join("shard.kdl")).unwrap();
    assert!(text.contains("gap=64 strength=strong"), "{text}");
    let mut restored = Project::open(dir.path()).unwrap();
    assert_eq!(restored.layout, p.layout);
    let before = Layered.arrange(&restored.model, &restored.layout);
    assert_eq!(before.boxes["proxy-b"].pos.x, b.x + 32.);
    restored.layout.toggle("proxy-a");
    let collapsed = Graphlay.arrange(&restored.model, &restored.layout);
    assert_eq!(
        collapsed.boxes["proxy-a"].pos.y,
        before.boxes["proxy-a"].pos.y
    );
    assert_eq!(
        collapsed.boxes["proxy-b"].pos.y,
        collapsed.boxes["proxy-a"].end().y + 56.
    );
}

// r[verify layout.drag.reflow]
#[test]
fn nested_drag_updates_ancestors_and_route() {
    let d = fixture();
    fs::write(d.path().join("guided.kdl"), include_str!("guided.kdl")).unwrap();
    let p = Project::open(d.path()).unwrap();
    let (m, l) = (&p.model, &p.layout);
    for physics in [false, true] {
        let base = Layered.arrange_with(m, l, physics);
        let mut scene = base.clone();
        let id = "proxy-a.auth.cache";
        for dy in [70., 30., -20.] {
            scene.preview_drag(&base, m, l, id, base.boxes[id].pos + pt(0., dy));
            for key in ["proxy-a.auth", "proxy-a"] {
                assert!((scene.boxes[key].size.y - base.boxes[key].size.y - dy).abs() < 0.01);
            }
            assert_eq!(
                scene.boxes["proxy-b"].pos.y,
                scene.boxes["proxy-a"].end().y + 56.
            );
            assert_eq!(
                scene.waypoint(m, "direct").unwrap().y,
                scene.boxes["proxy-a"].end().y + 24.
            );
        }
    }
}
