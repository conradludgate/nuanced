//! Read the draft-1 diagram subset. Retain original text for surgical saves.
use anyhow::{Context, Result, bail, ensure};
use kdl::{KdlDocument, KdlNode};
use nuanced_core::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Arc,
};
mod editing;
pub use editing::ModelEdit;
mod layouts;
mod save;
mod workspace;

#[derive(Debug)]
pub struct Project {
    pub model: Arc<Model>,
    pub layout: Layout,
    pub name: String,
    models: BTreeMap<String, Arc<Model>>,
    bindings: BTreeMap<String, String>,
    pending: Vec<editing::Change>,
    inherited: Layout,
    originals: BTreeMap<String, Layout>,
    others: BTreeMap<String, Layout>,
    files: BTreeMap<PathBuf, String>,
    root: PathBuf,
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
        let mut documents = BTreeMap::new();
        for path in paths {
            let text = fs::read_to_string(&path).with_context(|| path.display().to_string())?;
            documents.insert(path, text);
        }
        Self::load(root, documents)
    }

    // r[impl model.views]
    fn load(root: &Path, documents: BTreeMap<PathBuf, String>) -> Result<Self> {
        let mut sources = vec![];
        for (path, text) in &documents {
            let doc = parse(text).with_context(|| path.display().to_string())?;
            sources.push((path, doc));
        }
        let mut templates = BTreeMap::new();
        let mut roots = BTreeMap::<String, Vec<Def>>::new();
        let mut bindings = BTreeMap::new();
        for (path, doc) in &sources {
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
                    "component" | "edge" => roots.entry(String::new()).or_default().push(def),
                    "model" => {
                        let name = key(n)?;
                        ensure!(!name.starts_with('@'), "invalid model name {name}");
                        roots
                            .entry(name.into())
                            .or_default()
                            .extend(body(n).iter().map(|node| (path.as_path(), node)));
                    }
                    "layout" => {
                        if let Some(value) = n.get("model") {
                            let target = value.as_string().context("expected model name")?;
                            let name = key(n)?;
                            if let Some(old) = bindings.insert(name.to_owned(), target.to_owned()) {
                                ensure!(old == target, "conflicting models for layout {name}");
                            }
                        }
                    }
                    "template-layout" => {}
                    "migration" | "flow" => {}
                    _ => bail!("{}: unknown declaration {}", path.display(), n.name()),
                }
            }
        }
        ensure!(!roots.is_empty(), "no components in {}", root.display());
        let mut resolved = BTreeMap::new();
        for (name, defs) in roots {
            let mut model = Model::default();
            model.nodes.insert(String::new(), Node::default());
            resolve(&mut model, "", defs, &templates, &mut vec![])?;
            resolved.insert(name, Arc::new(model));
        }
        let default = resolved.keys().next().unwrap().clone();
        let mut models = BTreeMap::from([(String::new(), resolved[&default].clone())]);
        for (name, target) in &bindings {
            let m = resolved
                .get(target)
                .with_context(|| format!("unknown model {target} for layout {name}"))?;
            models.insert(name.clone(), m.clone());
        }
        for (t, (path, n)) in &templates {
            let mut local = Model::default();
            local.nodes.insert(
                String::new(),
                Node {
                    template: Some(t.to_string()),
                    ..Node::default()
                },
            );
            resolve(
                &mut local,
                "",
                body(n).iter().map(|c| (*path, c)).collect(),
                &templates,
                &mut vec![t.to_string()],
            )?;
            // An isolated template has no external connections to draw.
            local
                .links
                .retain(|e| !e.from.node.is_empty() && !e.to.node.is_empty());
            models.insert(format!("@{t}"), Arc::new(local));
        }
        let (mut others, name) = layouts::read(&documents, &models)?;
        for view in others.keys().filter(|k| !k.starts_with('@')) {
            if !bindings.contains_key(view) {
                ensure!(
                    resolved.len() == 1 || default.is_empty(),
                    "layout {view} must name a model"
                );
                bindings.insert(view.clone(), default.clone());
            }
        }
        let model = models.get(&name).unwrap_or(&models[""]).clone();
        let originals = others.clone();
        let layout = others.remove(&name).unwrap();
        let mut project = Self {
            model,
            models,
            bindings,
            pending: vec![],
            inherited: Layout::default(),
            layout,
            name,
            originals,
            others,
            files: documents,
            root: root.to_owned(),
        };
        project.refresh();
        Ok(project)
    }
    pub fn names(&self) -> Vec<String> {
        self.originals.keys().cloned().collect()
    }
    // r[impl layout.composition]
    pub fn switch(&mut self, name: &str) -> Result<()> {
        if name == self.name {
            return Ok(());
        }
        let next = self.others.remove(name).context("unknown layout")?;
        let old = std::mem::replace(&mut self.name, name.into());
        self.others
            .insert(old, std::mem::replace(&mut self.layout, next));
        self.model = self.models.get(name).unwrap_or(&self.models[""]).clone();
        self.refresh();
        Ok(())
    }
    pub fn dirty(&self) -> bool {
        self.originals.keys().any(|name| self.is_dirty(name))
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
                        template: template.map(str::to_string),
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
