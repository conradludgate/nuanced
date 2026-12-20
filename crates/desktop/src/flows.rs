//! Transient playback state. Never serialize filtering into the layout.
use super::*;
use nuanced_core::{Flow, Model};
use std::sync::Arc;
use std::time::{Duration, Instant};
const INTERVAL: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy)]
pub enum Command {
    Open(usize),
    Example(Option<usize>),
    Select(usize),
    Previous,
    Next,
    Filter,
    Play,
    Close,
}

pub struct Reader {
    model: Arc<Model>,
    flow: Flow,
    current: Option<usize>,
    visible: Vec<usize>,
    links: BTreeSet<usize>,
    nodes: BTreeSet<String>,
    hide: bool,
    started: Option<Instant>,
    elapsed: Duration,
    scroll: ScrollHandle,
}

impl Reader {
    pub fn name(&self) -> &str {
        &self.flow.name
    }
    pub(super) fn new(model: Arc<Model>, flow: Flow) -> Self {
        let mut links = BTreeSet::new();
        let mut nodes = BTreeSet::new();
        for step in &flow.steps {
            for i in std::iter::once(step.edge).chain(step.wires.iter().copied()) {
                links.insert(i);
                let e = &model.links[i];
                for port in [&e.from, &e.to] {
                    let mut node = port.node.as_str();
                    while !node.is_empty() && nodes.insert(node.into()) {
                        node = parent(node);
                    }
                }
            }
        }
        Self {
            model,
            flow,
            current: None,
            visible: vec![],
            links,
            nodes,
            hide: false,
            started: None,
            elapsed: Duration::ZERO,
            scroll: ScrollHandle::new(),
        }
    }
    pub fn dim(&self, id: &str) -> bool {
        !self.nodes.contains(id)
    }
    pub fn color(&self, i: usize) -> u32 {
        if self.current.is_some_and(|n| {
            let s = &self.flow.steps[n];
            i == s.edge || s.wires.contains(&i)
        }) {
            0xc94d11
        } else if self.links.contains(&i) {
            0x007d72
        } else {
            0xc6d0dc
        }
    }
    // r[impl flow.abstraction]
    pub fn project(&mut self, scene: &Scene) {
        let links: BTreeSet<_> = scene.links.iter().copied().collect();
        self.visible = self
            .flow
            .steps
            .iter()
            .enumerate()
            .filter_map(|(n, s)| links.contains(&s.edge).then_some(n))
            .collect();
        let current = self.current.unwrap_or_default();
        let next = self
            .visible
            .iter()
            .copied()
            .find(|n| *n >= current)
            .or_else(|| self.visible.last().copied());
        self.select(next);
    }
    // r[impl flow.playback]
    pub fn tick(&mut self, now: Instant) -> bool {
        let Some(start) = self.started else {
            return false;
        };
        self.elapsed += now.saturating_duration_since(start);
        self.started = Some(now);
        if self.elapsed >= INTERVAL {
            let last = self.current;
            self.move_by(1);
            // Keep each step readable even after an interrupted frame.
            self.elapsed = Duration::ZERO;
            if self.current == last {
                self.started = None;
            }
        }
        self.started.is_some()
    }
    fn play(&mut self, now: Instant) {
        if self.started.is_some() {
            self.tick(now);
            self.started = None;
        } else if self.current.is_some() {
            self.started = Some(now);
        }
    }
    pub fn marker(&self, i: usize) -> Option<f32> {
        (self.flow.steps[self.current?].edge == i
            && (self.started.is_some() || !self.elapsed.is_zero()))
        .then(|| self.elapsed.as_secs_f32() / INTERVAL.as_secs_f32())
    }
    fn select(&mut self, n: Option<usize>) {
        if n != self.current {
            self.elapsed = Duration::ZERO;
        }
        if n.is_none() {
            self.started = None;
        }
        self.current = n;
        if let Some(n) = n
            && let Ok(i) = self.visible.binary_search(&n)
        {
            self.scroll.scroll_to_item(i);
        }
    }
    fn move_by(&mut self, delta: isize) {
        if let Some(n) = self.current
            && let Ok(i) = self.visible.binary_search(&n)
            && let Some(next) = self.visible.get(i.saturating_add_signed(delta))
        {
            self.select(Some(*next));
        }
    }
}

