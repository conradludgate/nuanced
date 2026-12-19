use super::*;
use nuanced_core::{Guide, Patch, Port, Relation, Rule, Side, Weight};

pub const WIDTH: f32 = 312.;
pub enum Pick {
    Relation(String, Relation),
    Route(String),
}

fn button<F, T: Into<SharedString>>(label: T, cx: &mut Context<Editor>, f: F) -> Div
where
    F: Fn(&mut Editor, &mut Window) + 'static,
{
    div()
        .rounded_md()
        .bg(rgb(0xe8eef5))
        .px_2()
        .py_1()
        .text_size(px(12.))
        .cursor_pointer()
        .hover(|d| d.bg(rgb(0xc9efe8)))
        .child(label.into())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, w, cx| {
                cx.stop_propagation();
                if this.gesture.is_none() {
                    this.picking = None;
                    this.status.clear();
                    f(this, w);
                    cx.notify();
                }
            }),
        )
}
fn note(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .text_color(rgb(0x586b83))
        .child(text.into())
}
fn row() -> Div {
    div().flex().flex_wrap().gap_1()
}
impl Editor {
    fn add_relation(&mut self, a: String, b: String, kind: Relation) {
        let pin = if kind == Relation::Pin {
            let p = self.scene.local(&a);
            pt(p.x.round(), p.y.round())
        } else {
            XY::default()
        };
        let mut key = kind.name().to_string();
        let mut n = 2;
        while self.project.layout.rules.contains_key(&key) {
            key = format!("{}-{n}", kind.name());
            n += 1;
        }
        let gap = if matches!(kind, Relation::RightOf | Relation::Below) {
            24
        } else {
            0
        };
        self.edit(|l| {
            l.rules.insert(
                key,
                Rule {
                    a,
                    b,
                    kind,
                    pin,
                    gap,
                    weight: Weight::Required,
                    disabled: false,
                },
            );
        });
    }
    pub fn inspect_click(&mut self, p: XY, double: bool) -> bool {
        let hit = self.scene.hit(p).map(str::to_string);
        if let Some(pick) = self.picking.take() {
            self.status.clear();
            match (pick, hit) {
                (Pick::Relation(a, kind), Some(b)) if a != b && parent(&a) == parent(&b) => {
                    self.add_relation(a, b, kind)
                }
                (Pick::Route(key), Some(obstacle))
                    if self.project.model.links.iter().any(|e| {
                        e.name == key
                            && e.scope == parent(&obstacle)
                            && e.from.node != obstacle
                            && e.to.node != obstacle
                    }) =>
                {
                    self.edit(|l| {
                        l.routes.insert(
                            key,
                            Guide {
                                obstacle,
                                gap: 24,
                                side: Side::Below,
                            },
                        );
                    });
                }
                _ => self.status = "Choose a different component in the same group".into(),
            }
            return true;
        }
        let close = |a: XY| (p.x - a.x).abs().max((p.y - a.y).abs()) * self.camera.scale < 7.;
        for key in self.scene.guides.keys() {
            if let Some(via) = self.scene.waypoint(&self.project.model, key)
                && close(via)
            {
                let key = key.clone();
                if double {
                    self.edit(|l| {
                        l.routes.remove(&key);
                    });
                } else {
                    self.status = "Drag to change clearance · Double-click to remove guide".into();
                    self.gesture = Some(Gesture::Guide(key, p));
                }
                return true;
            }
        }
        if paint::show_ports(self.camera.scale)
            && let Some((port, anchor)) = self.hit_port(close)
        {
            self.selected = Some(port.node.clone());
            if double {
                if self.project.layout.anchors.contains_key(&port) {
                    self.edit(|l| {
                        l.anchors.remove(&port);
                    });
                }
            } else {
                self.status =
                    "Drag vertically to anchor · Double-click for automatic placement".into();
                self.gesture = Some(Gesture::Anchor(port, p, anchor.y));
            }
            return true;
        }
        false
    }

    fn hit_port(&self, close: impl Fn(XY) -> bool) -> Option<(Port, XY)> {
        let m = &self.project.model;
        for id in self.scene.order.iter().rev() {
            let node = &m.nodes[id];
            for (output, names) in [(false, &node.inputs), (true, &node.outputs)] {
                for name in names {
                    let port = Port {
                        node: id.clone(),
                        name: name.clone(),
                        output,
                    };
                    let anchor = self.scene.anchor(m, &port);
                    if close(anchor) {
                        return Some((port, anchor));
                    }
                }
            }
        }
        None
    }

