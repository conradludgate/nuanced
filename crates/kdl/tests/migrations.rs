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
