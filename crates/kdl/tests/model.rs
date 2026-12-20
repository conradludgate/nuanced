use nuanced_core::pt;
use nuanced_kdl::{ModelEdit::*, Project};
use std::fs;

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for file in fs::read_dir("../../example/reactive").unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), dir.path().join(file.file_name())).unwrap();
    }
    dir
}

fn add(name: &str) -> nuanced_kdl::ModelEdit {
    Add {
        key: name.into(),
        template: None,
    }
}

// r[verify model.views]
// r[verify model.edit]
// r[verify authoring.graphical]
#[test]
fn edits_follow_model_bindings_and_keep_layout_bytes() {
    let d = fixture();
    let root = d.path();
    fs::write(
        root.join("other.kdl"),
        "nuanced draft-1\nmodel staging { component client }\nlayout stage model=staging\n",
    )
    .unwrap();
    let file = root.join("system.kdl");
    let original = fs::read_to_string(&file).unwrap();
    let view = root.join("diagram.kdl");
    let layout = fs::read(&view).unwrap();
    let mut p = Project::open(root).unwrap();
    assert_eq!(p.model_name(), "region");
    p.edit_model(add("audit")).unwrap();
    assert!(p.edit_model(add("audit")).is_err());
    p.edit_model(Port {
        component: "audit".into(),
        name: "write".into(),
        output: false,
    })
    .unwrap();
    let edge = Connect {
        key: "events".into(),
        from: "client.events".into(),
        to: "audit.write".into(),
    };
    assert!(p.edit_model(edge.clone()).is_err());
    p.edit_model(Port {
        component: "client".into(),
        name: "events".into(),
        output: true,
    })
    .unwrap();
    p.edit_model(edge).unwrap();
    p.edit_model(Label {
        component: "audit".into(),
        label: "Audit log".into(),
    })
    .unwrap();
    p.edit_model(Add {
        key: "third".into(),
        template: Some("gateway".into()),
    })
    .unwrap();
    p.switch("overview").unwrap();
    assert_eq!(p.model.nodes["audit"].label, "Audit log");
    assert!(p.model.nodes.contains_key("third.auth.cache"));
    assert!(!p.is_dirty("overview"));
    assert!(
        p.model
            .links
            .iter()
            .any(|e| e.name == "events" && e.to.node == "audit")
    );
    p.switch("stage").unwrap();
    assert!(!p.model.nodes.contains_key("audit"));
    assert_eq!(fs::read_to_string(&file).unwrap(), original);
    p.switch("review").unwrap();
    p.save().unwrap();
    assert_eq!(fs::read(&view).unwrap(), layout);
    let saved = fs::read_to_string(&file).unwrap();
    assert!(
        saved.contains("component audit \"Audit log\" {\n        in write\n    }"),
        "{saved}"
    );
    let mut reopened = Project::open(root).unwrap();
    reopened.switch("overview").unwrap();
    assert_eq!(reopened.model.nodes["audit"].inputs, ["write"]);
    reopened.save_all().unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), saved);
}

// r[verify model.fork]
// r[verify model.template.edit]
// r[verify authoring.diff]
#[test]
fn fork_snapshots_defaults_and_retargets_only_the_selected_declaration() {
    let d = fixture();
    let root = d.path();
    let file = root.join("system.kdl");
    let original = fs::read_to_string(&file).unwrap().replace(
        "B\" template=gateway",
        "B\" template=gateway id=keep // retain",
    );
    fs::write(&file, &original).unwrap();
    let mut p = Project::open(root).unwrap();
    p.switch("@gateway").unwrap();
    p.edit_model(add("metrics")).unwrap();
    p.layout.places.insert("metrics".into(), pt(70., 190.));
    p.switch("review").unwrap();
    for id in ["proxy-a.metrics", "proxy-b.metrics"] {
        assert!(p.model.nodes.contains_key(id));
        assert_eq!(p.resolved().places[id], pt(70., 190.));
    }
    let fork = Fork {
        component: "proxy-b".into(),
        template: "gateway-v2".into(),
    };
    p.edit_model(fork.clone()).unwrap();
    assert_eq!(
        p.model.nodes["proxy-b"].persistent_id.as_deref(),
        Some("keep")
    );
    assert_eq!(p.layout.effective()["proxy-b.outbound"].gap, 64);
    assert!(p.edit_model(fork.clone()).is_err());
    p.undo_model(&fork).unwrap();
    assert!(!p.names().contains(&"@gateway-v2".into()));
    p.edit_model(fork).unwrap();
    p.save().unwrap();
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        original.replace("B\" template=gateway", "B\" template=gateway-v2")
    );
    assert!(p.is_dirty("@gateway"));
    p.switch("@gateway-v2").unwrap();
    p.edit_model(add("local")).unwrap();
    p.switch("overview").unwrap();
    assert!(p.model.nodes.contains_key("proxy-b.local"));
    assert!(!p.model.nodes.contains_key("proxy-a.local"));
    assert_eq!(
        p.model.nodes["proxy-b.auth"].template.as_deref(),
        Some("authentication")
    );
    p.save_all().unwrap();
    let p = Project::open(root).unwrap();
    assert!(p.model.nodes.contains_key("proxy-b.metrics"));
    assert!(p.model.nodes.contains_key("proxy-a.metrics"));
    assert_eq!(p.resolved().places["proxy-b.metrics"], pt(70., 190.));
    assert_eq!(
        p.model.nodes["proxy-a"].template.as_deref(),
        Some("gateway")
    );
    assert!(
        p.model
            .links
            .iter()
            .any(|e| e.name == "direct" && e.from.node == "proxy-b")
    );
}

