//! Editable architecture definitions and the graphs projected from them.
//! A definition contains local keys. Only the projection expands instances.
use super::*;
use std::sync::Arc;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Definition {
    pub shape: Option<String>,
    pub label: Option<String>,
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub components: Vec<Component>,
    pub links: Vec<Connection>,
    pub paths: BTreeMap<String, Vec<String>>,
    pub examples: BTreeMap<String, FlowExample>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Component {
    pub key: String,
    pub label: Option<String>,
    pub persistent_id: Option<String>,
    pub attributes: BTreeMap<String, String>,
    pub template: Option<String>,
    pub inline: Definition,
    pub origin: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    /// Boundary wires have no edge key.
    pub key: Option<String>,
    pub from: String,
    pub to: String,
    pub origin: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Catalog {
    definitions: BTreeMap<String, Arc<Definition>>,
    graphs: BTreeMap<String, Arc<Model>>,
    consumers: BTreeMap<String, BTreeSet<String>>,
}

fn diagnostic(origin: &Option<String>, message: String) -> String {
    match origin {
        Some(site) => format!("{site}: {message}"),
        None => message,
    }
}

impl Catalog {
    pub fn new(definitions: BTreeMap<String, Definition>) -> Result<Self, String> {
        let mut catalog = Self {
            definitions: definitions
                .into_iter()
                .map(|(k, d)| (k, Arc::new(d)))
                .collect(),
            graphs: BTreeMap::new(),
            consumers: BTreeMap::new(),
        };
        for name in catalog.definitions.keys().cloned().collect::<Vec<_>>() {
            catalog.rebuild(&name)?;
        }
        Ok(catalog)
    }

    /// Reuse a projection only when its definition and all its templates
    /// match. The reverse index includes indirect consumers.
    // r[impl workspace.incremental]
    pub fn reloaded(&self, definitions: BTreeMap<String, Definition>) -> Result<Self, String> {
        let mut next = self.clone();
        let mut affected = BTreeSet::new();
        for key in self.definitions.keys() {
            if !definitions.contains_key(key) {
                next.definitions.remove(key);
                next.graphs.remove(key);
                for users in next.consumers.values_mut() {
                    users.remove(key);
                }
                affected.insert(key.clone());
            }
        }
        for (key, definition) in definitions {
            if self.definitions.get(&key).map(Arc::as_ref) != Some(&definition) {
                affected.insert(key.clone());
                next.definitions.insert(key, Arc::new(definition));
            }
        }
        for key in affected.clone() {
            if let Some(template) = key.strip_prefix('@')
                && let Some(users) = self.consumers.get(template)
            {
                affected.extend(users.iter().cloned());
            }
        }
        for key in affected {
            if next.definitions.contains_key(&key) {
                next.rebuild(&key)?;
            }
        }
        Ok(next)
    }

    pub fn with_templates(
        &self,
        imports: &BTreeMap<String, Arc<Definition>>,
    ) -> Result<Self, String> {
        let mut next = self.clone();
        for (name, definition) in imports {
            if !name.starts_with('@')
                || next
                    .definitions
                    .insert(name.clone(), definition.clone())
                    .is_some()
            {
                return Err(format!("Duplicate template {name}"));
            }
        }
        for name in imports.keys() {
            next.rebuild(name)?;
        }
        Ok(next)
    }

    pub fn same_graphs(&self, other: &Self) -> bool {
        self.graphs == other.graphs
    }

    pub fn graph(&self, name: &str) -> Option<&Arc<Model>> {
        self.graphs.get(name)
    }

    /// Bind view names to the same immutable graph revision. A template is
    /// addressable directly as @name, independently of its consumers.
    pub fn views(
        &self,
        bindings: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, Arc<Model>>, String> {
        let mut views = BTreeMap::new();
        for (name, graph) in &self.graphs {
            if name.starts_with('@') {
                views.insert(name.clone(), graph.clone());
            } else if !views.contains_key("") {
                views.insert(String::new(), graph.clone());
            }
        }
        for (view, target) in bindings {
            let graph = self
                .graph(target)
                .filter(|_| !target.starts_with('@'))
                .ok_or_else(|| format!("unknown model {target} for layout {view}"))?;
            views.insert(view.clone(), graph.clone());
        }
        Ok(views)
    }

    fn resolve(&self, name: &str) -> Result<Arc<Model>, String> {
        let mut graph = Model::default();
        let template = name.strip_prefix('@').map(str::to_owned);
        let mut stack: Vec<_> = template.iter().cloned().collect();
        graph.nodes.insert(
            String::new(),
            Node {
                template,
                ..Node::default()
            },
        );
        self.expand(&mut graph, "", &self.definitions[name], &mut stack)?;
        // Standalone template tabs have no surrounding box. Boundary wires
        // remain in the definition and are projected into every instance.
        graph
            .links
            .retain(|e| !e.from.node.is_empty() && !e.to.node.is_empty());
        Ok(Arc::new(graph))
    }

    // r[impl component.definition]
    // r[impl catalogue.reuse]
    fn expand(
        &self,
        graph: &mut Model,
        scope: &str,
        def: &Definition,
        stack: &mut Vec<String>,
    ) -> Result<(), String> {
        let node = graph.nodes.get_mut(scope).unwrap();
        node.inputs.clone_from(&def.inputs);
        node.outputs.clone_from(&def.outputs);
        let mut names = BTreeSet::new();
        for c in &def.components {
            let id = child(scope, &c.key);
            if !names.insert(&c.key) {
                return Err(diagnostic(&c.origin, format!("duplicate {id}")));
            }
            let body = if let Some(t) = &c.template {
                if stack.contains(t) {
                    return Err(diagnostic(&c.origin, format!("recursive template {t}")));
                }
                stack.push(t.clone());
                self.definitions
                    .get(&format!("@{t}"))
                    .ok_or_else(|| diagnostic(&c.origin, format!("unknown template {t}")))?
                    .as_ref()
            } else {
                &c.inline
            };
            graph
                .nodes
                .get_mut(scope)
                .unwrap()
                .children
                .push(id.clone());
            graph.nodes.insert(
                id.clone(),
                Node {
                    shape: body.shape.clone(),
                    label: c
                        .label
                        .as_ref()
                        .or(body.label.as_ref())
                        .unwrap_or(&c.key)
                        .clone(),
                    template: c.template.clone(),
                    persistent_id: c.persistent_id.clone(),
                    attributes: c.attributes.clone(),
                    ..Node::default()
                },
            );
            self.expand(graph, &id, body, stack)?;
            if c.template.is_some() {
                stack.pop();
            }
        }
        let mut wires = BTreeSet::new();
        for link in &def.links {
            let wire = link.key.is_none();
            let context = |message| diagnostic(&link.origin, message);
            let from = graph
                .endpoint(scope, &link.from, true, wire)
                .map_err(context)?;
            let to = graph
                .endpoint(scope, &link.to, false, wire)
                .map_err(context)?;
            let name = if let Some(key) = &link.key {
                if !names.insert(key) {
                    return Err(context(format!("duplicate {key}")));
                }
                child(scope, key)
            } else {
                if !wires.insert((&link.from, &link.to)) {
                    return Err(context(format!(
                        "duplicate wire {} → {}",
                        link.from, link.to
                    )));
                }
                if (from.node == scope) == (to.node == scope) {
                    return Err(context("wire needs one boundary".into()));
                }
                format!("{} → {}", link.from, link.to)
            };
            graph.links.push(Link {
                scope: scope.into(),
                name,
                from,
                to,
            });
        }
        Ok(())
    }
}

impl Definition {
    pub fn port(&mut self, name: &str, output: bool) -> Result<(), String> {
        if name.is_empty() || name.contains('.') {
            return Err(format!("invalid port name {name}"));
        }
        if self.inputs.iter().chain(&self.outputs).any(|p| p == name) {
            return Err(format!("duplicate port {name}"));
        }
        let ports = if output {
            &mut self.outputs
        } else {
            &mut self.inputs
        };
        ports.push(name.into());
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ModelEdit {
    Primitive {
        key: String,
        kind: String,
    },
    Reconnect {
        key: String,
        from: String,
        to: String,
    },
    Disconnect {
        key: String,
    },
    Remove {
        component: String,
    },
    Attribute {
        component: String,
        key: String,
        value: Option<String>,
    },
    AssignId {
        component: String,
        id: String,
    },
    Add {
        key: String,
        template: Option<String>,
    },
    Label {
        component: String,
        label: String,
    },
    Port {
        component: String,
        name: String,
        output: bool,
    },
    Connect {
        key: String,
        from: String,
        to: String,
    },
    Wire {
        from: String,
        to: String,
    },
    Extract {
        component: String,
        template: String,
    },
    Fork {
        component: String,
        template: String,
    },
}

fn valid_key(key: &str) -> Result<(), String> {
    if key.is_empty() || key.contains('.') || key == "self" {
        return Err(format!("invalid key {key}"));
    }
    Ok(())
}

impl Definition {
    fn component_mut(&mut self, key: &str) -> Result<&mut Component, String> {
        self.components
            .iter_mut()
            .find(|c| c.key == key)
            .ok_or_else(|| format!("no local declaration for {key}"))
    }
    fn clear_ids(&mut self) {
        for c in &mut self.components {
            c.persistent_id = None;
            c.inline.clear_ids();
        }
    }
}

impl Catalog {
    fn rebuild(&mut self, name: &str) -> Result<(), String> {
        let graph = self.resolve(name)?;
        if let Some(old) = self.graphs.get(name) {
            for t in old.nodes.values().filter_map(|n| n.template.as_ref()) {
                if let Some(users) = self.consumers.get_mut(t) {
                    users.remove(name);
                }
            }
        }
        for t in graph.nodes.values().filter_map(|n| n.template.as_ref()) {
            self.consumers
                .entry(t.clone())
                .or_default()
                .insert(name.into());
        }
        self.graphs.insert(name.into(), graph);
        Ok(())
    }

    /// Build a candidate revision without mutating the current workspace.
    /// Only the changed definition and graphs containing its instances are
    /// rebuilt. Multiple views share one projection of a model.
    // r[impl workspace.incremental]
    pub fn edited(&self, scope: &str, edit: &ModelEdit) -> Result<Self, String> {
        self.edited_with_snapshot(scope, edit, None)
    }

    pub fn definition(&self, scope: &str) -> Option<&Arc<Definition>> {
        self.definitions.get(scope)
    }

    /// A fork copies the definition at the time of the original action.
    pub fn edited_with_snapshot(
        &self,
        scope: &str,
        edit: &ModelEdit,
        snapshot: Option<&Definition>,
    ) -> Result<Self, String> {
        let mut next = self.clone();
        let mut affected = scope
            .strip_prefix('@')
            .and_then(|t| self.consumers.get(t))
            .cloned()
            .unwrap_or_default();
        affected.insert(scope.to_owned());
        let def = Arc::make_mut(
            next.definitions
                .get_mut(scope)
                .ok_or_else(|| format!("unknown model {scope}"))?,
        );
        match edit {
            ModelEdit::Primitive { key, kind } => {
                valid_key(key)?;
                let preset = primitive(kind).ok_or("Unknown primitive")?;
                def.components.push(preset.component(key));
            }
            ModelEdit::Add { key, template } => {
                valid_key(key)?;
                def.components.push(Component {
                    key: key.clone(),
                    template: template.clone(),
                    ..Component::default()
                });
            }
            ModelEdit::Attribute {
                component,
                key,
                value,
            } => {
                let attributes = &mut def.component_mut(component)?.attributes;
                if key.trim().is_empty() {
                    return Err("Expected an attribute name".into());
                }
                if let Some(value) = value {
                    attributes.insert(key.clone(), value.clone());
                } else if attributes.remove(key).is_none() {
                    return Err(format!("Unknown attribute {key} on {component}"));
                }
            }
            ModelEdit::AssignId { component, id } => {
                let c = def.component_mut(component)?;
                if c.persistent_id.is_some() || id.is_empty() {
                    return Err(format!("cannot replace identity of {component}"));
                }
                c.persistent_id = Some(id.clone());
            }
            ModelEdit::Label { component, label } => {
                if label.trim().is_empty() {
                    return Err("empty label".into());
                }
                def.component_mut(component)?.label = Some(label.clone());
            }
            ModelEdit::Port {
                component,
                name,
                output,
            } => {
                if component == "self" && scope.starts_with('@') {
                    def.port(name, *output)?;
                } else {
                    let c = def.component_mut(component)?;
                    if c.template.is_some() {
                        return Err("Open the template to edit its interface".into());
                    }
                    c.inline.port(name, *output)?;
                }
            }
            ModelEdit::Reconnect { key, from, to } => {
                let link = def
                    .links
                    .iter_mut()
                    .find(|e| e.key.as_ref() == Some(key))
                    .ok_or_else(|| format!("unknown local edge {key}"))?;
                link.from = from.clone();
                link.to = to.clone();
            }
            ModelEdit::Disconnect { key } => {
                let index = def
                    .links
                    .iter()
                    .position(|e| e.key.as_ref() == Some(key))
                    .ok_or_else(|| format!("unknown local edge {key}"))?;
                if let Some((name, _)) = def.paths.iter().find(|(_, steps)| steps.contains(key)) {
                    return Err(format!("edge {key} is used by path {name}"));
                }
                if let Some((name, _)) = def.examples.iter().find(|(_, example)| {
                    example
                        .steps
                        .iter()
                        .any(|s| matches!(s,ExampleStep::Edge(k) if k==key))
                }) {
                    return Err(format!("edge {key} is used by example {name}"));
                }
                def.links.remove(index);
            }
            ModelEdit::Remove { component } => {
                let index = def
                    .components
                    .iter()
                    .position(|c| c.key == *component)
                    .ok_or_else(|| format!("unknown local component {component}"))?;
                if !def.components[index].inline.components.is_empty() {
                    return Err("Remove nested declarations first".into());
                }
                def.components.remove(index);
            }
            ModelEdit::Connect { key, from, to } => {
                valid_key(key)?;
                def.links.push(Connection {
                    key: Some(key.clone()),
                    from: from.clone(),
                    to: to.clone(),
                    origin: None,
                });
            }
            ModelEdit::Wire { from, to } => {
                if !scope.starts_with('@') {
                    return Err("Open a template to wire its boundary".into());
                }
                def.links.push(Connection {
                    key: None,
                    from: from.clone(),
                    to: to.clone(),
                    origin: None,
                });
            }
            ModelEdit::Extract {
                component,
                template,
            }
            | ModelEdit::Fork {
                component,
                template,
            } => {
                valid_key(template)?;
                let name = format!("@{template}");
                if self.definitions.contains_key(&name) {
                    return Err(format!("duplicate template {template}"));
                }
                let c = def.component_mut(component)?;
                let fork = if matches!(edit, ModelEdit::Extract { .. }) {
                    if c.template.is_some() {
                        return Err("Select an inline component".into());
                    }
                    let inline = std::mem::take(&mut c.inline);
                    if snapshot.is_some_and(|s| s != &inline) {
                        return Err(
                            "The extracted definition depends on prior component edits".into()
                        );
                    }
                    inline
                } else {
                    let t = c.template.as_ref().ok_or("select a template instance")?;
                    let mut fork = snapshot
                        .unwrap_or_else(|| &self.definitions[&format!("@{t}")])
                        .clone();
                    fork.clear_ids();
                    fork
                };
                c.template = Some(template.clone());
                next.definitions.insert(name.clone(), Arc::new(fork));
                affected.insert(name);
            }
        }
        for key in affected {
            next.rebuild(&key)?;
        }
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instance(key: &str, t: &str) -> Component {
        Component {
            key: key.into(),
            template: Some(t.into()),
            ..Component::default()
        }
    }

    // r[verify workspace.incremental]
    #[test]
    fn projection_reuses_unrelated_graphs_and_rejects_cycles() {
        let mut defs = BTreeMap::new();
        defs.insert("@leaf".to_owned(), Definition::default());
        defs.insert(
            "@outer".to_owned(),
            Definition {
                components: vec![instance("nested", "leaf")],
                ..Definition::default()
            },
        );
        defs.insert(
            "region".to_owned(),
            Definition {
                components: vec![instance("a", "outer"), instance("b", "outer")],
                ..Definition::default()
            },
        );
        defs.insert("other".to_owned(), Definition::default());
        let initial = Catalog::new(defs.clone()).unwrap();
        let same = initial.reloaded(defs.clone()).unwrap();
        assert!(Arc::ptr_eq(
            same.graph("region").unwrap(),
            initial.graph("region").unwrap()
        ));
        let mut missing = defs.clone();
        missing.remove("@leaf");
        assert!(initial.reloaded(missing).is_err());
        defs.get_mut("@leaf").unwrap().components.push(Component {
            key: "new".into(),
            ..Default::default()
        });
        let reloaded = initial.reloaded(defs.clone()).unwrap();
        assert!(reloaded.same_graphs(&Catalog::new(defs).unwrap()));
        assert!(Arc::ptr_eq(
            reloaded.graph("other").unwrap(),
            initial.graph("other").unwrap()
        ));
        let changed = initial
            .edited(
                "@leaf",
                &ModelEdit::Add {
                    key: "new".into(),
                    template: None,
                },
            )
            .unwrap();
        assert!(Arc::ptr_eq(
            initial.graph("other").unwrap(),
            changed.graph("other").unwrap()
        ));
        for id in ["a.nested.new", "b.nested.new"] {
            assert!(changed.graph("region").unwrap().nodes.contains_key(id));
            assert!(!initial.graph("region").unwrap().nodes.contains_key(id));
        }
        assert!(
            changed
                .edited(
                    "@leaf",
                    &ModelEdit::Add {
                        key: "cycle".into(),
                        template: Some("outer".into())
                    }
                )
                .is_err()
        );
        assert!(
            changed
                .graph("@outer")
                .unwrap()
                .nodes
                .contains_key("nested.new")
        );
    }
}