    // r[impl layout.inspector]
    pub fn inspector(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut panel = div()
            .id("inspector")
            .absolute()
            .right_0()
            .top(px(64.))
            .bottom(px(36.))
            .w(px(WIDTH))
            .bg(white())
            .border_l_1()
            .border_color(rgb(0xd6e0eb))
            .text_color(rgb(0x15273b))
            .text_size(px(14.))
            .overflow_y_scroll()
            .occlude()
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .p_3()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child("Constraints")
                    .child(button("Close", cx, |v, w| v.action(Action::Inspect, w))),
            );
        let mut content = div().flex().flex_col().px_3().pb_4().gap_2();
        if let Some(id) = self.selected.clone() {
            content = content.child(note(format!("Selected   /   {id}")));
            let mut actions = row();
            for (kind, label) in [
                (Relation::Pin, "Pin"),
                (Relation::Left, "Align left"),
                (Relation::Top, "Align top"),
                (Relation::RightOf, "Right of"),
                (Relation::Below, "Below"),
            ] {
                let a = id.clone();
                actions = actions.child(
                    button(label, cx, move |v, _| {
                        if kind == Relation::Pin {
                            v.add_relation(a.clone(), a.clone(), kind)
                        } else {
                            v.picking = Some(Pick::Relation(a.clone(), kind));
                            v.status = format!("{}   ·   Select a sibling for {a}", kind.name())
                        }
                    })
                    .debug_selector(move || kind.name().to_string()),
                );
            }
            content = content
                .child(actions)
                .child(note("Drag a port to set its anchor."));
            if self.project.layout.places.contains_key(&id) && !parent(&id).is_empty() {
                let key = id.clone();
                content = content.child(button("Restore default position", cx, move |v, _| {
                    v.edit(|l| {
                        l.places.remove(&key);
                        l.priority.remove(&key);
                    })
                }));
            }
            for port in self.project.layout.anchors.keys().filter(|p| p.node == id) {
                let port = port.clone();
                content = content.child(button(
                    format!("Restore {} anchor", port.name),
                    cx,
                    move |v, _| {
                        v.edit(|l| {
                            l.anchors.remove(&port);
                        })
                    },
                ));
            }
            for edge in self
                .scene
                .links
                .iter()
                .map(|&i| &self.project.model.links[i])
                .filter(|e| e.from.node == id && e.to.node != e.scope && e.from.node != e.scope)
            {
                let key = edge.name.clone();
                content = content.child(button(format!("Route {key} past…"), cx, move |v, _| {
                    v.picking = Some(Pick::Route(key.clone()));
                    v.status = "Select a sibling obstacle".into();
                }));
            }
        } else {
            content = content.child(note(
                "Select a component to add a constraint or drag a port.",
            ));
        }
        for (key, r) in &self.scene.rules {
            if self.selected.as_ref().is_some_and(|id| !r.touches(id)) {
                continue;
            }
            let inherited = self.project.layout.defaults.contains_key(key);
            let overridden = self.project.layout.overrides.contains_key(key);
            let state = match self.scene.issues.get(key) {
                Some(Weight::Required) => "Conflict",
                Some(_) => "Under tension",
                None if r.disabled => "Disabled",
                None => "",
            };
            let mut card = div()
                .flex()
                .flex_col()
                .gap_2()
                .rounded_md()
                .bg(rgb(0xf3f6fa))
                .p_2()
                .child(
                    div()
                        .text_color(rgb(if state == "Conflict" {
                            0xbd3547
                        } else if state == "Under tension" {
                            0xb06310
                        } else {
                            0x007d72
                        }))
                        .child(if state.is_empty() {
                            key.clone()
                        } else {
                            format!("{key}   ·   {state}")
                        }),
                );
            let details = if r.kind == Relation::Pin {
                format!("Pin {} at {}, {}", r.a, r.pin.x, r.pin.y)
            } else {
                format!("{}   {}   {}", r.a, r.kind.name(), r.b)
            };
            card = card.child(note(details));
            let mut controls = row();
            if r.kind != Relation::Pin {
                for delta in [-8, 8] {
                    let k = key.clone();
                    let gap = r.gap.saturating_add(delta);
                    controls = controls.child(
                        button(format!("{delta:+}"), cx, move |v, _| {
                            v.edit(|l| {
                                l.change(
                                    &k,
                                    Patch {
                                        gap: Some(gap),
                                        ..Default::default()
                                    },
                                )
                            })
                        })
                        .debug_selector(|| format!("gap-{key}-{delta}")),
                    );
                }
                controls = controls.child(note(format!("Gap {}", r.gap)));
            }
            let k = key.clone();
            let next = match r.weight {
                Weight::Required => Weight::Strong,
                Weight::Strong => Weight::Preferred,
                Weight::Preferred => Weight::Required,
            };
            controls = controls.child(button(r.weight.name(), cx, move |v, _| {
                v.edit(|l| {
                    l.change(
                        &k,
                        Patch {
                            weight: Some(next),
                            ..Default::default()
                        },
                    )
                })
            }));
            let k = key.clone();
            let disabled = r.disabled;
            let mut edit = row().child(button(
                if disabled { "Enable" } else { "Disable" },
                cx,
                move |v, _| {
                    v.edit(|l| {
                        l.change(
                            &k,
                            Patch {
                                disabled: Some(!disabled),
                                ..Default::default()
                            },
                        )
                    })
                },
            ));
            if !inherited || overridden {
                let k = key.clone();
                edit = edit.child(button(
                    if inherited {
                        "Restore default"
                    } else {
                        "Remove"
                    },
                    cx,
                    move |v, _| {
                        v.edit(|l| {
                            l.overrides.remove(&k);
                            l.rules.remove(&k);
                        })
                    },
                ));
            }
            content = content.child(card.child(controls).child(edit));
        }
        for (key, g) in &self.scene.guides {
            let mut controls = row();
            for side in [Side::Above, Side::Below, Side::Left, Side::Right] {
                let k = key.clone();
                let original = g.clone();
                controls = controls.child(button(side.name(), cx, move |v, _| {
                    v.edit(|l| l.routes.entry(k.clone()).or_insert(original.clone()).side = side)
                }));
            }
            let k = key.clone();
            content = content
                .child(note(format!(
                    "{key}   ·   {} {} by {}",
                    g.side.name(),
                    g.obstacle,
                    g.gap
                )))
                .child(
                    controls.when(self.project.layout.routes.contains_key(key), |d| {
                        d.child(button("Remove", cx, move |v, _| {
                            v.edit(|l| {
                                l.routes.remove(&k);
                            })
                        }))
                    }),
                );
        }
        panel = panel.child(content);
        panel
    }
}