// r[verify model.template.edit]
#[test]
fn recursive_edits_and_external_changes_are_atomic() {
    let d = fixture();
    let mut p = Project::open(d.path()).unwrap();
    p.switch("@authentication").unwrap();
    assert!(
        p.edit_model(Add {
            key: "loop".into(),
            template: Some("gateway".into())
        })
        .is_err()
    );
    assert!(!p.dirty());
    p.edit_model(add("validator")).unwrap();
    p.switch("review").unwrap();
    assert!(p.dirty_instances()["proxy-b"].contains("authentication"));
    assert!(p.model.nodes.contains_key("proxy-a.auth.validator"));
    let file = d.path().join("system.kdl");
    fs::write(&file, "// concurrent edit").unwrap();
    assert!(p.save_all().is_err());
    assert!(p.dirty());
    assert_eq!(fs::read_to_string(&file).unwrap(), "// concurrent edit");
}

// r[verify model.edit]
#[test]
fn template_interface_and_wiring() {
    let dir = fixture();
    let mut p = Project::open(dir.path()).unwrap();
    p.switch("@gateway").unwrap();
    p.edit_model(Port {
        component: "self".into(),
        name: "probe".into(),
        output: false,
    })
    .unwrap();
    p.edit_model(Wire {
        from: "self.probe".into(),
        to: "pool.open".into(),
    })
    .unwrap();
    p.switch("review").unwrap();
    p.edit_model(Connect {
        key: "probe".into(),
        from: "client.a".into(),
        to: "proxy-a.probe".into(),
    })
    .unwrap();
    assert!(p.save().is_err());
    p.save_all().unwrap();
    let p = Project::open(dir.path()).unwrap();
    assert!(p.model.links.iter().any(|link| link.from.node == "proxy-b"
        && link.from.name == "probe"
        && link.to.node == "proxy-b.pool"));
}

// r[verify model.fork]
#[test]
fn fork_keeps_parent_identity_and_does_not_duplicate_child_ids() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("model.kdl");
    fs::write(&file,"nuanced draft-1\ntemplate t id=original { component a id=child }\ncomponent main template=t id=parent\n").unwrap();
    let mut p = Project::open(d.path()).unwrap();
    p.edit_model(Fork {
        component: "main".into(),
        template: "other".into(),
    })
    .unwrap();
    p.edit_model(Label {
        component: "main".into(),
        label: "Primary".into(),
    })
    .unwrap();
    p.save().unwrap();
    let p = Project::open(d.path()).unwrap();
    assert_eq!(p.model.nodes["main"].label, "Primary");
    assert_eq!(
        p.model.nodes["main"].persistent_id.as_deref(),
        Some("parent")
    );
    assert!(p.model.nodes["main.a"].persistent_id.is_none());
    assert_eq!(
        fs::read_to_string(d.path().join("other.template.kdl")).unwrap(),
        "nuanced \"draft-1\"\ntemplate other { component a }\n"
    );
}

