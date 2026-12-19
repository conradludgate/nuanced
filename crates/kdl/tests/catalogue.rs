use nuanced_core::Direction;
use nuanced_kdl::{ModelEdit, Project};
use std::{fs, path::Path};

// r[verify catalogue.discovery]
// r[verify catalogue.reuse]
// r[verify catalogue.consumers]
#[test]
fn declarations_are_counted_once_across_views_and_template_expansions() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("network")).unwrap();
    fs::write(root.join("network/proxy.kdl"),"nuanced draft-1\ntemplate auth label=\"Authentication\" { in login; out result }\ntemplate proxy { component service { component check template=auth } }\n").unwrap();
    fs::write(root.join("region.kdl"),"nuanced draft-1\nmodel region {\n    component a template=proxy\n    component b template=proxy\n}\nlayout main model=region\nlayout detail model=region\n").unwrap();
    fs::write(
        root.join("extra.kdl"),
        "nuanced draft-1\nmodel other { component c template=proxy }\n",
    )
    .unwrap();
    let mut p = Project::open(root).unwrap();
    let catalog = p.catalogue().unwrap();
    assert_eq!(catalog.len(), 2);
    let auth = &catalog[0];
    assert_eq!(auth.label.as_deref(), Some("Authentication"));
    assert_eq!(auth.inputs, ["login"]);
    assert_eq!(auth.outputs, ["result"]);
    assert_eq!(auth.location.path, Path::new("network/proxy.kdl"));
    assert_eq!(auth.location.line, 2);
    assert_eq!(auth.consumers.len(), 1);
    assert_eq!(auth.consumers[0].component, "service.check");
    assert_eq!(auth.consumers[0].scope, "@proxy");
    assert_eq!(p.consumer_view("@proxy"), Some("@proxy"));
    let proxy = &catalog[1];
    assert_eq!(proxy.consumers.len(), 3);
    assert_eq!(proxy.consumers[2].location.line, 4);
    assert_eq!(p.consumer_view("other"), None);
    p.switch("detail").unwrap();
    assert_eq!(p.consumer_view("region"), Some("detail"));
    p.edit_model(ModelEdit::Fork {
        component: "b".into(),
        template: "private".into(),
    })
    .unwrap();
    let pending = p.catalogue().unwrap();
    assert_eq!(pending[0].consumers.len(), 2);
    assert_eq!(pending[1].name, "private");
    assert_eq!(pending[1].consumers[0].component, "b");
    assert!(pending[1].location.draft);
    assert_eq!(
        pending[1].location.path,
        Path::new("network/private.template.kdl")
    );
    assert!(!root.join(&pending[1].location.path).exists());
    p.step_history(Direction::Undo).unwrap();
    assert_eq!(p.catalogue().unwrap().len(), 2);
    p.step_history(Direction::Redo).unwrap();
    p.save().unwrap();
    let fresh = Project::open(root).unwrap().catalogue().unwrap();
    assert!(!fresh[1].location.draft);
    assert_eq!(fresh[2].consumers.len(), 2);
}
