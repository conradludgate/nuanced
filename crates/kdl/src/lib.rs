//! Read the draft-1 diagram subset. Retain original text for surgical saves.
use anyhow::{Context, Result, bail, ensure};
use kdl::{KdlDocument, KdlNode};
use nuanced_core::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};
mod save;

#[derive(Debug)]
pub struct Project {
    pub model: Model,
    pub layout: Layout,
    pub name: String,
    original: Layout,
    path: PathBuf,
    text: Option<String>,
}

fn parse(text: &str) -> Result<KdlDocument> {
    let doc = text
        .parse::<KdlDocument>()
        .map_err(|e| anyhow::anyhow!("{e:?}"))?;
    let h = doc.nodes().first().context("missing revision")?;
    ensure!(
        h.name().value() == "nuanced" && arg(h, 0)? == "draft-1",
        "unsupported revision (expected nuanced draft-1)"
    );
    Ok(doc)
}
fn arg(n: &KdlNode, i: usize) -> Result<&str> {
    n.get(i)
        .and_then(|v| v.as_string())
        .with_context(|| format!("expected name at argument {} of {}", i + 1, n.name()))
}
fn body(n: &KdlNode) -> &[KdlNode] {
    n.children().map(|d| d.nodes()).unwrap_or_default()
}
fn key(n: &KdlNode) -> Result<&str> {
    let name = arg(n, 0)?;
    ensure!(
        !name.is_empty() && !name.contains('.') && name != "self",
        "invalid key {name}"
    );
    Ok(name)
}
fn files(root: &Path, paths: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        let ty = entry.file_type()?;
        if ty.is_dir() && !entry.file_name().to_string_lossy().starts_with('.') {
            files(&path, paths)?;
        }
        if ty.is_file() && path.extension().is_some_and(|e| e == "kdl") {
            paths.push(path)
        }
    }
    Ok(())
}
type Def<'a> = (&'a Path, &'a KdlNode);

// r[impl desktop.offline]
// r[impl repository.composition]
impl Project {
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref();
        let mut paths = vec![];
        files(root, &mut paths).with_context(|| root.display().to_string())?;
        paths.sort();
        let mut sources = vec![];
        for path in paths {
            let text = fs::read_to_string(&path).with_context(|| path.display().to_string())?;
            let doc = parse(&text).with_context(|| path.display().to_string())?;
            sources.push((path, text, doc));
        }
        let mut templates = BTreeMap::new();
        let mut top = vec![];
        let mut selected = None;
        for (path, text, doc) in &sources {
            for n in &doc.nodes()[1..] {
                let def = (path.as_path(), n);
                match n.name().value() {
                    "template" => {
                        let k = key(n).with_context(|| path.display().to_string())?;
                        ensure!(
                            templates.insert(k, def).is_none(),
                            "{}: duplicate template {k}",
                            path.display()
                        );
                    }
                    "component" | "edge" => top.push(def),
                    "layout" => {
                        if selected.is_none() {
                            selected = Some((path, text, n))
                        }
                    }
                    "migration" | "flow" => {}
                    _ => bail!("{}: unknown declaration {}", path.display(), n.name()),
                }
            }
        }
        let mut model = Model::default();
        model.nodes.insert(String::new(), Node::default());
        resolve(&mut model, "", top, &templates, &mut vec![])?;
        ensure!(model.nodes.len() > 1, "no components in {}", root.display());
        let (path, text, name, layout) = if let Some((path, text, n)) = selected {
            let layout = read_layout(n, &model).with_context(|| path.display().to_string())?;
            (path.clone(), Some(text.clone()), key(n)?.to_owned(), layout)
        } else {
            (
                root.join("layouts.kdl"),
                None,
                "connections".into(),
                Layout::default(),
            )
        };
        Ok(Self {
            model,
            original: layout.clone(),
            layout,
            path,
            text,
            name,
        })
    }
    pub fn dirty(&self) -> bool {
        self.layout != self.original
    }
}