// r[verify layout.routing]
#[test]
fn return_lane_and_shared_output_leave_room_for_arrows() {
    use nuanced_core::{Graphlay, Layered, LayoutEngine};
    let dir = fixture();
    let mut p = Project::open(dir.path()).unwrap();
    p.edit_model(Fork {
        component: "proxy-b".into(),
        template: "green".into(),
    })
    .unwrap();
    p.switch("@green").unwrap();
    p.edit_model(add("metrics")).unwrap();
    p.edit_model(Port {
        component: "metrics".into(),
        name: "sample".into(),
        output: false,
    })
    .unwrap();
    p.edit_model(Connect {
        key: "observe".into(),
        from: "pool.session".into(),
        to: "metrics.sample".into(),
    })
    .unwrap();
    p.switch("review").unwrap();
    let m = &p.model;
    let ack = m.links.iter().find(|e| e.name == "ack").unwrap();
    let observe = m
        .links
        .iter()
        .find(|e| e.name == "proxy-b.observe")
        .unwrap();
    let exit = m
        .links
        .iter()
        .find(|e| e.from == observe.from && e.to.node == "proxy-b")
        .unwrap();
    for engine in [&Layered as &dyn LayoutEngine, &Graphlay] {
        let mut layout = p.resolved();
        let scene = engine.arrange(m, &layout);
        let path = scene.route(m, ack);
        let [start, out, right, left, input, end] = path.as_slice() else {
            panic!("{path:?}")
        };
        assert!(out.x - start.x >= 24. && end.x - input.x >= 24.);
        assert_eq!(right.y, left.y);
        assert!(right.y <= scene.bounds().pos.y - 24.);
        let bounds = scene.routed_bounds(m);
        assert!(path.iter().all(|p| bounds.contains(*p)));
        let wire = scene.route(m, exit);
        let metrics = scene.route(m, observe);
        assert_eq!(wire[0], metrics[0]);
        assert!(
            metrics.last().unwrap().x - metrics[0].x >= 55.,
            "{metrics:?}"
        );
        if metrics.len() == 2 {
            assert!(wire[1].x > metrics[0].x + 12.);
            assert!(wire[1].x < metrics[1].x - 20.);
        }
        let placed = scene.local("proxy-b.pool") + pt(152., 0.);
        layout.places.insert("proxy-b.metrics".into(), placed);
        let manual = engine.arrange(m, &layout);
        assert_eq!(manual.local("proxy-b.metrics"), placed);
    }
}

// r[verify workspace.incremental]
#[test]
fn edits_preserve_fragment_order_and_unrelated_allocations() {
    use std::sync::Arc;
    let dir = fixture();
    let fragment = dir.path().join("z-region.kdl");
    fs::write(
        &fragment,
        "nuanced draft-1\nmodel region { component last }\n",
    )
    .unwrap();
    let mut p = Project::open(dir.path()).unwrap();
    p.switch("@authentication").unwrap();
    let other = p.model.clone();
    p.switch("review").unwrap();
    let old = p.model.clone();
    p.edit_model(add("append")).unwrap();
    let updated = p.model.clone();
    assert_eq!(updated.nodes[""].children.last().unwrap(), "append");
    assert!(!Arc::ptr_eq(&old, &updated));
    p.switch("overview").unwrap();
    assert!(Arc::ptr_eq(&updated, &p.model));
    p.switch("@authentication").unwrap();
    assert!(Arc::ptr_eq(&other, &p.model));
    p.save_all().unwrap();
    assert_eq!(Project::open(dir.path()).unwrap().model, updated);
}

// r[verify workspace.history.persistence]
#[test]
fn saved_model_and_layout_reversals_round_trip_byte_for_byte() {
    use nuanced_core::Direction::*;
    let d = fixture();
    let file = d.path().join("system.kdl");
    let layout = d.path().join("diagram.kdl");
    let bytes = || (fs::read(&file).unwrap(), fs::read(&layout).unwrap());
    let original = bytes();
    let mut p = Project::open(d.path()).unwrap();
    p.switch("review").unwrap();
    p.edit_model(add("metrics")).unwrap();
    p.edit_layout(|l| {
        l.places.insert("metrics".into(), pt(13., 14.));
    })
    .unwrap();
    p.save().unwrap();
    let saved = bytes();
    assert_ne!(original, saved);
    assert!(!p.dirty());
    for _ in 0..2 {
        assert!(p.step_history(Undo).unwrap());
    }
    assert!(p.dirty());
    p.save_all().unwrap();
    assert_eq!(bytes(), original);
    for _ in 0..2 {
        assert!(p.step_history(Redo).unwrap());
    }
    p.save().unwrap();
    assert_eq!(bytes(), saved);
    p.step_history(Undo).unwrap();
    p.step_history(Redo).unwrap();
    assert!(!p.dirty());
}

