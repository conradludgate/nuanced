//! Framework-independent resolved graph and editor geometry.
use std::collections::{BTreeMap, BTreeSet};
mod primitives;
pub use primitives::*;
mod catalog;
mod flow;
pub use catalog::*;
pub use flow::*;
mod constraints;
mod engines;
mod routing;
pub use routing::{RoutedLink, Routes};
mod relax;
mod solve;
pub use constraints::*;
pub use relax::Relaxation;
mod history;
pub use history::*;
mod layout;
pub mod migration;
pub use engines::*;
pub use layout::*;

// r[impl component.interfaces]
// r[impl component.instances]
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub shape: Option<String>,
    pub label: String,
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
    pub children: Vec<String>,
    pub persistent_id: Option<String>,
    pub attributes: BTreeMap<String, String>,
    pub template: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Port {
    pub node: String,
    pub name: String,
    pub output: bool,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub scope: String,
    pub name: String,
    pub from: Port,
    pub to: Port,
}

/// Edges are named within their parent. Boundary wires are identified
/// by their owning instance and local endpoints, never by a vector index.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum LinkId {
    Edge(String),
    Wire {
        scope: String,
        from: String,
        to: String,
    },
}
impl Link {
    pub fn id(&self) -> LinkId {
        if self.from.node != self.scope && self.to.node != self.scope {
            return LinkId::Edge(self.name.clone());
        }
        let local = |port: &Port| {
            let key = if port.node == self.scope {
                "self"
            } else {
                port.node.rsplit('.').next().unwrap()
            };
            child(key, &port.name)
        };
        LinkId::Wire {
            scope: self.scope.clone(),
            from: local(&self.from),
            to: local(&self.to),
        }
    }
}

// r[impl component.sharing]
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Model {
    // Empty key denotes the document root.
    pub nodes: BTreeMap<String, Node>,
    pub links: Vec<Link>,
}

pub fn child(scope: &str, name: &str) -> String {
    if scope.is_empty() {
        name.into()
    } else {
        format!("{scope}.{name}")
    }
}
pub fn parent(id: &str) -> &str {
    id.rsplit_once('.').map_or("", |p| p.0)
}

// r[impl component.ports.wiring]
impl Model {
    pub fn endpoint(
        &self,
        scope: &str,
        reference: &str,
        source: bool,
        wire: bool,
    ) -> Result<Port, String> {
        let (key, name) = reference
            .split_once('.')
            .ok_or_else(|| format!("expected component.port, got {reference}"))?;
        let boundary = key == "self";
        if boundary && (!wire || (scope.is_empty() && self.nodes[""].template.is_none())) {
            return Err(format!("invalid boundary {reference}"));
        }
        let id = if boundary {
            scope.into()
        } else {
            child(scope, key)
        };
        let node = self
            .nodes
            .get(&id)
            .ok_or_else(|| format!("unknown component {id}"))?;
        let output = source != boundary;
        if !(if output { &node.outputs } else { &node.inputs })
            .iter()
            .any(|s| s == name)
        {
            return Err(format!(
                "unknown {} port {reference}",
                if output { "output" } else { "input" }
            ));
        }
        Ok(Port {
            node: id,
            name: name.into(),
            output,
        })
    }
}

