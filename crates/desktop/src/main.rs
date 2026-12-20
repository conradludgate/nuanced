mod agent;
mod export;
mod library;
mod relax;
mod symbol;
use gpui::{prelude::*, *};
use nuanced_core::{Camera, Layered, Layout, LayoutEngine, Point as XY, Scene, parent, pt};
use nuanced_kdl::{ModelEdit, Project};
mod allocations;
mod connect;
mod flows;
mod model;
mod review;
mod sketch;
use nuanced_core::Direction as HistoryDirection;
mod inspector;
mod layers;
mod paint;
mod palette;
mod sharing;
mod tabs;
mod visibility;
use std::collections::{BTreeMap, BTreeSet};
#[cfg(test)]
mod tests;

// GPUI debug selectors are disabled in optimized builds. Our tests
// measure the content of the control so both profiles click real targets.
trait TestTarget {
    fn test_target(self, name: impl FnOnce() -> String) -> Self;
}
impl TestTarget for Div {
    fn test_target(self, name: impl FnOnce() -> String) -> Self {
        #[cfg(test)]
        {
            tests::capture_target(self, name())
        }
        #[cfg(not(test))]
        {
            self.debug_selector(name)
        }
    }
}

fn main() -> anyhow::Result<()> {
    #[cfg(unix)]
    if std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == "--acp-tools")
    {
        return agent::bridge();
    }
    if std::env::args_os().nth(1).is_some_and(|a| a == "--mcp") {
        return agent::daemon();
    }
    if std::env::args_os()
        .nth(1)
        .is_some_and(|a| a == "--help" || a == "-h")
    {
        println!(
            "Nuanced [PROJECT] [OPTIONS]
    --new DIR          Create an empty project and open its overview
    --library DIR      Browse local templates
    --size WxH         Fit export to these dimensions (up to 4096 per side)
    --transparent      Export without a page background
    --dark             Export for a dark slide
    --view NAME        Open a named view
    --link URL         Open a local layout link
    --flow NAME        Follow a flow or instance.example
    --migration NAME[/CHECKPOINT]   Open historical review
    --allocations FILE Watch a provider's local rollout snapshot
    --export FILE      Write a new SVG or PNG without opening a window
    --mcp DIR [--view NAME]   Run a headless MCP server on stdin and stdout
    --render-stdio     Accept read-only render requests on stdin"
        );
        return Ok(());
    }
    let sharing::Startup {
        migration,
        project,
        allocations,
        frame_focus,
        render_stdio,

        options,
        folder,
        export,
        flow,
    } = sharing::startup()?;
    if let Some(path) = export {
        return export::headless(&project, &path, flow.as_deref(), options);
    }
    let flow = flow.as_deref().map(|key| project.flow(key)).transpose()?;
    gpui_platform::application().run(move |cx| {
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        open_editor(cx, move |w, cx| {
            let mut editor = Editor::new(project, w, cx);
            if let Some(lib) = folder {
                editor.set_folder(lib, w);
            }
            if let Some((name, key)) = migration {
                editor.open_checkpoint(&name, key.as_deref(), w);
            } else if let Some(flow) = flow {
                editor.start_flow(flow);
                editor.rebuild();
                editor.action(Action::Fit, w);
            } else if frame_focus {
                editor.frame_focus(w);
            } else if editor.project.recovery_paths().is_empty() {
                editor.open_reference(w);
            }
            if let Some(path) = allocations {
                allocations::watch(path, cx);
            }
            if render_stdio {
                export::serve(cx);
            }
            editor
        });
        cx.activate(true);
    });
    Ok(())
}

