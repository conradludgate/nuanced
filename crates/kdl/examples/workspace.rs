//! Repeated structural edits and saves in an isolated temporary project.
use nuanced_core::{Direction, pt};
use nuanced_kdl::{ModelEdit, Project};
use std::{
    fs,
    time::{Duration, Instant},
};

fn main() -> anyhow::Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let count = args.get(1).map_or(Ok(100), |s| s.parse::<usize>())?;
    let unrelated = args.get(2).map_or(Ok(20), |s| s.parse::<usize>())?;
    assert!(count > 0);
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::write(
        root.join("active.kdl"),
        "nuanced draft-1\nmodel active { component client }\nlayout review model=active\n",
    )?;
    for i in 0..unrelated {
        let fields = (0..20)
            .map(|j| format!("    component service{j}\n"))
            .collect::<String>();
        fs::write(
            root.join(format!("scope{i}.kdl")),
            format!(
                "nuanced draft-1\nmodel scope{i} {{\n{fields}}}\nlayout view{i} model=scope{i}\n"
            ),
        )?;
    }
    let start = Instant::now();
    let mut p = Project::open(root)?;
    println!("Open {} files: {:?}", unrelated + 1, start.elapsed());
    let mut edits = vec![];
    for i in 0..count {
        let label = ModelEdit::Label {
            component: "client".into(),
            label: format!("Client {i}"),
        };
        let start = Instant::now();
        p.edit_model(label)?;
        edits.push(start.elapsed());
    }
    edits.sort();
    println!(
        "{count} edits: p50 {:?}, p95 {:?}",
        edits[count / 2],
        edits[count * 95 / 100]
    );
    let start = Instant::now();
    p.save()?;
    println!("Save: {:?}", start.elapsed());
    assert_eq!(
        Project::open(root)?.model.nodes["client"].label,
        format!("Client {}", count - 1)
    );
    let start = Instant::now();
    p.step_history(Direction::Undo)?;
    p.step_history(Direction::Redo)?;
    println!("Undo + redo: {:?}", start.elapsed());
    let mut total = Duration::ZERO;
    for i in 1..=5 {
        p.edit_layout(|l| {
            l.places.insert("client".into(), pt(10., i as f32));
        })?;
        let start = Instant::now();
        p.save()?;
        total += start.elapsed();
    }
    println!("Subsequent placement save mean: {:?}", total / 5);
    assert_eq!(Project::open(root)?.layout.places["client"], pt(10., 5.));
    for i in 0..count {
        p.edit_model(ModelEdit::Add {
            key: format!("worker{i}"),
            template: None,
        })?;
    }
    let start = Instant::now();
    p.save()?;
    println!("Save {count} additions: {:?}", start.elapsed());
    assert_eq!(
        Project::open(root)?.model.nodes[""].children.len(),
        count + 1
    );
    Ok(())
}
