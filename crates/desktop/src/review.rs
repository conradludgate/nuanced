//! A separate read-only viewport. Reviewing a historical checkpoint never
//! changes the live project, its selection, its filter or its undo stack.
use super::*;
use nuanced_core::{
    LinkId, Model, Node,
    migration::{Change, Comparison, Frame, Migration, Plan},
};

mod transition;
pub use transition::MARGIN;
pub const WIDTH: f32 = 348.;
pub struct Review {
    pub migration: Migration,
    pub name: String,
    confirming: bool,
    message: Option<String>,
    plan: Plan,
    pub current: usize,
    pub path: usize,
    pub position: usize,
    scroll: ScrollHandle,
    origin: Option<(usize, usize)>,
    flow: Option<usize>,
    pub request: Option<Result<Vec<nuanced_core::Step>, String>>,
    source: Option<usize>,
    pub comparison: Option<Comparison>,
    pub camera: Camera,
    transition: transition::Transition,
    pan: Option<(XY, XY)>,
}

#[derive(Clone, Copy)]
pub enum Command {
    Open(usize),
    Canonical,
    Confirm,
    Cancel,
    Publish,
    Close,
    Fit,
    Previous,
    Next,
    Select(usize),
    Path(usize),
    Flow(usize),
    Play,
    Static,
    Compare,
}

pub fn style(kind: Option<Change>) -> (&'static str, u32, u32) {
    match kind {
        Some(Change::Added) => ("+", 0x007257, 0xdaf6e9),
        Some(Change::Removed) => ("−", 0xb33942, 0xffebeb),
        Some(Change::Modified) => ("~", 0x99520e, 0xffeed5),
        None => ("", 0x47617c, 0xffffff),
    }
}

fn describe_link(model: &Model, id: &LinkId) -> String {
    model
        .links
        .iter()
        .find(|e| e.id() == *id)
        .map_or_else(String::new, |e| {
            format!(
                "{}.{} → {}.{}",
                e.from.node, e.from.name, e.to.node, e.to.name
            )
        })
}

fn describe_node(node: &Node) -> String {
    let mut fields = vec![node.label.clone()];
    if !node.inputs.is_empty() {
        fields.push(format!("in {}", node.inputs.join(", ")))
    }
    if !node.outputs.is_empty() {
        fields.push(format!("out {}", node.outputs.join(", ")))
    }
    for (k, v) in &node.attributes {
        fields.push(format!("{k}={v}"))
    }
    fields.join("  ·  ")
}

impl Review {
    fn fit(&mut self, w: &Window) {
        let size = viewport(w);
        self.camera = Camera::fit(self.plan.bounds, pt((size.x - WIDTH).max(1.), size.y));
    }
    pub fn last_visit(&mut self, run: &str) {
        if let Some(index) = self
            .migration
            .paths
            .iter()
            .position(|p| p.recorded && p.key == run)
        {
            self.path = index;
            self.select(self.migration.paths[index].visits.len() - 1);
        }
    }
    fn select(&mut self, position: usize) {
        self.confirming = false;
        self.message = None;
        self.transition = Default::default();
        self.position = position;
        self.scroll.scroll_to_item(position);
        self.current = self.migration.paths[self.path].visits[position].checkpoint;
        self.comparison = self
            .source
            .filter(|_| self.origin != Some((self.path, position)))
            .map(|i| self.plan.comparison(&self.migration, i, self.current));
        self.resolve_request();
    }

    // r[impl runbook.explore]
    fn choose_path(&mut self, path: usize) {
        // Prefer the same occurrence, including a second failed attempt.
        // If a branch diverged earlier, land on the last shared visit.
        let old = &self.migration.paths[self.path].visits[..=self.position];
        let new = &self.migration.paths[path].visits;
        let mut position = 0;
        for (old_index, visit) in old.iter().enumerate().rev() {
            if let Some(i) = new
                .iter()
                .enumerate()
                .filter(|(_, v)| v.checkpoint == visit.checkpoint)
                .min_by_key(|(i, v)| (v.outcome != visit.outcome, i.abs_diff(old_index)))
                .map(|(i, _)| i)
            {
                position = i;
                break;
            }
        }
        self.path = path;
        self.select(position);
    }

