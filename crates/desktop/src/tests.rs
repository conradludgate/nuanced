use super::*;
use core::prelude::v1::test;
use paint::pixel;
use std::fs;
const STUDY: &str = "../../example/neon/format";
const ID: &str = "proxy-a.connector";

fn drag(cx: &mut VisualTestContext, start: XY, end: XY) {
    cx.simulate_mouse_down(pixel(start), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(pixel(end), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(pixel(end), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
}

// r[verify layout.human]
// r[verify layout.responsiveness]
// r[verify view.responsiveness]
// r[verify authoring.diff]
#[gpui::test]
fn walkthrough(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let mut originals = vec![];
    for entry in fs::read_dir(STUDY).unwrap() {
        let file = entry.unwrap();
        let path = dir.path().join(file.file_name());
        fs::copy(file.path(), &path).unwrap();
        originals.push((path, fs::read_to_string(file.path()).unwrap()));
    }
    let project = Project::open(dir.path()).unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1360.), px(820.)));
    keys(cx, "ctrl-shift-p f i t enter");
    cx.run_until_parked();
    keys(cx, "ctrl-shift-p e n g enter");
    view.read_with(cx, |v, _| {
        assert_eq!(v.engine.name(), "Graphlay");
        assert!(!v.project.dirty())
    });
    keys(cx, "ctrl-shift-p e n g enter");
    let initial = view.read_with(cx, |v, _| v.camera.origin);
    drag(cx, pt(40., 100.), pt(64., 116.));
    assert_eq!(
        view.read_with(cx, |v, _| v.camera.origin),
        initial + pt(24., 16.)
    );
    let anchor = pt(600., 390.);
    for pass in 0..2 {
        let camera = view.read_with(cx, |v, _| v.camera);
        let start = view.read_with(cx, |v, _| {
            camera.screen(v.scene.boxes[ID].pos + pt(40., 32.))
        });
        let end = start - pt(52. * camera.scale, 0.);
        cx.simulate_mouse_down(pixel(start), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(pixel(end), MouseButton::Left, Modifiers::default());
        view.read_with(cx, |v, _| {
            assert_eq!(v.selected.as_deref(), Some(ID));
            assert!((v.scene.local(ID).x - 410.).abs() < 0.01);
            assert!(!v.project.dirty());
        });
        cx.simulate_mouse_up(pixel(end), MouseButton::Left, Modifiers::default());
        view.read_with(cx, |v, _| assert_eq!(v.scene.local(ID), pt(410., 100.)));
        if pass == 0 {
            keys(cx, "ctrl-z");
            cx.simulate_event(ScrollEvent {
                position: pixel(anchor),
                delta: ScrollDelta::Lines(point(0., 1.)),
                ..Default::default()
            });
            view.read_with(cx, |v, _| {
                assert!(v.camera.scale > camera.scale);
                let shift = v.camera.world(anchor) - camera.world(anchor);
                assert!(shift.x.abs() + shift.y.abs() < 0.001);
                assert!(!v.project.dirty());
            });
        }
    }
    for open in [false, true] {
        let p = view.read_with(cx, |v, _| {
            let r = v.scene.boxes["proxy-a"];
            v.camera.screen(r.pos + pt(r.size.x - 20., 20.))
        });
        cx.simulate_click(pixel(p), Modifiers::default());
        view.read_with(cx, |v, _| {
            assert_eq!(v.scene.boxes.contains_key(ID), open);
            assert!(v.scene.boxes.contains_key("db.pool"));
        });
    }
    keys(cx, "ctrl-s");
    view.read_with(cx, |v, _| assert!(!v.project.dirty(), "{}", v.status));
    let mut reopened = Project::open(dir.path()).unwrap();
    assert_eq!(reopened.layout.places[ID], pt(410., 100.));
    reopened.save().unwrap();
    for (path, original) in originals {
        let expected = if path.ends_with("layouts.kdl") {
            original.replace("462", "410")
        } else {
            original
        };
        assert_eq!(fs::read_to_string(path).unwrap(), expected);
    }
}

// r[verify model.diagram]
#[test]
#[ignore = "requires a headless GPU renderer and fonts"]
fn snapshots() -> anyhow::Result<()> {
    let mut cx = HeadlessAppContext::with_platform(
        gpui_platform::current_platform(true).text_system(),
        std::sync::Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    let out = std::path::Path::new("../../target/frames");
    fs::create_dir_all(out)?;
    for name in ["expanded", "collapsed", "moved", "palette"] {
        let mut project = Project::open(STUDY)?;
        match name {
            "collapsed" => project.layout = Layout::default(),
            "moved" => project.layout.places.get_mut(ID).unwrap().x = 410.,
            _ => {}
        }
        let win = cx.open_window(size(px(1280.), px(780.)), |w, cx| {
            cx.new(|cx| {
                let mut editor = Editor::new(project, w, cx);
                if name == "palette" {
                    editor.action(Action::Commands, w);
                }
                editor
            })
        })?;
        cx.run_until_parked();
        cx.simulate_window_scale_factor_change(win.into(), 1.0);
        cx.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))?;
        let frame = cx.capture_screenshot(win.into())?;
        assert_eq!(frame.dimensions(), (1280, 780));
        assert_ne!(frame.get_pixel(4, 4), frame.get_pixel(4, 110));
        frame.save(out.join(format!("{name}.png")))?;
    }
    Ok(())
}