fn open_editor(
    cx: &mut App,
    init: impl FnOnce(&mut Window, &mut Context<Editor>) -> Editor + 'static,
) {
    let bounds = Bounds::centered(None, size(px(1280.), px(780.)), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Nuanced".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        move |w, cx| {
            let editor = cx.new(|cx| init(w, cx));
            if std::env::var_os("NUANCED_MEASURE_PAN").is_some() {
                measure_pan(w, editor.clone(), Vec::new());
            }
            let view = editor.downgrade();
            w.on_window_should_close(cx, move |_, cx| {
                view.update(cx, |v, cx| {
                    const WARN: &str =
                        "Unsaved changes   ·   Save documents and publish sketches or close again to discard";
                    let clean = !v.project.dirty() && v.sketches.values().all(|s| s.steps.is_empty());
                    if clean || v.status == WARN {
                        return true;
                    }
                    v.status = WARN.into();
                    cx.notify();
                    false
                })
                .unwrap_or(true)
            });
            editor
        },
    )
    .detach_and_log_err(cx);
}

/// Optional desktop probe. Measures frame callback intervals, including
/// platform pacing, without writing any project data.
fn measure_pan(w: &Window, editor: Entity<Editor>, mut frames: Vec<std::time::Instant>) {
    w.on_next_frame(move |w, cx| {
        frames.push(std::time::Instant::now());
        if frames.len() == 141 {
            let mut times: Vec<_> = frames[20..]
                .windows(2)
                .map(|p| (p[1] - p[0]).as_secs_f64() * 1000.)
                .collect();
            times.sort_by(f64::total_cmp);
            let scene = &editor.read(cx).scene;
            eprintln!(
                "Pan {:?}, {} nodes, {} links, p50 {:.2} ms, p95 {:.2} ms, {}/120 above 16.7 ms",
                viewport(w),
                scene.order.len(),
                scene.links.len(),
                times[59],
                times[113],
                times.iter().filter(|v| **v > 16.7).count()
            );
            cx.quit();
            return;
        }
        editor.update(cx, |editor, cx| {
            editor.camera.origin.x += if frames.len() % 60 < 30 { 1. } else { -1. };
            cx.notify();
        });
        measure_pan(w, editor, frames);
    });
}

fn xy(p: Point<Pixels>) -> XY {
    pt(p.x.into(), p.y.into())
}
fn viewport(w: &Window) -> XY {
    let s = w.viewport_size();
    pt(s.width.into(), s.height.into())
}

enum Gesture {
    Insert(library::Item, XY, XY),
    Marquee(XY, XY),
    Connect(connect::Drag),
    Pan {
        at: XY,
        origin: XY,
        button: MouseButton,
        moved: bool,
    },
    Move {
        id: String,
        at: XY,
        start: XY,
    },
    Anchor(nuanced_core::Port, XY, f32),
    Guide(String, XY),
}
struct Editor {
    agents: agent::Agents,
    project: Project,
    scene: Scene,
    routes: std::cell::OnceCell<nuanced_core::Routes>,
    engine: Box<dyn LayoutEngine>,
    camera: Camera,
    attached: std::cell::OnceCell<BTreeSet<nuanced_core::Port>>,
    hovered_side: Option<connect::Side>,
    selected: Option<String>,
    gesture: Option<Gesture>,
    tabs: Vec<String>,
    back: Vec<String>,
    forward: Vec<String>,
    tab_scroll: ScrollHandle,
    inactive: BTreeMap<String, tabs::Tab>,
    dirty_instances: BTreeMap<String, BTreeSet<String>>,
    ctrl: bool,
    resolved: Layout,
    relaxation: Option<relax::Session>,
    group: BTreeSet<String>,
    feed: Option<Result<nuanced_kdl::Allocations, String>>,
    inspect: bool,
    library: library::Panel,
    layers: Option<layers::Panel>,
    reader: Option<flows::Reader>,
    review: Option<review::Review>,
    sketches: BTreeMap<String, sketch::Draft>,
    sketching: bool,
    picking: Option<inspector::Pick>,
    before_drag: Option<Scene>,
    transition: Option<(Scene, std::time::Instant)>,
    palette: Option<palette::Palette>,
    status: String,
    focus: FocusHandle,
}
#[derive(Clone, Copy)]
enum Action {
    Flow(flows::Command),
    Review(review::Command),
    Sketch(sketch::Command),
    Visibility(visibility::Visibility),
    Inspect,
    Library,
    Layers,
    Model(model::Command),
    Physics,
    Open(usize),
    OpenTemplate(usize),
    Commands,
    SwitchEngine,
    ToggleGroup,
    ToggleFocus,
    ClearFocus,
    FrameFocus,
    ResetLayout,
    Undo,
    Fit,
    Save,
    SaveAll,
    Redo,
    Back,
    Forward,
    CloseTab,
}
const BUTTONS: [(Action, &str); 4] = [
    (Action::Commands, "Commands"),
    (Action::Undo, "Undo"),
    (Action::Fit, "Fit"),
    (Action::Save, "Save"),
];
fn button_x(width: f32, i: usize) -> f32 {
    width - 12. - 86. * (BUTTONS.len() - i) as f32
}

