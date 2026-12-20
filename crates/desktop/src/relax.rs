use super::*;
use nuanced_core::Relaxation;
use std::time::Instant;

pub(super) struct Session {
    simulation: Relaxation,
    clock: Option<Instant>,
    steps: usize,
    timed: bool,
}

impl Editor {
    pub(super) fn select_region(&mut self, a: XY, b: XY) {
        let min = self.camera.world(pt(a.x.min(b.x), a.y.min(b.y)));
        let max = self.camera.world(pt(a.x.max(b.x), a.y.max(b.y)));
        self.group.clear();
        for id in &self.scene.order {
            let r = self.scene.boxes[id];
            if r.pos.x >= min.x
                && r.pos.y >= min.y
                && r.end().x <= max.x
                && r.end().y <= max.y
                && !id
                    .match_indices('.')
                    .any(|(i, _)| self.group.contains(&id[..i]))
            {
                self.group.insert(id.clone());
            }
        }
        self.status = if self.group.is_empty() {
            "No components enclosed".into()
        } else {
            format!(
                "{} selected   ·   Hold R to relax   ·   Esc to clear",
                self.group.len()
            )
        };
    }

    pub(super) fn start_relax(&mut self, timed: bool) {
        if self.relaxation.is_some()
            || self.gesture.is_some()
            || self.sketching
            || self.picking.is_some()
        {
            return;
        }
        self.transition = None;
        let mut selection = self.group.clone();
        selection.extend(self.selected.iter().cloned());
        self.status = if selection.is_empty() {
            "Relaxing visible components".into()
        } else {
            format!("Relaxing {} selected   ·   Esc to cancel", selection.len())
        };
        self.relaxation = Some(Session {
            simulation: Relaxation::new(&self.scene, &selection),
            clock: Some(Instant::now()),
            steps: 0,
            timed,
        });
    }

    fn advance_relax(&mut self, steps: usize) {
        let Some(session) = &mut self.relaxation else {
            return;
        };
        for _ in 0..steps {
            session
                .simulation
                .step(&mut self.scene, &self.project.model);
            session.steps += 1;
        }
        if steps > 0 {
            self.routes.take();
        }
    }

    pub(super) fn tick_relax(&mut self, w: &mut Window) {
        let Some(session) = &self.relaxation else {
            return;
        };
        let Some(clock) = session.clock else { return };
        if !w.is_window_active() {
            self.finish_relax();
            return;
        }
        let target = (clock.elapsed().as_secs_f64() * 60.) as usize;
        let limit = if session.timed { 120 } else { usize::MAX };
        let steps = target.min(limit).saturating_sub(session.steps).min(8);
        self.advance_relax(steps);
        if self.relaxation.as_ref().unwrap().steps >= limit {
            self.finish_relax()
        } else {
            w.request_animation_frame()
        }
    }