    fn resolve_request(&mut self) {
        self.request = self
            .flow
            .and_then(|i| self.migration.flows.values().nth(i))
            .filter(|_| self.comparison.is_none())
            .map(|steps| {
                self.migration.checkpoints[self.current]
                    .model
                    .resolve_steps(steps)
            });
    }

    pub fn request_link(&self, i: usize) -> Option<bool> {
        self.request
            .as_ref()?
            .as_ref()
            .ok()
            .map(|steps| steps.iter().any(|s| s.edge == i || s.wires.contains(&i)))
    }

    pub fn frame(&self) -> (&Model, &Frame) {
        if let Some(c) = &self.comparison {
            (&c.model, &c.frame)
        } else {
            (
                &self.migration.checkpoints[self.current].model,
                &self.plan.frames[self.current],
            )
        }
    }
    pub fn heading(&self) -> String {
        if let Some(c) = &self.comparison {
            format!("Diff    {}  →  {}", c.diff.from, c.diff.to)
        } else {
            self.migration.checkpoints[self.current].title.clone()
        }
    }
    fn details(&self) -> Stateful<Div> {
        let mut rows = div()
            .id("changes")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2();
        let Some(c) = &self.comparison else {
            let m = &self.migration.checkpoints[self.current].model;
            if let Some(request) = &self.request {
                match request {
                    Ok(steps) => {
                        for (i, step) in steps.iter().enumerate() {
                            let e = &m.links[step.edge];
                            rows = rows.child(
                                div()
                                    .rounded_md()
                                    .bg(rgb(0xe8f7f3))
                                    .p_2()
                                    .text_color(rgb(0x00675d))
                                    .child(format!("{}    {}", i + 1, e.name))
                                    .child(div().mt_1().child(format!(
                                        "{}.{} → {}.{}",
                                        e.from.node, e.from.name, e.to.node, e.to.name
                                    ))),
                            );
                        }
                    }
                    Err(e) => rows = rows.child(format!("Flow unavailable   ·   {e}")),
                }
                return rows;
            }
            return rows.child(format!(
                "{} components   ·   {} connections",
                m.nodes.len() - 1,
                m.links.len()
            ));
        };
        let before = &self.migration.checkpoints[self.source.unwrap()].model;
        let after = &self.migration.checkpoints[self.current].model;
        let row = |name: &str, kind: Change, old: String, new: String| {
            let (mark, color, bg) = style(Some(kind));
            div()
                .flex_none()
                .rounded_md()
                .bg(rgb(bg))
                .p_2()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(color))
                        .child(format!("{mark}  {name}")),
                )
                .when(!old.is_empty(), |d| {
                    d.child(div().mt_1().child(format!("Before   {old}")))
                })
                .when(!new.is_empty(), |d| {
                    d.child(div().mt_1().child(format!("After   {new}")))
                })
        };
        if c.diff.nodes.is_empty() && c.diff.links.is_empty() {
            return rows.child("No changes");
        }
        for (id, &kind) in &c.diff.nodes {
            rows = rows.child(row(
                id,
                kind,
                before.nodes.get(id).map(describe_node).unwrap_or_default(),
                after.nodes.get(id).map(describe_node).unwrap_or_default(),
            ));
        }
        for (id, &kind) in &c.diff.links {
            let name = match id {
                LinkId::Edge(k) => k.clone(),
                LinkId::Wire { scope, .. } => format!("Wire in {scope}"),
            };
            rows = rows.child(row(
                &name,
                kind,
                describe_link(before, id),
                describe_link(after, id),
            ));
        }
        rows
    }
}

fn button(label: &str, cmd: Command, cx: &mut Context<Editor>) -> Div {
    flows::panel_button("review", label, Action::Review(cmd), cx)
}