impl Editor {
    fn new(project: Project, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let status = if let Some(path) = project.recovery_paths().first() {
            format!(
                "Possible interrupted save   ·   Check {}",
                path.file_name().unwrap().to_string_lossy()
            )
        } else {
            String::new()
        };
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        let engine = Box::new(Layered);
        let resolved = project.resolved();
        let scene = engine.arrange(&project.model, &resolved);
        let routes = scene.routes(&project.model);
        let camera = Camera::fit(routes.bounds, viewport(w));
        Self {
            agents: Default::default(),
            library: library::Panel::new(project.model.nodes[""].children.is_empty()),
            tabs: vec![project.name.clone()],
            dirty_instances: project.dirty_instances(),
            resolved,
            project,
            scene,
            routes: routes.into(),
            engine,
            camera,
            attached: Default::default(),
            hovered_side: None,
            selected: None,
            gesture: None,
            inactive: Default::default(),
            back: vec![],
            forward: vec![],
            tab_scroll: ScrollHandle::new(),
            ctrl: false,
            relaxation: None,
            group: Default::default(),
            feed: None,
            inspect: false,
            layers: None,
            reader: None,
            review: None,
            sketches: BTreeMap::new(),
            sketching: false,
            picking: None,
            before_drag: None,
            transition: None,
            palette: None,
            status,
            focus,
        }
    }
    fn canvas_size(&self, w: &Window) -> XY {
        let width: f32 = if self.library.open
            || self.layers.is_some()
            || self.inspect
            || self.reader.is_some()
            || self.sketching
        {
            inspector::WIDTH
        } else {
            0.
        };
        #[cfg(unix)]
        let width = width.max(self.chat_width());
        let size = viewport(w);
        pt((size.x - width).max(1.), size.y)
    }
    fn routes(&self) -> &nuanced_core::Routes {
        self.routes
            .get_or_init(|| self.scene.routes(&self.project.model))
    }
    fn rebuild(&mut self) {
        self.agents.revision += 1;
        self.attached.take();
        self.hovered_side = None;
        self.relaxation = None;
        self.group.clear();
        self.routes.take();
        self.transition = None;
        self.resolved = self.project.resolved();
        self.library.refresh_project(&self.project);
        self.filter_flow();
        self.refresh_sketch();
        self.dirty_instances = self.project.dirty_instances();
        if let Some(panel) = &mut self.layers {
            panel.refresh(&self.project);
        }
        self.scene = self.engine.arrange(&self.project.model, &self.resolved);
        if let Some(r) = &mut self.reader {
            r.project(&self.scene);
        }
        self.selected = self
            .selected
            .take()
            .filter(|id| self.scene.boxes.contains_key(id));
    }
    fn edit(&mut self, f: impl FnOnce(&mut Layout)) {
        let from = match self.project.edit_layout(f) {
            Ok(expanded) => expanded.then(|| self.frame()),
            Err(e) => {
                self.rebuild();
                self.status = format!("{e:#}");
                return;
            }
        };
        self.status.clear();
        self.rebuild();
        self.transition = from.map(|scene| (scene, std::time::Instant::now()));
    }
    fn frame(&self) -> Scene {
        match &self.transition {
            Some((old, at)) => {
                self.scene
                    .between(old, &self.project.model, at.elapsed().as_secs_f32() / 0.18)
            }
            None => self.scene.clone(),
        }
    }
    fn action(&mut self, a: Action, w: &Window) {
        self.finish_relax();
        if self.gesture.is_some() {
            return;
        }
        self.status.clear();
        self.picking = None;
        if matches!(
            a,
            Action::Layers
                | Action::Inspect
                | Action::Flow(_)
                | Action::Sketch(_)
                | Action::Review(_)
        ) {
            self.library.open = false;
        }
        match a {
            Action::Library => self.toggle_library(w),
            Action::Back | Action::Forward => self.navigate(matches!(a, Action::Back), w),
            Action::CloseTab => {
                let current = self.project.name.clone();
                if self.project.is_dirty(&current) {
                    self.status = "Save or undo changes before closing this tab".into();
                } else if self.tabs.len() > 1 {
                    self.tabs.retain(|t| t != &current);
                    let next = self.tabs.last().unwrap().clone();
                    self.open(&next, w);
                }
            }
            Action::Open(i) | Action::OpenTemplate(i) => self.open(&self.project.names()[i], w),
            Action::Sketch(cmd) => self.sketch_action(cmd, w),
            Action::Review(cmd) => self.review_action(cmd, w),
            Action::Flow(cmd) => self.flow_action(cmd, w),
            Action::Layers => self.toggle_layers(w),
            Action::Inspect => {
                self.layers = None;
                self.sketching = false;
                if self.reader.take().is_some() {
                    self.rebuild();
                }
                self.inspect = !self.inspect;
                self.action(Action::Fit, w);
            }
            Action::Physics => self.start_relax(true),
            Action::Commands => self.palette = Some(self.commands()),
            Action::SwitchEngine => {
                self.engine = if self.engine.name() == "Layered" {
                    Box::new(nuanced_core::Graphlay)
                } else {
                    Box::new(Layered)
                };
                self.rebuild();
                self.action(Action::Fit, w);
                self.status = format!("Layout engine   ·   {}", self.engine.name());
            }
            Action::ToggleGroup => {
                if let Some(id) = self.selected.clone()
                    && !self.project.model.nodes[&id].children.is_empty()
                {
                    self.edit(|l| l.toggle(&id))
                }
            }
            Action::ToggleFocus => {
                if let Some(id) = self.selected.clone() {
                    self.edit(|l| {
                        if l.focus.contains(&id) {
                            l.focus.retain(|key| key != &id);
                        } else {
                            l.focus.push(id);
                        }
                    });
                }
            }
            Action::ClearFocus => self.edit(|l| l.focus.clear()),
            Action::FrameFocus => self.frame_focus(w),
            Action::ResetLayout => {
                self.edit(|l| {
                    l.expanded.clear();
                    l.places.clear();
                    l.priority.clear();
                });
                self.action(Action::Fit, w);
                self.status = "Layout reset   ·   Undo to restore".into();
            }
            Action::Undo | Action::Redo => self.step_history(matches!(a, Action::Undo)),
            Action::Model(command) => self.show_model_prompt(command, w),
            Action::Visibility(action) => self.visibility(action),
            Action::Fit => {
                self.camera = Camera::fit(self.routes().bounds, self.canvas_size(w));
            }
            Action::Save | Action::SaveAll => {
                let all = matches!(a, Action::SaveAll);
                let result = if all {
                    self.project.save_all()
                } else {
                    self.project.save()
                };
                self.dirty_instances = self.project.dirty_instances();
                if let Some(panel) = &mut self.layers {
                    panel.refresh(&self.project);
                }
                self.status = match result {
                    Ok(()) if all => "Saved all documents".into(),
                    Ok(()) => format!("Saved {}", self.project.name),
                    Err(e) => format!("Save failed · {e:#}"),
                }
            }
        }
    }
    // r[impl view.responsiveness]
    fn down(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if e.button == MouseButton::Right && self.palette.as_ref().is_some_and(|p| p.is_popup()) {
            self.palette = None;
        }
        if self.palette.is_some() || self.gesture.is_some() {
            return;
        }
        cx.notify();
        self.finish_relax();
        self.hovered_side = None;
        #[cfg(unix)]
        {
            self.agents.chat.focused = false;
            if self.chat_width() == 0. {
                self.agents.chat.open = false;
            }
        }
        self.library.searching = false;
        let at = xy(e.position);
        if at.y <= 64. {
            if e.button != MouseButton::Left {
                return;
            }
            for (i, (action, _)) in BUTTONS.iter().enumerate() {
                if (0.0..78.).contains(&(at.x - button_x(viewport(w).x, i)))
                    && (14.0..50.).contains(&at.y)
                {
                    self.action(*action, w)
                }
            }
            return;
        }
        if at.y > viewport(w).y - 36. {
            return;
        }
        // Pan before hit testing, preserving selection and pending inspector picks.
        if e.button == MouseButton::Right {
            self.gesture = Some(Gesture::Pan {
                at,
                origin: self.camera.origin,
                button: e.button,
                moved: false,
            });
            return;
        }
        self.status.clear();
        self.transition = None;
        self.group.clear();
        if e.button == MouseButton::Left
            && e.modifiers.shift
            && !self.sketching
            && self.picking.is_none()
        {
            self.selected = None;
            self.gesture = Some(Gesture::Marquee(at, at));
            return;
        }
        let p = self.camera.world(at);
        if e.modifiers.control
            && let Some(name) = self.template_at(p)
        {
            self.open(&name, w);
            return;
        }
        if self.sketching && self.sketch_click(at) {
            return;
        }
        if self.inspect && self.inspect_click(p, e.click_count == 2) {
            return;
        }
        if self.begin_connection(at) {
            return;
        }
        self.selected = self.scene.hit(p).map(str::to_owned);
        if let Some(id) = self.selected.clone() {
            let r = self.scene.boxes[&id];
            if !self.project.model.nodes[&id].children.is_empty()
                && (e.click_count == 2 || (p.x > r.end().x - 32. && p.y < r.pos.y + 36.))
            {
                self.action(Action::ToggleGroup, w);
            } else if e.click_count == 2
                && parent(&id).is_empty()
                && self.reader.is_none()
                && !self.sketching
            {
                self.open_prompt(
                    palette::Palette::prompt(model::Command::Label, format!("Rename {id}")),
                    at,
                );
            } else {
                self.before_drag = Some(self.scene.clone());
                self.gesture = Some(Gesture::Move {
                    id,
                    at,
                    start: r.pos,
                })
            }
        } else {
            self.gesture = Some(Gesture::Pan {
                at,
                origin: self.camera.origin,
                button: e.button,
                moved: false,
            })
        }
    }
    fn motion(&mut self, p: XY) {
        if !matches!(
            self.gesture,
            None | Some(
                Gesture::Insert(..)
                    | Gesture::Pan { .. }
                    | Gesture::Connect(_)
                    | Gesture::Marquee(..)
            )
        ) {
            self.routes.take();
        }
        match &mut self.gesture {
            Some(Gesture::Insert(_, _, cursor) | Gesture::Marquee(_, cursor)) => *cursor = p,
            Some(Gesture::Connect(_)) => self.update_connection(p),
            Some(Gesture::Pan {
                at,
                origin,
                button,
                moved,
            }) => {
                let d = p - *at;
                *moved |= d.x.hypot(d.y) >= 4.;
                if *moved || *button == MouseButton::Left {
                    self.camera.origin = *origin + d;
                }
            }
            Some(Gesture::Move { id, at, start }) => {
                let base = self.before_drag.as_ref().unwrap();
                let mut target = *start + (p - *at) * (1. / self.camera.scale);
                if let Some(r) = base.boxes.get(parent(id)) {
                    target.x = target.x.max(r.pos.x + 12.);
                    target.y = target.y.max(r.pos.y + 48.);
                } else if self.project.name.starts_with('@') {
                    target.x = target.x.max(12.);
                    target.y = target.y.max(48.);
                }
                self.scene
                    .preview_drag(base, &self.project.model, &self.resolved, id, target);
            }
            Some(Gesture::Anchor(port, at, start_y)) => {
                let dy = self.camera.world(p).y - at.y;
                let value = if dy.abs() * self.camera.scale < 4. {
                    self.resolved.anchors.get(port).copied()
                } else {
                    let r = self.scene.boxes[&port.node];
                    let f = ((*start_y + dy - r.pos.y) / r.size.y).clamp(0., 1.);
                    Some((f * 100.).round() / 100.)
                };
                if self.scene.anchors.get(port).copied() != value {
                    self.scene.preview_anchor(&self.project.model, port, value);
                }
            }
            Some(Gesture::Guide(name, at)) => {
                let g = self.scene.guides.get_mut(name).unwrap();
                let delta = self.camera.world(p) - *at;
                let change = match g.side {
                    nuanced_core::Side::Above => -delta.y,
                    nuanced_core::Side::Below => delta.y,
                    nuanced_core::Side::Left => -delta.x,
                    nuanced_core::Side::Right => delta.x,
                };
                g.gap = self.resolved.routes[name].gap;
                if change.abs() * self.camera.scale >= 4. {
                    g.gap = g.gap.saturating_add(change.round() as i32).max(4);
                }
            }
            None => {}
        }
    }
    // r[impl layout.human]
    fn up(&mut self, e: &MouseUpEvent, w: &mut Window, cx: &mut Context<Self>) {
        let button = match &self.gesture {
            Some(Gesture::Pan { button, .. }) => *button,
            Some(_) => MouseButton::Left,
            None => return,
        };
        if e.button != button {
            return;
        }
        self.motion(xy(e.position));
        let before = self.before_drag.take();
        match self.gesture.take() {
            Some(Gesture::Pan {
                at,
                button: MouseButton::Right,
                moved: false,
                ..
            }) if at.x < self.canvas_size(w).x => self.context_menu(at),
            Some(Gesture::Insert(item, start, p)) => self.drop_item(item, start, p, w),
            Some(Gesture::Marquee(a, b)) => self.select_region(a, b),
            Some(Gesture::Connect(drag)) => self.finish_connection(drag),
            Some(Gesture::Anchor(port, ..)) => {
                if self.scene.anchors.get(&port) != self.resolved.anchors.get(&port) {
                    let value = self.scene.anchors[&port];
                    self.edit(|l| {
                        l.anchors.insert(port, value);
                    });
                }
            }
            Some(Gesture::Guide(key, _)) => {
                let value = self.scene.guides[&key].clone();
                if value != self.resolved.routes[&key] {
                    self.edit(|l| {
                        l.routes.insert(key, value);
                    });
                }
            }
            Some(Gesture::Move { id, .. }) => {
                let start = before.unwrap().local(&id);
                let local = self.scene.local(&id);
                if (local.x - start.x).abs().max((local.y - start.y).abs()) >= 0.5 {
                    self.edit(|l| {
                        l.set_position(id, start, pt(local.x.round(), local.y.round()));
                    });
                } else {
                    self.rebuild()
                }
            }
            _ => {}
        }
        cx.notify();
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        #[cfg(unix)]
        if self.agents.settings.is_some() {
            self.settings_key(&e.keystroke, cx);
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.palette.is_some() {
            self.palette_key(&e.keystroke, w, cx);
            cx.stop_propagation();
            cx.notify();
            return;
        }
        #[cfg(unix)]
        if self.chat_key(&e.keystroke, w, cx) {
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if self.library.filter_key(&e.keystroke) {
            cx.notify();
            return;
        }
        let m = e.keystroke.modifiers;
        let primary = if cfg!(target_os = "macos") {
            m.platform
        } else {
            m.control
        };
        match e.keystroke.key.as_str() {
            "r" if m == Modifiers::default() && !e.is_held => self.start_relax(false),
            "escape" => {
                self.picking = None;
                self.before_drag = None;
                self.status.clear();
                self.gesture = None;
                self.selected = None;
                self.rebuild()
            }
            "s" if primary && !m.shift && !m.alt => self.action(Action::Save, w),
            "z" if primary && !m.shift && !m.alt => self.action(Action::Undo, w),
            "p" if primary && m.shift && !m.alt => self.action(Action::Commands, w),
            _ => return,
        }
        cx.notify();
    }
}

// r[impl model.diagram]
impl Render for Editor {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        tests::begin_frame(w, cx);
        self.tick_relax(w);
        if let Some(review) = &mut self.review {
            if review.tick() {
                w.request_animation_frame();
            }
            return self.review_panel(cx).into_any_element();
        }
        if let Some((_, start)) = &self.transition {
            if start.elapsed().as_secs_f32() >= 0.18 {
                self.transition = None
            } else {
                w.request_animation_frame();
            }
        }
        if let Some(reader) = &mut self.reader
            && reader.tick(std::time::Instant::now())
        {
            w.request_animation_frame();
        }
        #[cfg(unix)]
        if self.agents.chat.open || self.selected.is_some() || !self.group.is_empty() {
            self.warm_context(w);
        }
        let view = cx.entity();
        let root = div()
            .size_full()
            .track_focus(&self.focus)
            .on_modifiers_changed(cx.listener(|this, e: &ModifiersChangedEvent, _, cx| {
                this.ctrl = e.modifiers.control;
                cx.notify();
            }))
            .when(
                self.ctrl
                    && self
                        .template_at(self.camera.world(xy(w.mouse_position())))
                        .is_some(),
                |d| d.cursor_pointer(),
            )
            .when(matches!(self.gesture, Some(Gesture::Pan { .. })), |d| {
                d.cursor(CursorStyle::ClosedHand)
            })
            .on_mouse_down(MouseButton::Right, cx.listener(Self::down))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::up))
            .on_mouse_up_out(MouseButton::Right, cx.listener(Self::up))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::up))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                if this.gesture.is_some() {
                    this.motion(xy(e.position));
                    cx.notify()
                } else {
                    let side = if this.connecting_enabled() && this.palette.is_none() {
                        this.nearest_local_port(xy(e.position), None)
                    } else {
                        None
                    };
                    if side != this.hovered_side
                        || this.ctrl
                        || this.reader.is_some()
                        || !this.dirty_instances.is_empty()
                        || !paint::show_ports(this.camera.scale)
                    {
                        this.hovered_side = side;
                        cx.notify();
                    }
                }
            }))
            .on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                if this.gesture.is_none() && this.palette.is_none() {
                    let delta: f32 = e.delta.pixel_delta(px(30.)).y.into();
                    this.camera.zoom(xy(e.position), (delta * 0.004).exp());
                    cx.notify()
                }
            }))
            .on_key_down(cx.listener(Self::key))
            .on_key_up(cx.listener(Self::release_relax))
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, _, w, cx| view.update(cx, |this, cx| this.paint(w, cx)),
                )
                .size_full(),
            )
            .child(self.tab_bar(w, cx))
            .when(self.library.open, |root| root.child(self.library_panel(cx)))
            .when(self.inspect, |root| root.child(self.inspector(cx)))
            .when(self.sketching, |root| root.child(self.sketch_panel(cx)))
            .when_some(self.layers.as_ref(), |root, l| {
                root.child(l.render(self.reader.is_some(), cx))
            })
            .when_some(
                self.reader.as_ref().filter(|_| self.layers.is_none()),
                |root, r| root.child(r.panel(cx)),
            );
        #[cfg(unix)]
        let root = root.when(self.agents.chat.open, |root| {
            root.child(self.chat_panel(w, cx))
        });
        #[cfg(unix)]
        let root = root.when_some(self.agents.settings.as_ref(), |root, p| {
            root.child(p.render(viewport(w), cx))
        });
        root.when_some(self.palette.as_ref(), |root, p| {
            root.child(p.render(viewport(w), cx))
        })
        .into_any_element()
    }
}
