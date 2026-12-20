use nuanced_core::{Graphlay, Layered, LayoutEngine, LinkId, migration::Change::*};
use nuanced_kdl::Project;
use std::fs;

// r[verify migration.diff]
// r[verify migration.visibility]
// r[verify migration.stability]
#[test]
fn websocket_bridge_is_retired_and_socket_retargeted() {
    let project = Project::open("../../example/neon/format").unwrap();
    assert_eq!(project.migration_names(), ["websocket"]);
    let m = project.migration("websocket").unwrap();
    let [a, b] = m.checkpoints.as_slice() else {
        panic!()
    };
    let diff = a.compare(b);
    assert_eq!(
        (diff.from.as_str(), diff.to.as_str()),
        ("bridge", "integrated")
    );
    assert_eq!(diff.nodes.len(), 2);
    assert_eq!(diff.nodes["proxy"], Modified);
    assert_eq!(diff.nodes["bridge"], Removed);
    assert_eq!(diff.links.len(), 2);
    assert_eq!(diff.links[&LinkId::Edge("socket".into())], Modified);
    assert_eq!(diff.links[&LinkId::Edge("forward".into())], Removed);
    assert_eq!(b.compare(a).nodes["bridge"], Added);
    for engine in [&Layered as &dyn LayoutEngine, &Graphlay] {
        let plan = m.plan(engine);
        let first = &plan.frames[0];
        let last = &plan.frames[1];
        assert_eq!(first.routes.links.len(), 2);
        assert_eq!(last.routes.links.len(), 1);
        assert!(!last.scene.boxes.contains_key("bridge"));
        for id in ["driver", "proxy"] {
            assert_eq!(first.scene.boxes[id], last.scene.boxes[id]);
        }
    }
    assert!(!project.dirty());
}

// r[verify migration.layout]
// r[verify migration.state]
#[test]
fn reserve_transient_nested_components_and_show_state_only_changes() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("study.kdl"),
        r#"nuanced draft-1
