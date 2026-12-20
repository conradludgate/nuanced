//! A separate read-only viewport. Reviewing a historical checkpoint never
//! changes the live project, its selection, its filter or its undo stack.
use super::*;
use nuanced_core::{
    LinkId, Model, Node,
    migration::{Change, Comparison, Frame, Migration, Plan},
};

pub const WIDTH: f32 = 348.;
pub struct Review {
    pub migration: Migration,
    plan: Plan,
    pub current: usize,
    source: Option<usize>,
    pub comparison: Option<Comparison>,
    pub camera: Camera,
    pan: Option<(XY, XY)>,
}

#[derive(Clone, Copy)]
pub enum Command {
    Open(usize),
    Close,
    Fit,
    Previous,
    Next,
    Select(usize),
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
    fn select(&mut self, index: usize) {
        self.current = index;
        self.comparison = self
            .source
            .filter(|&i| i != index)
            .map(|i| self.plan.comparison(&self.migration, i, index));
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
    // r[impl migration.stages]
    pub fn review_action(&mut self, cmd: Command, w: &Window) {
        match cmd {
            Command::Open(i) => {
                let Some(name) = self.project.migration_names().into_iter().nth(i) else {
                    return;
                };
                match self.project.migration(&name) {
                    Ok(migration) => {
                        let plan = migration.plan(self.engine.as_ref());
                        let mut r = Review {
                            migration,
                            plan,
                            current: 0,
                            source: None,
                            comparison: None,
                            camera: self.camera,
                            pan: None,
                        };
                        r.fit(w);
                        self.review = Some(r);
                    }
                    Err(e) => self.status = format!("{e:#}"),
                }
            }
            Command::Close => self.review = None,
            _ => {
                let Some(r) = &mut self.review else { return };
                let count = r.migration.checkpoints.len();
                match cmd {
                    Command::Fit => r.fit(w),
                    Command::Previous => r.select(r.current.saturating_sub(1)),
                    Command::Next => r.select((r.current + 1).min(count - 1)),
                    Command::Select(i) => r.select(i),
                    Command::Compare => {
                        if r.source.take().is_some() {
                            r.comparison = None;
                        } else {
                            r.source = Some(r.current);
                            r.select(if r.current + 1 < count {
                                r.current + 1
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
        let mut list = div().id("checkpoints").max_h(px(180.)).overflow_y_scroll();
        for (i, stage) in r.migration.checkpoints.iter().enumerate() {
            let name = format!("{}    {}", i + 1, stage.key);
            list = list.child(
                button(&name, Command::Select(i), cx)
                    .mb_1()
                    .py_2()
                    .when(i == r.current, |d| {
                        d.bg(rgb(0xc5efe7)).text_color(rgb(0x005e54))
                    })
                    .when(Some(i) == r.source, |d| {
                        d.child(div().text_color(rgb(0x586b83)).child("Compare from"))
                    }),
            );
        }
        let panel = flows::side_panel()
            .w(px(WIDTH))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(17.))
                    .child(r.migration.title.clone()),
            )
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
            .on_mouse_move(cx.listener(|v, e: &MouseMoveEvent, _, cx| {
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
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, _, w, cx| {
                        view.update(cx, |v, cx| {
                            if let Some(r) = &v.review {
                                paint::review(r, w, cx)
                            }
                        })
                    },
                )
                .size_full(),
            )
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
                    .child(button("Fit", Command::Fit, cx))
                    .child(button("Close", Command::Close, cx)),
            )
    }
}
