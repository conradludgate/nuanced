//! Resolve named interactions against one projection. Boundary wires carry
//! traffic, but only named edges consume a step in the reader.
use super::*;

#[derive(Clone, Debug)]
pub struct Flow {
    pub name: String,
    pub title: String,
    pub steps: Vec<Step>,
    pub stop: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Step {
    pub edge: usize,
    pub wires: Vec<usize>,
}

// r[impl flow.template]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlowExample {
    pub title: String,
    pub enter: String,
    pub steps: Vec<ExampleStep>,
    pub leave: Option<String>,
    pub stop: Option<String>,
    pub conditions: BTreeMap<String, bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExampleStep {
    Edge(String),
    Path(String),
}

impl FlowExample {
    pub fn local_steps(&self, def: &Definition) -> Result<Vec<String>, String> {
        let mut steps = vec![];
        for step in &self.steps {
            match step {
                ExampleStep::Edge(key) => steps.push(key.clone()),
                ExampleStep::Path(path) => {
                    let local = def
                        .paths
                        .get(path)
                        .filter(|v| !v.is_empty())
                        .ok_or_else(|| format!("unknown or empty path {path}"))?;
                    steps.extend(local.iter().cloned());
                }
            }
        }
        Ok(steps)
    }
}

/// Build once per selected instance, then validate each candidate against
/// the same projection. Neither edge indices nor eligibility survive edits.
struct FlowIndex<'a> {
    model: &'a Model,
    edges: BTreeMap<&'a String, usize>,
    boundaries: BTreeMap<&'a Port, Vec<usize>>,
}

// r[impl flow.model]
impl Model {
    /// Check a linear request path, including the ports reached across
    /// nested boundaries. A split needs an explicit choice in a future draft.
    // r[impl component.ports.routing]
    pub fn resolve_steps(&self, names: &[String]) -> Result<Vec<Step>, String> {
        FlowIndex::new(self).resolve(names)
    }

    // r[impl flow.instance]
    pub fn examples(&self, id: &str, def: &Definition) -> BTreeMap<String, Result<Flow, String>> {
        if def.examples.is_empty() {
            return BTreeMap::new();
        }
        let index = FlowIndex::new(self);
        def.examples
            .iter()
            .map(|(key, example)| {
                let name = child(id, key);
                let flow = index.bind(id, def, example, &name);
                (name, flow)
            })
            .collect()
    }
}
impl<'a> FlowIndex<'a> {
    fn new(model: &'a Model) -> Self {
        let mut edges = BTreeMap::new();
        let mut boundaries = BTreeMap::<&Port, Vec<usize>>::new();
        for (i, e) in model.links.iter().enumerate() {
            if e.scope == e.from.node {
                boundaries.entry(&e.from).or_default().push(i);
            } else if e.scope == e.to.node {
                boundaries.entry(&e.to).or_default().push(i);
            } else {
                edges.insert(&e.name, i);
            }
        }
        Self {
            model,
            edges,
            boundaries,
        }
    }

    // r[impl flow.eligibility]
    // Walk out through enclosing wires until we find the actual caller or
    // receiver. Guessing on a fan-out could describe the wrong request.
    fn external(&self, id: &str, name: &str, output: bool) -> Result<String, String> {
        let initial = Port {
            node: id.into(),
            name: name.into(),
            output,
        };
        let mut port = &initial;
        loop {
            let mut options = self.model.links.iter().filter(|link| {
                let local = if output { &link.from } else { &link.to };
                local == port && link.scope != local.node
            });
            let Some(link) = options.next() else {
                return Err(format!("disconnected port {id}.{name}"));
            };
            if options.next().is_some() {
                return Err(format!("ambiguous port {id}.{name}"));
            }
            let other = if output { &link.to } else { &link.from };
            if link.scope != other.node {
                return Ok(link.name.clone());
            }
            if other.node.is_empty() || parent(&port.node) != other.node {
                return Err(format!("no external edge at {id}.{name}"));
            }
            port = other;
        }
    }
    fn bind(
        &self,
        id: &str,
        def: &Definition,
        example: &FlowExample,
        name: &str,
    ) -> Result<Flow, String> {
        let node = self
            .model
            .nodes
            .get(id)
            .ok_or_else(|| format!("unknown component {id}"))?;
        // r[impl flow.conditions]
        for (key, &expected) in &example.conditions {
            let value = if expected { "#true" } else { "#false" };
            if node.attributes.get(key).map(String::as_str) != Some(value) {
                return Err(format!("{id} requires {key}={value}"));
            }
        }
        let mut steps = vec![self.external(id, &example.enter, false)?];
        steps.extend(example.local_steps(def)?.iter().map(|key| child(id, key)));
        if let Some(out) = &example.leave {
            steps.push(self.external(id, out, true)?)
        }
        Ok(Flow {
            name: name.into(),
            title: format!("{id} · {}", example.title),
            steps: self.resolve(&steps)?,
            stop: example.stop.clone(),
        })
    }
    fn resolve(&self, names: &[String]) -> Result<Vec<Step>, String> {
        if names.is_empty() {
            return Err("flow needs at least one step".into());
        }
        let mut result = Vec::new();
        let mut last = None;
        for name in names {
            let &edge = self
                .edges
                .get(name)
                .ok_or_else(|| format!("unknown edge {name}"))?;
            let link = &self.model.links[edge];
            let mut wires = Vec::new();
            let mut descend = |mut port: &'a Port| -> Result<String, String> {
                while let Some(options) = self.boundaries.get(port) {
                    let &[i] = options.as_slice() else {
                        return Err(format!("ambiguous wiring at {}.{}", port.node, port.name));
                    };
                    wires.push(i);
                    let wire = &self.model.links[i];
                    let next = if port.output { &wire.from } else { &wire.to };
                    if parent(&next.node) != port.node || next.node.is_empty() {
                        return Err(format!("invalid boundary at {}", port.node));
                    }
                    port = next;
                }
                Ok(port.node.clone())
            };
            let source = descend(&link.from)?;
            if let Some(previous) = last
                && previous != source
            {
                return Err(format!(
                    "cannot reach {name} from {previous}, expected {source}"
                ));
            }
            last = Some(descend(&link.to)?);
            result.push(Step { edge, wires });
        }
        Ok(result)
    }
}