component active
layout view
migration drain {
    checkpoint ready {
        component group { component node { attributes accepting=#true } }
    }
    checkpoint draining {
        component group { component node { attributes accepting=#false } }
    }
    checkpoint transfer {
        component group {
            component node { attributes accepting=#false }
            component temp
        }
    }
    checkpoint done {
        component group { component node { attributes accepting=#true } }
    }
}
"#,
    )
    .unwrap();
    let p = Project::open(dir.path()).unwrap();
    let m = p.migration("drain").unwrap();
    let c = &m.checkpoints;
    let diff = c[0].compare(&c[1]);
    assert_eq!(diff.nodes.len(), 1);
    assert_eq!(diff.nodes["group.node"], Modified);
    assert!(diff.links.is_empty());
    assert!(c[0].compare(&c[3]).nodes.is_empty());
    let plan = m.plan(&Layered);
    let group = plan.frames[2].scene.boxes["group"];
    for (i, stage) in plan.frames.iter().enumerate() {
        assert_eq!(stage.scene.boxes["group"], group);
        assert_eq!(stage.scene.boxes.contains_key("group.temp"), i == 2);
        assert!(!stage.scene.boxes.contains_key("active"));
    }
}

// r[verify migration.checkpoints]
#[test]
fn capture_live_template_instances_without_saving_or_rewriting_earlier_snapshots() {
    use nuanced_core::{Direction, ModelEdit};
    let d = tempfile::tempdir().unwrap();
    for e in fs::read_dir("../../example/neon/format").unwrap() {
        let e = e.unwrap();
        if e.path().extension().is_some_and(|v| v == "kdl") {
            fs::copy(e.path(), d.path().join(e.file_name())).unwrap();
        }
    }
    let mut p = Project::open(d.path()).unwrap();
    let path = p.record_checkpoint("rollout", "before").unwrap();
    let before = fs::read_to_string(&path).unwrap();
    assert!(!before.contains("template="));
    assert!(before.contains("inst_01h2xcejqtf2nbrexx3vqjhp41"));
    assert!(p.record_checkpoint("rollout", "before").is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), before);
    p.switch("@proxy").unwrap();
    p.edit_model(ModelEdit::Label {
        component: "access".into(),
        label: "New auth".into(),
    })
    .unwrap();
    p.switch("connections").unwrap();
    p.record_checkpoint("rollout", "after").unwrap();
    assert!(p.dirty());
    assert!(
        fs::read_to_string(&path)
            .unwrap()
            .starts_with(before.strip_suffix("}\n").unwrap())
    );
    p.switch("@proxy").unwrap();
    p.step_history(Direction::Undo).unwrap();
    p.save_all().unwrap();
    let reopened = Project::open(d.path()).unwrap();
    let m = reopened.migration("rollout").unwrap();
    assert_eq!(m.checkpoints.len(), 2);
    assert_eq!(
        m.checkpoints[0].model.nodes["proxy-a.access"].label,
        "Authentication"
    );
    assert_eq!(
        m.checkpoints[1].model.nodes["proxy-a.access"].label,
        "New auth"
    );
    assert_eq!(m.checkpoints[0].compare(&m.checkpoints[1]).nodes.len(), 2);
    assert_eq!(
        reopened.model.nodes["proxy-a.access"].label,
        "Authentication"
    );
}

#[test]
fn capture_in_a_shared_file_preserves_crlf_and_layout_history() {
    use nuanced_core::{Direction, pt};
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("service.kdl");
    let first = "nuanced draft-1\r\nmodel service { component server }\r\nlayout view model=service\r\nmigration update model=service {\r\n    checkpoint a { component old } // preserve\r\n}\r\n";
    fs::write(&path, first).unwrap();
    let mut p = Project::open(d.path()).unwrap();
    p.edit_layout(|l| {
        l.places.insert("server".into(), pt(10., 20.));
    })
    .unwrap();
    p.save().unwrap();
    p.record_checkpoint("update", "b").unwrap();
    p.step_history(Direction::Undo).unwrap();
    p.save().unwrap();
    let expected = first.strip_suffix("}\r\n").unwrap().to_owned()
        + "    checkpoint b {\r\n        component server\r\n    }\r\n}\r\n";
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    assert_eq!(p.migration("update").unwrap().checkpoints.len(), 2);
}

// r[verify runbook.paths]
// r[verify runbook.history]
#[test]
fn visits_capture_failures_retries_and_rollback_without_cloning_topology() {
    let p = Project::open("../../example/operations").unwrap();
    let m = p.migration("drain").unwrap();
    assert_eq!(m.paths.len(), 6);
    let run = m.paths.iter().find(|r| r.recorded).unwrap();
    let keys = run
        .visits
        .iter()
        .map(|v| m.checkpoints[v.checkpoint].key.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        keys,
        [
            "active", "draining", "partial", "partial", "partial", "active"
        ]
    );
    assert_eq!(run.visits[3].outcome, "C unavailable");
    assert_eq!(run.visits[4].outcome, "Retry failed");
    assert_eq!(run.visits[5].outcome, "Rolled back");
    let endpoints = m
        .paths
        .iter()
        .map(|p| {
            m.checkpoints[p.visits.last().unwrap().checkpoint]
                .key
                .as_str()
        })
        .collect::<Vec<_>>();
    assert_eq!(
        endpoints,
        [
            "retired",
            "retired",
            "retired-d",
            "active",
            "partial",
            "active"
        ]
    );
    for route in &m.paths {
        for visit in &route.visits {
            let model = &m.checkpoints[visit.checkpoint].model;
            let steps = model.resolve_steps(&m.flows["read-two"]).unwrap();
            let node = &model.links[steps[0].edge].to.node;
            let expected = match m.checkpoints[visit.checkpoint].key.as_str() {
                "alternate" | "retired-d" => "d",
                "empty" | "retired" => "c",
                _ => "a",
            };
            assert_eq!(node, expected);
        }
    }
}

#[test]
fn malformed_itineraries_are_isolated_from_the_live_project() {
    let d = tempfile::tempdir().unwrap();
    for invalid in [
        "path go { visit missing }",
        "run demo",
        "run demo { step here }",
        "path go { visit here }; run go { visit here }",
    ] {
        fs::write(d.path().join("study.kdl"),format!("nuanced draft-1\ncomponent x\nlayout main\nmigration test {{ checkpoint here {{ component y }}; {invalid} }}\n")).unwrap();
        let p = Project::open(d.path()).unwrap();
        assert!(p.migration("test").is_err(), "{invalid}");
        assert!(p.model.nodes.contains_key("x"));
    }
}

// r[verify layout.routing]
#[test]
fn separate_steep_reads_from_different_router_ports() {
    let p = Project::open("../../example/operations").unwrap();
    let m = p.migration("drain").unwrap();
    let plan = m.plan(&Layered);
    let i = m
        .checkpoints
        .iter()
        .position(|c| c.key == "alternate")
        .unwrap();
    let edges = &plan.frames[i].routes.links;
    let a = &edges[0].points;
    let b = &edges[1].points;
    assert!(a[0].y < b[0].y && a[3].y < b[3].y);
    assert!(a[1].x - b[1].x >= 10.);
    assert!(a[1].x < a[3].x - 10. && b[1].x > b[0].x + 10.);
}

// r[verify migration.promotion]
#[test]
fn promotion_changes_only_the_reference_and_survives_other_edits() {
    use nuanced_core::{Direction, ModelEdit};
    let d = tempfile::tempdir().unwrap();
    for file in ["cluster.kdl", "drain.kdl"] {
        fs::copy(
            format!("../../example/operations/{file}"),
            d.path().join(file),
        )
        .unwrap();
    }
    let path = d.path().join("canonical.kdl");
    let mut p = Project::open(d.path()).unwrap();
    p.edit_model(ModelEdit::Label {
        component: "a".into(),
        label: "Working".into(),
    })
    .unwrap();
    let m = p.migration("drain").unwrap();
    let _ = m.plan(&Layered);
    assert!(p.canonical().is_none());
    for key in ["draining", "partial", "active", "missing"] {
        assert!(p.promote("drain", key).is_err());
    }
    assert!(!path.exists());
    p.promote("drain", "retired").unwrap();
    assert!(p.dirty());
    assert_eq!(p.model.nodes["a"].label, "Working");
    assert!(!p.reference_model().unwrap().nodes.contains_key("a"));
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "nuanced \"draft-1\"\ncanonical drain retired\n"
    );
    p.save_all().unwrap();
    p.step_history(Direction::Undo).unwrap();
    p.save_all().unwrap();
    let mut p = Project::open(d.path()).unwrap();
    assert_eq!(p.canonical(), Some(("drain", "retired")));
    assert!(p.model.nodes.contains_key("a"));
    p.promote("drain", "retired-d").unwrap();
    assert_eq!(p.reference_model().unwrap().links[1].to.node, "d");
    fs::write(&path, "// concurrent edit").unwrap();
    assert!(p.clear_canonical().is_err());
    assert_eq!(p.canonical(), Some(("drain", "retired-d")));
    assert_eq!(fs::read_to_string(&path).unwrap(), "// concurrent edit");
}

#[test]
fn linear_promotion_is_pinned_across_new_checkpoints() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("canonical.kdl");
    let base = "nuanced draft-1\r\ncomponent live\r\nlayout view\r\n// keep";
    fs::write(&path, base).unwrap();
    let mut p = Project::open(d.path()).unwrap();
    p.record_checkpoint("deploy", "one").unwrap();
    p.promote("deploy", "one").unwrap();
    p.record_checkpoint("deploy", "two").unwrap();
    assert_eq!(p.canonical(), Some(("deploy", "one")));
    p.promote("deploy", "two").unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        format!("{base}\r\ncanonical deploy two\r\n")
    );
    p.clear_canonical().unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), format!("{base}\r\n"));
    assert!(Project::open(d.path()).unwrap().canonical().is_none());
}

