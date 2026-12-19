//! Preview a batch of placement edits. Only --save writes to disk.
use anyhow::{Result, ensure};
use nuanced_core::{Graphlay, pt};
use nuanced_kdl::Project;

fn main() -> Result<()> {
    let mut args: Vec<_> = std::env::args().skip(1).collect();
    let save = args.last().is_some_and(|s| s == "--save");
    if save {
        args.pop();
    }
    ensure!(
        args.len() >= 5 && (args.len() - 2).is_multiple_of(3),
        "usage: place DIRECTORY VIEW ID X Y [ID X Y ...] [--save]"
    );
    let mut p = Project::open(&args[0])?;
    p.switch(&args[1])?;
    let mut moves = Vec::new();
    for triple in args[2..].as_chunks::<3>().0 {
        moves.push((
            triple[0].clone(),
            pt(
                triple[1].parse::<i32>()? as f32,
                triple[2].parse::<i32>()? as f32,
            ),
        ));
    }
    let scene = p.place_components(&Graphlay, &moves)?;
    for (id, target) in &moves {
        let end = scene.local(id);
        println!(
            "{id} requested ({}, {}), resolved ({}, {})",
            target.x, target.y, end.x, end.y
        );
    }
    if save {
        p.save()?;
    }
    Ok(())
}