// r[verify workspace.history.references]
#[test]
fn saving_one_view_keeps_other_edits_and_undo_dependencies() {
    use nuanced_core::Direction::*;
    let d = fixture();
    let mut p = Project::open(d.path()).unwrap();
    p.switch("review").unwrap();
    p.edit_model(add("queue")).unwrap();
    p.switch("overview").unwrap();
    p.edit_model(add("events")).unwrap();
    p.save().unwrap();
    let disk = Project::open(d.path()).unwrap();
    assert!(disk.model.nodes.contains_key("events"));
    assert!(!disk.model.nodes.contains_key("queue"));
    p.edit_layout(|l| {
        l.places.insert("queue".into(), pt(100., 20.));
    })
    .unwrap();
    p.switch("review").unwrap();
    assert!(p.step_history(Undo).is_err());
    assert_eq!(p.history_len(Undo), 1);
    p.switch("overview").unwrap();
    p.step_history(Undo).unwrap();
    assert!(!p.is_dirty("overview"));
    p.switch("review").unwrap();
    p.step_history(Undo).unwrap();
    assert!(!p.dirty());
    p.step_history(Redo).unwrap();
    p.save().unwrap();
    p.switch("overview").unwrap();
    p.step_history(Redo).unwrap();
    p.save().unwrap();
    assert!(!p.dirty());
}

#[test]
fn fork_redo_uses_original_snapshot_and_checks_disk_before_removal() {
    use nuanced_core::Direction::*;
    let d = fixture();
    let mut p = Project::open(d.path()).unwrap();
    p.switch("review").unwrap();
    p.edit_model(Fork {
        component: "proxy-b".into(),
        template: "private".into(),
    })
    .unwrap();
    p.save().unwrap();
    let path = d.path().join("private.template.kdl");
    let original = fs::read(&path).unwrap();
    p.step_history(Undo).unwrap();
    fs::write(&path, "// external change").unwrap();
    assert!(p.save().is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "// external change");
    fs::write(&path, &original).unwrap();
    p.save().unwrap();
    assert!(!path.exists());
    assert!(!d.path().join("private.layout.kdl").exists());
    p.switch("@gateway").unwrap();
    p.edit_model(add("new")).unwrap();
    p.switch("review").unwrap();
    p.step_history(Redo).unwrap();
    assert!(p.model.nodes.contains_key("proxy-a.new"));
    assert!(!p.model.nodes.contains_key("proxy-b.new"));
    p.save_all().unwrap();
    assert_eq!(fs::read(path).unwrap(), original);
    assert!(!p.dirty());
}

// r[verify workspace.history.persistence]
// r[verify workspace.save]
#[test]
fn repeated_labels_keep_each_tabs_saved_revision_and_undo_steps() {
    use nuanced_core::Direction::*;
    let d = fixture();
    let mut p = Project::open(d.path()).unwrap();
    let rename = |s: &str| Label {
        component: "client".into(),
        label: s.into(),
    };
    let disk = || {
        Project::open(d.path()).unwrap().model.nodes["client"]
            .label
            .clone()
    };
    p.switch("review").unwrap();
    for name in ["Reader", "Proxy caller", "Backend"] {
        p.edit_model(rename(name)).unwrap();
    }
    p.switch("overview").unwrap();
    p.edit_model(rename("Frontend")).unwrap();
    p.switch("review").unwrap();
    p.save().unwrap();
    assert_eq!(disk(), "Backend");
    assert_eq!(p.model.nodes["client"].label, "Frontend");
    assert!(p.is_dirty("overview"));
    p.step_history(Undo).unwrap();
    p.save().unwrap();
    assert_eq!(disk(), "Proxy caller");
    p.switch("overview").unwrap();
    p.step_history(Undo).unwrap();
    assert_eq!(p.model.nodes["client"].label, "Proxy caller");
    assert!(!p.dirty());
    p.step_history(Redo).unwrap();
    p.save().unwrap();
    assert_eq!(disk(), "Frontend");
    p.step_history(Undo).unwrap();
    p.switch("review").unwrap();
    p.step_history(Undo).unwrap();
    p.save_all().unwrap();
    assert_eq!(disk(), "Reader");
}

