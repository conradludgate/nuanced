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
    cx.simulate_keystrokes("f");
    cx.run_until_parked();
    cx.simulate_keystrokes("l");
    view.read_with(cx, |v, _| {
        assert_eq!(v.engine.name(), "Graphlay");
        assert!(!v.project.dirty())
    });
    cx.simulate_keystrokes("l");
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
            cx.simulate_keystrokes("ctrl-z");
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
    cx.simulate_keystrokes("ctrl-s");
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
    for name in ["expanded", "collapsed", "moved"] {
        let mut project = Project::open(STUDY)?;
        match name {
            "collapsed" => project.layout = Layout::default(),
            "moved" => project.layout.places.get_mut(ID).unwrap().x = 410.,
            _ => {}
        }
        let win = cx.open_window(size(px(1280.), px(780.)), |w, cx| {
            cx.new(|cx| Editor::new(project, w, cx))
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
fn generate_cancel_and_restore(cx: &mut TestAppContext) {
    let project = Project::open(STUDY).unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    cx.run_until_parked();
    let click = |cx: &mut VisualTestContext, at| cx.simulate_click(pixel(at), Modifiers::default());
    click(cx, pt(button_x(1280., 0) + 24., 32.));
    view.read_with(cx, |v, _| assert_eq!(v.scene.boxes.len(), 5));
    for id in ["proxy-a", "db"] {
        let at = view.read_with(cx, |v, _| {
            let r = v.scene.boxes[id];
            v.camera.screen(r.pos + pt(r.size.x - 20., 20.))
        });
        click(cx, at);
        cx.simulate_keystrokes("f");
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
    cx.simulate_keystrokes("escape");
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
    cx.simulate_keystrokes("ctrl-z ctrl-z ctrl-z");
    view.read_with(cx, |v, _| {
        assert!(!v.project.dirty());
        assert_eq!(v.scene.local(ID), pt(462., 100.));
    });
}
