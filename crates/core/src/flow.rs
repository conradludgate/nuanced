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

// r[impl flow.model]
impl Model {
    /// Check a linear request path, including the ports reached across
    /// nested boundaries. A split needs an explicit choice in a future draft.
    // r[impl component.ports.routing]
    pub fn resolve_steps<'a>(&'a self, names: &[String]) -> Result<Vec<Step>, String> {
        if names.is_empty() {
            return Err("flow needs at least one step".into());
        }
        let mut edges = BTreeMap::new();
        let mut boundaries = BTreeMap::<&Port, Vec<usize>>::new();
        for (i, e) in self.links.iter().enumerate() {
            if e.scope == e.from.node {
                boundaries.entry(&e.from).or_default().push(i);
            } else if e.scope == e.to.node {
                boundaries.entry(&e.to).or_default().push(i);
            } else {
                edges.insert(&e.name, i);
            }
        }
        let mut result = Vec::new();
        let mut last = None;
        for name in names {
            let &edge = edges
                .get(name)
                .ok_or_else(|| format!("unknown edge {name}"))?;
            let link = &self.links[edge];
            let mut wires = Vec::new();
            let mut descend = |mut port: &'a Port| -> Result<String, String> {
                while let Some(options) = boundaries.get(port) {
                    let &[i] = options.as_slice() else {
                        return Err(format!("ambiguous wiring at {}.{}", port.node, port.name));
                    };
                    wires.push(i);
                    let wire = &self.links[i];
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
