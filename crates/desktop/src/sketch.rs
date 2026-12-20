//! In-memory request sketches use edge names across model revisions. The
//! highlighted indices are derived from the current model for painting.
use super::*;

#[derive(Default)]
pub struct Draft {
    pub steps: Vec<String>,
    highlighted: BTreeSet<usize>,
    last: Option<usize>,
    scroll: ScrollHandle,
    error: Option<String>,
}

#[derive(Clone, Copy)]
pub enum Command {
    Start,
    Append(usize),
    Back,
    Publish,
    Discard,
    Hide,
}

impl Editor {
    pub fn sketch_commands(&self, commands: &mut Vec<(Action, String)>) {
        if self.project.name.starts_with('@') {
            return;
        }
        let mut add = |c, label| commands.push((Action::Sketch(c), label));
        if !self.sketching {
            let resume = self
                .sketches
                .get(&self.project.name)
                .is_some_and(|d| !d.steps.is_empty());
            add(
                Command::Start,
                if resume {
                    "Resume flow sketch"
                } else {
                    "Sketch flow"
                }
                .into(),
            );
            return;
        }
        add(Command::Back, "Remove last flow step".into());
        add(Command::Publish, "Publish flow sketch to file".into());
        add(Command::Discard, "Discard flow sketch".into());
        add(Command::Hide, "Put flow sketch aside".into());
        for &i in &self.scene.links {
            let e = &self.project.model.links[i];
            if e.scope != e.from.node && e.scope != e.to.node {
                add(
                    Command::Append(i),
                    format!(
                        "Append step {}   ·   {} → {}",
                        e.name, e.from.node, e.to.node
                    ),
                );
            }
        }
    }

    pub fn refresh_sketch(&mut self) {
        if !self.sketching {
            return;
        }
        let d = self.sketches.get_mut(&self.project.name).unwrap();
        d.highlighted.clear();
        d.last = None;
        d.error = None;
        if d.steps.is_empty() {
            return;
        }
        match self.project.model.resolve_steps(&d.steps) {
            Ok(path) => {
                for step in path {
                    d.last = Some(step.edge);
                    d.highlighted.insert(step.edge);
                    d.highlighted.extend(step.wires);
                }
            }
            Err(e) => d.error = Some(e),
        }
        d.scroll.scroll_to_item(d.steps.len() - 1);
    }

    pub fn sketch_color(&self, i: usize) -> Option<u32> {
        if !self.sketching {
            return None;
        }
        let d = self.sketches.get(&self.project.name)?;
        if d.last == Some(i) {
            Some(0xc94d11)
        } else if d.highlighted.contains(&i) {
            Some(0x007d72)
        } else {
            Some(0x8297ad)
        }
    }

    // r[impl flow.sketch]
    pub fn sketch_click(&mut self, at: XY) -> bool {
        let mut nearest = None;
        let mut distance = 7.;
        let mut route = vec![];
        for link in &self.routes().links {
            let e = &self.project.model.links[link.index];
            if e.scope == e.from.node || e.scope == e.to.node {
                continue;
            }
            let a = self.camera.screen(link.bounds.pos);
            let b = self.camera.screen(link.bounds.end());
            if at.x < a.x - distance
                || at.x > b.x + distance
                || at.y < a.y - distance
                || at.y > b.y + distance
            {
                continue;
            }
            route.clear();
            route.extend(link.points.iter().map(|p| self.camera.screen(*p)));
            let gap = paint::distance(&route, link.smooth, link.branch, at);
            if gap < distance {
                nearest = Some(link.index);
                distance = gap;
            }
        }
        if let Some(i) = nearest {
            self.append_step(i);
            true
        } else {
            false
        }
    }

    fn append_step(&mut self, i: usize) {
        let d = self.sketches.get_mut(&self.project.name).unwrap();
        d.steps.push(self.project.model.links[i].name.clone());
        self.refresh_sketch();
        let d = self.sketches.get_mut(&self.project.name).unwrap();
        if let Some(message) = d.error.take() {
            d.steps.pop();
            self.refresh_sketch();
            self.status = message;
        }
    }

    pub fn sketch_action(&mut self, c: Command, w: &Window) {
        match c {
            Command::Start => {
                self.layers = None;
                self.sketching = true;
                self.sketches.entry(self.project.name.clone()).or_default();
                self.reader = None;
                self.inspect = false;
            }
            Command::Append(i) => return self.append_step(i),
            Command::Back => {
                self.sketches
                    .get_mut(&self.project.name)
                    .unwrap()
                    .steps
                    .pop();
                self.refresh_sketch();
                return;
            }
            Command::Discard => {
                self.sketches.remove(&self.project.name);
                self.sketching = false;
            }
            Command::Hide => self.sketching = false,
            Command::Publish => {
                self.open_prompt(palette::Palette::publish(), xy(w.mouse_position()));
                return;
            }
        }
        self.rebuild();
        self.action(Action::Fit, w);
    }

    // r[impl flow.publish]
    pub fn publish_sketch(&mut self, name: &str, w: &Window) -> anyhow::Result<()> {
        let draft = &self.sketches[&self.project.name];
        let path = self.project.publish_flow(name, &draft.steps)?;
        self.sketches.remove(&self.project.name);
        self.sketching = false;
        let i = self
            .project
            .flow_names()
            .iter()
            .position(|key| key == name)
            .unwrap();
        self.flow_action(flows::Command::Open(i), w);
        self.status = format!("Published {}", path.display());
        Ok(())
    }

    pub fn sketch_panel(&self, cx: &mut Context<Editor>) -> impl IntoElement + use<> {
        let d = &self.sketches[&self.project.name];
        let mut rows = div()
            .id("draft-steps")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&d.scroll);
        for (i, name) in d.steps.iter().enumerate() {
            rows = rows.child(
                div()
                    .rounded_md()
                    .p_2()
                    .mb_1()
                    .bg(rgb(0xe9f4f3))
                    .text_color(rgb(0x00675d))
                    .child(format!("{}    {name}", i + 1)),
            );
        }
        flows::side_panel()
            .child(div().flex().items_center().justify_between()
                .child(div().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).child("Flow sketch"))
                .child(button("Put aside",Command::Hide,cx)))
            .child("Click connections in order, or search for Append step in Commands. Expand groups to include internal steps.")
            .child(div().flex().gap_1().child(button("Remove last",Command::Back,cx)).child(button("Discard",Command::Discard,cx)))
            .when_some(d.error.clone(),|d,e|d.child(div().text_color(rgb(0x9d370c)).child(e)))
            .child(rows)
            .child(div().text_color(rgb(0x586b83)).child("This draft lives in memory. Publish creates a new file in the project."))
            .when(!d.steps.is_empty() && d.error.is_none(),|d|d.child(button("Publish…",Command::Publish,cx)))
    }
}

fn button(label: &'static str, cmd: Command, cx: &mut Context<Editor>) -> Div {
    flows::panel_button("draft", label, Action::Sketch(cmd), cx)
}
