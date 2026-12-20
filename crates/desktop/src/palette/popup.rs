//! Context menus reuse palette actions, filtering and prompt validation.
use super::*;
use nuanced_core::Model;

impl Editor {
    // r[impl creation.context]
    pub fn context_menu(&mut self, at: XY) {
        self.selected = self.scene.hit(self.camera.world(at)).map(str::to_owned);
        if self
            .selected
            .as_ref()
            .is_some_and(|key| !self.group.contains(key))
        {
            self.group.clear();
        }
        self.status.clear();
        let mut menu = self.commands();
        let node = self.selected.is_some();
        menu.popup = Some(at);
        menu.title = self.selected.clone().unwrap_or_else(|| "Canvas".into());
        menu.commands.retain_mut(|(choice, label)| {
            use crate::Action::*;
            let short = match *choice {
                Choice::Editor(ToggleGroup) => {
                    if !self
                        .project
                        .layout
                        .expanded
                        .contains(self.selected.as_ref().unwrap())
                    {
                        "Expand"
                    } else {
                        "Collapse"
                    }
                }
                Choice::Editor(OpenTemplate(_)) => return true,
                Choice::Editor(Model(Command::Label)) => "Rename",
                Choice::Editor(Model(Command::Input)) => "Add input port",
                Choice::Editor(Model(Command::Output)) => "Add output port",
                Choice::Editor(Model(Command::Extract)) => "Extract template",
                Choice::Editor(Model(Command::Fork)) => "Fork template",
                Choice::Editor(Visibility(visibility::Visibility::HideSelection)) => {
                    "Hide in this view"
                }
                Choice::Editor(ToggleFocus) => {
                    if !self
                        .project
                        .layout
                        .focus
                        .contains(self.selected.as_ref().unwrap())
                    {
                        "Add to layout focus"
                    } else {
                        "Remove from layout focus"
                    }
                }
                Choice::Editor(Physics) => {
                    if node {
                        "Relax component"
                    } else if self.group.is_empty() {
                        "Relax layout"
                    } else {
                        "Relax selection"
                    }
                }
                Choice::Editor(Inspect) if node => return true,
                Choice::Editor(Library | SwitchEngine | Fit | Layers) if !node => return true,
                Choice::Editor(Model(Command::Add)) if !node => "Add component",
                Choice::Create(_) | Choice::Export(_) if !node => return true,
                #[cfg(unix)]
                Choice::AgentChat(true) if node => "Ask agent",
                #[cfg(unix)]
                Choice::AgentChat(false) if !node => "Agent chat",
                Choice::References if node => "Code and docs",
                _ => return false,
            };
            *label = short.into();
            true
        });
        self.palette = Some(menu);
    }
    pub(super) fn choose_port(&mut self, i: usize, at: XY) {
        let mut menu = self.palette.take().unwrap();
        let mut p = menu.pending.take().unwrap();
        let name = menu.commands.swap_remove(i).1;
        if p.input.is_none() {
            p.input = Some(name);
        } else {
            p.output = Some(name);
        }
        if p.input.is_some() && p.output.is_some() {
            p.at = at;
        }
        self.resolve_connection(p);
    }
}

impl Palette {
    pub fn is_popup(&self) -> bool {
        self.popup.is_some()
    }

    pub fn ports(p: connect::Pending, m: &Model) -> Self {
        let (direction, side) = if p.input.is_none() {
            ("input", &p.to)
        } else {
            ("output", &p.from)
        };
        Self {
            popup: Some(p.at),
            title: format!("Choose {direction}  ·  {}", side.node),
            commands: side
                .names(m)
                .iter()
                .enumerate()
                .map(|(i, s)| (Choice::Port(i), s.clone()))
                .collect(),
            pending: Some(p),
            ..Self::empty()
        }
    }

    pub(super) fn popup_view(&self, at: XY, size: XY, cx: &mut Context<Editor>) -> Div {
        let width = 272f32.min(size.x - 8.);
        let height = (size.y - 56.).clamp(32., 352.);
        let rows = (self.commands.len() as f32 * 32.).min(height);
        let left = (at.x + 6.).min(size.x - width - 4.).max(4.);
        let top = (at.y + 6.).min(size.y - rows - 48.).max(4.);
        let mut list = div()
            .id("context-actions")
            .max_h(px(height))
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        for (index, (action, label)) in self.results().enumerate() {
            let action = *action;
            list = list.child(
                div()
                    .h(px(32.))
                    .rounded_md()
                    .px_2()
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .test_target(|| format!("popup-{label}"))
                    .when(index == self.selected, |d| d.bg(rgb(0xe5f4f2)))
                    .hover(|d| d.bg(rgb(0xc9ebe6)))
                    .child(div().truncate().child(label.clone()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, _, w, cx| {
                            cx.stop_propagation();
                            v.run_command(action, w, cx);
                            cx.notify();
                        }),
                    ),
            );
        }
        if self.results().next().is_none() {
            list = list.child(div().p_2().child("No matches"));
        }
        let title = if self.query.is_empty() {
            self.title.clone()
        } else {
            format!("Filter  ·  {}", self.query)
        };
        div()
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    cx.stop_propagation();
                    v.palette = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(width))
                    .bg(white())
                    .shadow_lg()
                    .rounded_lg()
                    .border_1()
                    .border_color(rgb(0xd7e4ef))
                    .p_1()
                    .text_size(px(13.))
                    .text_color(rgb(0x15273b))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .h(px(32.))
                            .px_2()
                            .flex()
                            .items_center()
                            .text_color(rgb(0x547086))
                            .text_size(px(12.))
                            .child(div().truncate().child(title)),
                    )
                    .child(list),
            )
    }
}
