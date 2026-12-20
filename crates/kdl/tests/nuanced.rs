use nuanced_core::{Layered, LayoutEngine};
use nuanced_kdl::Project;
use std::collections::BTreeSet;

#[test]
fn architecture_walkthrough_covers_the_diagram() -> anyhow::Result<()> {
    let mut project = Project::open("../../example/nuanced")?;
    assert_eq!(project.name, "overview");
    assert_eq!(project.issues(), Vec::<String>::new());

    let mut covered = BTreeSet::new();
    for name in project.flow_names() {
        for step in project.flow(&name)?.steps {
            covered.insert(step.edge);
            covered.extend(step.wires);
        }
    }
    for (index, link) in project.model.links.iter().enumerate() {
        assert!(covered.contains(&index), "Missing walkthrough for {link:?}");
    }

    let mut visible = BTreeSet::new();
    for view in project.names().into_iter().filter(|v| !v.starts_with('@')) {
        project.switch(&view)?;
        let scene = Layered.arrange(&project.model, &project.resolved());
        assert!(scene.issues.is_empty(), "{view}: {:?}", scene.issues);
        visible.extend(scene.order);
    }
    for id in project.model.nodes.keys().filter(|id| !id.is_empty()) {
        assert!(visible.contains(id), "No view shows {id}");
        let docs = project.backlink_query(id).unwrap().discover()?;
        assert!(!docs.is_empty(), "Missing Code and docs entry for {id}");
    }
    Ok(())
}