impl Editor {
    pub fn open_reference(&mut self, w: &Window) {
        let Some((name, key)) = self.project.canonical() else {
            return;
        };
        let (name, key) = (name.to_owned(), key.to_owned());
        self.open_checkpoint(&name, Some(&key), w)
    }
    pub fn open_checkpoint(&mut self, name: &str, key: Option<&str>, w: &Window) {
        let Some(i) = self
            .project
            .migration_names()
            .iter()
            .position(|id| id == name)
        else {
            self.status = format!("Missing canonical migration {name}. Check canonical.kdl");
            return;
        };
        self.review_action(Command::Open(i), w);
        let Some(key) = key else { return };
        if let Some(r) = &mut self.review {
            for (index, path) in r.migration.paths.iter().enumerate() {
                if let Some(position) = path
                    .visits
                    .iter()
                    .position(|v| r.migration.checkpoints[v.checkpoint].key == key)
                {
                    r.path = index;
                    r.select(position);
                    return;
                }
            }
            self.review = None;
            self.status = format!("Missing canonical checkpoint {key}. Check canonical.kdl");
        }
    }

    // r[impl migration.stages]
    pub fn review_action(&mut self, cmd: Command, w: &Window) {
        match cmd {
            Command::Canonical => self.open_reference(w),
            Command::Open(i) => {
                let Some(name) = self.project.migration_names().into_iter().nth(i) else {
                    return;
                };
                match self.project.migration(&name) {
                    Ok(migration) => {
                        let plan = migration.plan(self.engine.as_ref());
                        let mut r = Review {
                            migration,
                            name,
                            confirming: false,
                            message: None,
                            plan,
                            current: 0,
                            path: 0,
                            position: 0,
                            origin: None,
                            request: None,
                            flow: None,
                            scroll: ScrollHandle::new(),
                            source: None,
                            comparison: None,
                            camera: self.camera,
                            transition: Default::default(),
                            pan: None,
                        };
                        r.select(0);
                        r.fit(w);
                        self.review = Some(r);
                    }
                    Err(e) => self.status = format!("{e:#}"),
                }
            }
            Command::Close => self.review = None,
            _ => {
                let Some(r) = &mut self.review else { return };
                let count = r.migration.paths[r.path].visits.len();
                match cmd {
                    Command::Fit => r.fit(w),
                    Command::Play => r.transition.toggle(std::time::Instant::now()),
                    Command::Static => r.transition = Default::default(),
                    Command::Confirm => {
                        r.confirming = true;
                        r.message = None;
                    }
                    Command::Cancel => r.confirming = false,
                    // r[impl migration.promotion]
                    Command::Publish if r.confirming && r.source.is_none() => {
                        r.confirming = false;
                        let key = &r.migration.checkpoints[r.current].key;
                        let result =
                            if self.project.canonical() == Some((r.name.as_str(), key.as_str())) {
                                self.project.clear_canonical()
                            } else {
                                self.project.promote(&r.name, key)
                            };
                        r.message = Some(match result {
                            Ok(()) => "Reference updated on disk".into(),
                            Err(e) => format!("Could not update reference · {e:#}"),
                        });
                    }
                    Command::Publish => {}

                    Command::Path(i) => r.choose_path(i),
                    Command::Flow(i) => {
                        r.flow = (r.flow != Some(i)).then_some(i);
                        r.resolve_request();
                    }
                    Command::Previous => r.select(r.position.saturating_sub(1)),
                    Command::Next => r.select((r.position + 1).min(count - 1)),
                    Command::Select(i) => r.select(i),
                    Command::Compare => {
                        r.confirming = false;
                        r.message = None;
                        if r.source.take().is_some() {
                            r.transition = Default::default();
                            r.comparison = None;
                            r.origin = None;
                            r.resolve_request();
                        } else {
                            r.source = Some(r.current);
                            r.origin = Some((r.path, r.position));
                            r.select(if r.position + 1 < count {
                                r.position + 1
                            } else {
                                0
                            });
                        }
                    }
                    _ => unreachable!(),
                }
            }
        }
    }

