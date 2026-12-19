use nuanced_core::*;
use nuanced_kdl::Project;
use std::fs;

fn fixture() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for entry in fs::read_dir("../../example/reactive").unwrap() {
        let file = entry.unwrap();
        fs::copy(file.path(), dir.path().join(file.file_name())).unwrap();
    }
    dir
}

// r[verify layout.visibility]
// r[verify view.detail]
#[test]
fn hide_components_and_scoped_wires_without_editing_the_graph() {
    let dir = fixture();
    let model_file = dir.path().join("system.kdl");
    let original = fs::read(&model_file).unwrap();
    let mut p = Project::open(dir.path()).unwrap();
    let graph = p.model.clone();
    let base = Layered.arrange(&graph, &p.resolved());
    let wire = LinkId::Wire {
        scope: "proxy-b".into(),
        from: "self.request".into(),
        to: "auth.request".into(),
    };
    p.edit_layout(|l| {
        l.hidden.insert("proxy-a.auth.cache".into());
        l.hidden_links.insert(wire.clone());
        l.hidden_links.insert(LinkId::Edge("proxy-a.open".into()));
    })
    .unwrap();
    let scene = Layered.arrange(&graph, &p.resolved());
    assert!(!scene.boxes.contains_key("proxy-a.auth.cache"));
    assert!(scene.boxes.contains_key("proxy-a.auth"));
    let shown: Vec<_> = scene.links.iter().map(|&i| graph.links[i].id()).collect();
    assert!(!shown.contains(&wire));
    assert!(!shown.contains(&LinkId::Edge("proxy-a.open".into())));
    assert!(shown.contains(&LinkId::Edge("proxy-b.open".into())));
    assert!(shown.contains(&LinkId::Wire {
        scope: "proxy-a".into(),
        from: "self.request".into(),
        to: "auth.request".into()
    }));
    assert_eq!(scene.routes(&graph).links.len(), scene.links.len());
    p.save().unwrap();
    let mut fresh = Project::open(dir.path()).unwrap();
    assert_eq!(fresh.layout, p.layout);
    assert_eq!(fresh.model, graph);
    assert_eq!(fs::read(&model_file).unwrap(), original);
    fresh.switch("overview").unwrap();
    assert!(fresh.layout.hidden.is_empty() && fresh.layout.hidden_links.is_empty());
    p.step_history(Direction::Undo).unwrap();
    assert_eq!(Layered.arrange(&graph, &p.resolved()), base);
    p.step_history(Direction::Redo).unwrap();
    assert!(!p.dirty());
}

// r[verify layout.visibility.performance]
#[test]
fn hidden_subtrees_never_reach_seed_solver_or_router() {
    struct Check;
    impl LayoutEngine for Check {
        fn name(&self) -> &'static str {
            "Check"
        }
        fn seed(&self, level: &Level) -> Vec<Point> {
            assert!(level.ids.iter().all(|id| !id.starts_with("proxy-a")));
            Layered.seed(level)
        }
    }
    let dir = fixture();
    let mut p = Project::open(dir.path()).unwrap();
    p.layout.hidden.insert("proxy-a".into());
    p.layout.routes.insert(
        "direct".into(),
        Guide {
            side: Side::Above,
            obstacle: "proxy-a".into(),
            gap: 24,
        },
    );
    let l = p.resolved();
    for physics in [false, true] {
        let mut scene = Check.arrange_with(&p.model, &l, physics);
        assert!(scene.guides.is_empty());
        assert!(scene.issues.is_empty());
        assert!(!scene.rules.contains_key("stack"));
        let start = scene.boxes["proxy-b.auth"].pos;
        scene.drag(&p.model, &l, "proxy-b.auth", start + pt(0., 52.));
        for link in scene.routes(&p.model).links {
            let e = &p.model.links[link.index];
            assert!(!e.from.node.starts_with("proxy-a") && !e.to.node.starts_with("proxy-a"));
        }
    }
    assert!(p.layout.expanded.contains("proxy-a.auth"));
}

// r[verify authoring.text]
// r[verify layout.visibility]
#[test]
fn hand_authored_files_restore_visibility_and_keep_unrelated_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let model = "nuanced draft-1\nmodel system { component a { out send }; component b { in receive }; edge invoke a.send b.receive }\n";
    let view = "nuanced draft-1\nlayout review model=system {\n    // Hide a side effect\n    hide-edge invoke\n    place a 10 20\n}\n";
    fs::write(root.join("model.kdl"), model).unwrap();
    let file = root.join("review.kdl");
    fs::write(&file, view).unwrap();
    let mut p = Project::open(root).unwrap();
    assert!(Layered.arrange(&p.model, &p.layout).links.is_empty());
    p.edit_layout(|l| l.hidden_links.clear()).unwrap();
    p.save().unwrap();
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        view.replace("    hide-edge invoke\n", "")
    );
    p.step_history(Direction::Undo).unwrap();
    p.save().unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), view);
    for bad in [
        "hide missing",
        "hide-edge absent",
        "hide-wire a self.x b.y",
        "hide a; hide a",
    ] {
        fs::write(&file, view.replace("hide-edge invoke", bad)).unwrap();
        assert!(Project::open(root).is_err(), "{bad}");
    }
}

#[test]
fn focus_spans_fragments_and_frames_the_visible_ancestors() {
    let dir = fixture();
    let file = dir.path().join("focus.kdl");
    let second = dir.path().join("second.kdl");
    fs::write(
        &file,
        "nuanced draft-1\nlayout review { focus client \"proxy-a.auth.cache\" }\n",
    )
    .unwrap();
    fs::write(
        &second,
        "nuanced draft-1\nlayout review {\n    focus proxy-b // keep\n}\n",
    )
    .unwrap();
    let mut p = Project::open(dir.path()).unwrap();
    p.edit_layout(|l| l.focus = vec!["proxy-a.auth.cache".into(), "db".into()])
        .unwrap();
    p.save().unwrap();
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "nuanced draft-1\nlayout review { focus \"proxy-a.auth.cache\" }\n"
    );
    assert!(
        fs::read_to_string(&second)
            .unwrap()
            .contains("focus db // keep")
    );
    let mut p = Project::open(dir.path()).unwrap();
    p.edit_layout(|l| {
        l.expanded.remove("proxy-a");
        l.hidden.insert("db".into());
    })
    .unwrap();
    let scene = Layered.arrange(&p.model, &p.resolved());
    assert_eq!(scene.focus_bounds(&p.layout), Some(scene.boxes["proxy-a"]));
    p.edit_layout(|l| l.focus.clear()).unwrap();
    p.save().unwrap();
    assert!(Project::open(dir.path()).unwrap().layout.focus.is_empty());
}
