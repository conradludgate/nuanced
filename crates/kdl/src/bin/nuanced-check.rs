//! Headless validation for pre-commit hooks and continuous integration.
use anyhow::{Result, ensure};
use nuanced_kdl::Project;
use std::path::PathBuf;

fn main() -> Result<()> {
    let roots = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    ensure!(
        !roots.is_empty(),
        "Usage: nuanced-check PROJECT [PROJECT ...]"
    );
    let mut errors = 0;
    for root in roots {
        let issues = match Project::open(&root) {
            Ok(p) => p.issues(),
            Err(e) => vec![format!("{e:#}")],
        };
        if issues.is_empty() {
            println!("{} OK", root.display());
        }
        for issue in issues {
            eprintln!("{} · {issue}", root.display());
            errors += 1;
        }
    }
    ensure!(errors == 0, "{errors} project problem(s)");
    Ok(())
}
