//! Direct connections are scoped to the editable document. Dragging never
//! changes the projection. A named connection is one history operation.
use super::*;
use nuanced_core::Port;

pub struct Drag {
    pub start: Port,
    pub cursor: XY,
    pub target: Option<Port>,
}

fn endpoint(p: &Port) -> String {
    format!("{}.{}", p.node, p.name)
}

impl Editor {
    fn nearest_local_port(&self, at: XY, output: Option<bool>) -> Option<Port> {
        let m = &self.project.model;
        let mut best = None;
        let mut radius = if output.is_some() { 12. } else { 7. };
        let p = self.camera.world(at);
        for id in self
            .scene
            .order
            .iter()
            .rev()
            .filter(|id| parent(id).is_empty())
        {
            let rect = self.scene.boxes[id];
            let gap = radius / self.camera.scale;
            if p.y < rect.pos.y - gap || p.y > rect.end().y + gap {
                continue;
            }
            let node = &m.nodes[id];
            for (out, names, x) in [
                (false, &node.inputs, rect.pos.x),
                (true, &node.outputs, rect.end().x),
            ] {
                if output.is_some_and(|o| o != out) || (p.x - x).abs() > gap {
                    continue;
                }
                for name in names {
                    let port = Port {
                        node: id.clone(),
                        output: out,
                        name: name.clone(),
                    };
                    let delta = at - self.camera.screen(self.scene.anchor(m, &port));
                    let dist = delta.x.hypot(delta.y);
                    if dist < radius {
                        radius = dist;
                        best = Some(port);
                    }
                }
            }
        }
        best
    }
    pub fn begin_connection(&mut self, at: XY) -> bool {
        if !paint::show_ports(self.camera.scale) {
            return false;
        }
        let Some(start) = self.nearest_local_port(at, None) else {
            return false;
        };
        self.selected = Some(start.node.clone());
        self.status = format!(
            "{}   ·   Drag to an {} port",
            endpoint(&start),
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
            self.status = match &target {
                Some(t) if drag.start.output => format!(
                    "{} → {}   ·   Release to name",
                    endpoint(&drag.start),
                    endpoint(t)
                ),
                Some(t) => format!(
                    "{} → {}   ·   Release to name",
                    endpoint(t),
                    endpoint(&drag.start)
                ),
                None => format!("{}   ·   Drop on a compatible port", endpoint(&drag.start)),
            };
            drag.target = target;
        }
    }
    pub fn finish_connection(&mut self, drag: Drag) {
        let Some(target) = drag.target else {
            self.status = format!(
                "{}   ·   Drag between an output and an input in this document",
                endpoint(&drag.start)
            );
            return;
        };
        let (from, to) = if drag.start.output {
            (drag.start, target)
        } else {
            (target, drag.start)
        };
        self.status.clear();
        self.palette = Some(palette::Palette::edge(endpoint(&from), endpoint(&to)));
    }
}