// r[verify authoring.diff]
// r[verify workspace.history.persistence]
#[test]
fn batched_additions_keep_format_and_individual_undo() {
    use nuanced_core::Direction::*;
    for src in [
        "nuanced draft-1\r\nmodel m { component app }\r\n",
        "nuanced draft-1\r\nmodel m {\r\n    component app\r\n}\r\n",
        "nuanced draft-1\r\ncomponent app\r\n",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("model.kdl");
        fs::write(&file, src).unwrap();
        let mut p = Project::open(dir.path()).unwrap();
        p.edit_model(add("a")).unwrap();
        p.edit_model(add("b")).unwrap();
        for name in ["inbound", "metrics"] {
            p.edit_model(Port {
                component: "a".into(),
                name: name.into(),
                output: false,
            })
            .unwrap();
        }
        p.save().unwrap();
        let saved = fs::read_to_string(&file).unwrap();
        assert!(!saved.replace("\r\n", "").contains('\n'));
        let m = Project::open(dir.path()).unwrap().model;
        assert_eq!(m.nodes[""].children, ["app", "a", "b"]);
        assert_eq!(m.nodes["a"].inputs, ["inbound", "metrics"]);
        p.step_history(Undo).unwrap();
        p.save().unwrap();
        assert_eq!(
            Project::open(dir.path()).unwrap().model.nodes["a"].inputs,
            ["inbound"]
        );
        for _ in 0..3 {
            p.step_history(Undo).unwrap();
        }
        p.save_all().unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), src);
    }
}

// r[verify component.definition]
#[test]
fn template_references_allow_local_attributes_but_never_silently_drop_structure() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("sample.kdl");
    let text = "nuanced draft-1\ntemplate service { in query }\ncomponent a template=service { attributes shard=alpha accepting=#false }\n";
    std::fs::write(&path, text).unwrap();
    let p = Project::open(d.path()).unwrap();
    assert_eq!(p.model.nodes["a"].attributes["shard"], "alpha");
    assert_eq!(p.model.nodes["a"].attributes["accepting"], "#false");
    for invalid in ["component hidden", "in event", "attributes shard=a shard=b"] {
        std::fs::write(
            &path,
            text.replace("attributes shard=alpha accepting=#false", invalid),
        )
        .unwrap();
        assert!(Project::open(d.path()).is_err());
    }
}

// r[verify component.metadata]
// r[verify flow.conditions]
#[test]
fn attribute_edits_preserve_owners_types_comments_and_identity() {
    use nuanced_core::Direction::*;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("system.kdl");
    let source = r#"nuanced draft-1
template proxy {
    in request
    example rejected { when enabled; enter request; stop rejected }
}
component caller { out send }
component a template=proxy id=inst_test {
    attributes shard=red enabled=#false // retain
}
edge call caller.send a.request
layout one
layout two
"#;
    fs::write(&path, source).unwrap();
    let mut p = Project::open(dir.path()).unwrap();
    let edit = |key: &str, value: Option<&str>| Attribute {
        component: "a".into(),
        key: key.into(),
        value: value.map(str::to_owned),
    };
    assert!(p.flow("a.rejected").is_err());
    for value in ["#true extra", "1 { child }", "", "foo=bar"] {
        assert!(p.edit_model(edit("enabled", Some(value))).is_err());
    }
    assert!(!p.dirty());
    p.edit_model(edit("enabled", Some("#true"))).unwrap();
    assert!(p.flow("a.rejected").is_ok());
    p.switch("two").unwrap();
    assert_eq!(p.model.nodes["a"].attributes["enabled"], "#true");
    p.switch("one").unwrap();
    p.save().unwrap();
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        source.replace("#false", "#true")
    );
    p.edit_model(edit("slack", Some("\"#team proxy\"")))
        .unwrap();
    p.edit_model(edit("shard", None)).unwrap();
    p.save().unwrap();
    let after = Project::open(dir.path()).unwrap();
    assert_eq!(
        after.model.nodes["a"].persistent_id.as_deref(),
        Some("inst_test")
    );
    assert_eq!(
        after.model.nodes["a"].attributes["slack"],
        "\"#team proxy\""
    );
    assert!(!after.model.nodes["a"].attributes.contains_key("shard"));
    for _ in 0..3 {
        assert!(p.step_history(Undo).unwrap());
    }
    p.save().unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}

#[test]
fn add_and_clear_the_only_attribute() {
    let d = fixture();
    let mut p = Project::open(d.path()).unwrap();
    for value in [Some("42".into()), None] {
        p.edit_model(Attribute {
            component: "proxy-a".into(),
            key: "weight".into(),
            value,
        })
        .unwrap();
        p.save().unwrap();
        let after = Project::open(d.path()).unwrap();
        assert_eq!(
            after.model.nodes["proxy-a"].attributes,
            p.model.nodes["proxy-a"].attributes
        );
    }
}

