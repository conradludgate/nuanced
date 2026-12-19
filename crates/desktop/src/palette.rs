use super::*;

pub const HINT: &str = if cfg!(target_os = "macos") {
    "Cmd+Shift+P for commands"
} else {
    "Ctrl+Shift+P for commands"
};

pub struct Palette {
    query: String,
    selected: usize,
    commands: Vec<(Action, String)>,
}

impl Editor {
    pub fn commands(&self) -> Palette {
        let mut commands = vec![(Action::Fit, "Fit diagram to window".into())];
        if let Some(id) = &self.selected
            && !self.project.model.nodes[id].children.is_empty()
        {
            let verb = if self.project.layout.expanded.contains(id) {
                "Collapse"
            } else {
                "Expand"
            };
            commands.push((Action::ToggleGroup, format!("{verb} {id}")));
        }
        let next = if self.engine.name() == "Layered" {
            "Graphlay"
        } else {
            "Layered"
        };
        commands.push((
            Action::SwitchEngine,
            format!("Switch layout engine to {next}"),
        ));
        commands.push((
            Action::Inspect,
            if self.inspect {
                "Close constraint inspector"
            } else {
                "Open constraint inspector"
            }
            .into(),
        ));
        commands.push((
            Action::Physics,
            format!(
                "{} experimental physics",
                if self.physics { "Disable" } else { "Enable" }
            ),
        ));
        for (i, name) in self.project.names().into_iter().enumerate() {
            if name != self.project.name {
                commands.push((
                    Action::Open(i),
                    if let Some(t) = name.strip_prefix('@') {
                        format!("Open template {t}")
                    } else {
                        format!("Open layout {name}")
                    },
                ))
            }
        }
        if !self.back.is_empty() {
            commands.push((Action::Back, "Go back".into()));
        }
        if !self.forward.is_empty() {
            commands.push((Action::Forward, "Go forward".into()));
        }
        if self.tabs.len() > 1 {
            commands.push((Action::CloseTab, "Close current tab".into()));
        }
        if !self.history.is_empty() {
            commands.push((Action::Undo, "Undo last edit".into()))
        }
        if !self.redo.is_empty() {
            commands.push((Action::Redo, "Redo last edit".into()));
        }
        commands.push((Action::Save, "Save current view".into()));
        commands.push((Action::SaveAll, "Save all documents".into()));
        commands.push((Action::ResetLayout, "Reset layout".into()));
        Palette {
            query: String::new(),
            selected: 0,
            commands,
        }
    }
    pub fn palette_key(&mut self, key: &Keystroke, w: &Window) {
        let Some(p) = self.palette.as_mut() else {
            return;
        };
        match key.key.as_str() {
            "escape" => self.palette = None,
            "enter" => {
                let choice = p.results().nth(p.selected).map(|entry| entry.0);
                if let Some(action) = choice {
                    self.palette = None;
                    self.action(action, w);
                }
            }
            "up" | "down" => {
                let n = p.results().count().max(1);
                p.selected = (p.selected + if key.key == "up" { n - 1 } else { 1 }) % n;
            }
            _ if !key.modifiers.control && !key.modifiers.platform && !key.modifiers.alt => {
                match key.key.as_str() {
                    "backspace" => {
                        p.query.pop();
                    }
                    "space" => p.query.push(' '),
                    _ => {
                        let text = key.key_char.as_deref().unwrap_or(&key.key);
                        if text.chars().count() != 1 || p.query.len() >= 64 {
                            return;
                        }
                        p.query.push_str(text);
                    }
                }
                p.selected = 0;
            }
            _ => {}
        }
    }
}
impl Palette {
    fn results(&self) -> impl Iterator<Item = &(Action, String)> {
        let query = self.query.to_lowercase();
        self.commands.iter().filter(move |(_, label)| {
            let label = label.to_lowercase();
            query.split_whitespace().all(|word| label.contains(word))
        })
    }

    pub fn render(&self, cx: &mut Context<Editor>) -> impl IntoElement + use<> {
        let mut panel = div()
            .w_full()
            .max_w(px(500.))
            .bg(white())
            .rounded_xl()
            .shadow_lg()
            .p_2()
            .text_size(px(14.))
            .text_color(rgb(0x15273b))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .px_3()
                    .py_2()
                    .flex()
                    .justify_between()
                    .border_b_1()
                    .border_color(rgb(0xdce3eb))
                    .mb_1()
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .when(self.query.is_empty(), |d| d.text_color(rgb(0x586b83)))
                            .child(if self.query.is_empty() {
                                "Search commands…".to_string()
                            } else {
                                self.query.clone()
                            }),
                    )
                    .child(
                        div()
                            .text_color(rgb(0x586b83))
                            .text_size(px(12.))
                            .child("Esc"),
                    ),
            );
        if self.results().next().is_none() {
            panel = panel.child(
                div()
                    .p_3()
                    .text_color(rgb(0x586b83))
                    .child("No matching commands"),
            );
        }
        for (i, (action, label)) in self.results().enumerate() {
            let action = *action;
            panel = panel.child(
                div()
                    .id(i)
                    .flex()
                    .justify_between()
                    .items_center()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|d| d.bg(rgb(0xe7eef7)))
                    .when(i == self.selected, |d| {
                        d.bg(rgb(0xd5f6ee)).text_color(rgb(0x006357))
                    })
                    .child(div().flex().flex_col().child(label.clone()).when(
                        matches!(action, Action::ResetLayout),
                        |d| {
                            d.child(div().text_size(px(12.)).text_color(rgb(0x586b83)).child(
                                "Clear manual positions and collapse all groups. Undo to restore.",
                            ))
                        },
                    ))
                    .when(i == self.selected, |d| {
                        d.child(div().text_size(px(12.)).child("Enter"))
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, w, cx| {
                            cx.stop_propagation();
                            this.palette = None;
                            this.action(action, w);
                            cx.notify();
                        }),
                    ),
            );
        }
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x14263b55))
            .flex()
            .justify_center()
            .items_start()
            .pt(px(85.))
            .px_3()
            .child(panel)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.palette = None;
                    cx.notify();
                }),
            )
    }
}