// r[verify layout.seed]
// r[verify view.expand.multiple]
// r[verify layout.collapse.restore]
// r[verify layout.human]
#[gpui::test]
fn reset_cancel_and_restore(cx: &mut TestAppContext) {
    let project = Project::open(STUDY).unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    cx.run_until_parked();
    let click = |cx: &mut VisualTestContext, at| cx.simulate_click(pixel(at), Modifiers::default());
    assert!(
        !BUTTONS
            .iter()
            .any(|(action, _)| matches!(action, Action::ResetLayout))
    );
    keys(cx, "ctrl-shift-p r e s e t enter");
    view.read_with(cx, |v, _| assert_eq!(v.scene.boxes.len(), 5));
    for id in ["proxy-a", "db"] {
        let at = view.read_with(cx, |v, _| {
            let r = v.scene.boxes[id];
            v.camera.screen(r.pos + pt(r.size.x - 20., 20.))
        });
        click(cx, at);
        keys(cx, "ctrl-shift-p f i t enter");
    }
    let at = view.read_with(cx, |v, _| {
        assert!(v.scene.boxes.contains_key("db.pool"));
        v.camera.screen(v.scene.boxes[ID].pos + pt(40., 28.))
    });
    cx.simulate_mouse_down(pixel(at), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        pixel(at + pt(15., 8.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    keys(cx, "escape");
    cx.simulate_mouse_up(
        pixel(at + pt(15., 8.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    view.read_with(cx, |v, _| {
        assert!(v.project.layout.places.is_empty());
        assert_eq!(
            v.scene,
            v.engine.arrange(&v.project.model, &v.project.layout)
        );
    });
    keys(cx, "ctrl-z ctrl-z ctrl-z");
    view.read_with(cx, |v, _| {
        assert!(!v.project.dirty());
        assert_eq!(v.scene.local(ID), pt(462., 100.));
    });
}

fn keys(cx: &mut VisualTestContext, sequence: &str) {
    if cfg!(target_os = "macos") {
        cx.simulate_keystrokes(&sequence.replace("ctrl-", "cmd-"))
    } else {
        cx.simulate_keystrokes(sequence)
    }
}

#[gpui::test]
fn palette_filters_and_isolates_input(cx: &mut TestAppContext) {
    let project = Project::open(STUDY).unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    cx.run_until_parked();
    let click = |cx: &mut VisualTestContext, p| cx.simulate_click(pixel(p), Modifiers::default());
    let button = pt(button_x(1280., 0) + 20., 32.);
    let header = view.read_with(cx, |v, _| {
        v.camera.screen(v.scene.boxes["proxy-a"].pos + pt(24., 20.))
    });
    click(cx, header);
    drag(cx, pt(50., 120.), pt(70., 130.));
    click(cx, header + pt(20., 10.));
    let origin = view.read_with(cx, |v, _| v.camera.origin);
    keys(cx, "f l enter");
    click(cx, button);
    keys(cx, "x x enter");
    cx.simulate_event(ScrollEvent {
        position: pixel(pt(400., 400.)),
        delta: ScrollDelta::Lines(point(0., 1.)),
        ..Default::default()
    });
    view.read_with(cx, |v, _| {
        assert!(v.palette.is_some());
        assert_eq!(v.engine.name(), "Layered");
        assert_eq!(v.camera.origin, origin);
        assert_eq!(v.selected.as_deref(), Some("proxy-a"));
        assert!(!v.project.dirty());
    });
    keys(cx, "escape");
    click(cx, button);
    click(cx, pt(45., 120.));
    view.read_with(cx, |v, _| {
        assert!(v.palette.is_none());
        assert_eq!(v.selected.as_deref(), Some("proxy-a"));
    });
    keys(cx, "ctrl-shift-p c o l z backspace enter");
    view.read_with(cx, |v, _| assert!(!v.scene.boxes.contains_key(ID)));
    keys(cx, "ctrl-shift-p down up down enter");
    view.read_with(cx, |v, _| assert!(v.scene.boxes.contains_key(ID)));
    click(cx, button);
    keys(cx, "g r a p h");
    click(cx, pt(550., 155.));
    view.read_with(cx, |v, _| {
        assert!(v.palette.is_none());
        assert_eq!(v.engine.name(), "Graphlay");
        assert!(!v.project.dirty());
    });
}