    pub(super) fn release_relax(&mut self, e: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.key == "r" && self.relaxation.as_ref().is_some_and(|s| !s.timed) {
            self.finish_relax();
            cx.notify();
        }
    }
    pub(super) fn finish_relax(&mut self) {
        let Some(session) = self.relaxation.take() else {
            return;
        };
        let changes = session.simulation.changes(&self.scene);
        let n = changes.len();
        let group = std::mem::take(&mut self.group);
        if n == 0 {
            self.rebuild();
            self.status = "Layout unchanged".into();
        } else {
            self.edit(|l| {
                for (id, start, end) in changes {
                    l.set_position(id, start, end)
                }
            });
            if self.status.is_empty() {
                self.status = format!("Relaxed {n} components   ·   Undo to restore");
            }
        }
        self.group = group;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    use std::fs;

    // r[verify layout.physics]
    #[gpui::test]
    fn relax_selection(cx: &mut TestAppContext) {
        let project = Project::open("../../example/neon/atlas").unwrap();
        let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
        cx.update(|w, _| w.activate_window());
        cx.run_until_parked();
        cx.simulate_resize(size(px(1600.), px(960.)));
        crate::tests::keys(cx, "ctrl-shift-p f i t enter");
        let (start, end, initial) = view.read_with(cx, |v, _| {
            let r = v.scene.boxes["proxy"];
            (
                paint::pixel(v.camera.screen(r.pos + pt(8., 44.))),
                paint::pixel(v.camera.screen(r.end() - pt(8., 8.))),
                v.scene.boxes.clone(),
            )
        });
        let modifiers = Modifiers {
            shift: true,
            ..Default::default()
        };
        cx.simulate_mouse_down(start, MouseButton::Left, modifiers);
        cx.simulate_mouse_move(end, MouseButton::Left, modifiers);
        cx.simulate_mouse_up(end, MouseButton::Left, modifiers);
        cx.simulate_event(KeyDownEvent {
            keystroke: Keystroke::parse("r").unwrap(),
            is_held: false,
            prefer_character_input: false,
        });
        view.update(cx, |v, _| {
            assert_eq!(v.group.len(), 10);
            v.relaxation.as_mut().unwrap().clock = None;
            v.advance_relax(120);
            assert!(!v.project.dirty());
            for (id, r) in &initial {
                if !id.starts_with("proxy.") {
                    assert_eq!(v.scene.boxes[id], *r);
                }
            }
        });
        cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse("r").unwrap(),
        });
        view.read_with(cx, |v, _| {
            assert!(v.relaxation.is_none());
            assert_eq!(v.project.history_len(HistoryDirection::Undo), 1);
            assert_eq!(v.scene.boxes["compute"], initial["compute"]);
            let row = |boxes: &BTreeMap<String, nuanced_core::Rect>| {
                (boxes["proxy.session"].pos.y - boxes["proxy.access"].pos.y).abs()
            };
            assert!(row(&v.scene.boxes) < row(&initial) * 0.2);
        });
        crate::tests::keys(cx, "ctrl-z");
        view.read_with(cx, |v, _| assert_eq!(v.scene.boxes, initial));
        view.update(cx, |v, _| {
            v.start_relax(true);
            v.advance_relax(12);
            assert_ne!(v.scene.boxes, initial);
        });
        crate::tests::keys(cx, "escape");
        view.read_with(cx, |v, _| {
            assert_eq!(v.scene.boxes, initial);
            assert!(v.relaxation.is_none());
            assert!(!v.project.dirty());
        });
    }

    // r[verify layout.physics]
    #[test]
    #[ignore = "requires headless GPU and fonts"]
    fn expanded_walkthrough() -> anyhow::Result<()> {
        let mut cx = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            std::sync::Arc::new(()),
            gpui_platform::current_headless_renderer,
        );
        let out = std::path::Path::new("../../target/frames");
        fs::create_dir_all(out)?;
        let capture = |cx: &mut HeadlessAppContext,
                       win: WindowHandle<Editor>,
                       name: &str|
         -> anyhow::Result<()> {
            cx.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))?;
            cx.capture_screenshot(win.into())?
                .save(out.join(format!("nuanced-{name}.png")))?;
            Ok(())
        };
        let mut open = |name: &str, width, height, flow: Option<&str>| -> anyhow::Result<_> {
            let mut project = Project::open("../../example/nuanced")?;
            project.switch(name)?;
            let flow = flow.map(|name| project.flow(name)).transpose()?;
            let win = cx.open_window(size(px(width), px(height)), |w, cx| {
                cx.new(|cx| {
                    let mut v = Editor::new(project, w, cx);
                    if let Some(flow) = flow {
                        v.start_flow(flow);
                        v.rebuild();
                        v.action(Action::Fit, w);
                    }
                    v
                })
            })?;
            cx.run_until_parked();
            cx.simulate_window_scale_factor_change(win.into(), 1.);
            capture(&mut cx, win, name)?;
            Ok(win)
        };
        open("architecture", 1960., 2220., None)?;
        open("runtime", 2840., 1060., None)?;
        open("overview", 2360., 1100., Some("runbook"))?;
        let win = open("expanded", 3090., 2110., None)?;
        let before = win.update(&mut cx, |v, w, _| {
            let before = v.scene.clone();
            assert_eq!(before.boxes.len(), v.project.model.nodes.len() - 1);
            assert_eq!(before.links.len(), v.project.model.links.len());
            v.action(Action::Physics, w);
            let start = Instant::now();
            v.advance_relax(120);
            eprintln!("120 steps: {:?}", start.elapsed());
            v.finish_relax();
            eprintln!("{}", v.status);
            for (middle, left, right) in [
                ("physics.simulation", "physics.gesture", "physics.preview"),
                ("geometry.solve", "geometry.seed", "geometry.router"),
                ("writer.verify", "writer.patch", "writer.check"),
            ] {
                let offset = |s: &Scene| {
                    (s.local(middle).y - (s.local(left).y + s.local(right).y) * 0.5).abs()
                };
                eprintln!(
                    "{middle} offset: {} -> {}",
                    offset(&before),
                    offset(&v.scene)
                );
                assert!(
                    offset(&v.scene) < offset(&before) * 0.25,
                    "{middle} failed to align"
                );
            }
            for (id, r) in &v.scene.boxes {
                for (other, b) in &v.scene.boxes {
                    if id < other && parent(id) == parent(other) {
                        assert!(!r.conflicts(*b), "{id} overlaps {other}");
                    }
                }
            }
            assert_eq!(v.project.history_len(HistoryDirection::Undo), 1);
            before
        })?;
        capture(&mut cx, win, "relaxed")?;
        win.update(&mut cx, |v, w, _| {
            v.action(Action::Undo, w);
            assert_eq!(v.scene.boxes, before.boxes);
            assert!(!v.project.dirty());
        })?;
        Ok(())
    }

    // Capture the GPUI framebuffer at 24 fps with a deterministic input clock.
    #[test]
    #[ignore = "requires headless GPU and fonts"]
    fn record_neon_relaxation() -> anyhow::Result<()> {
        let Some(output) = std::env::var_os("NUANCED_RECORD") else {
            return Ok(());
        };
        let out = std::path::PathBuf::from(output);
        fs::create_dir_all(&out)?;
        anyhow::ensure!(
            fs::read_dir(&out)?.next().is_none(),
            "Choose an empty capture directory"
        );
        let mut cx = HeadlessAppContext::with_platform(
            gpui_platform::current_platform(true).text_system(),
            std::sync::Arc::new(()),
            gpui_platform::current_headless_renderer,
        );
        let project = Project::open("../../example/neon/atlas")?;
        let win = cx.open_window(size(px(1920.), px(1080.)), |w, cx| {
            cx.new(|cx| Editor::new(project, w, cx))
        })?;
        cx.run_until_parked();
        cx.simulate_window_scale_factor_change(win.into(), 1.);
        let wide = win.update(&mut cx, |v, _, _| v.camera)?;
        let mut previous = wide;
        let mut frame = 0;
        let mut capture =
            |edit: &mut dyn FnMut(&mut Editor), repeats: usize| -> anyhow::Result<()> {
                win.update(&mut cx, |v, _, _| edit(v))?;
                cx.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))?;
                let path = out.join(format!("{frame:04}.png"));
                cx.capture_screenshot(win.into())?.save(&path)?;
                frame += 1;
                for _ in 1..repeats {
                    fs::hard_link(&path, out.join(format!("{frame:04}.png")))?;
                    frame += 1;
                }
                Ok(())
            };
        capture(
            &mut |v| {
                v.status = format!(
                    "Neon   ·   {} components   ·   Shift-drag to select a group",
                    v.scene.boxes.len()
                )
            },
            30,
        )?;
        for id in ["proxy", "compute", ""] {
            let mut target = wide;
            let mut a = XY::default();
            let mut b = a;
            capture(
                &mut |v| {
                    v.group.clear();
                    v.status.clear();
                    if !id.is_empty() {
                        let r = v.scene.boxes[id];
                        target = Camera::fit(r, pt(1920., 1080.));
                        a = target.screen(r.pos + pt(7., 45.));
                        b = target.screen(r.end() - pt(7., 7.));
                        v.status = format!(
                            "{}   ·   Shift-drag to select the internals",
                            v.project.model.nodes[id].label
                        );
                    }
                },
                1,
            )?;
            for i in 1..=30 {
                let t = i as f32 / 30.;
                let t = t * t * (3. - 2. * t);
                capture(
                    &mut |v| {
                        v.camera = Camera {
                            origin: previous.origin + (target.origin - previous.origin) * t,
                            scale: previous.scale + (target.scale - previous.scale) * t,
                        };
                    },
                    if i == 30 { 16 } else { 1 },
                )?;
            }
            previous = target;
            if id.is_empty() {
                break;
            }
            for i in 1..=20 {
                capture(
                    &mut |v| v.gesture = Some(Gesture::Marquee(a, a + (b - a) * (i as f32 / 20.))),
                    1,
                )?;
            }
            capture(
                &mut |v| {
                    v.gesture = None;
                    v.select_region(a, b);
                    assert_eq!(v.group.len(), v.project.model.nodes[id].children.len());
                },
                18,
            )?;
            let mut elapsed = 0;
            for i in 1..=48 {
                capture(
                    &mut |v| {
                        if i == 1 {
                            v.start_relax(false);
                            v.relaxation.as_mut().unwrap().clock = None;
                        }
                        let steps = i * 60 / 24;
                        v.advance_relax(steps - elapsed);
                        elapsed = steps;
                    },
                    1,
                )?;
            }
            capture(
                &mut |v| {
                    v.finish_relax();
                    eprintln!("{}", v.status);
                },
                26,
            )?;
        }
        capture(
            &mut |v| {
                v.status =
                    "Neon   ·   Proxy and primary compute relaxed   ·   Two undoable edits".into()
            },
            30,
        )?;
        Ok(())
    }
}
