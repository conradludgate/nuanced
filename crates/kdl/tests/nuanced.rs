use nuanced_core::{Layered, LayoutEngine};
use nuanced_kdl::Project;
use std::{collections::BTreeSet, sync::Arc};

#[test]
fn architecture_walkthrough_covers_the_diagram() -> anyhow::Result<()> {
    let mut project = Project::open("../../example/nuanced")?;
    assert_eq!(project.name, "overview");
    assert_eq!(project.issues(), Vec::<String>::new());
    let model = project.model.clone();

    // Cargo dependencies and module membership are static. They must appear
    // in architecture, but should never become steps in a user interaction.
    let mut covered = BTreeSet::new();
    for name in project.flow_names() {
        for step in project.flow(&name)?.steps {
            covered.insert(step.edge);
            covered.extend(step.wires);
        }
    }
    let mut structure = BTreeSet::new();
    for (index, link) in model.links.iter().enumerate() {
        if link.from.name == "module" || link.to.name == "modules" || link.from.name == "uses" {
            structure.insert(index);
            assert!(!covered.contains(&index), "Static link in a flow: {link:?}");
        } else {
            assert!(covered.contains(&index), "Missing walkthrough for {link:?}");
        }
    }
    for view in project.names().into_iter().filter(|v| !v.starts_with('@')) {
        project.switch(&view)?;
        assert!(
            Arc::ptr_eq(&model, &project.model),
            "{view} has its own model"
        );
        let scene = Layered.arrange(&project.model, &project.resolved());
        assert!(scene.issues.is_empty(), "{view}: {:?}", scene.issues);
        let links = scene.links.into_iter().collect::<BTreeSet<_>>();
        match view.as_str() {
            "architecture" => assert_eq!(links, structure),
            "expanded" => {
                assert_eq!(scene.boxes.len(), model.nodes.len() - 1);
                assert_eq!(links.len(), model.links.len());
            }
            _ => assert!(
                links.is_disjoint(&structure),
                "Static links visible in {view}"
            ),
        }
    }
    for id in model.nodes.keys().filter(|id| !id.is_empty()) {
        let docs = project.backlink_query(id).unwrap().discover()?;
        assert!(!docs.is_empty(), "Missing Code and docs entry for {id}");
    }
    Ok(())
}
