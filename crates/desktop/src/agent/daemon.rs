//! One project per stdio connection. No window, listener or editor state.
use super::*;
use std::{io, path::PathBuf};

struct Workspace {
    project: Project,
    revision: u64,
    selection: BTreeSet<String>,
}

impl Workspace {
    fn open(path: PathBuf, view: Option<String>) -> Result<Self> {
        let mut project = Project::open(path)?;
        if let Some(name) = view {
            project.switch(&name)?;
        }
        Ok(Self {
            project,
            revision: 0,
            selection: Default::default(),
        })
    }

    fn call(&mut self, tool: &str, args: &Value) -> Result<Reply> {
        // Check every source, including files owned by other views. Publication
        // also checks the baseline again immediately before replacing files.
        let mut next = Project::open(self.project.root())?;
        if !next.same_sources(&self.project) {
            self.revision += 1;
            self.selection.clear();
        }
        if next.names().contains(&self.project.name) {
            next.switch(&self.project.name)?;
        }
        self.project = next;
        let p = &self.project;
        let scene = Layered.arrange(&p.model, &p.resolved());
        match tool {
            "nuanced_inspect" => {
                let mut data = inspect(p, &scene, self.revision);
                data["selection"] = json!(self.selection);
                Ok(Reply::Text(data))
            }
            "nuanced_render" => {
                let format = field(args, "format")?;
                ensure!(matches!(format, "png" | "svg"), "Choose svg or png");
                Ok(Reply::Render(export::diagram(p, &scene), format == "png"))
            }
            _ => {
                ensure!(
                    args["revision"].as_u64() == Some(self.revision)
                        && args["view"].as_str() == Some(&p.name),
                    "Stale view or revision. Inspect again."
                );
                if tool == "nuanced_select" {
                    let ids = args["ids"]
                        .as_array()
                        .context("Expected ids")?
                        .iter()
                        .map(|v| {
                            let key = v.as_str().context("Expected an id")?;
                            ensure!(scene.boxes.contains_key(key), "No visible component {key}");
                            Ok(key.to_owned())
                        })
                        .collect::<Result<_>>()?;
                    self.selection = ids;
                    return Ok(Reply::Text(json!({"selection":self.selection})));
                }
                field(args, "reason")?;
                ensure!(
                    p.recovery_paths().is_empty(),
                    "Resolve interrupted save before editing"
                );
                let mut selection = BTreeSet::new();
                let mut candidate = p.clone();
                let diff = apply(&mut candidate, &scene, tool, args, &mut selection)?;
                candidate.save()?;
                self.project = candidate;
                self.selection = selection;
                self.revision += 1;
                Ok(Reply::Text(
                    json!({"view":self.project.name,"revision":self.revision,"saved":true,"diff":diff}),
                ))
            }
        }
    }
}

// r[impl agent.daemon]
pub fn daemon() -> Result<()> {
    let mut args = std::env::args_os().skip(2);
    let root = PathBuf::from(
        args.next()
            .context("Expected --mcp PROJECT [--view NAME]")?,
    )
    .canonicalize()?;
    let view = match args.next() {
        None => None,
        Some(a) if a == "--view" => Some(
            args.next()
                .and_then(|v| v.into_string().ok())
                .context("Expected a view name")?,
        ),
        _ => bail!("Expected --view NAME"),
    };
    ensure!(args.next().is_none(), "Unexpected arguments");
    let mut workspace = Workspace::open(root, view)?;
    protocol::serve(
        protocol::Target::Disk,
        io::stdin().lock(),
        io::stdout().lock(),
        |tool, args| workspace.call(tool, args),
    )
}

// r[verify agent.daemon]
#[core::prelude::v1::test]
fn disk_changes_invalidate_revisions() -> Result<()> {
    let dir = tempfile::tempdir()?;
    Project::create(dir.path())?;
    let mut a = Workspace::open(dir.path().into(), None)?;
    let mut b = Workspace::open(dir.path().into(), None)?;
    let args =
        json!({"view":"overview","revision":0,"kind":"service","id":"api","reason":"Create"});
    a.call("nuanced_add", &args)?;
    assert!(Project::open(dir.path())?.model.nodes.contains_key("api"));
    assert!(
        b.call(
            "nuanced_add",
            &json!({"view":"overview","revision":0,"kind":"service","id":"stale","reason":"Add"})
        )
        .is_err()
    );
    assert!(
        matches!(b.call("nuanced_render",&json!({"format":"svg"}))?,Reply::Render(s,false) if s.contains("api"))
    );
    assert!(!Project::open(dir.path())?.model.nodes.contains_key("stale"));
    Ok(())
}