// r[impl layout.persistence]
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Layout {
    pub expanded: BTreeSet<String>,
    pub hidden: BTreeSet<String>,
    pub hidden_links: BTreeSet<LinkId>,
    pub places: BTreeMap<String, Point>,
    pub focus: Vec<String>,
    pub defaults: BTreeMap<String, Rule>,
    pub rules: BTreeMap<String, Rule>,
    pub overrides: BTreeMap<String, Patch>,
    pub anchors: BTreeMap<Port, f32>,
    pub routes: BTreeMap<String, Guide>,
    pub priority: BTreeMap<String, [i64; 2]>,
}
impl Layout {
    /// Check authored references against the current model. History entries
    /// may predate a change in another document. Cached defaults are ignored.
    // r[impl workspace.history.references]
    pub fn validate_references(
        &self,
        model: &Model,
        has_rule: impl Fn(&str, &str) -> bool,
    ) -> Result<(), String> {
        let node = |id: &str| {
            model
                .nodes
                .get(id)
                .filter(|_| !id.is_empty())
                .ok_or_else(|| format!("Missing component {id}"))
        };
        for key in self
            .places
            .keys()
            .chain(self.expanded.iter())
            .chain(&self.hidden)
            .chain(&self.focus)
            .chain(self.priority.keys())
        {
            node(key)?;
        }
        if !self.hidden_links.is_empty() {
            let links: BTreeSet<_> = model.links.iter().map(Link::id).collect();
            if let Some(missing) = self.hidden_links.difference(&links).next() {
                return Err(format!("Missing hidden connection {missing:?}"));
            }
        }
        for rule in self.rules.values() {
            node(&rule.a)?;
            node(&rule.b)?;
            if parent(&rule.a) != parent(&rule.b) {
                return Err(format!("{} and {} must be siblings", rule.a, rule.b));
            }
        }
        for key in self.overrides.keys() {
            let found = key.rsplit_once('.').is_some_and(|(scope, id)| {
                model
                    .nodes
                    .get(scope)
                    .and_then(|node| node.template.as_deref())
                    .is_some_and(|template| has_rule(template, id))
            });
            if !found {
                return Err(format!("Missing template constraint {key}"));
            }
        }
        for port in self.anchors.keys() {
            let n = node(&port.node)?;
            let ports = if port.output { &n.outputs } else { &n.inputs };
            if !ports.contains(&port.name) {
                return Err(format!("Missing port {}.{}", port.node, port.name));
            }
        }
        for (key, g) in &self.routes {
            node(&g.obstacle)?;
            if !model.links.iter().any(|e| {
                e.name == *key
                    && e.scope == parent(&g.obstacle)
                    && e.from.node != e.scope
                    && e.to.node != e.scope
                    && e.from.node != g.obstacle
                    && e.to.node != g.obstacle
            }) {
                return Err(format!("Invalid route {key} past {}", g.obstacle));
            }
        }
        Ok(())
    }

    // r[impl layout.collapse.reflow]
    pub fn toggle(&mut self, id: &str) {
        if !self.expanded.remove(id) {
            self.expanded.insert(id.into());
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}
pub const fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}
impl std::ops::Add for Point {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        pt(self.x + b.x, self.y + b.y)
    }
}
impl std::ops::Sub for Point {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        pt(self.x - b.x, self.y - b.y)
    }
}
impl std::ops::Mul<f32> for Point {
    type Output = Self;
    fn mul(self, b: f32) -> Self {
        pt(self.x * b, self.y * b)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub pos: Point,
    pub size: Point,
}
impl Rect {
    pub fn end(self) -> Point {
        self.pos + self.size
    }
    pub fn contains(self, p: Point) -> bool {
        p.x >= self.pos.x && p.y >= self.pos.y && p.x <= self.end().x && p.y <= self.end().y
    }
    pub fn conflicts(self, b: Self) -> bool {
        self.pos.x < b.end().x + 12.
            && b.pos.x < self.end().x + 12.
            && self.pos.y < b.end().y + 12.
            && b.pos.y < self.end().y + 12.
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub origin: Point,
    pub scale: f32,
}
impl Camera {
    pub fn screen(self, p: Point) -> Point {
        self.origin + p * self.scale
    }
    pub fn world(self, p: Point) -> Point {
        (p - self.origin) * (1. / self.scale)
    }
    // r[impl view.responsiveness]
    pub fn zoom(&mut self, at: Point, factor: f32) {
        let anchor = self.world(at);
        self.scale = (self.scale * factor).clamp(0.08, 3.);
        self.origin = at - anchor * self.scale;
    }
    pub fn fit(bounds: Rect, size: Point) -> Self {
        let scale = ((size.x - 80.) / bounds.size.x)
            .min((size.y - 160.) / bounds.size.y)
            .clamp(0.08, 1.4);
        Self {
            origin: (size - bounds.size * scale) * 0.5 - bounds.pos * scale + pt(0., 16.),
            scale,
        }
    }
}