// r[impl component.definition]
fn resolve<'a>(
    m: &mut Model,
    scope: &str,
    defs: Vec<Def<'a>>,
    templates: &BTreeMap<&str, Def<'a>>,
    stack: &mut Vec<String>,
) -> Result<()> {
    let mut links = vec![];
    let mut names = BTreeSet::new();
    for (path, n) in defs {
        let context = || format!("{} at byte {} ({scope})", path.display(), n.span().offset());
        match n.name().value() {
            "component" => {
                let id = child(scope, key(n).with_context(context)?);
                ensure!(names.insert(key(n)?), "{}: duplicate {id}", context());
                let template = n
                    .get("template")
                    .map(|v| v.as_string().context("expected template key"))
                    .transpose()
                    .with_context(context)?;
                let (file, definition) = if let Some(t) = template {
                    ensure!(
                        !stack.iter().any(|s| s == t),
                        "{}: recursive template {t}",
                        context()
                    );
                    stack.push(t.into());
                    *templates
                        .get(t)
                        .with_context(|| format!("{}: unknown template {t}", context()))?
                } else {
                    (path, n)
                };
                let label = n
                    .get(1)
                    .or(n.get("label"))
                    .or(definition.get("label"))
                    .and_then(|v| v.as_string())
                    .unwrap_or(key(n)?);
                m.nodes.get_mut(scope).unwrap().children.push(id.clone());
                m.nodes.insert(
                    id.clone(),
                    Node {
                        label: label.into(),
                        persistent_id: n.get("id").and_then(|v| v.as_string()).map(str::to_owned),
                        ..Node::default()
                    },
                );
                resolve(
                    m,
                    &id,
                    body(definition).iter().map(|c| (file, c)).collect(),
                    templates,
                    stack,
                )?;
                if template.is_some() {
                    stack.pop();
                }
            }
            "in" | "out" => {
                let node = m.nodes.get_mut(scope).unwrap();
                for i in 0..n.entries().len() {
                    let p = arg(n, i).with_context(context)?.to_owned();
                    ensure!(
                        !node.inputs.contains(&p) && !node.outputs.contains(&p),
                        "{}: duplicate port {p}",
                        context()
                    );
                    if n.name().value() == "in" {
                        node.inputs.push(p)
                    } else {
                        node.outputs.push(p)
                    }
                }
            }
            "edge" | "wire" => links.push((path, n)),
            "attributes" | "path" => {}
            _ => bail!("{}: unknown {}", context(), n.name()),
        }
    }
    for (path, n) in links {
        let wire = n.name().value() == "wire";
        let i = usize::from(!wire);
        let context = || format!("{} at byte {} ({scope})", path.display(), n.span().offset());
        let end = |idx, source| {
            m.endpoint(scope, arg(n, idx)?, source, wire)
                .map_err(anyhow::Error::msg)
        };
        let from = end(i, true).with_context(context)?;
        let to = end(i + 1, false).with_context(context)?;
        ensure!(
            !wire || (from.node == scope) != (to.node == scope),
            "{}: wire needs one boundary",
            context()
        );
        let name = if wire {
            format!("{} → {}", arg(n, 0)?, arg(n, 1)?)
        } else {
            let k = key(n).with_context(context)?;
            ensure!(names.insert(k), "{}: duplicate {k}", context());
            child(scope, k)
        };
        m.links.push(Link {
            scope: scope.into(),
            name,
            from,
            to,
        });
    }
    Ok(())
}
fn read_layout(n: &KdlNode, m: &Model) -> Result<Layout> {
    let mut l = Layout::default();
    for line in body(n) {
        let id = arg(line, 0)?;
        ensure!(
            m.nodes.contains_key(id) && !id.is_empty(),
            "unknown target {id}"
        );
        match line.name().value() {
            "expand" => ensure!(l.expanded.insert(id.into()), "duplicate expansion {id}"),
            "focus" => {
                for i in 0..line.entries().len() {
                    let target = arg(line, i)?;
                    ensure!(m.nodes.contains_key(target), "unknown focus {target}");
                    l.focus.push(target.into());
                }
            }
            "place" => {
                let coord = |i: usize| {
                    line.get(i)
                        .and_then(|v| v.as_integer())
                        .filter(|v| v.abs_diff(0) <= 16_000_000)
                        .map(|v| v as f32)
                        .context("expected integer coordinate")
                };
                ensure!(
                    l.places
                        .insert(id.into(), pt(coord(1)?, coord(2)?))
                        .is_none(),
                    "duplicate placement {id}"
                );
            }
            _ => bail!("unknown layout entry {}", line.name()),
        }
    }
    Ok(l)
}
