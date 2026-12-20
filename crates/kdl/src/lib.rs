//! Read the draft-1 diagram subset. Retain original text for surgical saves.
use anyhow::{Context, Result, bail, ensure};
use kdl::{KdlDocument, KdlNode};
use nuanced_core::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
mod allocations;
pub use allocations::Allocations;
mod backlinks;
pub use backlinks::{Backlink, BacklinkQuery};
mod canonical;
mod catalogue;
mod check;
pub use catalogue::{Consumer, Location, Template};
mod editing;
pub use editing::Receipt;
mod flows;
pub use nuanced_core::ModelEdit;
mod library;
pub use library::Library;
mod layouts;
mod migrations;
mod procedures;
mod save;
mod storage;
mod visits;
mod workspace;

#[derive(Clone, Debug)]
pub struct Project {
    pub model: Arc<Model>,
    pub layout: Layout,
    pub name: String,
    catalog: Catalog,
    models: BTreeMap<String, Arc<Model>>,
    bindings: BTreeMap<String, String>,
    created_views: BTreeSet<String>,
    history: History<editing::Change>,
    initial_catalog: Catalog,
    initial_files: Arc<Sources>,
    inherited: Layout,
    originals: BTreeMap<String, Layout>,
    others: BTreeMap<String, Layout>,
    files: Arc<Sources>,
    root: PathBuf,
    recovery: Vec<PathBuf>,
    reference: Option<(String, String)>,
}

/// Keep the token spans and the bytes they index in the same revision.
/// Candidate saves share syntax trees with the session baseline.
#[derive(Clone, Debug, Default)]
struct Sources {
    text: BTreeMap<PathBuf, String>,
    syntax: BTreeMap<PathBuf, Arc<KdlDocument>>,
}

impl Sources {
    fn replace(&mut self, path: PathBuf, text: String) -> Result<()> {
        if self.text.get(&path) == Some(&text) {
            return Ok(());
        }
        let doc = parse(&text).with_context(|| path.display().to_string())?;
        self.syntax.insert(path.clone(), Arc::new(doc));
        self.text.insert(path, text);
        Ok(())
    }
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
// r[impl repository.git]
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
// r[impl authoring.text]
// r[impl repository.composition]
impl Project {
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref();
        let recovery = storage::recovery_paths(root).with_context(|| root.display().to_string())?;
        let mut project = Self::read(root).map_err(|error| {
            if recovery.is_empty() {
                error
            } else {
                error.context(format!(
                    "Possible interrupted save. Compare the files in {}",
                    recovery[0].display()
                ))
            }
        })?;
        project.recovery = recovery;
        Ok(project)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn same_sources(&self, other: &Self) -> bool {
        self.files.text == other.files.text
    }

    pub fn recovery_paths(&self) -> &[PathBuf] {
        &self.recovery
    }

    fn read(root: &Path) -> Result<Self> {
        let mut paths = vec![];
        files(root, &mut paths).with_context(|| root.display().to_string())?;
        paths.sort();
        let mut documents = Sources::default();
        for path in paths {
            let text = fs::read_to_string(&path).with_context(|| path.display().to_string())?;
            documents.replace(path, text)?;
        }
        Self::load(root, documents, None)
    }

