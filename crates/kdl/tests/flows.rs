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
