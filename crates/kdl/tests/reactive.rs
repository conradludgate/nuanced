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
    // Keep legacy multi-file ownership covered after migrating the example.
    let text = fs::read_to_string(&main).unwrap();
    fs::write(
        &main,
        text.replace("    override proxy-b outbound gap=64\n", ""),
    )
    .unwrap();
    fs::write(
        &shard,
        "nuanced draft-1\nlayout review {\n    override proxy-b outbound gap=64\n}\n",
    )
    .unwrap();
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
    assert!(p.save_all().is_err() && p.dirty());
    assert_eq!(fs::read_to_string(&main).unwrap(), original);
    fs::write(&shard, &before).unwrap();
    p.save_all().unwrap();
    assert_eq!(
        fs::read_to_string(&main).unwrap(),
        original.replace("    expand proxy-a.auth\n", "")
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
fn relax_atlas_respects_pins_and_repeats() {
    let mut project = Project::open("../../example/neon/atlas").unwrap();
    let id = "proxy.session";
    let start = project.layout.places[id];
    project.layout.rules.insert(
        "hold".into(),
        Rule {
            kind: Relation::Pin,
            a: id.into(),
            b: id.into(),
            pin: start,
            gap: 0,
            disabled: false,
            weight: Weight::Required,
        },
    );
    let run = || {
        let mut scene = Layered.arrange(&project.model, &project.layout);
        assert_eq!((scene.boxes.len(), scene.links.len()), (47, 82));
        let mut sim = Relaxation::new(&scene, &Default::default());
        for _ in 0..120 {
            sim.step(&mut scene, &project.model);
            assert!((scene.local(id).x - start.x).abs() < 0.01);
            assert!((scene.local(id).y - start.y).abs() < 0.01);
        }
        let changes = sim.changes(&scene);
        assert!(changes.iter().any(|(key, _, _)| key == "proxy.access"));
        assert!(changes.iter().all(|(key, _, _)| key != id));
        changes
    };
    assert_eq!(run(), run());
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
    let text = fs::read_to_string(dir.path().join("diagram.kdl")).unwrap();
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

// r[verify workspace.inheritance]
// r[verify workspace.dirty]
// r[verify workspace.save]
#[test]
fn live_defaults_and_independent_saves() {
    let d = fixture();
    let root = d.path();
    let file = root.join("diagram.kdl");
    let original = fs::read_to_string(&file).unwrap();
    let template = root.join("gateway.layout.kdl");
    let saved = fs::read_to_string(&template).unwrap();
    let mut p = Project::open(root).unwrap();
    p.switch("@authentication").unwrap();
    p.layout.places.insert("cache".into(), pt(50., 130.));
    p.switch("@gateway").unwrap();
    assert_eq!(p.resolved().places["auth.cache"], pt(50., 130.));
    assert!(!p.is_dirty("@gateway"));
    p.layout.rules.get_mut("outbound").unwrap().gap = 44;
    p.layout.places.insert("auth".into(), pt(30., 110.));
    p.switch("review").unwrap();
    assert!(!p.is_dirty("review"));
    let dirty = p.dirty_instances();
    assert_eq!(dirty["proxy-a"].len(), 2);
    assert!(dirty["proxy-b"].contains("authentication"));
    assert!(!dirty.contains_key("db"));
    assert_eq!(p.layout.effective()["proxy-a.outbound"].gap, 44);
    assert_eq!(p.layout.effective()["proxy-b.outbound"].gap, 64);
    p.layout
        .places
        .insert("proxy-a.auth.cache".into(), pt(34., 90.));
    assert_eq!(p.resolved().places["proxy-a.auth.cache"], pt(34., 90.));
    assert_eq!(p.resolved().places["proxy-b.auth.cache"], pt(50., 130.));
    p.save().unwrap();
    assert_eq!(fs::read_to_string(&template).unwrap(), saved);
    assert!(!root.join("authentication.layout.kdl").exists());
    assert_eq!(
        fs::read_to_string(&file)
            .unwrap()
            .replace("    place proxy-a.auth.cache 34 90\n", ""),
        original
    );
    assert!(!p.is_dirty("review") && p.dirty());
    p.switch("@authentication").unwrap();
    p.save().unwrap();
    assert!(p.is_dirty("@gateway"));
    p.switch("review").unwrap();
    assert_eq!(p.dirty_instances()["proxy-a"].len(), 1);
    p.layout.places.remove("proxy-a.auth.cache");
    assert_eq!(p.resolved().places["proxy-a.auth.cache"], pt(50., 130.));
    p.save_all().unwrap();
    assert!(!p.dirty());
    assert!(p.dirty_instances().is_empty());
    let reopened = Project::open(root).unwrap();
    assert_eq!(reopened.resolved(), p.resolved());
    assert_eq!(fs::read_to_string(&file).unwrap(), original);
    assert_eq!(
        fs::read_to_string(&template).unwrap(),
        saved
            .replace("gap=36", "gap=44")
            .replace("}\n", "    place auth 30 110\n}\n")
    );
}

// r[verify workspace.inheritance]
#[test]
fn local_drag_wins_over_template_drag_history() {
    let dir = fixture();
    let mut p = Project::open(dir.path()).unwrap();
    p.switch("@gateway").unwrap();
    p.layout.places.insert("pool".into(), pt(250., 130.));
    p.layout.priority.insert("pool".into(), [20, 20]);
    p.switch("review").unwrap();
    let pos = pt(60., 120.);
    p.layout
        .set_position("proxy-a.auth".into(), pt(24., 100.), pos);
    let s = Layered.arrange(&p.model, &p.resolved());
    assert_eq!(s.local("proxy-a.auth"), pos);
    assert_eq!(s.local("proxy-b.pool"), pt(250., 130.));
    assert_eq!(p.layout.priority["proxy-a.auth"], [1, 1]);
}

// r[verify workspace.save]
// r[verify workspace.dirty]
#[test]
fn new_rule_and_override_need_a_loadable_save() {
    let dir = fixture();
    let mut p = Project::open(dir.path()).unwrap();
    p.switch("@authentication").unwrap();
    p.layout.rules.insert(
        "lock".into(),
        Rule {
            kind: Relation::Pin,
            a: "cache".into(),
            b: "cache".into(),
            pin: pt(50., 110.),
            gap: 0,
            weight: Weight::Required,
            disabled: false,
        },
    );
    p.switch("overview").unwrap();
    assert!(p.layout.expanded.is_empty());
    assert!(p.dirty_instances()["proxy-a"].contains("authentication"));
    assert!(p.dirty_instances()["proxy-b"].contains("authentication"));
    p.layout.change(
        "proxy-a.auth.lock",
        Patch {
            disabled: Some(true),
            ..Default::default()
        },
    );
    let path = dir.path().join("overview.kdl");
    let before = fs::read(&path).unwrap();
    assert!(p.save().is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(p.is_dirty("overview") && p.is_dirty("@authentication"));
    p.save_all().unwrap();
    let mut reopened = Project::open(dir.path()).unwrap();
    reopened.switch("overview").unwrap();
    let rules = reopened.layout.effective();
    assert!(rules["proxy-a.auth.lock"].disabled);
    assert!(!rules["proxy-b.auth.lock"].disabled);
}

// r[verify workspace.inheritance]
#[test]
fn template_port_and_guide_are_scoped_to_each_instance() {
    let dir = fixture();
    let file = dir.path().join("system.kdl");
    let model = fs::read_to_string(&file)
        .unwrap()
        .replace("    edge open", "    component audit\n    edge open");
    fs::write(file, model).unwrap();
    let mut p = Project::open(dir.path()).unwrap();
    p.switch("@gateway").unwrap();
    let mut port = Port {
        node: "pool".into(),
        name: "open".into(),
        output: false,
    };
    p.layout.anchors.insert(port.clone(), 0.25);
    p.layout.routes.insert(
        "open".into(),
        Guide {
            side: Side::Above,
            obstacle: "audit".into(),
            gap: 16,
        },
    );
    p.switch("review").unwrap();
    port.node = "proxy-a.pool".into();
    p.layout.anchors.insert(port.clone(), 0.75);
    let resolved = p.resolved();
    assert_eq!(resolved.anchors[&port], 0.75);
    port.node = "proxy-b.pool".into();
    assert_eq!(resolved.anchors[&port], 0.25);
    assert_eq!(resolved.routes["proxy-a.open"].obstacle, "proxy-a.audit");
    assert_eq!(resolved.routes["proxy-b.open"].obstacle, "proxy-b.audit");
    p.save_all().unwrap();
    let reopened = Project::open(dir.path()).unwrap();
    assert_eq!(reopened.resolved(), resolved);
}

// r[verify workspace.history.references]
// r[verify workspace.inheritance]
#[test]
fn removing_a_template_rule_checks_inactive_override_consumers() {
    let d = fixture();
    let mut p = Project::open(d.path()).unwrap();
    p.switch("@gateway").unwrap();
    let err = p
        .edit_layout(|l| {
            l.rules.remove("outbound");
        })
        .unwrap_err();
    assert!(format!("{err:#}").contains("review"));
    assert!(p.layout.rules.contains_key("outbound"));
    assert!(!p.dirty());
    p.edit_layout(|l| {
        l.rules.insert("extra".into(), l.rules["outbound"].clone());
    })
    .unwrap();
    p.switch("overview").unwrap();
    p.edit_layout(|l| {
        l.change(
            "proxy-a.extra",
            Patch {
                gap: Some(80),
                ..Default::default()
            },
        )
    })
    .unwrap();
    p.save_all().unwrap();
    p.switch("@gateway").unwrap();
    let err = p.step_history(Direction::Undo).unwrap_err();
    assert!(format!("{err:#}").contains("proxy-a.extra"));
    assert!(!p.dirty());
    assert_eq!(p.history_len(Direction::Undo), 1);
    p.switch("overview").unwrap();
    p.step_history(Direction::Undo).unwrap();
    p.switch("@gateway").unwrap();
    p.step_history(Direction::Undo).unwrap();
    assert!(p.save().is_err());
    p.save_all().unwrap();
    assert!(!Project::open(d.path()).unwrap().dirty());
}

// r[verify layout.agent]
#[test]
fn place_visible_components_as_one_checked_action() {
    let d = fixture();
    let root = d.path();
    let file = root.join("diagram.kdl");
    let before = fs::read_to_string(&file).unwrap();
    let mut p = Project::open(root).unwrap();
    let original = p.layout.clone();
    let client = ("client".to_owned(), pt(-40., 200.));
    let db = ("db".to_owned(), pt(1240., 220.));
    let scene = p
        .place_components(&Graphlay, &[client.clone(), db.clone()])
        .unwrap();
    assert_eq!(scene.local("client"), client.1);
    assert_eq!(scene.local("db"), db.1);
    assert_eq!(fs::read_to_string(&file).unwrap(), before);
    assert_eq!(p.history_len(Direction::Undo), 1);
    p.step_history(Direction::Undo).unwrap();
    assert_eq!(p.layout, original);
    for bad in [
        client.clone(),
        ("proxy-b.auth.cache".into(), pt(1., 1.)),
        ("missing".into(), pt(1., 1.)),
        ("db".into(), pt(f32::NAN, 100.)),
        ("db".into(), pt(0., 1.5)),
        ("db".into(), pt(16_000_001., 0.)),
    ] {
        assert!(
            p.place_components(&Graphlay, &[client.clone(), bad])
                .is_err()
        );
    }
    assert!(p.edit_layout(|l| l.defaults.clear()).is_err());
    assert!(
        p.edit_layout(|l| l.rules.get_mut("stack").unwrap().gap = i32::MAX)
            .is_err()
    );
    assert_eq!(p.layout, original);
    assert!(!p.dirty());
    p.step_history(Direction::Redo).unwrap();
    p.save().unwrap();
    assert_eq!(
        fs::read_to_string(file).unwrap(),
        before
            .replace("0 160", "-40 200")
            .replace("870 180", "1240 220")
    );
    assert_eq!(Project::open(root).unwrap().layout, p.layout);
}

// r[verify authoring.diff]
#[test]
fn priority_properties_preserve_trailing_comments_and_crlf() {
    let dir = fixture();
    let path = dir.path().join("diagram.kdl");
    let input = fs::read_to_string(&path)
        .unwrap()
        .replace("270 80", "270 80   // keep this")
        .replace('\n', "\r\n");
    fs::write(&path, &input).unwrap();
    let mut p = Project::open(dir.path()).unwrap();
    p.place_components(&Graphlay, &[("proxy-a".into(), pt(300., 120.))])
        .unwrap();
    p.save().unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        input.replace("270 80", "300 120 priority-x=1 priority-y=1")
    );
    p.step_history(Direction::Undo).unwrap();
    p.save().unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), input);
}

// r[verify workspace.save]
#[test]
fn malformed_direct_layout_mutation_returns_an_error_without_touching_disk() {
    let dir = fixture();
    let mut p = Project::open(dir.path()).unwrap();
    let file = dir.path().join("diagram.kdl");
    let original = fs::read(&file).unwrap();
    p.layout
        .overrides
        .insert("unscoped".into(), Patch::default());
    let err = p.save_all().unwrap_err();
    assert!(err.to_string().contains("instance.constraint"));
    p.layout.overrides.remove("unscoped");
    p.layout.places.insert("db".into(), pt(f32::INFINITY, 0.));
    assert!(p.save().is_err());
    assert_eq!(fs::read(file).unwrap(), original);
}