// r[verify model.reconnect]
// r[verify model.remove]
#[test]
fn reconnect_and_remove_keep_files_and_undo_stable() {
    use nuanced_core::Direction::*;
    let d = tempfile::tempdir().unwrap();
    let source = r#"nuanced draft-1
model region {
    component caller { out send }
    component a { in receive }
    edge request "caller.send" a.receive // keep on rewire
}
"#;
    let file = d.path().join("first.kdl");
    let other = d.path().join("second.kdl");
    fs::write(&file, source).unwrap();
    let second = "nuanced draft-1\nmodel region { component b { in receive } }\nlayout one model=region\nlayout two model=region\n";
    fs::write(&other, second).unwrap();
    let mut p = Project::open(d.path()).unwrap();
    let rewire = |to: &str| Reconnect {
        key: "request".into(),
        from: "caller.send".into(),
        to: to.into(),
    };
    let remove = || Remove {
        component: "a".into(),
    };
    assert!(p.edit_model(remove()).is_err());
    assert!(p.edit_model(rewire("caller.send")).is_err());
    assert!(!p.dirty());
    p.edit_model(rewire("b.receive")).unwrap();
    p.switch("two").unwrap();
    assert_eq!(p.model.links[0].to.node, "b");
    p.switch("one").unwrap();
    p.save().unwrap();
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        source.replace("a.receive", "b.receive")
    );
    p.edit_model(remove()).unwrap();
    p.edit_model(Disconnect {
        key: "request".into(),
    })
    .unwrap();
    p.save().unwrap();
    let reopened = Project::open(d.path()).unwrap();
    assert!(!reopened.model.nodes.contains_key("a"));
    assert!(reopened.model.links.is_empty());
    for _ in 0..3 {
        p.step_history(Undo).unwrap();
    }
    p.save().unwrap();
    assert_eq!(fs::read_to_string(file).unwrap(), source);
    assert_eq!(fs::read_to_string(other).unwrap(), second);
}

// r[verify model.remove]
#[test]
fn reject_deletion_with_a_reference_in_an_unopened_view() {
    let d = tempfile::tempdir().unwrap();
    let source = "nuanced draft-1\ncomponent caller { out a }\ncomponent receiver { in a }\ncomponent idle\nedge send caller.a receiver.a\nlayout one\nlayout two { hide-edge send; place idle 10 20 }\n";
    fs::write(d.path().join("system.kdl"), source).unwrap();
    let mut p = Project::open(d.path()).unwrap();
    for change in [
        Disconnect { key: "send".into() },
        Remove {
            component: "idle".into(),
        },
    ] {
        let err = p.edit_model(change).unwrap_err();
        assert!(format!("{err:#}").contains("Layout two"), "{err:#}");
    }
    assert!(!p.dirty());
}

// r[verify workspace.documents]
#[test]
fn duplicate_draft_into_an_independently_saveable_file() {
    use nuanced_core::Direction::*;
    let d = fixture();
    let mut p = Project::open(d.path()).unwrap();
    p.edit_layout(|l| {
        l.focus.push("proxy-a".into());
    })
    .unwrap();
    let layout = p.layout.clone();
    p.create_view("copy", true).unwrap();
    p.create_view("empty", false).unwrap();
    assert!(p.create_view("copy", true).is_err());
    assert!(p.create_view("../escape", false).is_err());
    assert!(p.is_dirty("empty"));
    p.switch("copy").unwrap();
    assert_eq!(p.history_len(Undo), 0);
    assert!(p.layout.same_authored(&layout));
    assert_eq!(p.model_name(), "region");
    p.save().unwrap();
    assert!(p.is_dirty("review"));
    assert!(p.is_dirty("empty"));
    assert!(!p.is_dirty("copy"));
    assert!(!d.path().join("view-empty.kdl").exists());
    let mut saved = Project::open(d.path()).unwrap();
    saved.switch("copy").unwrap();
    assert!(saved.layout.same_authored(&layout));
    saved.switch("review").unwrap();
    assert_ne!(saved.layout.focus, layout.focus);
    p.switch("empty").unwrap();
    p.save().unwrap();
    p.save_all().unwrap();
    assert!(!p.dirty());
    let mut saved = Project::open(d.path()).unwrap();
    saved.switch("empty").unwrap();
    assert!(saved.layout.places.is_empty());
    saved.switch("copy").unwrap();
    assert!(saved.layout.same_authored(&layout));
}

