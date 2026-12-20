//! Plan positions from the union, then route each checkpoint independently.
use super::*;
use std::sync::Arc;

pub struct Checkpoint {
    pub target: bool,
    pub key: String,
    pub title: String,
    pub model: Arc<Model>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Visit {
    pub checkpoint: usize,
    pub outcome: String,
}

/// Preserve visits by occurrence. Two failed attempts can leave the
/// architecture identical and still represent different events.
// r[impl runbook.history]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Itinerary {
    pub key: String,
    pub recorded: bool,
    pub visits: Vec<Visit>,
}

pub struct Rollout {
    pub unit: String,
    pub routes: BTreeMap<String, String>,
}

pub struct Migration {
    pub rollouts: BTreeMap<String, Rollout>,
    pub title: String,
    pub checkpoints: Vec<Checkpoint>,
    pub paths: Vec<Itinerary>,
    pub flows: BTreeMap<String, Vec<String>>,
}

pub struct Frame {
    pub scene: Scene,
    pub routes: Routes,
}

pub struct Plan {
    pub frames: Vec<Frame>,
    pub bounds: Rect,
}

fn extend(dest: &mut Vec<String>, names: &[String]) {
    let mut seen: BTreeSet<_> = dest.iter().cloned().collect();
    dest.extend(names.iter().filter(|s| seen.insert((*s).clone())).cloned());
}

impl Migration {
    // r[impl migration.layout]
    pub fn plan(&self, engine: &dyn LayoutEngine) -> Plan {
        let mut union = Model::default();
        union.nodes.insert(String::new(), Node::default());
        let mut connections = BTreeSet::new();
        let mut layout = Layout::default();
        for stage in &self.checkpoints {
            for (id, node) in &stage.model.nodes {
                let dest = union.nodes.entry(id.clone()).or_default();
                extend(&mut dest.inputs, &node.inputs);
                extend(&mut dest.outputs, &node.outputs);
                extend(&mut dest.children, &node.children);
                if !id.is_empty() && !node.children.is_empty() {
                    layout.expanded.insert(id.clone());
                }
            }
            for e in &stage.model.links {
                if connections.insert((&e.from, &e.to)) {
                    union.links.push(e.clone());
                }
            }
        }
        let slots = engine.arrange(&union, &layout);
        let bounds = slots.bounds();
        let mut lo = bounds.pos;
        let mut hi = bounds.end();
        // r[impl migration.stability]
        layout.places = slots
            .order
            .iter()
            .map(|id| (id.clone(), slots.local(id)))
            .collect();
        // r[impl migration.visibility]
        let frames = self
            .checkpoints
            .iter()
            .map(|stage| {
                let model = &stage.model;
                let mut scene = engine.arrange(model, &layout);
                for (key, r) in &mut scene.boxes {
                    *r = slots.boxes[key];
                }
                scene.align_boundaries(model);
                let routes = scene.routes(model);
                let a = routes.bounds.pos;
                let b = routes.bounds.end();
                lo = pt(lo.x.min(a.x), lo.y.min(a.y));
                hi = pt(hi.x.max(b.x), hi.y.max(b.y));
                Frame { scene, routes }
            })
            .collect();
        Plan {
            frames,
            bounds: Rect {
                pos: lo,
                size: hi - lo,
            },
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Added,
    Removed,
    Modified,
}

#[derive(Debug)]
pub struct Diff {
    pub from: String,
    pub to: String,
    pub nodes: BTreeMap<String, Change>,
    pub links: BTreeMap<LinkId, Change>,
}

fn changes<K: Ord + Clone, T: PartialEq>(
    a: &BTreeMap<K, T>,
    b: &BTreeMap<K, T>,
) -> BTreeMap<K, Change> {
    let mut out = BTreeMap::new();
    for (k, v) in a {
        let kind = match b.get(k) {
            Some(w) if w == v => continue,
            Some(_) => Change::Modified,
            None => Change::Removed,
        };
        out.insert(k.clone(), kind);
    }
    for k in b.keys().filter(|k| !a.contains_key(*k)) {
        out.insert(k.clone(), Change::Added);
    }
    out
}

impl Checkpoint {
    // r[impl migration.diff]
    // r[impl migration.state]
    pub fn compare(&self, target: &Self) -> Diff {
        fn links(model: &Model) -> BTreeMap<LinkId, &Link> {
            model.links.iter().map(|e| (e.id(), e)).collect()
        }
        let mut nodes = changes(&self.model.nodes, &target.model.nodes);
        nodes.remove("");
        Diff {
            from: self.key.clone(),
            to: target.key.clone(),
            nodes,
            links: changes(&links(&self.model), &links(&target.model)),
        }
    }
}

/// The comparison includes only this pair. Route around retired components
/// too, so a bypass cannot cut through the old implementation.
pub struct Comparison {
    pub diff: Diff,
    pub model: Model,
    pub frame: Frame,
    /// Indices of the previous endpoints of retargeted edges.
    pub previous: BTreeSet<usize>,
}

impl Plan {
    pub fn comparison(&self, migration: &Migration, from: usize, to: usize) -> Comparison {
        let source = &migration.checkpoints[from];
        let target = &migration.checkpoints[to];
        let diff = source.compare(target);
        let mut model = target.model.as_ref().clone();
        for (id, n) in &source.model.nodes {
            let dest = model.nodes.entry(id.clone()).or_insert_with(|| n.clone());
            extend(&mut dest.inputs, &n.inputs);
            extend(&mut dest.outputs, &n.outputs);
            extend(&mut dest.children, &n.children);
        }
        let mut previous = BTreeSet::new();
        for e in &source.model.links {
            if let Some(kind) = diff.links.get(&e.id()) {
                if *kind == Change::Modified {
                    previous.insert(model.links.len());
                }
                model.links.push(e.clone());
            }
        }
        let layout = Layout {
            expanded: model
                .nodes
                .keys()
                .filter(|id| !id.is_empty())
                .cloned()
                .collect(),
            ..Default::default()
        };
        let mut scene = Layered.arrange(&model, &layout);
        for (id, r) in &mut scene.boxes {
            *r = self.frames[to]
                .scene
                .boxes
                .get(id)
                .copied()
                .unwrap_or_else(|| self.frames[from].scene.boxes[id]);
        }
        scene.align_boundaries(&model);
        let routes = scene.routes(&model);
        Comparison {
            diff,
            model,
            frame: Frame { scene, routes },
            previous,
        }
    }
}