// r[verify migration.procedure]
// r[verify migration.run]
#[test]
fn separate_rehearsals_bind_roles_and_keep_their_own_snapshots() {
    let d = tempfile::tempdir().unwrap();
    for file in ["cluster.kdl", "handoff.kdl"] {
        fs::copy(
            format!("../../example/operations/{file}"),
            d.path().join(file),
        )
        .unwrap();
    }
    let mut project = Project::open(d.path()).unwrap();
    assert_eq!(
        project.roles("handoff").unwrap(),
        ["retiring", "destination"]
    );
    for ids in [&["a", "a"][..], &["router", "a"], &["q", "b"], &["a"]] {
        assert!(project.start_run("handoff", "invalid", ids).is_err());
        assert!(!d.path().join("migration-invalid.kdl").exists());
    }
    let first = project.start_run("handoff", "first", &["a", "b"]).unwrap();
    let before = fs::read(&first).unwrap();
    project.start_run("handoff", "second", &["b", "c"]).unwrap();
    assert!(project.start_run("handoff", "first", &["c", "d"]).is_err());
    assert_eq!(fs::read(first).unwrap(), before);
    assert_eq!(
        fs::read(d.path().join("handoff.kdl")).unwrap(),
        fs::read("../../example/operations/handoff.kdl").unwrap()
    );
    let saved = Project::open(d.path()).unwrap();
    assert!(saved.issues().is_empty());
    for (key, from, to) in [("first", "a", "b"), ("second", "b", "c")] {
        let m = saved.migration(key).unwrap();
        assert_eq!(m.paths.len(), 2);
        let stages = &m.checkpoints;
        assert_eq!(stages[0].model.links[0].to.node, from);
        assert_eq!(stages[1].model.links[0].to.node, to);
        assert_eq!(
            stages[0].model.nodes[from].label,
            project.model.nodes[from].label
        );
        assert_eq!(stages[1].compare(&stages[2]).nodes[from], Removed);
    }
}

// r[verify runbook.history]
#[test]
fn recording_retries_and_rollback_preserves_linear_targets() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("test.kdl");
    fs::write(&file,"nuanced draft-1\ncomponent x\nmigration demo {checkpoint start {component x}; checkpoint end {component y}}\n").unwrap();
    let mut p = Project::open(d.path()).unwrap();
    for (key, outcome) in [
        ("start", ""),
        ("start", "failed twice"),
        ("end", "success"),
        ("start", "rolled back"),
    ] {
        p.record_visit("demo", "actual", key, outcome).unwrap();
    }
    p.record_visit("demo", "other", "start", "new attempt")
        .unwrap();
    assert!(p.record_visit("demo", "actual", "missing", "oops").is_err());
    let m = Project::open(d.path()).unwrap().migration("demo").unwrap();
    assert!(m.checkpoints[1].target);
    assert!(!m.paths[0].recorded);
    assert_eq!(m.paths[1].visits.len(), 4);
    assert_eq!(m.paths[1].visits[1].outcome, "failed twice");
    assert_eq!(m.paths[1].visits[3].checkpoint, 0);
    assert_eq!(m.paths[2].visits.len(), 1);
}
