//! A virtualized outline of the current document. The outline is derived
//! from authored expansion, so hidden siblings stay available to restore.
use super::*;

#[derive(Default)]
pub struct Panel {
    rows: Vec<(String, usize)>,
    links: bool,
    count: usize,
    scroll: UniformListScrollHandle,
}

impl Panel {
    pub fn refresh(&mut self, p: &Project) {
        self.rows.clear();
        self.count = p.model.links.len();
        let mut stack = vec![(String::new(), 0)];
        while let Some((id, depth)) = stack.pop() {
            if id.is_empty() || p.layout.expanded.contains(&id) {
                stack.extend(
                    p.model.nodes[&id]
                        .children
                        .iter()
                        .rev()
                        .map(|child| (child.clone(), depth + 1)),
                );
            }
            if !id.is_empty() {
                self.rows.push((id, depth - 1));
            }
        }
    }

    pub fn render(&self, flow: bool, cx: &mut Context<Editor>) -> Div {
        let view = cx.entity();
        let title = if flow { "Back to flow" } else { "Close" };
        let count = if self.links {
            self.count
        } else {
            self.rows.len()
        };
        let list = uniform_list("component-outline", count, move |range, _, cx| {
            view.update(cx, |editor, cx| {
                range
                    .filter_map(|i| {
                        if editor.layers.as_ref()?.links {
                            return editor.connection_row(i, cx);
                        }
                        let (id, depth) = editor.layers.as_ref()?.rows.get(i)?;
                        Some(editor.layer_row(id, *depth, cx))
                    })
                    .collect::<Vec<_>>()
            })
        })
        .track_scroll(&self.scroll)
        .flex_1()
        .min_h_0();
        let mut tabs = div().flex().gap_1();
        for (links, label) in [(false, "Components"), (true, "Connections")] {
            tabs = tabs.child(
                div()
                    .flex_1()
                    .text_center()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .when(links == self.links, |d| {
                        d.bg(rgb(0xd5f6ee)).text_color(rgb(0x006357))
                    })
                    .when(links != self.links, |d| d.bg(rgb(0xe8eef5)))
                    .test_target(|| format!("layers-{label}"))
                    .child(label)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, _, _, cx| {
                            if let Some(panel) = &mut v.layers
                                && panel.links != links
                            {
                                panel.links = links;
                                panel.scroll = Default::default();
                                cx.notify();
                            }
                        }),
                    ),
            );
        }
        flows::side_panel()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(17.))
                            .child("Layers"),
                    )
                    .child(flows::panel_button("layers", title, Action::Layers, cx)),
            )
            .child(tabs)
            .child(list)
            .child(flows::panel_button(
                "layers",
                "Fit diagram",
                Action::Fit,
                cx,
            ))
    }
}

impl Editor {
    pub fn toggle_layers(&mut self, w: &Window) {
        if self.layers.take().is_none() {
            self.inspect = false;
            self.sketching = false;
            let mut panel = Panel::default();
            panel.refresh(&self.project);
            if let Some(id) = &self.selected
                && let Some(i) = panel.rows.iter().position(|(key, _)| key == id)
            {
                panel.scroll.scroll_to_item(i, ScrollStrategy::Center);
            }
            self.layers = Some(panel);
        }
        self.action(Action::Fit, w);
    }