impl Editor {
    fn examples(&self) -> Vec<Flow> {
        self.selected
            .as_ref()
            .map(|id| {
                self.project
                    .examples(id)
                    .into_values()
                    .filter_map(Result::ok)
                    .collect()
            })
            .unwrap_or_default()
    }
    pub fn flow_commands(&self, commands: &mut Vec<(Action, String)>) {
        for (i, name) in self.project.flow_names().into_iter().enumerate() {
            commands.push((
                Action::Flow(Command::Open(i)),
                format!("Follow flow {name}"),
            ));
        }
        if let Some(id) = &self.selected
            && self.project.model.nodes[id].template.is_some()
        {
            for (i, flow) in self.examples().iter().enumerate() {
                commands.push((
                    Action::Flow(Command::Example(Some(i))),
                    format!("Follow example {}", flow.name),
                ));
            }
            commands.push((
                Action::Flow(Command::Example(None)),
                format!("Random example for {id}"),
            ));
        }
        if self.reader.is_some() {
            for (cmd, label) in [
                (Command::Play, "Play or pause flow"),
                (Command::Next, "Next flow step"),
                (Command::Previous, "Previous flow step"),
                (Command::Filter, "Toggle flow filter"),
                (Command::Close, "Close flow"),
            ] {
                commands.push((Action::Flow(cmd), label.into()));
            }
        }
    }
    // r[impl flow.visibility]
    pub fn filter_flow(&mut self) {
        let Some(r) = &mut self.reader else { return };
        if !Arc::ptr_eq(&r.model, &self.project.model) {
            match self.project.flow(&r.flow.name) {
                Ok(flow) => {
                    let mut new = Reader::new(self.project.model.clone(), flow);
                    new.current = r.current;
                    new.hide = r.hide;
                    *r = new;
                }
                Err(e) => {
                    self.status = e.to_string();
                    self.reader = None;
                    return;
                }
            }
        }
        if r.hide {
            self.resolved.hidden.extend(
                r.model
                    .nodes
                    .keys()
                    .filter(|id| !id.is_empty() && r.dim(id))
                    .cloned(),
            );
            self.resolved.hidden_links.extend(
                r.model
                    .links
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !r.links.contains(i))
                    .map(|(_, e)| e.id()),
            );
        }
    }
    pub fn start_flow(&mut self, flow: Flow) {
        self.reader = Some(Reader::new(self.project.model.clone(), flow));
        self.library.open = false;
        self.layers = None;
        self.inspect = false;
        self.sketching = false;
    }
    // r[impl flow.steps]
    pub fn flow_action(&mut self, cmd: Command, w: &Window) {
        match cmd {
            // r[impl flow.selection]
            Command::Example(which) => {
                let mut examples = self.examples();
                if examples.is_empty() {
                    self.status = format!(
                        "No matching example for {}",
                        self.selected.as_deref().unwrap_or("selection")
                    );
                    return;
                }
                let index = which.unwrap_or_else(|| fastrand::usize(..examples.len()));
                if index >= examples.len() {
                    return;
                }
                self.start_flow(examples.swap_remove(index));
            }
            Command::Open(i) => {
                let Some(name) = self.project.flow_names().into_iter().nth(i) else {
                    return;
                };
                match self.project.flow(&name) {
                    Ok(flow) => self.start_flow(flow),
                    Err(e) => {
                        self.status = format!("{name} · {e}");
                        return;
                    }
                }
            }
            Command::Close => self.reader = None,
            other => {
                let Some(r) = &mut self.reader else { return };
                match other {
                    Command::Filter => r.hide = !r.hide,
                    Command::Previous => return r.move_by(-1),
                    Command::Next => return r.move_by(1),
                    Command::Play => return r.play(Instant::now()),
                    Command::Select(n) => {
                        if r.visible.contains(&n) {
                            r.select(Some(n));
                        }
                        return;
                    }
                    _ => unreachable!(),
                }
            }
        }
        self.rebuild();
        self.action(Action::Fit, w);
    }
}

pub(super) fn side_panel() -> Div {
    div()
        .absolute()
        .top(px(64.))
        .bottom(px(36.))
        .right_0()
        .w(px(inspector::WIDTH))
        .bg(white())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_scroll(|_, _, cx| cx.stop_propagation())
        .p_4()
        .flex()
        .flex_col()
        .gap_3()
        .text_size(px(13.))
        .text_color(rgb(0x15273b))
}

fn control(label: &str, cmd: Command, cx: &mut Context<Editor>) -> Div {
    panel_button("flow", label, Action::Flow(cmd), cx)
}

pub(super) fn panel_button(
    prefix: &str,
    label: &str,
    action: Action,
    cx: &mut Context<Editor>,
) -> Div {
    div()
        .rounded_md()
        .px_2()
        .py_1()
        .cursor_pointer()
        .bg(rgb(0xe8eef5))
        .hover(|d| d.bg(rgb(0xd7e4f2)))
        .test_target(|| format!("{prefix}-{label}"))
        .child(label.to_owned())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |v, _, w, cx| {
                cx.stop_propagation();
                v.action(action, w);
                cx.notify();
            }),
        )
}