    pub fn review_panel(&self, cx: &mut Context<Editor>) -> impl IntoElement + use<> {
        let r = self.review.as_ref().unwrap();
        let view = cx.entity();
        let layer = |endpoint, pass| {
            let view = view.clone();
            canvas(
                |_, _, _| (),
                move |_, _, w, cx| {
                    view.update(cx, |v, cx| {
                        if let Some(r) = &v.review {
                            paint::review(
                                r,
                                w,
                                cx,
                                endpoint,
                                pass,
                                v.allocation_labels().ok().as_ref(),
                            )
                        }
                    })
                },
            )
            .size_full()
        };
        let opacity = r.overlay_opacity();
        let blending = opacity > 0. && opacity < 1.;
        let pass = if blending {
            paint::Pass::Geometry
        } else {
            paint::Pass::All
        };
        let mut list = div()
            .id("checkpoints")
            .max_h(px(254.))
            .overflow_y_scroll()
            .track_scroll(&r.scroll);
        let path = &r.migration.paths[r.path];
        for (i, visit) in path.visits.iter().enumerate() {
            let stage = &r.migration.checkpoints[visit.checkpoint];
            let name = if visit.outcome.is_empty() {
                format!("{}    {}", i + 1, stage.key)
            } else {
                format!("{}    {}  ·  {}", i + 1, stage.key, visit.outcome)
            };
            list = list.child(
                button(&name, Command::Select(i), cx)
                    .mb_1()
                    .when(path.visits.len() <= 4, |d| d.py_2())
                    .when(i == r.position, |d| {
                        d.bg(rgb(0xc5efe7)).text_color(rgb(0x005e54))
                    })
                    .when(r.origin == Some((r.path, i)), |d| {
                        d.child(div().text_color(rgb(0x586b83)).child("Compare from"))
                    }),
            );
        }
        let mut paths = div().flex().flex_wrap().gap_1();
        for (i, p) in r.migration.paths.iter().enumerate() {
            let name = if p.recorded {
                format!("Run · {}", p.key)
            } else {
                p.key.clone()
            };
            paths = paths.child(button(&name, Command::Path(i), cx).when(i == r.path, |d| {
                d.bg(rgb(0xc5efe7)).text_color(rgb(0x005e54))
            }));
        }
        let mut requests = div().flex().flex_wrap().gap_1();
        for (i, key) in r.migration.flows.keys().enumerate() {
            requests = requests.child(
                button(&format!("Flow · {key}"), Command::Flow(i), cx)
                    .when(Some(i) == r.flow, |d| {
                        d.bg(rgb(0xc5efe7)).text_color(rgb(0x005e54))
                    }),
            );
        }
        let outcome = &path.visits[r.position].outcome;
        let stage = &r.migration.checkpoints[r.current];
        let canonical = self.project.canonical() == Some((r.name.as_str(), stage.key.as_str()));
        let offer = r.source.is_none() && (canonical || stage.target);
        let reference = if canonical {
            "Use working model instead"
        } else {
            "Make canonical…"
        };
        let panel = flows::side_panel()
            .w(px(WIDTH))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(17.))
                    .child(r.migration.title.clone()),
            )
            .when(r.migration.paths.len() > 1 || path.recorded, |panel| {
                panel.child(paths)
            })
            .child(
                div()
                    .flex()
                    .gap_1()
                    .child(button("Previous", Command::Previous, cx))
                    .child(button("Next", Command::Next, cx))
                    .when(r.migration.checkpoints.len() > 1, |d| {
                        d.child(button(
                            if r.source.is_some() {
                                "End comparison"
                            } else {
                                "Compare from here"
                            },
                            Command::Compare,
                            cx,
                        ))
                    }),
            )
            .child(list)
            .child(div().font_weight(FontWeight::SEMIBOLD).child(r.heading()))
            .when(!outcome.is_empty(), |d| {
                d.child(div().text_color(rgb(0x586b83)).child(outcome.clone()))
            })
            .when(
                r.comparison.is_none() && !r.migration.flows.is_empty(),
                |d| d.child(requests),
            )
            .when(offer,|panel| {
                let mut section=div().flex().flex_col().gap_1();
                if canonical {section=section.child(div().font_weight(FontWeight::SEMIBOLD).text_color(rgb(0x007257)).child("Canonical architecture"));}
                if r.confirming {
                    let notice=if canonical{"Remove this checkout’s reference and open the working model by default.".to_owned()}else{
                        let prior=self.project.canonical().map_or_else(||"working model".to_owned(),|(m,k)|format!("{m}/{k}"));
                        format!("Change the checkout default from {prior} to {}/{}. Working files stay intact.",r.name,stage.key)
                    };
                    section=section.child(notice).child(div().flex().gap_1()
                        .child(button("Update reference",Command::Publish,cx))
                        .child(button("Cancel",Command::Cancel,cx)));
                }else{
                    section=section.child(button(reference,Command::Confirm,cx));
                }
                panel.child(section)
            })
            .when_some(r.message.clone(),|d,m|d.child(div().text_color(rgb(0x586b83)).child(m)))
            .when(self.feed.is_some()&&!r.migration.rollouts.is_empty(),|panel|{
                let mut card=div().rounded_md().bg(rgb(0xe8f7f3)).p_2().text_color(rgb(0x006357))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Configured allocation"));
                match self.allocation_labels(){
                    Ok(labels)=>for (edge,share) in labels{card=card.child(format!("{edge}   ·   {share}"));},
                    Err(e)=>card=card.child(e),
                }
                panel.child(card)
            })
            .child(r.details());

        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|v, e: &KeyDownEvent, w, cx| {
                if e.keystroke.key == "escape" {
                    v.review_action(Command::Close, w);
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|v, e: &MouseDownEvent, _, _| {
                    if let Some(r) = &mut v.review {
                        r.pan = Some((xy(e.position), r.camera.origin));
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, e: &MouseDownEvent, w, cx| {
                    if let Some(r) = &mut v.review
                        && r.seek_at(xy(e.position), viewport(w), true)
                    {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|v, _, _, _| {
                    if let Some(r) = &mut v.review {
                        r.transition.dragging = false;
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|v, _, _, _| {
                    if let Some(r) = &mut v.review {
                        r.transition.dragging = false;
                    }
                }),
            )
            .on_mouse_move(cx.listener(|v, e: &MouseMoveEvent, w, cx| {
                if let Some(r) = &mut v.review
                    && r.seek_at(xy(e.position), viewport(w), false)
                {
                    cx.notify();
                }
                if let Some(r) = &mut v.review
                    && let Some((at, start)) = r.pan
                {
                    r.camera.origin = start + xy(e.position) - at;
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Right,
                cx.listener(|v, _, _, _| {
                    if let Some(r) = &mut v.review {
                        r.pan = None;
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Right,
                cx.listener(|v, _, _, _| {
                    if let Some(r) = &mut v.review {
                        r.pan = None;
                    }
                }),
            )
            .on_scroll(cx.listener(|v, e: &ScrollEvent, _, cx| {
                if let Some(r) = &mut v.review {
                    let delta: f32 = e.delta.pixel_delta(px(30.)).y.into();
                    r.camera.zoom(xy(e.position), (delta * 0.004).exp());
                    cx.notify();
                }
            }))
            .when(opacity < 1., |d| d.child(layer(true, pass)))
            .when(opacity > 0., |d| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .size_full()
                        .opacity(opacity)
                        .child(layer(false, pass)),
                )
            })
            .when(blending, |d| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .size_full()
                        .child(layer(opacity < 0.5, paint::Pass::Labels)),
                )
            })
            .child(panel)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(64.))
                    .px_5()
                    .bg(rgb(0x15273b))
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(13.))
                    .child(
                        div()
                            .flex_1()
                            .text_color(white())
                            .child("Nuanced    /    Migration review"),
                    )
                    .when(r.comparison.is_some(), |d| d.child(r.controls(cx)))
                    .child(button("Fit", Command::Fit, cx))
                    .child(button("Close", Command::Close, cx)),
            )
    }
}