    // r[impl layout.visibility]
    // r[impl view.expand.multiple]
    fn layer_row(&self, id: &str, depth: usize, cx: &mut Context<Self>) -> Div {
        let n = &self.project.model.nodes[id];
        let hidden = self.project.layout.hidden.contains(id);
        let shown = self.scene.boxes.contains_key(id);
        let open = self.project.layout.expanded.contains(id);
        let selected = self.selected.as_deref() == Some(id);
        let mut row = div()
            .w(px(inspector::WIDTH - 36.))
            .h(px(48.))
            .flex()
            .items_center()
            .gap_1()
            .pl(px(depth.min(6) as f32 * 12.))
            .pr_1()
            .rounded_md()
            .when(selected, |d| d.bg(rgb(0xd5f6ee)));
        let toggle = id.to_owned();
        let select = toggle.clone();
        let visibility = toggle.clone();
        let expand = div()
            .w(px(22.))
            .flex_none()
            .text_size(px(17.))
            .text_center();
        row = row.child(if n.children.is_empty() {
            expand
        } else {
            expand
                .cursor_pointer()
                .rounded_md()
                .bg(rgb(0xe8eef5))
                .test_target(|| format!("expand-{id}"))
                .child(if open { "−" } else { "+" })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |v, _, _, cx| {
                        v.edit(|layout| layout.toggle(&toggle));
                        cx.notify();
                    }),
                )
        });
        let detail = if !shown && !hidden {
            "Out of view".into()
        } else if self.dirty_instances.contains_key(id) {
            "Unsaved template".into()
        } else {
            id.to_owned()
        };
        row.child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_color(rgb(if shown { 0x15273b } else { 0x768ba4 }))
                .cursor_pointer()
                .test_target(|| format!("locate-{id}"))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(n.label.clone()),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(rgb(0x586b83))
                        .child(detail),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |v, _, w, cx| {
                        if let Some(r) = v.scene.boxes.get(&select) {
                            v.selected = Some(select.clone());
                            v.camera.origin = v.canvas_size(w) * 0.5 + pt(0., 14.)
                                - (r.pos + r.size * 0.5) * v.camera.scale;
                            v.status = select.clone();
                        } else {
                            v.status =
                                format!("{select} is hidden by this view or the flow filter");
                        }
                        cx.notify();
                    }),
                ),
        )
        .child(
            div()
                .flex_none()
                .cursor_pointer()
                .px_2()
                .py_1()
                .rounded_md()
                .text_size(px(12.))
                .text_color(rgb(0x006357))
                .hover(|d| d.bg(rgb(0xe8eef5)))
                .test_target(|| format!("visible-{id}"))
                .child(if hidden { "Show" } else { "Hide" })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |v, _, _, cx| {
                        v.edit(|l| {
                            if !l.hidden.remove(&visibility) {
                                l.hidden.insert(visibility.clone());
                            }
                        });
                        cx.notify();
                    }),
                ),
        )
    }
}

impl Editor {
    fn connection_row(&self, i: usize, cx: &mut Context<Self>) -> Option<Div> {
        let link = self.project.model.links.get(i)?;
        let key = link.id();
        let hidden = self.project.layout.hidden_links.contains(&key);
        let label = match &key {
            nuanced_core::LinkId::Edge(k) => k.clone(),
            nuanced_core::LinkId::Wire { scope, .. } => format!("{scope} · boundary"),
        };
        let detail = format!(
            "{}.{} → {}.{}",
            link.from.node, link.from.name, link.to.node, link.to.name
        );
        Some(
            div()
                .w(px(inspector::WIDTH - 36.))
                .h(px(48.))
                .flex()
                .items_center()
                .gap_1()
                .px_1()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .cursor_pointer()
                        .text_color(rgb(if hidden { 0x768ba4 } else { 0x15273b }))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(rgb(0x586b83))
                                .child(detail.clone()),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |v, _, w, cx| {
                                let bounds = v
                                    .routes()
                                    .links
                                    .iter()
                                    .find(|route| route.index == i)
                                    .map(|route| route.bounds);
                                if let Some(r) = bounds {
                                    v.camera.origin = v.canvas_size(w) * 0.5 + pt(0., 14.)
                                        - (r.pos + r.size * 0.5) * v.camera.scale;
                                    v.status = detail.clone();
                                } else {
                                    v.status = format!("Out of view   ·   {detail}");
                                }
                                cx.notify();
                            }),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .text_size(px(12.))
                        .cursor_pointer()
                        .text_color(rgb(0x006357))
                        .hover(|d| d.bg(rgb(0xe8eef5)))
                        .test_target(|| format!("link-{}", link.name))
                        .child(if hidden { "Show" } else { "Hide" })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |v, _, _, cx| {
                                v.edit(|layout| {
                                    if !layout.hidden_links.remove(&key) {
                                        layout.hidden_links.insert(key.clone());
                                    }
                                });
                                cx.notify();
                            }),
                        ),
                ),
        )
    }
}