// r[impl flow.overview]
impl Reader {
    pub fn panel(&self, cx: &mut Context<Editor>) -> impl IntoElement + use<> {
        let mut rows = div()
            .id("flow-steps")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        let mut previous = 0;
        for &n in &self.visible {
            let e = &self.model.links[self.flow.steps[n].edge];
            let selected = self.current == Some(n);
            let label = format!("{}    {}", n + 1, e.name);
            let row = control(&label, Command::Select(n), cx)
                .mb_1()
                .py_2()
                .bg(rgb(if selected { 0xffebdc } else { 0xf3f6fa }))
                .text_color(rgb(if selected { 0x9d370c } else { 0x00675d }))
                .font_weight(FontWeight::SEMIBOLD)
                .child(
                    div()
                        .mt_1()
                        .text_color(rgb(0x586b83))
                        .font_weight(FontWeight::NORMAL)
                        .child(format!("{}  →  {}", e.from.node, e.to.node)),
                );
            rows =
                rows.child(row.when(n > previous, |d| d.border_t_2().border_color(rgb(0xc6d0dc))));
            previous = n + 1;
        }
        let hidden = self.flow.steps.len() - self.visible.len();
        let summary = if hidden == 0 {
            format!("{} steps", self.flow.steps.len())
        } else {
            format!("{} visible   ·   {hidden} abstracted", self.visible.len())
        };
        side_panel()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_color(rgb(0x586b83))
                            .child(format!("FLOW   /   {}", self.flow.name)),
                    )
                    .child(control("Close", Command::Close, cx)),
            )
            .child(
                div()
                    .text_size(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.flow.title.clone()),
            )
            .child(
                div()
                    .flex()
                    .gap_1()
                    .child(control(
                        if self.started.is_some() {
                            "Pause"
                        } else {
                            "Play"
                        },
                        Command::Play,
                        cx,
                    ))
                    .child(control("Previous", Command::Previous, cx))
                    .child(control("Next", Command::Next, cx))
                    .child(control(
                        if self.hide {
                            "Dim others"
                        } else {
                            "Hide others"
                        },
                        Command::Filter,
                        cx,
                    )),
            )
            .child(div().text_color(rgb(0x586b83)).child(summary))
            .child(rows)
            .when_some(self.flow.stop.clone(), |d, reason| {
                d.child(
                    div()
                        .rounded_md()
                        .p_2()
                        .bg(rgb(0xffebdc))
                        .text_color(rgb(0x9d370c))
                        .child(reason),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{click_target, keys};
    use core::prelude::v1::test;

    fn click(cx: &mut VisualTestContext, label: &str) {
        let target = click_target(cx, &format!("flow-{label}"));
        cx.simulate_click(target, Modifiers::default());
        cx.run_until_parked();
    }

    // r[verify flow.selection]
    #[gpui::test]
    fn follow_an_eligible_example_by_name_or_at_random(cx: &mut TestAppContext) {
        let p = Project::open("../../example/neon/format").unwrap();
        let (view, cx) = cx.add_window_view(|w, cx| Editor::new(p, w, cx));
        cx.simulate_resize(size(px(1280.), px(780.)));
        view.update(cx, |v, _| {
            v.selected = Some("proxy-b".into());
            let mut commands = vec![];
            v.flow_commands(&mut commands);
            assert!(
                !commands
                    .iter()
                    .any(|(_, label)| label.contains("proxy-b.pooled"))
            );
        });
        keys(
            cx,
            "ctrl-shift-p e x a m p l e space p r o x y - b . d i r enter",
        );
        view.read_with(cx, |v, _| {
            assert_eq!(v.reader.as_ref().unwrap().flow.name, "proxy-b.direct")
        });
        click(cx, "Close");
        keys(cx, "ctrl-shift-p r a n d o m enter");
        view.read_with(cx, |v, _| {
            assert!(matches!(
                v.reader.as_ref().unwrap().flow.name.as_str(),
                "proxy-b.direct" | "proxy-b.rejected"
            ))
        });
        click(cx, "Close");
        view.update(cx, |v, _| v.selected = Some("db".into()));
        keys(cx, "ctrl-shift-p r a n d o m enter");
        view.read_with(cx, |v, _| {
            assert!(v.reader.is_none());
            assert!(v.status.contains("No matching example for db"));
            assert!(!v.project.dirty());
        });
    }
    // r[verify flow.playback]
    #[test]
    fn pause_seek_resume_across_a_collapsed_component() {
        let p = Project::open("../../example/neon/format").unwrap();
        let mut r = Reader::new(p.model.clone(), p.flow("pooled").unwrap());
        let scene = Layered.arrange(&p.model, &Layout::default());
        r.project(&scene);
        let now = Instant::now();
        r.play(now);
        r.play(now + INTERVAL / 2);
        assert!(!r.tick(now + INTERVAL * 2));
        assert_eq!(r.marker(r.flow.steps[0].edge), Some(0.5));
        r.play(now + INTERVAL * 2);
        assert!(r.tick(now + INTERVAL * 3));
        assert_eq!(r.current, Some(4));
        r.play(now + INTERVAL * 3);
        r.select(Some(0));
        r.play(now + INTERVAL * 4);
        assert!(r.tick(now + INTERVAL * 5));
        assert_eq!(r.current, Some(4));
        assert!(!r.tick(now + INTERVAL * 6));
        assert_eq!(r.current, Some(4));
    }

    // r[verify flow.steps]
    // r[verify flow.abstraction]
    #[gpui::test]
    fn follow_without_revealing_abstracted_steps(cx: &mut TestAppContext) {
        let mut p = Project::open("../../example/neon/format").unwrap();
        p.layout.hidden.insert("proxy-a.session".into());
        let layout = p.layout.clone();
        let (v, cx) = cx.add_window_view(|w, cx| Editor::new(p, w, cx));
        cx.simulate_resize(size(px(1280.), px(780.)));
        keys(
            cx,
            "ctrl-shift-p f o l l o w space f l o w space p o o l enter",
        );
        v.read_with(cx, |v, _| {
            assert_eq!(v.reader.as_ref().unwrap().visible, [0, 3, 4, 5]);
            assert!(!v.scene.boxes.contains_key("proxy-a.session"));
        });
        click(cx, "Next");
        v.read_with(cx, |v, _| {
            assert_eq!(v.reader.as_ref().unwrap().current, Some(3))
        });
        click(cx, "5    session-a");
        v.read_with(cx, |v, _| {
            assert_eq!(v.reader.as_ref().unwrap().current, Some(4))
        });
        click(cx, "Previous");
        v.update(cx, |v, _| {
            assert_eq!(v.reader.as_ref().unwrap().current, Some(3));
            v.edit(|l| l.toggle("proxy-a"));
            let r = v.reader.as_ref().unwrap();
            assert_eq!(r.visible, [0, 4, 5]);
            assert_eq!(r.current, Some(4));
        });
        keys(cx, "ctrl-z");
        click(cx, "Close");
        v.read_with(cx, |v, _| {
            assert_eq!(v.project.layout, layout);
            assert!(v.reader.is_none());
        });
    }

    // r[verify flow.visibility]
    // r[verify flow.overview]
    #[gpui::test]
    fn repeated_edge_and_unused_parallel_edge(cx: &mut TestAppContext) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("file.kdl"),
            r#"nuanced draft-1
model system {
    component a { in reply; out request other }
    component b { in request other; out reply }
    component c
    edge send a.request b.request
    edge unused a.other b.other
    edge retry b.reply a.reply
}
layout view model=system
flow replay model=system { step send; step retry; step send }
"#,
        )
        .unwrap();
        let p = Project::open(dir.path()).unwrap();
        let (v, cx) = cx.add_window_view(|w, cx| Editor::new(p, w, cx));
        cx.simulate_resize(size(px(1280.), px(780.)));
        keys(cx, "ctrl-shift-p r e p l a y enter");
        v.read_with(cx, |v, _| {
            let r = v.reader.as_ref().unwrap();
            assert!(r.dim("c"));
            assert_eq!(r.visible, [0, 1, 2]);
            assert_eq!(r.color(1), 0xc6d0dc);
            assert_eq!(v.scene.links.len(), 3);
        });
        click(cx, "3    send");
        click(cx, "Hide others");
        v.read_with(cx, |v, _| {
            let r = v.reader.as_ref().unwrap();
            assert_eq!(r.current, Some(2));
            assert_eq!(r.color(0), 0xc94d11);
            assert_eq!(v.scene.links, [0, 2]);
            assert!(!v.scene.boxes.contains_key("c"));
            assert!(!v.project.dirty());
        });
        click(cx, "Dim others");
        click(cx, "Close");
        v.read_with(cx, |v, _| {
            assert_eq!(v.scene.links.len(), 3);
            assert!(v.scene.boxes.contains_key("c"));
            assert!(!v.project.dirty());
        });
    }
}
