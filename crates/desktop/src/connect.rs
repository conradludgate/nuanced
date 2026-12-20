//! A handle represents one side of a declaration. Resolve both logical
//! names before presenting the edge prompt. No draft writes during picking.
use super::*;
use nuanced_core::{Model, Port};

#[derive(Clone, PartialEq)]
pub struct Side {
    pub node: String,
    pub output: bool,
}

impl Side {
    pub fn names<'m>(&self, m: &'m Model) -> &'m [String] {
        let n = &m.nodes[&self.node];
        if self.output { &n.outputs } else { &n.inputs }
    }
    pub fn point(&self, scene: &Scene, m: &Model) -> XY {
        let names = self.names(m);
        if names.len() > 1 {
            let r = scene.boxes[&self.node];
            r.pos + pt(if self.output { r.size.x } else { 0. }, r.size.y * 0.5)
        } else {
            scene.anchor(
                m,
                &Port {
                    node: self.node.clone(),
                    output: self.output,
                    name: names[0].clone(),
                },
            )
        }
    }
    pub fn label(&self, m: &Model) -> String {
        let direction = if self.output { "Output" } else { "Input" };
        let names = self.names(m);
        if names.len() == 1 {
            format!("{direction}  ·  {}", names[0])
        } else {
            format!("{direction}s  ·  {}", names.join(", "))
        }
    }
}

pub struct Drag {
    pub start: Side,
    pub cursor: XY,
    pub target: Option<Side>,
}

pub struct Pending {
    pub at: XY,
    pub from: Side,
    pub to: Side,
    pub output: Option<String>,
    pub input: Option<String>,
}

impl Editor {
    // Connected names keep their own routed terminal even when the
    // editor groups the available ports into one handle.
    pub fn attached_ports(&self) -> &BTreeSet<Port> {
        self.attached.get_or_init(|| {
            self.project
                .model
                .links
                .iter()
                .flat_map(|e| [&e.from, &e.to])
                .filter(|p| parent(&p.node).is_empty())
                .cloned()
                .collect()
        })
    }
    pub fn connecting_enabled(&self) -> bool {
        !self.inspect
            && !self.sketching
            && self.reader.is_none()
            && paint::show_ports(self.camera.scale)
    }

    pub fn nearest_local_port(&self, at: XY, output: Option<bool>) -> Option<Side> {
        let m = &self.project.model;
        let mut best = None;
        let mut radius = if output.is_some() { 14. } else { 9. };
        let p = self.camera.world(at);
        for id in self
            .scene
            .order
            .iter()
            .rev()
            .filter(|id| parent(id).is_empty())
        {
            let r = self.scene.boxes[id];
            let gap = radius / self.camera.scale;
            if p.y < r.pos.y - gap || p.y > r.end().y + gap {
                continue;
            }
            for (out, x) in [(false, r.pos.x), (true, r.end().x)] {
                if output.is_some_and(|o| o != out) || (p.x - x).abs() > gap {
                    continue;
                }
                let side = Side {
                    node: id.clone(),
                    output: out,
                };
                if side.names(m).is_empty() {
                    continue;
                }
                let delta = at - self.camera.screen(side.point(&self.scene, m));
                let mut dist = delta.x.hypot(delta.y);
                // An attached terminal is also a way to grab this side.
                if side.names(m).len() > 1 && dist >= radius {
                    for name in side.names(m) {
                        let port = Port {
                            node: id.clone(),
                            name: name.clone(),
                            output: out,
                        };
                        if !self.attached_ports().contains(&port) {
                            continue;
                        }
                        let delta = at - self.camera.screen(self.scene.anchor(m, &port));
                        dist = dist.min(delta.x.hypot(delta.y));
                    }
                }
                if dist < radius {
                    radius = dist;
                    best = Some(side);
                }
            }
        }
        best
    }

    pub fn begin_connection(&mut self, at: XY) -> bool {
        if !self.connecting_enabled() {
            return false;
        }
        let Some(start) = self.nearest_local_port(at, None) else {
            return false;
        };
        self.selected = Some(start.node.clone());
        self.status = format!(
            "{}   ·   Drag to an {} handle",
            start.label(&self.project.model),
            if start.output { "input" } else { "output" }
        );
        self.gesture = Some(Gesture::Connect(Drag {
            start,
            cursor: at,
            target: None,
        }));
        true
    }
    pub fn update_connection(&mut self, at: XY) {
        let Some(Gesture::Connect(drag)) = &self.gesture else {
            return;
        };
        let target = self.nearest_local_port(at, Some(!drag.start.output));
        let Some(Gesture::Connect(drag)) = &mut self.gesture else {
            return;
        };
        drag.cursor = at;
        if drag.target != target {
            let m = &self.project.model;
            self.status = match &target {
                Some(t) => format!(
                    "{}   ·   {}",
                    t.label(m),
                    if t.names(m).len() > 1 || drag.start.names(m).len() > 1 {
                        "Release to choose ports"
                    } else {
                        "Release to name"
                    }
                ),
                None => format!("{}   ·   Drop on a compatible handle", drag.start.label(m)),
            };
            drag.target = target;
        }
    }
    pub fn finish_connection(&mut self, drag: Drag) {
        let Some(target) = drag.target else {
            self.status = drag.start.label(&self.project.model);
            return;
        };
        let (from, to) = if drag.start.output {
            (drag.start, target)
        } else {
            (target, drag.start)
        };
        let only = |s: &Side| match s.names(&self.project.model) {
            [name] => Some(name.clone()),
            _ => None,
        };
        self.status.clear();
        self.resolve_connection(Pending {
            at: drag.cursor,
            output: only(&from),
            input: only(&to),
            from,
            to,
        });
    }

    // r[impl creation.ports]
    pub fn resolve_connection(&mut self, p: Pending) {
        match (&p.output, &p.input) {
            (Some(out), Some(input)) => self.open_prompt(
                palette::Palette::edge(
                    format!("{}.{out}", p.from.node),
                    format!("{}.{input}", p.to.node),
                ),
                p.at,
            ),
            _ => self.palette = Some(palette::Palette::ports(p, &self.project.model)),
        }
    }
}