// r[verify workspace.save]
#[test]
fn first_explicit_view_keeps_an_implicit_tab_and_its_pending_work() {
    let d = tempfile::tempdir().unwrap();
    fs::write(
        d.path().join("base.kdl"),
        "nuanced draft-1\ncomponent solo\n",
    )
    .unwrap();
    let mut p = Project::open(d.path()).unwrap();
    p.edit_layout(|l| {
        l.places.insert("solo".into(), pt(10., 20.));
    })
    .unwrap();
    p.create_view("another", false).unwrap();
    p.switch("another").unwrap();
    p.save().unwrap();
    let mut saved = Project::open(d.path()).unwrap();
    saved.switch("connections").unwrap();
    assert!(saved.layout.places.is_empty());
    p.switch("connections").unwrap();
    assert!(p.dirty());
    p.save().unwrap();
    let mut saved = Project::open(d.path()).unwrap();
    saved.switch("connections").unwrap();
    assert_eq!(saved.layout.places["solo"], pt(10., 20.));
}

// r[verify model.extract]
#[test]
fn extract_nested_inline_definition_and_reuse_it_across_an_undo() {
    use nuanced_core::Direction::*;
    let d = tempfile::tempdir().unwrap();
    let source = r#"nuanced draft-1
model region {
    component caller { out send }
    component worker "Processor" id=inst_one {
        attributes team=storage
        in receive
        // Entry point
        component child "Service" { in request }
        wire self.receive child.request
    }
    edge send caller.send worker.receive
}
layout primary model=region { expand worker; place worker.child 12 50 }
"#;
    let path = d.path().join("system.kdl");
    fs::write(&path, source).unwrap();
    let mut p = Project::open(d.path()).unwrap();
    p.edit_model(Extract {
        component: "worker".into(),
        template: "processor".into(),
    })
    .unwrap();
    let node = &p.model.nodes["worker"];
    assert_eq!(node.label, "Processor");
    assert_eq!(node.template.as_deref(), Some("processor"));
    assert_eq!(node.attributes["team"], "storage");
    assert_eq!(node.persistent_id.as_deref(), Some("inst_one"));
    p.edit_model(Add {
        key: "other".into(),
        template: Some("processor".into()),
    })
    .unwrap();
    assert!(p.model.nodes["other"].attributes.is_empty());
    assert!(p.model.nodes.contains_key("other.child"));
    p.save().unwrap();
    let file = d.path().join("processor.template.kdl");
    let generated = fs::read_to_string(&file).unwrap();
    assert!(generated.contains("// Entry point"), "{generated}");
    assert!(!generated.contains("team="));
    let saved = Project::open(d.path()).unwrap();
    assert_eq!(saved.model, p.model);
    p.step_history(Undo).unwrap();
    p.step_history(Undo).unwrap();
    p.save().unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), source);
    assert!(!file.exists());
    p.step_history(Redo).unwrap();
    p.save().unwrap();
    assert_eq!(fs::read_to_string(file).unwrap(), generated);
}

