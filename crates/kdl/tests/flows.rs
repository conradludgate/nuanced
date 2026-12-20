use nuanced_kdl::Project;
use std::fs;

// r[verify flow.model]
#[test]
fn instance_paths_and_failure_prefixes() {
    let p = Project::open("../../example/neon/format").unwrap();
    assert_eq!(p.flow_names(), ["pooled", "rejected", "shard-b"]);
    let names = |key| {
        p.flow(key)
            .unwrap()
            .steps
            .into_iter()
            .map(|s| p.model.links[s.edge].name.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names("pooled"),
        [
            "socket-a",
            "proxy-a.tunnel",
            "proxy-a.login",
            "proxy-a.connect",
            "session-a",
            "db.assign"
        ]
    );
    assert_eq!(
        names("shard-b"),
        [
            "socket-b",
            "proxy-b.tunnel",
            "proxy-b.login",
            "proxy-b.connect",
            "session-b"
        ]
    );
    let rejected = p.flow("rejected").unwrap();
    assert_eq!(rejected.stop.as_deref(), Some("Authentication failed"));
    assert_eq!(names("rejected"), names("pooled")[..3]);
    assert_eq!(rejected.steps[0].wires.len(), 1);
    assert_eq!(p.flow("pooled").unwrap().steps[4].wires.len(), 2);
}

#[test]
fn reject_disconnected_ports_ambiguous_prefixes_and_cycles_on_selection() {
    let d = tempfile::tempdir().unwrap();
    for file in fs::read_dir("../../example/neon/format").unwrap() {
        let file = file.unwrap();
        if file.path().extension().is_some_and(|x| x == "kdl") {
            fs::copy(file.path(), d.path().join(file.file_name())).unwrap();
        }
    }
    fs::write(
        d.path().join("other.kdl"),
        r#"nuanced draft-1
flow wrong { step session-b; step db.assign }
flow loop { follow loop through=socket-a }
flow repeat { step socket-b; step socket-b }
flow ambiguous { follow repeat through=socket-b }
flow missing { follow pooled through=socket-b }
flow invalid { use proxy-a.missing }
"#,
    )
    .unwrap();
    let p = Project::open(d.path()).unwrap();
    for (name, msg) in [
        ("wrong", "cannot reach db.assign from db.pg"),
        ("loop", "cycle"),
        ("ambiguous", "repeated step"),
        ("missing", "missing step"),
        ("invalid", "unknown path"),
    ] {
        let error = p.flow(name).unwrap_err().to_string();
        assert!(error.contains(msg), "{error}");
    }
    assert!(p.flow("pooled").is_ok());
}

// r[verify flow.publish]
#[test]
fn publish_only_the_named_path_across_views_and_later_saves() {
    use nuanced_core::{Direction, pt};
    let d = tempfile::tempdir().unwrap();
    let source = d.path().join("model.kdl");
    let model = r#"nuanced draft-1
model shop {
    component a { out request }
    component b { in request }
    edge send a.request b.request
}
layout one model=shop
layout two model=shop
"#;
    fs::write(&source, model).unwrap();
    let mut p = Project::open(d.path()).unwrap();
    p.edit_layout(|l| {
        l.places.insert("a".into(), pt(20., 30.));
    })
    .unwrap();
    let steps = ["send".into()];
    for key in ["", "../oops", "self", "a/b", "a b"] {
        assert!(p.publish_flow(key, &steps).is_err());
    }
    assert!(p.publish_flow("empty", &[]).is_err());
    assert!(p.publish_flow("missing", &["unknown".into()]).is_err());
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
    let path = p.publish_flow("login", &steps).unwrap();
    assert!(p.dirty());
    assert_eq!(fs::read_to_string(&source).unwrap(), model);
    let file = fs::read_to_string(&path).unwrap();
    assert_eq!(
        file,
        "nuanced \"draft-1\"\nflow login model=shop {\n    step send\n}\n"
    );
    assert!(p.publish_flow("login", &steps).is_err());
    p.save_all().unwrap();
    p.step_history(Direction::Undo).unwrap();
    p.save_all().unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), file);
    for mut p in [p, Project::open(d.path()).unwrap()] {
        for view in ["one", "two"] {
            p.switch(view).unwrap();
            assert_eq!(p.flow("login").unwrap().steps[0].edge, 0);
        }
    }
}

