use nuanced_core::{Direction, pt};
use nuanced_kdl::{ModelEdit as Edit, Project};
fn setup() -> anyhow::Result<(tempfile::TempDir, Project)> {
    let dir = tempfile::tempdir()?;
    let mut p = Project::create(dir.path())?;
    for key in ["web", "api"] {
        p.edit_model(Edit::Primitive {
            key: key.into(),
            kind: "service".into(),
        })?;
    }
    p.save()?;
    Ok((dir, p))
}
fn label(id: &str, text: &str) -> Edit {
    Edit::Label {
        component: id.into(),
        label: text.into(),
    }
}

// r[verify agent.undo]
// r[verify agent.undo.conflict]
#[test]
fn selective_move_and_conflict() -> anyhow::Result<()> {
    let (dir, mut p) = setup()?;
    p.edit_layout(|l| {
        l.places.insert("api".into(), pt(400., 40.));
        l.places.insert("web".into(), pt(0., 40.));
    })?;
    let batch = p.receipt().unwrap();
    p.edit_model(label("api", "Orders"))?;
    p.save()?;
    p.edit_layout(|l| {
        l.places.insert("api".into(), pt(500., 100.));
    })?;
    assert!(p.undo_request(&batch).is_err());
    assert_eq!(p.layout.places["web"], pt(0., 40.));
    p.step_history(Direction::Undo)?;
    p.undo_request(&batch)?;
    assert!(p.layout.places.is_empty());
    assert_eq!(p.model.nodes["api"].label, "Orders");
    p.save()?;
    let reopened = Project::open(dir.path())?;
    assert!(reopened.layout.places.is_empty());
    assert_eq!(reopened.model.nodes["api"].label, "Orders");
    Ok(())
}

// r[verify agent.undo]
// r[verify agent.undo.conflict]
#[test]
fn dependencies_and_later_edits() -> anyhow::Result<()> {
    let (_dir, mut p) = setup()?;
    p.edit_model(Edit::Port {
        component: "api".into(),
        name: "http".into(),
        output: false,
    })?;
    let port = p.receipt().unwrap();
    p.edit_model(Edit::Connect {
        key: "browse".into(),
        from: "web.call".into(),
        to: "api.http".into(),
    })?;
    let link = p.receipt().unwrap();
    assert!(p.undo_request(&port).is_err());
    assert_eq!(p.model.links.len(), 1);
    p.edit_model(label("api", "Orders"))?;
    let rename = p.receipt().unwrap();
    p.edit_model(label("web", "Browser"))?;
    p.save()?;
    p.undo_request(&rename)?;
    assert_eq!(p.model.nodes["web"].label, "Browser");
    assert_eq!(p.model.nodes["api"].label, "Service");
    p.step_history(Direction::Redo)?;
    p.edit_model(label("api", "Storage"))?;
    assert!(p.undo_request(&rename).is_err());
    p.publish_flow("visit", &["browse".into()])?;
    assert!(p.undo_request(&link).is_err());
    assert_eq!(p.model.nodes["api"].label, "Storage");
    assert_eq!(p.model.links.len(), 1);
    Ok(())
}
