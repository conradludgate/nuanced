use gpui::{prelude::*, *};
use nuanced_core::{Camera, Layered, Layout, LayoutEngine, Point as XY, Scene, parent, pt};
use nuanced_kdl::Project;
mod paint;
mod palette;
#[cfg(test)]
mod tests;

fn main() -> anyhow::Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "example/neon/format".into());
    let project = Project::open(path)?;
    gpui_platform::application().run(move |cx| {
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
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
                let editor = cx.new(|cx| Editor::new(project, w, cx));
                if std::env::var_os("NUANCED_MEASURE_PAN").is_some() {
                    measure_pan(w, editor.clone(), Vec::new());
                }
                let view = editor.downgrade();
                w.on_window_should_close(cx, move |_, cx| {
                    view.update(cx, |v, cx| {
                        const WARN: &str = "Unsaved layout   ·   Save or close again to discard";
                        if !v.project.dirty() || v.status == WARN {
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
        cx.activate(true);
    });
    Ok(())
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
    Pan { at: XY, origin: XY },
    Move { id: String, at: XY, start: XY },
}
struct Editor {
    project: Project,
    scene: Scene,
    engine: Box<dyn LayoutEngine>,
    camera: Camera,
    selected: Option<String>,
    gesture: Option<Gesture>,
    history: Vec<Layout>,
    palette: Option<palette::Palette>,
    status: String,
    focus: FocusHandle,
}
#[derive(Clone, Copy)]
enum Action {
    Commands,
    SwitchEngine,
    ToggleGroup,
    Generate,
    Undo,
    Fit,
    Save,
}
const BUTTONS: [(Action, &str); 5] = [
    (Action::Commands, "Commands"),
    (Action::Generate, "Generate"),
    (Action::Undo, "Undo"),
    (Action::Fit, "Fit"),
    (Action::Save, "Save"),
];
fn button_x(width: f32, i: usize) -> f32 {
    width - 442. + 86. * i as f32
}

impl Editor {
    fn new(project: Project, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(w, cx);
        let engine = Box::new(Layered);
        let scene = engine.arrange(&project.model, &project.layout);
        let camera = Camera::fit(scene.bounds(), viewport(w));
        Self {
            project,
            scene,
            engine,
            camera,
            selected: None,
            gesture: None,
            history: vec![],
            palette: None,
            status: String::new(),
            focus,
        }
    }
    fn rebuild(&mut self) {
        self.scene = self
            .engine
            .arrange(&self.project.model, &self.project.layout);
        self.selected = self
            .selected
            .take()
            .filter(|id| self.scene.boxes.contains_key(id));
    }
    fn edit(&mut self, f: impl FnOnce(&mut Layout)) {
        let old = self.project.layout.clone();
        f(&mut self.project.layout);
        if old != self.project.layout {
            self.history.push(old);
        }
        self.status.clear();
        self.rebuild();
    }
    fn action(&mut self, a: Action, w: &Window) {
        if self.gesture.is_some() {
            return;
        }
        self.status.clear();
        match a {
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
            Action::Generate => {
                self.edit(|l| {
                    l.expanded.clear();
                    l.places.clear()
                });
                self.action(Action::Fit, w);
                self.status = "Generated layout   ·   Undo to restore".into();
            }
            Action::Undo => {
                if let Some(l) = self.history.pop() {
                    self.project.layout = l;
                    self.rebuild()
                }
            }
            Action::Fit => self.camera = Camera::fit(self.scene.bounds(), viewport(w)),
            Action::Save => {
                self.status = match self.project.save() {
                    Ok(()) => "Saved locally".into(),
                    Err(e) => format!("Save failed · {e:#}"),
                }
            }
        }
    }
    fn down(&mut self, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.palette.is_some() {
            return;
        }
        cx.notify();
        let at = xy(e.position);
        if at.y <= 64. {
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
        self.status.clear();
        let p = self.camera.world(at);
        self.selected = self.scene.hit(p).map(str::to_owned);
        if let Some(id) = self.selected.clone() {
            let r = self.scene.boxes[&id];
            if !self.project.model.nodes[&id].children.is_empty()
                && (e.click_count == 2 || (p.x > r.end().x - 32. && p.y < r.pos.y + 36.))
            {
                self.action(Action::ToggleGroup, w);
            } else {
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
            })
        }
    }
    fn motion(&mut self, p: XY) {
        match &self.gesture {
            Some(Gesture::Pan { at, origin }) => self.camera.origin = *origin + (p - *at),
            Some(Gesture::Move { id, at, start }) => {
                let mut target = *start + (p - *at) * (1. / self.camera.scale);
                if let Some(r) = self.scene.boxes.get(parent(id)) {
                    target.x = target.x.max(r.pos.x + 12.);
                    target.y = target.y.max(r.pos.y + 48.);
                }
                let delta = target - self.scene.boxes[id].pos;
                self.scene.translate(&self.project.model, id, delta);
            }
            None => {}
        }
    }
    // r[impl layout.human]
    fn up(&mut self, e: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.motion(xy(e.position));
        if let Some(Gesture::Move { id, start, .. }) = self.gesture.take() {
            let pos = self.scene.boxes[&id].pos;
            if (pos.x - start.x).abs().max((pos.y - start.y).abs()) >= 0.5 {
                let local = self.scene.local(&id);
                self.edit(|l| {
                    l.places.insert(id, pt(local.x.round(), local.y.round()));
                });
            } else {
                self.rebuild()
            }
        }
        cx.notify();
    }
    fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.palette.is_some() {
            self.palette_key(&e.keystroke, w);
            cx.stop_propagation();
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
            "escape" => {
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
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::up))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                if this.gesture.is_some() {
                    this.motion(xy(e.position));
                    cx.notify()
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
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, _, w, cx| view.update(cx, |this, cx| this.paint(w, cx)),
                )
                .size_full(),
            )
            .when_some(self.palette.as_ref(), |root, p| root.child(p.render(cx)))
    }
}
