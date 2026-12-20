//! Source-level references. Traversing projected graphs here would report
//! the same declaration once for every expanded copy of its parent.
use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location {
    pub path: PathBuf,
    pub line: usize,
    pub draft: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Consumer {
    pub scope: String,
    pub component: String,
    pub location: Location,
}

#[derive(Debug)]
pub struct Template {
    pub name: String,
    pub label: Option<String>,
    pub shape: Option<String>,
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub location: Location,
    pub consumers: Vec<Consumer>,
}

struct Source<'a> {
    path: &'a Path,
    starts: Vec<usize>,
    draft: bool,
}

impl Source<'_> {
    fn location(&self, n: &KdlNode) -> Location {
        Location {
            path: self.path.into(),
            line: self
                .starts
                .partition_point(|&start| start <= n.span().offset()),
            draft: self.draft,
        }
    }

    fn components(
        &self,
        nodes: &[KdlNode],
        scope: &str,
        parent: &str,
        uses: &mut BTreeMap<String, Vec<Consumer>>,
    ) -> Result<()> {
        for n in nodes.iter().filter(|n| n.name().value() == "component") {
            let component = child(parent, key(n)?);
            if let Some(name) = n.get("template").and_then(|v| v.as_string()) {
                uses.entry(name.into()).or_default().push(Consumer {
                    component,
                    scope: scope.into(),
                    location: self.location(n),
                });
            } else {
                self.components(body(n), scope, &component, uses)?;
            }
        }
        Ok(())
    }
}

impl Project {
    // r[impl catalogue.discovery]
    // r[impl catalogue.consumers]
    pub fn catalogue(&self) -> Result<Vec<Template>> {
        // Read saved locations directly unless there are structural drafts.
        // New declarations then use the proposed path and line from replay.
        let draft;
        let sources = if self
            .originals
            .keys()
            .any(|name| self.history.model_dirty(name))
        {
            draft = self.replay(Revision::Current)?;
            &draft
        } else {
            self.files.as_ref()
        };
        let mut definitions = BTreeMap::new();
        let mut uses = BTreeMap::new();
        for (path, doc) in &sources.syntax {
            let text = &sources.text[path];
            let source = Source {
                path: path.strip_prefix(&self.root)?,
                starts: std::iter::once(0)
                    .chain(text.match_indices('\n').map(|(i, _)| i + 1))
                    .collect(),
                draft: self.files.text.get(path) != Some(text),
            };
            source.components(doc.nodes(), "", "", &mut uses)?;
            for node in doc.nodes() {
                match node.name().value() {
                    "template" => {
                        let name = key(node)?;
                        definitions.insert(name, source.location(node));
                        source.components(body(node), &format!("@{name}"), "", &mut uses)?;
                    }
                    "model" => source.components(body(node), key(node)?, "", &mut uses)?,
                    _ => {}
                }
            }
        }
        definitions
            .into_iter()
            .map(|(name, location)| {
                let def = self
                    .catalog
                    .definition(&format!("@{name}"))
                    .context("missing template definition")?;
                Ok(Template {
                    name: name.into(),
                    location,
                    label: def.label.clone(),
                    shape: def.shape.clone(),
                    inputs: def.inputs.clone(),
                    outputs: def.outputs.clone(),
                    consumers: uses.remove(name).unwrap_or_default(),
                })
            })
            .collect()
    }

    pub fn consumer_view(&self, scope: &str) -> Option<&str> {
        if self.model_name() == scope {
            return Some(&self.name);
        }
        if scope.starts_with('@') {
            return self
                .originals
                .get_key_value(scope)
                .map(|(key, _)| key.as_str());
        }
        self.bindings
            .iter()
            .find(|(_, target)| *target == scope)
            .map(|(key, _)| key.as_str())
    }
}