#[test]
fn publication_waits_for_dependencies_and_never_overwrites_a_concurrent_file() {
    use nuanced_core::ModelEdit;
    let d = tempfile::tempdir().unwrap();
    fs::write(
        d.path().join("model.kdl"),
        "nuanced draft-1\ncomponent a { out x }\ncomponent b { in y }\nlayout test\n",
    )
    .unwrap();
    let mut p = Project::open(d.path()).unwrap();
    p.edit_model(ModelEdit::Connect {
        key: "send".into(),
        from: "a.x".into(),
        to: "b.y".into(),
    })
    .unwrap();
    let steps = ["send".into()];
    assert!(p.publish_flow("login", &steps).is_err());
    assert!(p.flow_names().is_empty());
    p.save().unwrap();
    let path = d.path().join("flow-login.kdl");
    fs::write(&path, "other editor").unwrap();
    assert!(p.publish_flow("login", &steps).is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), "other editor");
    assert!(p.flow_names().is_empty());
}

// r[verify component.ports.routing]
#[test]
fn logical_ports_sharing_one_listener_enter_distinct_handlers() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("listeners.kdl"),
        r#"nuanced draft-1
component client { out sql ws }
component proxy {
    attributes listener=443
    in http websocket
    component json { in query; out session }
    component upgrade { in request; out session }
    component pool { in acquire }
    wire self.http json.query
    wire self.websocket upgrade.request
    edge from-json json.session pool.acquire
    edge from-ws upgrade.session pool.acquire
}
edge sql client.sql proxy.http
edge ws client.ws proxy.websocket
layout main
flow http { step sql; step proxy.from-json }
flow websocket { step ws; step proxy.from-ws }
flow mismatch { step sql; step proxy.from-ws }
"#,
    )
    .unwrap();
    let p = Project::open(dir.path()).unwrap();
    for (name, expected) in [("http", "proxy.json"), ("websocket", "proxy.upgrade")] {
        let f = p.flow(name).unwrap();
        assert_eq!(p.model.links[f.steps[0].wires[0]].to.node, expected);
        assert_eq!(p.model.links[f.steps[1].edge].from.node, expected);
    }
    assert!(p.flow("mismatch").is_err());
}

// r[verify flow.instance]
// r[verify flow.template]
// r[verify flow.eligibility]
#[test]
fn template_examples_follow_the_connections_of_each_shard() {
    let project = Project::open("../../example/neon/format").unwrap();
    for (id, route, missing) in [
        ("proxy-a", "pooled", "direct"),
        ("proxy-b", "direct", "pooled"),
    ] {
        let all = project.examples(id);
        let session = all[&format!("{id}.{route}")].as_ref().unwrap();
        assert_eq!(session.steps.len(), 5);
        let suffix = id.chars().last().unwrap();
        assert_eq!(
            project.model.links[session.steps[0].edge].name,
            format!("socket-{suffix}")
        );
        assert_eq!(
            project.model.links[session.steps[4].edge].name,
            format!("session-{suffix}")
        );
        assert!(
            all[&format!("{id}.{missing}")]
                .as_ref()
                .unwrap_err()
                .contains("disconnected")
        );
        let rejected = project.flow(&format!("{id}.rejected")).unwrap();
        assert_eq!(rejected.stop.as_deref(), Some("Authentication failed"));
        assert_eq!(rejected.steps.len(), 3);
    }
}

// r[verify flow.conditions]
#[test]
fn conditions_require_explicit_booleans_and_bind_across_nested_wires() {
    let d = tempfile::tempdir().unwrap();
    for (value, allowed) in [
        ("#true", Some("fast")),
        ("#false", Some("slow")),
        ("\"true\"", None),
    ] {
        let source = r#"nuanced draft-1
template proxy {
    in request
    out session
    example fast { when enabled; enter request; leave session }
    example slow { unless enabled; enter request; leave session }
}
template shard {
    in inbound
    out outbound
    component inner template=proxy { attributes enabled=VALUE }
    wire self.inbound inner.request
    wire inner.session self.outbound
}
component caller { out send }
component service template=shard
component database { in open }
edge request caller.send service.inbound
edge connected service.outbound database.open
layout overview {}
"#
        .replace("VALUE", value);
        fs::write(d.path().join("region.kdl"), source).unwrap();
        let p = Project::open(d.path()).unwrap();
        let eligible = p
            .examples("service.inner")
            .into_values()
            .filter_map(Result::ok)
            .collect::<Vec<_>>();
        assert_eq!(eligible.len(), usize::from(allowed.is_some()));
        if let Some(key) = allowed {
            assert_eq!(eligible[0].name, format!("service.inner.{key}"));
            assert_eq!(eligible[0].steps[0].wires.len(), 1);
            assert_eq!(eligible[0].steps[1].wires.len(), 1);
        }
    }
}