    // r[impl model.views]
    fn load(root: &Path, documents: Sources, previous: Option<&Catalog>) -> Result<Self> {
        let reference = canonical::declaration(&documents)?
            .map(|(_, n)| -> Result<_> { Ok((arg(n, 0)?.to_owned(), arg(n, 1)?.to_owned())) })
            .transpose()?;
        let mut templates = BTreeMap::new();
        let mut roots = BTreeMap::<String, Vec<Def>>::new();
        let mut bindings = BTreeMap::new();
        for (path, doc) in &documents.syntax {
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
                    "procedure" | "migration" | "flow" | "canonical" => {}
                    _ => bail!("{}: unknown declaration {}", path.display(), n.name()),
                }
            }
        }
        ensure!(!roots.is_empty(), "no components in {}", root.display());
        let default = roots.keys().next().unwrap().clone();
        let ambiguous = roots.len() > 1 && !default.is_empty();
        let mut definitions = BTreeMap::new();
        for (name, defs) in roots {
            definitions.insert(name, definition(defs)?);
        }
        for (t, (path, n)) in templates {
            let mut def = definition(body(n).iter().map(|child| (path, child)).collect())?;
            def.shape = shape(n)?;
            def.label = n
                .get("label")
                .and_then(|v| v.as_string())
                .map(str::to_owned);
            definitions.insert(format!("@{t}"), def);
        }
        let catalog = match previous {
            Some(cache) => cache.reloaded(definitions),
            None => Catalog::new(definitions),
        }
        .map_err(anyhow::Error::msg)?;
        let models = catalog.views(&bindings).map_err(anyhow::Error::msg)?;
        let (mut others, name) = layouts::read(&documents, &models)?;
        for view in others.keys().filter(|k| !k.starts_with('@')) {
            if !bindings.contains_key(view) {
                ensure!(!ambiguous, "layout {view} must name a model");
                bindings.insert(view.clone(), default.clone());
            }
        }
        let model = models.get(&name).unwrap_or(&models[""]).clone();
        let originals = others.clone();
        let layout = others.remove(&name).unwrap();
        let documents = Arc::new(documents);
        let mut project = Self {
            model,
            initial_catalog: catalog.clone(),
            catalog,
            models,
            bindings,
            created_views: BTreeSet::new(),
            history: History::default(),
            initial_files: documents.clone(),
            inherited: Layout::default(),
            layout,
            name,
            originals,
            others,
            files: documents,
            root: root.to_owned(),
            recovery: vec![],
            reference,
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

// Only decode source syntax here. Graph expansion and reference validation
// belong to the same core used for live edits.
fn shape(n: &KdlNode) -> Result<Option<String>> {
    n.get("shape")
        .map(|value| {
            value
                .as_string()
                .context("Expected a shape name")
                .map(str::to_owned)
        })
        .transpose()
}

fn definition<'a>(defs: Vec<Def<'a>>) -> Result<Definition> {
    let mut def = Definition::default();
    for (path, n) in defs {
        let site = || format!("{} at byte {}", path.display(), n.span().offset());
        match n.name().value() {
            "component" => {
                let template = n
                    .get("template")
                    .map(|v| {
                        v.as_string()
                            .context("expected template key")
                            .map(str::to_owned)
                    })
                    .transpose()
                    .with_context(site)?;
                let mut attributes = BTreeMap::new();
                for entry in body(n) {
                    if entry.name().value() == "attributes" {
                        for field in entry.entries() {
                            let name = field
                                .name()
                                .with_context(|| format!("{}: expected a named attribute", site()))?
                                .value();
                            ensure!(
                                attributes
                                    .insert(name.to_owned(), field.value().to_string())
                                    .is_none(),
                                "{}: duplicate attribute {name}",
                                site()
                            );
                        }
                    } else {
                        ensure!(
                            template.is_none(),
                            "{}: cannot mix a template reference and inline {}",
                            site(),
                            entry.name()
                        );
                    }
                }
                let inline = if template.is_none() {
                    let mut def = definition(body(n).iter().map(|child| (path, child)).collect())?;
                    def.shape = shape(n)?;
                    def
                } else {
                    Definition::default()
                };
                def.components.push(Component {
                    key: key(n).with_context(site)?.into(),
                    label: n
                        .get(1)
                        .or(n.get("label"))
                        .and_then(|v| v.as_string())
                        .map(str::to_owned),
                    template,
                    attributes,
                    inline,
                    // r[impl repository.identity]
                    persistent_id: n
                        .get("id")
                        .map(|v| {
                            v.as_string()
                                .filter(|v| !v.is_empty())
                                .map(str::to_owned)
                                .context("expected a non-empty component id")
                        })
                        .transpose()
                        .with_context(site)?,
                    origin: Some(site()),
                });
            }
            "in" | "out" => {
                for i in 0..n.entries().len() {
                    def.port(arg(n, i).with_context(site)?, n.name().value() == "out")
                        .map_err(anyhow::Error::msg)
                        .with_context(site)?;
                }
            }
            "edge" | "wire" => {
                let edge = n.name().value() == "edge";
                let i = usize::from(edge);
                def.links.push(Connection {
                    key: if edge {
                        Some(key(n).with_context(site)?.into())
                    } else {
                        None
                    },
                    from: arg(n, i).with_context(site)?.into(),
                    to: arg(n, i + 1).with_context(site)?.into(),
                    origin: Some(site()),
                });
            }
            "example" => {
                let name = key(n).with_context(site)?;
                let example = flows::decode_example(n).with_context(site)?;
                ensure!(
                    def.examples.insert(name.into(), example).is_none(),
                    "{}: duplicate example {name}",
                    site()
                );
            }
            "path" => {
                let name = key(n).with_context(site)?;
                let mut steps = vec![];
                for step in body(n) {
                    ensure!(
                        step.name().value() == "step",
                        "{}: expected step in path {name}",
                        site()
                    );
                    steps.push(arg(step, 0).with_context(site)?.into());
                }
                ensure!(
                    def.paths.insert(name.into(), steps).is_none(),
                    "{}: duplicate path {name}",
                    site()
                );
            }
            "attributes" => {}
            _ => bail!("{}: unknown {}", site(), n.name()),
        }
    }
    Ok(def)
}