// r[verify model.extract.layout]
#[test]
fn extract_promotes_only_authored_internal_layout_as_one_edit() {
    use nuanced_core::{Direction::*, LinkId, Port};
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let source = r#"nuanced draft-1
template worker {
    component parser
    component cache
}
template-layout worker {
    place parser 25 65
    right-of spacing cache parser gap=32
}
model region {
    component app {out send}
    component proxy {
        in request
        component auth {in request; out session}
        component pool {in session}
        component helper template=worker
        wire self.request auth.request
        edge open auth.session pool.session
    }
    component proxy2
    edge call app.send proxy.request
}
layout study model=region {
    expand proxy
    expand proxy.helper
    hide proxy.helper.cache
    hide-edge proxy.open
    focus proxy.auth
    place proxy 310 100
    place proxy2 500 500
    place proxy.auth 20 60 priority-x=5
    right-of outside proxy app gap=45
    right-of inside proxy.pool proxy.auth gap=40
    pin helper-pin proxy.helper 200 240
    override proxy.helper spacing gap=77
    anchor proxy.request 0.4
    anchor proxy.auth.request 0.3
    route proxy.open below=proxy.helper gap=20
    route call above=proxy2 gap=10
}
"#;
    let path = root.join("model.kdl");
    fs::write(&path, source).unwrap();
    let other = "nuanced draft-1\nlayout overview model=region { place proxy.auth 101 99 }\n";
    fs::write(root.join("other.kdl"), other).unwrap();
    let mut p = Project::open(root).unwrap();
    p.edit_layout(|l| {
        l.places.insert("proxy.pool".into(), pt(300., 80.));
    })
    .unwrap();
    let before = p.layout.clone();
    let extract = Extract {
        component: "proxy".into(),
        template: "gateway".into(),
    };
    p.edit_model(extract.clone()).unwrap();
    assert_eq!(p.history_len(Undo), 2);
    assert_eq!(p.layout.expanded, before.expanded);
    assert_eq!(p.layout.hidden, before.hidden);
    assert!(
        p.layout
            .hidden_links
            .contains(&LinkId::Edge("proxy.open".into()))
    );
    assert_eq!(p.layout.focus, before.focus);
    assert_eq!(p.layout.places.len(), 2);
    assert_eq!(p.layout.places["proxy"], pt(310., 100.));
    assert_eq!(p.layout.rules.len(), 1);
    assert_eq!(p.layout.rules["outside"], before.rules["outside"]);
    assert_eq!(p.layout.routes.len(), 1);
    assert_eq!(p.layout.routes["call"], before.routes["call"]);
    assert!(p.layout.overrides.is_empty());
    assert!(p.layout.priority.is_empty());
    assert_eq!(p.layout.anchors.len(), 1);
    assert_eq!(
        p.layout.anchors[&Port {
            node: "proxy".into(),
            name: "request".into(),
            output: false
        }],
        0.4
    );
    let resolved = p.resolved();
    assert_eq!(resolved.anchors, before.anchors);
    assert_eq!(resolved.routes, before.routes);
    assert_eq!(resolved.priority["proxy.auth"], [5, 0]);
    assert_eq!(resolved.places["proxy.pool"], pt(300., 80.));
    assert_eq!(resolved.effective()["proxy.inside"], before.rules["inside"]);
    assert_eq!(resolved.effective()["proxy.helper.spacing"].gap, 77);
    p.switch("@gateway").unwrap();
    assert_eq!(p.layout.places.len(), 2);
    assert_eq!(p.layout.places["auth"], pt(20., 60.));
    assert_eq!(p.layout.rules["helper-pin"].a, "helper");
    assert_eq!(p.layout.routes["open"].obstacle, "helper");
    assert_eq!(p.resolved().places["helper.parser"], pt(25., 65.));
    assert!(
        p.layout.expanded.is_empty() && p.layout.hidden.is_empty() && p.layout.focus.is_empty()
    );
    p.switch("overview").unwrap();
    assert_eq!(p.resolved().places["proxy.auth"], pt(101., 99.));
    assert!(!p.is_dirty("overview"));
    p.switch("study").unwrap();
    p.save().unwrap();
    let file = root.join("gateway.layout.kdl");
    let content = fs::read_to_string(&file).unwrap();
    assert!(content.contains("place auth 20 60 priority-x=5"));
    assert!(content.contains("override helper spacing gap=77"));
    assert!(!content.contains("proxy.") && !content.contains("place helper.parser"));
    assert_eq!(fs::read_to_string(root.join("other.kdl")).unwrap(), other);
    let mut saved = Project::open(root).unwrap();
    assert_eq!(saved.resolved(), resolved);
    saved
        .edit_model(Add {
            key: "another".into(),
            template: Some("gateway".into()),
        })
        .unwrap();
    assert_eq!(saved.resolved().places["another.pool"], pt(300., 80.));
    assert_eq!(
        saved.resolved().effective()["another.helper.spacing"].gap,
        77
    );
    saved.switch("@gateway").unwrap();
    saved
        .edit_layout(|l| {
            l.places.insert("pool".into(), pt(345., 80.));
        })
        .unwrap();
    saved.switch("study").unwrap();
    assert_eq!(saved.resolved().places["proxy.pool"], pt(345., 80.));
    p.step_history(Undo).unwrap();
    assert_eq!(p.layout, before);
    p.step_history(Undo).unwrap();
    p.save().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    assert!(!file.exists());
    p.step_history(Redo).unwrap();
    p.step_history(Redo).unwrap();
    assert_eq!(p.resolved(), resolved);
    p.save().unwrap();
    assert_eq!(fs::read_to_string(file).unwrap(), content);
}

// r[verify model.extract.layout]
#[test]
fn conflicting_layout_filename_leaves_extraction_and_history_untouched() {
    use nuanced_core::Direction::Undo;
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("service.layout.kdl"),"nuanced draft-1\ncomponent worker {component child}\nlayout view {place worker.child 24 60}\n").unwrap();
    let mut p = Project::open(d.path()).unwrap();
    let before = p.layout.clone();
    let err = p
        .edit_model(Extract {
            component: "worker".into(),
            template: "service".into(),
        })
        .unwrap_err();
    assert!(err.to_string().contains("already exists"));
    assert_eq!(p.layout, before);
    assert!(p.model.nodes["worker"].template.is_none());
    assert_eq!(p.history_len(Undo), 0);
    assert!(!p.dirty());
}
