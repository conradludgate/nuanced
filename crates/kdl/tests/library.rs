use nuanced_core::{Direction, ModelEdit, PRIMITIVES, pt};
use nuanced_kdl::{Library, Project};
use std::fs;

fn instance(key: &str, name: &str) -> ModelEdit {
    ModelEdit::Add {
        key: key.into(),
        template: Some(name.into()),
    }
}

// r[verify creation.blank]
// r[verify creation.primitives]
// r[verify creation.place]
#[test]
fn blank_to_two_views() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("shop");
    let mut project = Project::create(&root)?;
    assert!(Project::create(&root).is_err());
    assert!(project.model.nodes[""].children.is_empty());
    project.create_view("details", false)?;
    for (i, preset) in PRIMITIVES.iter().enumerate() {
        let at = pt(240. * i as f32, 100.);
        project.insert_at(
            ModelEdit::Primitive {
                key: preset.key.into(),
                kind: preset.key.into(),
            },
            at,
            None,
        )?;
        assert_eq!(project.layout.places[preset.key], at);
        project.step_history(Direction::Undo)?;
        assert!(!project.model.nodes.contains_key(preset.key));
        assert!(!project.layout.places.contains_key(preset.key));
        project.step_history(Direction::Redo)?;
    }
    project.edit_model(ModelEdit::Connect {
        key: "read".into(),
        from: "client.request".into(),
        to: "database.query".into(),
    })?;
    project.switch("details")?;
    assert!(project.layout.places.is_empty());
    assert_eq!(
        project.model.nodes["database"].shape.as_deref(),
        Some("database")
    );
    project.save_all()?;
    let mut reopened = Project::open(root)?;
    reopened.switch("overview")?;
    assert_eq!(reopened.model, project.model);
    assert_eq!(reopened.layout.places.len(), PRIMITIVES.len());
    Ok(())
}

// r[verify creation.library]
// r[verify creation.place]
#[test]
fn import_only_reachable_templates_and_preserve_examples() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut p = Project::create(root)?;
    let lib = Library::builtin()?;
    assert_eq!(lib.catalogue()?.len(), 4);
    p.edit_model(ModelEdit::Add {
        key: "client".into(),
        template: None,
    })?;
    p.insert_at(
        instance("store", "pooled-postgres"),
        pt(300., 50.),
        Some(&lib),
    )?;
    assert_eq!(p.catalogue()?.len(), 2);
    assert!(!root.join("postgres.template.kdl").exists());
    assert_eq!(p.resolved().places["store.db.log"], pt(216., 64.));
    p.step_history(Direction::Undo)?;
    assert!(p.catalogue()?.is_empty());
    p.step_history(Direction::Redo)?;
    p.insert_at(
        instance("other", "pooled-postgres"),
        pt(300., 210.),
        Some(&lib),
    )?;
    p.save()?;
    let mut p = Project::open(root)?;
    assert_eq!(p.catalogue()?.len(), 2);
    assert!(p.flow("store.db.write").is_ok());
    p.switch("@postgres")?;
    p.edit_model(ModelEdit::Label {
        component: "log".into(),
        label: "Log".into(),
    })?;
    p.save()?;
    let p = Project::open(root)?;
    assert_eq!(p.model.nodes["other.db.log"].label, "Log");
    Ok(())
}

// r[verify creation.library]
#[test]
fn folder_snapshots_and_name_conflicts() -> anyhow::Result<()> {
    let src = tempfile::tempdir()?;
    let dst = tempfile::tempdir()?;
    let source = src.path().join("shared.kdl");
    fs::write(&source, "nuanced draft-1\ntemplate orders { in submit }\n")?;
    let lib = Library::open(src.path())?;
    let mut p = Project::create(dst.path())?;
    p.insert_at(instance("api", "orders"), pt(0., 0.), Some(&lib))?;
    p.save()?;
    assert_eq!(
        fs::read_to_string(&source)?,
        "nuanced draft-1\ntemplate orders { in submit }\n"
    );
    fs::write(source, "nuanced draft-1\ntemplate orders { in other }\n")?;
    let lib = Library::open(src.path())?;
    assert!(
        p.insert_at(instance("bad", "orders"), pt(0., 0.), Some(&lib))
            .is_err()
    );
    assert!(!p.dirty());
    drop(src);
    let p = Project::open(dst.path())?;
    assert_eq!(p.model.nodes["api"].inputs, ["submit"]);
    Ok(())
}

// r[verify creation.library]
// r[verify creation.primitives]
#[test]
fn saved_import_undo_and_extracted_symbol() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let mut p = Project::create(dir.path())?;
    p.insert_at(
        instance("db", "pooled-postgres"),
        pt(50., 10.),
        Some(&Library::builtin()?),
    )?;
    p.save()?;
    p.step_history(Direction::Undo)?;
    p.save()?;
    assert!(Project::open(dir.path())?.catalogue()?.is_empty());
    p.step_history(Direction::Redo)?;
    p.insert_at(
        ModelEdit::Primitive {
            key: "jobs".into(),
            kind: "queue".into(),
        },
        pt(200., 50.),
        None,
    )?;
    p.edit_model(ModelEdit::Extract {
        component: "jobs".into(),
        template: "inbox".into(),
    })?;
    p.save_all()?;
    let reopened = Project::open(dir.path())?;
    assert_eq!(reopened.model, p.model);
    assert!(!fs::read_to_string(dir.path().join("model.kdl"))?.contains("shape="));
    assert_eq!(reopened.model.nodes["jobs"].shape.as_deref(), Some("queue"));
    Ok(())
}
