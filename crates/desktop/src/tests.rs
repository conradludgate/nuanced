use super::*;
use core::prelude::v1::test;
use paint::pixel;
use std::fs;

#[derive(Default)]
struct ClickTargets(std::collections::HashMap<WindowId, BTreeMap<String, Point<Pixels>>>);
impl Global for ClickTargets {}

pub(super) fn begin_frame(w: &Window, cx: &mut App) {
    cx.default_global::<ClickTargets>()
        .0
        .entry(w.window_handle().window_id())
        .or_default()
        .clear();
}
pub(super) fn capture_target(control: Div, name: String) -> Div {
    control.on_children_prepainted(move |children, w, cx| {
        if let Some(content) = children.first() {
            cx.default_global::<ClickTargets>()
                .0
                .entry(w.window_handle().window_id())
                .or_default()
                .insert(name.clone(), content.center());
        }
    })
}
pub(super) fn click_target(cx: &mut VisualTestContext, name: &str) -> Point<Pixels> {
    cx.update(|w, cx| cx.global::<ClickTargets>().0[&w.window_handle().window_id()][name])
}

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
    let mut differences = vec![];
    for name in [
        "naming",
        "creation",
        "expanded",
        "layers",
        "allocation",
        "flow",
        "migration",
        "transition",
        "runbook",
        "catalogue",
        "collapsed",
        "moved",
        "palette",
        "constraints",
        "reflow",
        "workspace",
        "model",
    ] {
        let dir = tempfile::tempdir()?;
        let mut project = if matches!(name, "creation" | "naming") {
            created_project(dir.path())?
        } else {
            Project::open(if name == "allocation" {
                "../../example/rollout"
            } else if name == "runbook" {
                "../../example/operations"
            } else if matches!(name, "constraints" | "reflow" | "workspace" | "model") {
                "../../example/reactive"
            } else {
                STUDY
            })?
        };
        match name {
            "collapsed" => project.layout = Layout::default(),
            "moved" => project.layout.places.get_mut(ID).unwrap().x = 410.,
            _ => {}
        }
        let win = cx.open_window(size(px(1280.), px(780.)), |w, cx| {
            cx.new(|cx| {
                let mut editor = Editor::new(project, w, cx);
                if matches!(name, "constraints" | "reflow") {
                    editor.action(Action::Inspect, w);
                }
                if name == "reflow" {
                    let start = editor
                        .camera
                        .screen(editor.scene.boxes["proxy-a.auth"].pos + pt(44., 26.));
                    editor.down(
                        &MouseDownEvent {
                            position: pixel(start),
                            button: MouseButton::Left,
                            click_count: 1,
                            ..Default::default()
                        },
                        w,
                        cx,
                    );
                    editor.motion(start + pt(0., 60.) * editor.camera.scale);
                }
                if name == "model" {
                    editor.selected = Some("proxy-b".into());
                    editor
                        .submit_model(model::Command::Fork, "green", w)
                        .unwrap();
                    editor.open("@green", w);
                    editor
                        .submit_model(model::Command::Add, "metrics", w)
                        .unwrap();
                    editor
                        .submit_model(model::Command::Label, "Metrics collector", w)
                        .unwrap();
                    editor
                        .submit_model(model::Command::Input, "sample", w)
                        .unwrap();
                    editor
                        .submit_model(
                            model::Command::Connect,
                            "observe pool.session metrics.sample",
                            w,
                        )
                        .unwrap();
                    editor.open("review", w);
                    editor.action(Action::Fit, w);
                }
                if name == "workspace" {
                    editor.open("@gateway", w);
                    editor.open("@authentication", w);
                    editor.edit(|l| {
                        l.places.insert("cache".into(), pt(24., 140.));
                    });
                    editor.open("review", w);
                    editor.action(Action::Fit, w);
                    editor.ctrl = true;
                }
                if name == "runbook" {
                    use review::Command::*;
                    for cmd in [Open(0), Path(2), Select(4), Flow(1)] {
                        editor.review_action(cmd, w);
                    }
                }
                if matches!(name, "migration" | "transition") {
                    editor.review_action(review::Command::Open(0), w);
                    editor.review_action(review::Command::Compare, w);
                    if name == "transition" {
                        editor.review.as_mut().unwrap().seek_at(
                            pt(316., 762.),
                            pt(1280., 780.),
                            true,
                        );
                    }
                }
                if name == "flow" {
                    editor.action(Action::Flow(flows::Command::Open(0)), w);
                    editor.action(Action::Flow(flows::Command::Select(4)), w);
                }
                if name == "allocation" {
                    editor.feed = Some(Ok(nuanced_kdl::Allocations::read(std::path::Path::new(
                        "../../example/rollout/live.flags",
                    ))
                    .unwrap()));
                    editor.review_action(review::Command::Open(0), w);
                    editor.review_action(review::Command::Next, w);
                }
                if name == "layers" {
                    editor.selected = Some("proxy-a.connector".into());
                    editor.action(Action::Layers, w);
                }
                if name == "naming" {
                    let at = editor
                        .camera
                        .screen(editor.scene.boxes["orders"].pos + pt(0., 32.));
                    editor.open_prompt(
                        palette::Palette::edge("api.query".into(), "orders.sql".into()),
                        at,
                    );
                }
                if name == "creation" {
                    editor.action(Action::Library, w);
                }
                if name == "catalogue" {
                    editor.catalogue(false);
                }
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
        let reference = match name {
            "expanded" => "connection-study",

            "layers" | "constraints" | "reflow" | "workspace" | "model" | "catalogue" | "flow"
            | "migration" | "runbook" => name,
            _ => continue,
        };
        let expected = image::open(format!("../../docs/{reference}.png"))?.into_rgba8();
        if let Some(diff) = visual_difference(&expected, &frame) {
            let path = out.join(format!("{name}.diff.png"));
            diff.save(&path)?;
            differences.push(path);
        }
    }
    anyhow::ensure!(
        differences.is_empty(),
        "Frame regressions marked in {differences:?}"
    );
    Ok(())
}

// Compare local regions too. Losing a short wire can be invisible in an
// average over the whole canvas. Preserve the actual frame under the mask.
fn visual_difference(
    expected: &image::RgbaImage,
    actual: &image::RgbaImage,
) -> Option<image::RgbaImage> {
    assert_eq!(expected.dimensions(), actual.dimensions());
    let columns = actual.width().div_ceil(64);
    let mut tiles = vec![0u32; (columns * actual.height().div_ceil(64)) as usize];
    let mut total = 0u64;
    let mut diff = actual.clone();
    for ((x, y, a), b) in actual.enumerate_pixels().zip(expected.pixels()) {
        if a.0
            .iter()
            .zip(b.0)
            .any(|(left, right)| left.abs_diff(right) > 32)
        {
            total += 1;
            tiles[(y / 64 * columns + x / 64) as usize] += 1;
            diff.put_pixel(x, y, image::Rgba([255, 0, 128, 255]));
        }
    }
    let area = u64::from(actual.width()) * u64::from(actual.height());
    (total * 1000 > area || tiles.iter().any(|&n| n > 96)).then_some(diff)
}

#[test]
fn visual_check_tolerates_noise_but_detects_missing_wire() {
    let reference = image::RgbaImage::from_pixel(500, 500, image::Rgba([250, 250, 250, 255]));
    let mut frame = image::RgbaImage::from_pixel(500, 500, image::Rgba([240, 240, 240, 255]));
    assert!(visual_difference(&reference, &frame).is_none());
    for x in 4..60 {
        for y in 10..12 {
            frame.put_pixel(x, y, image::Rgba([15, 15, 15, 255]));
        }
    }
    assert!(visual_difference(&reference, &frame).is_some());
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

pub(super) fn keys(cx: &mut VisualTestContext, sequence: &str) {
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

// r[verify layout.inspector]
// r[verify layout.drag]
// r[verify layout.multifile]
// r[verify layout.composition]
#[gpui::test]
fn inspect_drag_switch_and_save(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    for file in fs::read_dir("../../example/reactive").unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), dir.path().join(file.file_name())).unwrap();
    }
    fs::write(
        dir.path().join("guided.kdl"),
        include_str!("../../kdl/tests/guided.kdl"),
    )
    .unwrap();
    let project = Project::open(dir.path()).unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    keys(cx, "ctrl-shift-p i n s p enter");
    cx.run_until_parked();
    // Tiny pointer movements must not create edits. Double-clicking each
    // handle restores automatic routing and each change is undoable.
    let (port, guide) = view.read_with(cx, |v, _| {
        let m = &v.project.model;
        let edge = m.links.iter().find(|e| e.name == "direct").unwrap();
        (
            v.scene.anchor(m, &edge.to),
            v.scene.waypoint(m, "direct").unwrap(),
        )
    });
    for handle in [port, guide] {
        let at = view.read_with(cx, |v, _| v.camera.screen(handle));
        drag(cx, at, at + pt(1., 2.));
    }
    view.read_with(cx, |v, _| assert!(!v.project.dirty()));
    for handle in [port, guide] {
        view.update(cx, |v, _| assert!(v.inspect_click(handle, true)));
    }
    view.read_with(cx, |v, _| {
        assert!(v.project.layout.anchors.is_empty());
        assert!(v.project.layout.routes.is_empty());
    });
    keys(cx, "ctrl-z ctrl-z");
    cx.simulate_click(pixel(pt(40., 100.)), Modifiers::default());
    cx.run_until_parked();
    // Click +8 on the local column constraint, then undo the change.
    let target = click_target(cx, "gap-column-8");
    cx.simulate_click(target, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert_eq!(v.project.layout.rules["column"].gap, 8)
    });
    keys(cx, "ctrl-z");
    let (start, delta) = view.read_with(cx, |v, _| {
        assert!(!v.project.dirty());
        let b = v.scene.boxes["proxy-b"].pos;
        (
            v.camera.screen(b + pt(44., 26.)),
            pt(40., 0.) * v.camera.scale,
        )
    });
    cx.simulate_mouse_down(pixel(start), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(
        pixel(start + delta),
        MouseButton::Left,
        Modifiers::default(),
    );
    view.read_with(cx, |v, _| {
        assert_eq!(v.scene.boxes["proxy-a"].pos.x, 310.);
        assert_eq!(v.scene.boxes["proxy-b"].pos.x, 310.);
        assert!(!v.project.dirty());
    });
    cx.simulate_mouse_up(
        pixel(start + delta),
        MouseButton::Left,
        Modifiers::default(),
    );
    let (via, delta) = view.read_with(cx, |v, _| {
        assert_eq!(v.project.layout.places["proxy-a"].x, 270.);
        (
            v.camera
                .screen(v.scene.waypoint(&v.project.model, "direct").unwrap()),
            pt(0., 8.) * v.camera.scale,
        )
    });
    drag(cx, via, via + delta);
    view.read_with(cx, |v, _| {
        assert_eq!(v.project.layout.routes["direct"].gap, 32)
    });
    let (anchor, end) = view.read_with(cx, |v, _| {
        let r = v.scene.boxes["db"];
        (
            v.camera.screen(r.pos + pt(0., 48.)),
            v.camera.screen(r.pos + pt(0., 40.)),
        )
    });
    drag(cx, anchor, end);
    view.read_with(cx, |v, _| {
        assert_eq!(v.project.layout.anchors.values().next(), Some(&0.63))
    });
    // Select empty canvas to expose inherited rules. Change only A's outbound gap.
    cx.simulate_click(pixel(pt(40., 100.)), Modifiers::default());
    cx.run_until_parked();
    let target = click_target(cx, "gap-proxy-a.outbound-8");
    cx.simulate_click(target, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert_eq!(v.scene.rules["proxy-a.outbound"].gap, 44)
    });
    keys(cx, "ctrl-shift-p p h y s enter");
    keys(cx, "ctrl-shift-p o v e r enter");
    view.read_with(cx, |v, _| {
        assert!(v.relaxation.is_none());
        assert_eq!(v.project.name, "overview");
        assert!(v.project.history_len(HistoryDirection::Undo) == 0)
    });
    keys(cx, "ctrl-shift-p r e v i enter");
    keys(cx, "ctrl-s");
    view.read_with(cx, |v, _| {
        assert_eq!(v.project.name, "review");
        assert!(!v.project.dirty(), "{}", v.status)
    });
    let p = Project::open(dir.path()).unwrap();
    assert_eq!(p.layout.routes["direct"].gap, 32);
    assert_eq!(p.layout.effective()["proxy-a.outbound"].gap, 44);
    assert_eq!(p.layout.effective()["proxy-b.outbound"].gap, 64);
    assert_eq!(
        Layered.arrange(&p.model, &p.layout).boxes["proxy-a"].pos.x,
        310.
    );
}

// r[verify layout.drag.reflow]
#[gpui::test]
fn drag_auth_resizes_and_moves_the_stack_before_release(cx: &mut TestAppContext) {
    let project = Project::open("../../example/reactive").unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    keys(cx, "ctrl-shift-p f i t enter");
    let id = "proxy-a.auth";
    let (base, start, end) = view.read_with(cx, |v, _| {
        let start = v.camera.screen(v.scene.boxes[id].pos + pt(44., 26.));
        (v.scene.clone(), start, start + pt(0., 60.) * v.camera.scale)
    });
    cx.simulate_mouse_down(pixel(start), MouseButton::Left, Modifiers::default());
    let motion = |cx: &mut VisualTestContext, at| {
        cx.simulate_mouse_move(pixel(at), MouseButton::Left, Modifiers::default())
    };
    motion(cx, end);
    let preview = view.read_with(cx, |v, _| {
        assert_eq!(v.routes(), &v.scene.routes(&v.project.model));
        assert_ne!(v.routes(), &base.routes(&v.project.model));
        assert!(!v.project.dirty());
        for key in ["proxy-b", "proxy-b.pool", "proxy-a.auth.cache"] {
            assert!(
                (v.scene.boxes[key].pos.y - base.boxes[key].pos.y - 60.).abs() < 0.01,
                "{key}"
            );
        }
        assert!(
            (v.scene.boxes["proxy-a"].size.y - base.boxes["proxy-a"].size.y - 60.).abs() < 0.01
        );
        v.scene.clone()
    });
    motion(cx, start);
    view.read_with(cx, |v, _| assert_eq!(v.scene, base));
    motion(cx, end);
    cx.simulate_mouse_up(pixel(end), MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| {
        assert_eq!(v.project.layout.places[id], base.local(id) + pt(0., 60.));
        assert!(!v.project.layout.places.contains_key("proxy-b"));
        assert!((v.scene.boxes["proxy-b"].pos.y - preview.boxes["proxy-b"].pos.y).abs() < 0.01);
    });
    keys(cx, "ctrl-z");
    view.read_with(cx, |v, _| assert_eq!(v.scene, base));
}

// r[verify workspace.documents]
// r[verify workspace.navigation]
// r[verify workspace.dirty]
// r[verify workspace.inheritance]
// r[verify workspace.save]
#[gpui::test]
fn navigate_and_edit_nested_templates(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    for file in fs::read_dir("../../example/reactive").unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), dir.path().join(file.file_name())).unwrap();
    }
    let project = Project::open(dir.path()).unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    keys(cx, "ctrl-shift-p f i t enter");
    let ctrl = Modifiers {
        control: true,
        ..Default::default()
    };
    let click_template = |cx: &mut VisualTestContext, id: &str| {
        let pos = view.read_with(cx, |v, _| {
            v.camera.screen(v.scene.boxes[id].pos + pt(44., 24.))
        });
        cx.simulate_modifiers_change(ctrl);
        view.read_with(cx, |v, _| assert!(v.ctrl));
        cx.simulate_click(pixel(pos), ctrl);
        cx.simulate_modifiers_change(Modifiers::default());
        cx.run_until_parked();
    };
    let click_tab = |cx: &mut VisualTestContext, name: &'static str| {
        cx.run_until_parked();
        let at = click_target(cx, name);
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
        view.read_with(cx, |v, _| assert_eq!(v.project.name, name));
    };
    let camera = view.read_with(cx, |v, _| v.camera);
    click_template(cx, "proxy-a");
    view.read_with(cx, |v, _| assert_eq!(v.project.name, "@gateway"));
    click_template(cx, "auth");
    let (start, end) = view.read_with(cx, |v, _| {
        assert_eq!(v.project.name, "@authentication");
        let start = v.camera.screen(v.scene.boxes["cache"].pos + pt(30., 20.));
        (start, start + pt(0., 40.) * v.camera.scale)
    });
    drag(cx, start, end);
    click_tab(cx, "review");
    view.read_with(cx, |v, _| {
        assert_eq!(v.camera.origin, camera.origin);
        assert_eq!(v.scene.local("proxy-a.auth.cache"), pt(24., 140.));
        assert!(v.dirty_instances["proxy-b"].contains("authentication"));
        assert!(v.project.history_len(HistoryDirection::Undo) == 0);
        assert!(!v.project.is_dirty("review"));
    });
    let start = view.read_with(cx, |v, _| {
        v.camera.screen(v.scene.boxes["client"].pos + pt(40., 25.))
    });
    drag(cx, start, start + pt(10., 0.));
    keys(cx, "ctrl-s");
    view.read_with(cx, |v, _| {
        assert!(v.project.is_dirty("@authentication"));
        assert!(!v.project.is_dirty("review"));
        assert_eq!(v.project.history_len(HistoryDirection::Undo), 1);
    });
    click_template(cx, "proxy-b");
    click_tab(cx, "@authentication");
    keys(cx, "ctrl-z");
    click_tab(cx, "review");
    view.read_with(cx, |v, _| {
        assert!(v.dirty_instances.is_empty());
        assert_eq!(v.tabs.len(), 3);
        assert_eq!(v.scene.local("proxy-a.auth.cache"), pt(24., 100.));
        assert_eq!(v.project.history_len(HistoryDirection::Undo), 1);
    });
    click_tab(cx, "@authentication");
    keys(cx, "ctrl-shift-p r e d o enter");
    click_tab(cx, "review");
    keys(cx, "ctrl-shift-p s a v e space a l l enter");
    view.read_with(cx, |v, _| {
        assert!(v.dirty_instances.is_empty());
        assert!(!v.project.dirty(), "{}", v.status);
        assert_eq!(v.scene.local("proxy-a.auth.cache"), pt(24., 140.));
    });
    assert!(dir.path().join("authentication.layout.kdl").exists());
    keys(cx, "ctrl-shift-p b a c k enter");
    view.read_with(cx, |v, _| assert_eq!(v.project.name, "@authentication"));
    keys(cx, "ctrl-shift-p f o r w enter");
    view.read_with(cx, |v, _| assert_eq!(v.project.name, "review"));
    keys(cx, "ctrl-shift-p c l o s e space c u r enter");
    view.read_with(cx, |v, _| assert_eq!(v.tabs.len(), 2));
}

// r[verify view.responsiveness]
#[gpui::test]
fn right_drag_pans_over_interactive_targets(cx: &mut TestAppContext) {
    let mut project = Project::open("../../example/reactive").unwrap();
    project.layout.routes.insert(
        "direct".into(),
        nuanced_core::Guide {
            obstacle: "proxy-a".into(),
            gap: 24,
            side: nuanced_core::Side::Below,
        },
    );
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    keys(cx, "ctrl-shift-p i n s p enter");
    view.update(cx, |v, _| v.selected = Some("client".into()));
    let (scene, layout, targets) = view.read_with(cx, |v, _| {
        let s = &v.scene;
        let m = &v.project.model;
        let edge = m.links.iter().find(|e| e.name == "direct").unwrap();
        let a = s.boxes["proxy-a"];
        (
            s.clone(),
            v.project.layout.clone(),
            [
                a.pos + pt(44., 24.),
                a.pos + pt(a.size.x - 20., 20.),
                s.boxes["proxy-a.auth.cache"].pos + pt(40., 20.),
                s.anchor(m, &edge.to),
                s.waypoint(m, "direct").unwrap(),
            ],
        )
    });
    let cached = view.read_with(cx, |v, _| v.routes().links.as_ptr());
    for target in targets {
        let cam = view.read_with(cx, |v, _| v.camera);
        let start = cam.screen(target);
        let delta = pt(12., -6.);
        let mods = Modifiers {
            control: target == targets[0],
            ..Default::default()
        };
        cx.simulate_mouse_down(pixel(start), MouseButton::Right, mods);
        cx.simulate_mouse_move(pixel(start + delta), MouseButton::Right, mods);
        view.read_with(cx, |v, _| {
            assert_eq!(v.camera.origin, cam.origin + delta);
            assert_eq!(v.routes.get().unwrap().links.as_ptr(), cached);
            assert_eq!(v.scene, scene);
        });
        cx.simulate_mouse_up(pixel(start + delta * 2.), MouseButton::Right, mods);
        view.read_with(cx, |v, _| {
            assert_eq!(v.camera.origin, cam.origin + delta * 2.);
            assert_eq!(v.selected.as_deref(), Some("client"));
            assert_eq!(v.project.name, "review");
            assert_eq!(v.project.layout, layout);
            assert!(v.project.history_len(HistoryDirection::Undo) == 0 && v.gesture.is_none());
        });
    }
}

// r[verify model.template.edit]
// r[verify model.fork]
// r[verify authoring.graphical]
#[gpui::test]
fn fork_from_palette_and_edit_the_new_template(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    for file in fs::read_dir("../../example/reactive").unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), dir.path().join(file.file_name())).unwrap();
    }
    let project = Project::open(dir.path()).unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    keys(cx, "ctrl-shift-p f i t enter");
    let proxy = view.read_with(cx, |v, _| {
        v.camera.screen(v.scene.boxes["proxy-b"].pos + pt(44., 24.))
    });
    cx.simulate_click(pixel(proxy), Modifiers::default());
    keys(cx, "ctrl-shift-p f o r k enter g r e e n enter");
    view.read_with(cx, |v, _| {
        assert!(v.palette.is_none());
        assert_eq!(
            v.project.model.nodes["proxy-b"].template.as_deref(),
            Some("green")
        );
        assert_eq!(
            v.project.model.nodes["proxy-a"].template.as_deref(),
            Some("gateway")
        );
    });
    keys(cx, "ctrl-z");
    view.read_with(cx, |v, _| assert!(!v.project.dirty()));
    keys(cx, "ctrl-shift-p r e d o enter");
    cx.simulate_click(
        pixel(proxy),
        Modifiers {
            control: true,
            ..Default::default()
        },
    );
    keys(
        cx,
        "ctrl-shift-p a d d space c o m p enter m e t r i c s enter",
    );
    view.read_with(cx, |v, _| {
        assert_eq!(v.project.name, "@green");
        assert!(v.scene.boxes.contains_key("metrics"));
    });
    keys(cx, "ctrl-shift-p b a c k enter");
    view.read_with(cx, |v, _| {
        assert_eq!(v.project.name, "review");
        assert!(v.scene.boxes.contains_key("proxy-b.metrics"));
        assert!(!v.scene.boxes.contains_key("proxy-a.metrics"));
        assert!(v.dirty_instances.contains_key("proxy-b"));
    });
    keys(cx, "ctrl-shift-p s a v e space a l l enter");
    view.read_with(cx, |v, _| assert!(!v.project.dirty(), "{}", v.status));
    let mut p = Project::open(dir.path()).unwrap();
    p.switch("overview").unwrap();
    assert!(p.model.nodes.contains_key("proxy-b.metrics"));
    assert!(!p.model.nodes.contains_key("proxy-a.metrics"));
}

// r[verify workspace.history.references]
#[gpui::test]
fn retry_pin_after_restoring_component_in_other_view(cx: &mut TestAppContext) {
    let p = Project::open("../../example/reactive").unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(p, w, cx));
    keys(cx, "ctrl-shift-p a d d space c o m p enter t e s t enter");
    keys(cx, "ctrl-shift-p o v e r enter");
    view.update(cx, |v, _| {
        v.edit(|l| {
            l.rules.insert(
                "pin".into(),
                nuanced_core::Rule {
                    kind: nuanced_core::Relation::Pin,
                    a: "test".into(),
                    b: "test".into(),
                    pin: pt(150., 150.),
                    gap: 0,
                    weight: nuanced_core::Weight::Required,
                    disabled: false,
                },
            );
        })
    });
    keys(
        cx,
        "ctrl-z ctrl-shift-p r e v i enter ctrl-z ctrl-shift-p o v e r enter",
    );
    let before = view.read_with(cx, |v, _| v.scene.clone());
    keys(cx, "ctrl-shift-p r e d o enter");
    view.read_with(cx, |v, _| {
        assert_eq!(v.project.name, "overview");
        assert!(v.status.contains("Missing component test"), "{}", v.status);
        assert_eq!(v.scene, before);
        assert!(!v.project.dirty());
        assert_eq!(v.project.history_len(HistoryDirection::Redo), 1);
    });
    keys(
        cx,
        "ctrl-shift-p r e v i enter ctrl-shift-p r e d o enter ctrl-shift-p o v e r enter ctrl-shift-p r e d o enter",
    );
    view.read_with(cx, |v, _| {
        assert_eq!(v.scene.boxes["test"].pos, pt(150., 150.));
        assert!(v.project.history_len(HistoryDirection::Redo) == 0);
    });
}

// r[verify layout.inspector]
// r[verify authoring.roundtrip]
#[gpui::test]
fn save_new_sibling_constraints_from_inspector(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    for file in fs::read_dir("../../example/reactive").unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), dir.path().join(file.file_name())).unwrap();
    }
    let mut project = Project::open(dir.path()).unwrap();
    project.switch("overview").unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    keys(cx, "ctrl-shift-p i n s p enter");
    for rule in ["align-left", "align-top", "below", "right-of", "pin"] {
        let select = |cx: &mut VisualTestContext, id: &str| {
            let pos = view.read_with(cx, |v, _| {
                v.camera.screen(v.scene.boxes[id].pos + pt(36., 24.))
            });
            cx.simulate_click(pixel(pos), Modifiers::default());
            cx.run_until_parked();
        };
        select(cx, "db");
        let at = click_target(cx, rule);
        cx.simulate_click(at, Modifiers::default());
        if rule != "pin" {
            select(cx, "client");
        }
        keys(cx, "ctrl-s");
        let mut reopened = Project::open(dir.path()).unwrap();
        reopened.switch("overview").unwrap();
        view.read_with(cx, |v, _| {
            assert!(
                v.project.layout.rules.contains_key(rule),
                "{rule}: {}",
                v.status
            );
            assert!(!v.project.dirty(), "{rule}: {}", v.status);
            assert!(reopened.layout.same_authored(&v.project.layout));
        });
        keys(cx, "ctrl-z ctrl-s");
    }
}

mod large;

// r[verify layout.visibility]
#[gpui::test]
fn hide_and_show_through_commands(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    for file in fs::read_dir("../../example/reactive").unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), dir.path().join(file.file_name())).unwrap();
    }
    let project = Project::open(dir.path()).unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    keys(cx, "ctrl-shift-p f i t enter");
    let before = view.read_with(cx, |v, _| v.scene.clone());
    let start = view.read_with(cx, |v, _| {
        v.camera.screen(v.scene.boxes["proxy-a"].pos + pt(44., 26.))
    });
    cx.simulate_click(pixel(start), Modifiers::default());
    keys(
        cx,
        "ctrl-shift-p h i d e space e d g e space f i r s t enter",
    );
    view.read_with(cx, |v, _| {
        assert_eq!(v.scene.links.len() + 1, before.links.len());
        assert!(
            v.project
                .layout
                .hidden_links
                .contains(&nuanced_core::LinkId::Edge("first".into()))
        );
    });
    keys(cx, "ctrl-shift-p h i d e space w i r e space r e q enter");
    keys(cx, "ctrl-shift-p h i d e space c o m p enter ctrl-s");
    view.read_with(cx, |v, _| {
        assert!(!v.scene.boxes.contains_key("proxy-a"));
        assert!(v.selected.is_none());
        assert!(!v.project.dirty(), "{}", v.status);
    });
    let reopened = Project::open(dir.path()).unwrap();
    assert_eq!(reopened.layout.hidden_links.len(), 2);
    assert!(reopened.layout.hidden.contains("proxy-a"));
    keys(cx, "ctrl-shift-p s h o w space c o m p enter");
    view.read_with(cx, |v, _| {
        assert!(v.scene.boxes.contains_key("proxy-a.auth.cache"));
        assert_eq!(v.scene.links.len() + 2, before.links.len());
    });
    keys(cx, "ctrl-shift-p s h o w space w i r e enter");
    view.read_with(cx, |v, _| {
        assert_eq!(v.scene.links.len() + 1, before.links.len())
    });
    keys(cx, "ctrl-shift-p s h o w space a l l enter");
    view.read_with(cx, |v, _| assert_eq!(v.scene, before));
    keys(cx, "ctrl-z ctrl-z ctrl-z");
    view.read_with(cx, |v, _| assert!(!v.project.dirty()));
}

// r[verify layout.sharing]
#[gpui::test]
fn share_focused_layout_across_window_sizes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    for file in fs::read_dir("../../example/reactive").unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), dir.path().join(file.file_name())).unwrap();
    }
    let project = Project::open(dir.path()).unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    for id in ["proxy-a.pool", "db"] {
        view.update(cx, |v, _| v.selected = Some(id.into()));
        keys(cx, "ctrl-shift-p a d d space f o c u s enter");
    }
    view.update(cx, |v, _| v.selected = Some("proxy-b".into()));
    keys(cx, "ctrl-shift-p h i d e space c o m p enter ctrl-s");
    let saved = Project::open(dir.path()).unwrap();
    assert_eq!(saved.layout.focus, ["proxy-a.pool", "db"]);
    keys(cx, "ctrl-shift-p c o p y space l i n k enter");
    keys(cx, "ctrl-shift-p o v e r enter");
    view.read_with(cx, |v, _| assert_eq!(v.project.name, "overview"));
    cx.simulate_resize(size(px(920.), px(600.)));
    keys(cx, "ctrl-shift-p o p e n space l i n k enter");
    cx.run_until_parked();
    view.read_with(cx, |v, _| {
        assert_eq!(v.project.name, "review", "{}", v.status);
        assert_eq!(v.project.layout, saved.layout);
        assert!(!v.scene.boxes.contains_key("proxy-b"));
        let bounds = v.scene.focus_bounds(&v.project.layout).unwrap();
        assert_eq!(v.camera.origin, Camera::fit(bounds, pt(920., 600.)).origin);
        assert!(v.camera.screen(bounds.pos).x >= 39.);
        assert!(v.camera.screen(bounds.end()).x <= 881.);
        assert!(!v.project.dirty());
    });
    keys(cx, "ctrl-shift-p c l e a r space f o c u s enter ctrl-z");
    view.read_with(cx, |v, _| assert!(!v.project.dirty()));
}

// r[verify catalogue.discovery]
// r[verify catalogue.consumers]
#[gpui::test]
fn catalogue_navigates_from_a_port_to_a_direct_consumer(cx: &mut TestAppContext) {
    let project = Project::open("../../example/reactive").unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    // "allowed" is an output on Authentication.
    keys(cx, "ctrl-shift-p c a t a l enter a l l o w e d enter");
    view.read_with(cx, |v, _| assert_eq!(v.project.name, "@authentication"));
    keys(cx, "ctrl-shift-p c o n s u m enter s y s t e m enter");
    view.read_with(cx, |v, _| {
        assert_eq!(v.project.name, "@gateway");
        assert_eq!(v.selected.as_deref(), Some("auth"));
        assert!(v.status.contains("system.kdl:"));
    });
    view.update(cx, |v, _| v.selected = None);
    keys(cx, "ctrl-shift-p c o n s u m enter p r o x y down enter");
    view.read_with(cx, |v, _| {
        assert_eq!(v.selected.as_deref(), Some("proxy-b"));
        assert!(v.project.model_name() == "region");
        assert!(!v.project.dirty());
    });
}

// r[verify layout.routing]
#[gpui::test]
fn nested_anchor_preview_follows_drag(cx: &mut TestAppContext) {
    let project = Project::open("../../example/reactive").unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    keys(cx, "ctrl-shift-p i n s p enter");
    let input = |node: &str, name: &str| nuanced_core::Port {
        node: node.into(),
        name: name.into(),
        output: false,
    };
    let leaf = input("proxy-a.auth.cache", "lookup");
    let outer = input("proxy-a", "request");
    let (start, original) = view.read_with(cx, |v, _| {
        assert!(v.inspect);
        (
            v.camera.screen(v.scene.anchor(&v.project.model, &leaf)),
            v.scene.clone(),
        )
    });
    let end = start + pt(0., 14.);
    cx.simulate_mouse_down(pixel(start), MouseButton::Left, Modifiers::default());
    let motion = |cx: &mut VisualTestContext, p| {
        cx.simulate_mouse_move(pixel(p), MouseButton::Left, Modifiers::default())
    };
    motion(cx, end);
    let preview = view.read_with(cx, |v, _| {
        assert!(matches!(v.gesture, Some(Gesture::Anchor(..))));
        assert!(!v.project.dirty());
        let m = &v.project.model;
        let y = v.scene.anchor(m, &leaf).y;
        assert!(y > original.anchor(m, &leaf).y);
        assert_eq!(v.scene.anchor(m, &outer).y, y);
        assert_eq!(v.scene.anchor(m, &input("proxy-a.auth", "request")).y, y);
        v.scene.clone()
    });
    motion(cx, start);
    view.read_with(cx, |v, _| assert_eq!(v.scene, original));
    motion(cx, end);
    cx.simulate_mouse_up(pixel(end), MouseButton::Left, Modifiers::default());
    view.read_with(cx, |v, _| assert_eq!(v.scene, preview));
    keys(cx, "ctrl-z");
    view.read_with(cx, |v, _| assert_eq!(v.scene, original));
}

// r[verify flow.sketch]
// r[verify flow.publish]
#[gpui::test]
fn sketch_on_canvas_revise_discard_and_publish(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    for entry in fs::read_dir(STUDY).unwrap() {
        let entry = entry.unwrap();
        if entry.path().extension().is_some_and(|ext| ext == "kdl") {
            fs::copy(entry.path(), dir.path().join(entry.file_name())).unwrap();
        }
    }
    let project = Project::open(dir.path()).unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    let edge = |cx: &mut VisualTestContext, name: &str| {
        let at = view.read_with(cx, |v, _| {
            let link = v
                .routes()
                .links
                .iter()
                .find(|l| v.project.model.links[l.index].name == name)
                .unwrap();
            v.camera
                .screen((link.points[0] + *link.points.last().unwrap()) * 0.5)
        });
        cx.simulate_click(pixel(at), Modifiers::default());
        cx.run_until_parked();
    };
    let click = |cx: &mut VisualTestContext, name: &str| {
        let at = click_target(cx, &format!("draft-{name}"));
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
    };
    keys(cx, "ctrl-shift-p s k e t c h enter");
    edge(cx, "socket-a");
    edge(cx, "socket-b");
    view.read_with(cx, |v, _| {
        assert!(v.sketching);
        assert_eq!(v.sketches["connections"].steps, ["socket-a"]);
        assert!(v.status.contains("cannot reach"), "{}", v.status);
    });
    edge(cx, "proxy-a.tunnel");
    click(cx, "Remove last");
    click(cx, "Put aside");
    keys(cx, "ctrl-shift-p r e s u m e enter");
    view.read_with(cx, |v, _| {
        assert_eq!(v.sketches["connections"].steps, ["socket-a"])
    });
    click(cx, "Discard");
    view.read_with(cx, |v, _| {
        assert!(v.sketches.is_empty() && !v.project.dirty())
    });
    keys(cx, "ctrl-shift-p s k e t c h enter");
    edge(cx, "socket-a");
    edge(cx, "proxy-a.tunnel");
    keys(cx, "ctrl-shift-p a p p e n d space l o g i n enter");
    click(cx, "Publish…");
    keys(cx, "p o o l e d enter");
    view.read_with(cx, |v, _| assert!(v.palette.is_some() && v.sketching));
    keys(cx, "escape");
    click(cx, "Publish…");
    keys(cx, "s a m p l e enter");
    view.read_with(cx, |v, _| {
        assert!(v.reader.is_some() && !v.sketching);
        assert!(!v.project.dirty());
        assert!(v.sketches.is_empty());
    });
    let p = Project::open(dir.path()).unwrap();
    let path = p.flow("sample").unwrap();
    assert_eq!(path.steps.len(), 3);
    assert_eq!(p.model.links[path.steps[2].edge].name, "proxy-a.login");
}

// r[verify migration.stages]
// r[verify migration.diff]
// r[verify migration.visibility]
#[gpui::test]
fn checkpoint_review_preserves_live_edits_and_history(cx: &mut TestAppContext) {
    let p = Project::open(STUDY).unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(p, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    let before = view.update(cx, |v, _| {
        v.edit(|l| l.toggle("db"));
        v.scene.clone()
    });
    let click = |cx: &mut VisualTestContext, label: &str| {
        let pos = click_target(cx, &format!("review-{label}"));
        cx.simulate_click(pos, Modifiers::default());
        cx.run_until_parked();
    };
    keys(cx, "ctrl-shift-p m i g r a enter");
    view.read_with(cx, |v, _| {
        assert!(
            v.review
                .as_ref()
                .unwrap()
                .frame()
                .0
                .nodes
                .contains_key("bridge")
        )
    });
    click(cx, "Next");
    view.read_with(cx, |v, _| {
        assert!(
            !v.review
                .as_ref()
                .unwrap()
                .frame()
                .1
                .scene
                .boxes
                .contains_key("bridge")
        )
    });
    click(cx, "Previous");
    click(cx, "Compare from here");
    view.read_with(cx, |v, _| {
        let r = v.review.as_ref().unwrap();
        let c = r.comparison.as_ref().unwrap();
        assert_eq!(c.diff.from, "bridge");
        assert_eq!(c.diff.to, "integrated");
        assert_eq!(c.frame.routes.links.len(), 3);
        assert_eq!(c.previous.len(), 1);
        assert!(c.frame.scene.boxes.contains_key("bridge"));
    });
    drag(cx, pt(100., 762.), pt(910., 762.));
    view.read_with(cx, |v, _| {
        let r = v.review.as_ref().unwrap();
        assert_eq!(r.progress(), Some(0.75));
        assert!(!r.endpoint().0.nodes.contains_key("bridge"));
    });
    click(cx, "Show diff");
    view.read_with(cx, |v, _| {
        assert_eq!(v.review.as_ref().unwrap().progress(), None)
    });
    click(cx, "End comparison");
    click(cx, "1    bridge");
    keys(cx, "ctrl-z escape");
    view.read_with(cx, |v, _| {
        assert!(v.review.is_none());
        assert_eq!(v.scene, before);
        assert!(v.project.dirty());
    });
    keys(cx, "ctrl-z");
    view.read_with(cx, |v, _| assert!(!v.project.dirty()));
}

// r[verify migration.checkpoints]
#[gpui::test]
fn record_and_review_from_palette(cx: &mut TestAppContext) {
    let d = tempfile::tempdir().unwrap();
    fs::write(
        d.path().join("main.kdl"),
        "nuanced draft-1\ncomponent a\nlayout view\n",
    )
    .unwrap();
    let project = Project::open(d.path()).unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    keys(
        cx,
        "ctrl-shift-p r e c o r d enter t e s t space o n e enter",
    );
    keys(cx, "ctrl-shift-p a d d space c o m p enter b enter");
    keys(
        cx,
        "ctrl-shift-p r e c o r d enter t e s t space t w o enter",
    );
    keys(cx, "ctrl-shift-p r e v i e w space m i g enter");
    view.read_with(cx, |v, _| {
        let stages = &v.review.as_ref().unwrap().migration.checkpoints;
        assert_eq!(stages.len(), 2);
        assert!(!stages[0].model.nodes.contains_key("b"));
        assert!(stages[1].model.nodes.contains_key("b"));
        assert!(v.project.dirty());
    });
    assert!(
        !Project::open(d.path())
            .unwrap()
            .model
            .nodes
            .contains_key("b")
    );
}

// r[verify component.attributes]
// r[verify component.metadata]
// r[verify desktop.files]
// r[verify component.uuid]
#[gpui::test]
fn find_identical_labels_copy_identity_and_save_owners(cx: &mut TestAppContext) {
    let d = tempfile::tempdir().unwrap();
    fs::write(
        d.path().join("model.kdl"),
        r#"nuanced draft-1
model region {
    component one "Proxy" { attributes app=proxy shard=a }
    component two "Proxy" { attributes app=proxy shard=b channel=database }
    component three "Proxy" { attributes app=other shard=b }
}
"#,
    )
    .unwrap();
    fs::write(
        d.path().join("view.kdl"),
        "nuanced draft-1\nlayout review model=region\n",
    )
    .unwrap();
    let project = Project::open(d.path()).unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    keys(
        cx,
        "ctrl-shift-p f i n d space c o m p enter a p p = p r o x y space s h a r d = b enter",
    );
    let at = view.read_with(cx, |v, _| {
        assert_eq!(v.selected.as_deref(), Some("two"));
        assert!(v.status.contains("channel=database"));
        assert!(!v.project.dirty());
        v.camera.screen(v.scene.boxes["two"].pos + pt(44., 26.))
    });
    keys(cx, "ctrl-shift-p g e n e r a t e space a n d enter");
    let id = view.read_with(cx, |v, _| {
        v.project.model.nodes["two"].persistent_id.clone().unwrap()
    });
    assert!(id.starts_with("inst_"));
    drag(cx, at, at + pt(45., 60.));
    keys(cx, "ctrl-s");
    let p = Project::open(d.path()).unwrap();
    assert_eq!(
        p.model.nodes["two"].persistent_id.as_deref(),
        Some(id.as_str())
    );
    assert!(p.model.nodes["one"].persistent_id.is_none());
    assert!(p.layout.places.contains_key("two"));
    assert!(
        fs::read_to_string(d.path().join("model.kdl"))
            .unwrap()
            .contains("channel=database")
    );
    assert!(
        fs::read_to_string(d.path().join("view.kdl"))
            .unwrap()
            .contains("place two")
    );
}

// r[verify runbook.explore]
// r[verify runbook.history]
#[gpui::test]
fn explore_an_alternate_destination_without_altering_recorded_visits(cx: &mut TestAppContext) {
    let project = Project::open("../../example/operations").unwrap();
    let recorded = project.migration("drain").unwrap().paths.pop().unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    let click = |cx: &mut VisualTestContext, label: &str| {
        let pos = click_target(cx, &format!("review-{label}"));
        cx.simulate_click(pos, Modifiers::default());
        cx.run_until_parked();
    };
    keys(cx, "ctrl-shift-p d r a i n enter");
    click(cx, "Run · rehearsal");
    for _ in 0..3 {
        click(cx, "Next");
    }
    click(cx, "Flow · read-two");
    let verify = |cx: &mut VisualTestContext, position: usize, node: &str| {
        view.read_with(cx, |v, _| {
            let r = v.review.as_ref().unwrap();
            assert_eq!(r.position, position);
            let step = &r.request.as_ref().unwrap().as_ref().unwrap()[0];
            assert_eq!(r.frame().0.links[step.edge].to.node, node);
            assert_eq!(r.migration.paths.last().unwrap(), &recorded);
            assert!(!v.project.dirty());
        });
    };
    verify(cx, 3, "a");
    click(cx, "use-d");
    verify(cx, 3, "a");
    click(cx, "Next");
    verify(cx, 4, "d");
    click(cx, "Run · rehearsal");
    verify(cx, 3, "a");
    click(cx, "Next");
    verify(cx, 4, "a");
    click(cx, "Next");
    verify(cx, 5, "a");
    click(cx, "Next");
    verify(cx, 5, "a");
}

// r[verify migration.promotion]
#[gpui::test]
fn explicit_promotion_and_reopening_the_canonical_review(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    for file in ["cluster.kdl", "drain.kdl"] {
        fs::copy(
            format!("../../example/operations/{file}"),
            dir.path().join(file),
        )
        .unwrap();
    }
    let marker = dir.path().join("canonical.kdl");
    let project = Project::open(dir.path()).unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    let click = |cx: &mut VisualTestContext, label: &str| {
        let pos = click_target(cx, &format!("review-{label}"));
        cx.simulate_click(pos, Modifiers::default());
        cx.run_until_parked();
    };
    keys(cx, "ctrl-shift-p d r a i n enter");
    click(cx, "5    retired");
    assert!(!marker.exists());
    click(cx, "Make canonical…");
    click(cx, "Cancel");
    assert!(!marker.exists());
    click(cx, "Make canonical…");
    click(cx, "Update reference");
    assert_eq!(
        Project::open(dir.path()).unwrap().canonical(),
        Some(("drain", "retired"))
    );
    click(cx, "Close");
    keys(cx, "ctrl-shift-p c a n o n i c a l enter");
    view.read_with(cx, |v, _| {
        let r = v.review.as_ref().unwrap();
        assert_eq!(r.migration.checkpoints[r.current].key, "retired");
        assert!(!r.frame().0.nodes.contains_key("a"));
        assert!(v.project.model.nodes.contains_key("a"));
    });
    click(cx, "Use working model instead");
    click(cx, "Update reference");
    assert!(Project::open(dir.path()).unwrap().canonical().is_none());
}

#[gpui::test]
fn change_and_remove_an_instance_attribute_from_commands(cx: &mut TestAppContext) {
    let p = Project::open(STUDY).unwrap();
    let (v, cx) = cx.add_window_view(|w, cx| Editor::new(p, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    v.update(cx, |v, _| v.selected = Some("proxy-b".into()));
    keys(
        cx,
        "ctrl-shift-p s e t space a t t r enter s h a r d = g r e e n enter",
    );
    v.read_with(cx, |v, _| {
        assert_eq!(
            v.project.model.nodes["proxy-b"].attributes["shard"],
            "green"
        )
    });
    keys(
        cx,
        "ctrl-shift-p r e m o v e space a t t r enter s h a r d enter",
    );
    v.read_with(cx, |v, _| {
        assert!(
            !v.project.model.nodes["proxy-b"]
                .attributes
                .contains_key("shard")
        )
    });
    keys(cx, "ctrl-z ctrl-z");
    v.read_with(cx, |v, _| {
        assert_eq!(v.project.model.nodes["proxy-b"].attributes["shard"], "b")
    });
}

// r[verify model.edit]
#[gpui::test]
fn drag_ports_in_either_direction_then_name_or_cancel(cx: &mut TestAppContext) {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("model.kdl"),"nuanced draft-1\ncomponent source { out emit }\ncomponent sink { in accept }\nlayout diagram\n").unwrap();
    let project = Project::open(d.path()).unwrap();
    let (v, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    keys(cx, "ctrl-shift-p f i t enter");
    let (a, b) = v.read_with(cx, |v, _| {
        let port = |node: &str, name: &str, output| {
            v.camera.screen(v.scene.anchor(
                &v.project.model,
                &nuanced_core::Port {
                    node: node.into(),
                    name: name.into(),
                    output,
                },
            ))
        };
        (port("source", "emit", true), port("sink", "accept", false))
    });
    drag(cx, a, b);
    v.read_with(cx, |v, _| {
        assert!(v.palette.is_some());
        assert!(!v.project.dirty())
    });
    keys(cx, "escape");
    drag(cx, a, a + pt(50., -25.));
    v.read_with(cx, |v, _| {
        assert!(v.palette.is_none());
        assert!(!v.project.dirty())
    });
    drag(cx, b, a);
    keys(cx, "s o u r c e enter");
    v.read_with(cx, |v, _| {
        assert!(v.palette.is_some());
        assert!(!v.project.dirty())
    });
    keys(
        cx,
        "backspace backspace backspace backspace backspace backspace s e n d enter",
    );
    v.read_with(cx, |v, _| {
        let link = &v.project.model.links[0];
        assert_eq!(link.name, "send");
        assert_eq!(link.from.node, "source");
        assert_eq!(link.to.node, "sink");
        assert_eq!(v.project.history_len(HistoryDirection::Undo), 1);
    });
    keys(cx, "ctrl-s ctrl-z");
    assert_eq!(Project::open(d.path()).unwrap().model.links.len(), 1);
    v.read_with(cx, |v, _| assert!(v.project.model.links.is_empty()));
}

// r[verify model.reconnect]
// r[verify model.remove]
#[gpui::test]
fn change_destination_then_diagnose_a_broken_request(cx: &mut TestAppContext) {
    let p = Project::open(STUDY).unwrap();
    let (v, cx) = cx.add_window_view(|w, cx| Editor::new(p, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    v.update(cx, |v, _| v.selected = Some("proxy-a".into()));
    keys(
        cx,
        "ctrl-shift-p d e s t i n a t i o n space s e s s i o n enter d b . d i r e c t enter",
    );
    v.read_with(cx, |v, _| {
        assert_eq!(v.project.flow_issues().len(), 1);
        assert!(v.status.contains("pooled"), "{}", v.status);
    });
    keys(cx, "ctrl-shift-p c h e c k space a l l space r e q enter");
    v.read_with(cx, |v, _| assert!(v.palette.is_some()));
    keys(cx, "escape ctrl-z");
    v.read_with(cx, |v, _| assert!(v.project.flow_issues().is_empty()));
    keys(
        cx,
        "ctrl-shift-p d i s c o n n e c t space s e s s i o n enter",
    );
    v.read_with(cx, |v, _| {
        assert!(v.project.flow("pooled").is_err(), "{}", v.status)
    });
    keys(cx, "ctrl-z");
    v.read_with(cx, |v, _| assert!(!v.project.dirty()));
}

// r[verify workspace.documents]
#[gpui::test]
fn duplicate_and_switch_back_keeps_the_original_dirty(cx: &mut TestAppContext) {
    let d = tempfile::tempdir().unwrap();
    fs::write(
        d.path().join("base.kdl"),
        "nuanced draft-1\ncomponent node\nlayout original\n",
    )
    .unwrap();
    let p = Project::open(d.path()).unwrap();
    let (v, cx) = cx.add_window_view(|w, cx| Editor::new(p, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    let camera = v.update(cx, |v, _| {
        v.edit(|l| {
            l.places.insert("node".into(), pt(100., 150.));
        });
        v.camera.origin = pt(32., 64.);
        v.camera
    });
    keys(cx, "ctrl-shift-p d u p l i c a t e enter s t u d y enter");
    v.read_with(cx, |v, _| {
        assert_eq!(v.project.name, "study");
        assert_eq!(v.camera.origin, camera.origin);
        assert!(v.project.is_dirty("study"));
        assert!(v.project.is_dirty("original"));
    });
    keys(cx, "ctrl-s ctrl-shift-p g o space b a c k enter");
    v.read_with(cx, |v, _| {
        assert_eq!(v.project.name, "original");
        assert!(v.project.is_dirty("original"));
        assert!(!v.project.is_dirty("study"));
    });
    keys(cx, "ctrl-z");
    let mut reloaded = Project::open(d.path()).unwrap();
    reloaded.switch("study").unwrap();
    assert_eq!(reloaded.layout.places["node"], pt(100., 150.));
}

// r[verify model.extract]
#[gpui::test]
fn extract_a_leaf_then_open_its_template_tab(cx: &mut TestAppContext) {
    let p = Project::open("../../example/reactive").unwrap();
    let (v, cx) = cx.add_window_view(|w, cx| Editor::new(p, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    v.update(cx, |v, _| v.selected = Some("db".into()));
    keys(cx, "ctrl-shift-p e x t r a c t enter s t o r e enter");
    v.read_with(cx, |v, _| {
        assert_eq!(
            v.project.model.nodes["db"].template.as_deref(),
            Some("store")
        )
    });
    keys(
        cx,
        "ctrl-shift-p e d i t space t e m p l a t e space s t o r e enter",
    );
    v.read_with(cx, |v, _| assert_eq!(v.project.name, "@store"));
    keys(cx, "ctrl-shift-p g o space b a c k enter ctrl-z");
    v.read_with(cx, |v, _| {
        assert!(!v.project.dirty());
        assert!(!v.tabs.iter().any(|name| name == "@store"));
    });
}

// r[verify layout.visibility]
// r[verify view.expand.multiple]
#[gpui::test]
fn layers_reveal_and_hide_nested_items_during_flow_review(cx: &mut TestAppContext) {
    let p = Project::open(STUDY).unwrap();
    let (v, cx) = cx.add_window_view(|w, cx| Editor::new(p, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    keys(
        cx,
        "ctrl-shift-p f o l l o w space f l o w space p o o l enter ctrl-shift-p l a y e r s enter",
    );
    let click = |cx: &mut VisualTestContext, label: &str| {
        let pos = click_target(cx, label);
        cx.simulate_click(pos, Modifiers::default());
        cx.run_until_parked();
    };
    click(cx, "locate-proxy-a.connector");
    v.read_with(cx, |v, _| {
        assert_eq!(v.selected.as_deref(), Some("proxy-a.connector"))
    });
    click(cx, "visible-proxy-a.connector");
    v.read_with(cx, |v, _| assert!(!v.scene.boxes.contains_key(ID)));
    click(cx, "visible-proxy-a.connector");
    click(cx, "expand-proxy-a");
    v.read_with(cx, |v, _| {
        assert!(v.project.layout.expanded.contains("db"));
        assert!(!v.project.layout.expanded.contains("proxy-a"));
    });
    keys(cx, "ctrl-z ctrl-z ctrl-z");
    click(cx, "layers-Connections");
    click(cx, "link-proxy-a.tunnel");
    v.read_with(cx, |v, _| {
        assert_eq!(v.project.layout.hidden_links.len(), 1)
    });
    keys(cx, "ctrl-z");
    click(cx, "layers-Back to flow");
    v.read_with(cx, |v, _| {
        assert!(v.layers.is_none() && v.reader.is_some());
        assert!(!v.project.dirty());
    });
}

// r[verify migration.run]
#[gpui::test]
fn start_a_run_and_inspect_the_bound_destinations(cx: &mut TestAppContext) {
    let d = tempfile::tempdir().unwrap();
    for file in ["cluster.kdl", "handoff.kdl"] {
        fs::copy(
            format!("../../example/operations/{file}"),
            d.path().join(file),
        )
        .unwrap();
    }
    let p = Project::open(d.path()).unwrap();
    let (v, cx) = cx.add_window_view(|w, cx| Editor::new(p, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    keys(
        cx,
        "ctrl-shift-p s t a r t space r u n enter d e m o space b space d enter",
    );
    v.read_with(cx, |v, _| {
        let r = v.review.as_ref().unwrap();
        assert_eq!(r.name, "demo");
        assert_eq!(r.frame().0.links[0].to.node, "b");
    });
    let target = click_target(cx, "review-Next");
    cx.simulate_click(target, Modifiers::default());
    v.read_with(cx, |v, _| {
        assert_eq!(v.review.as_ref().unwrap().frame().0.links[0].to.node, "d")
    });
    assert!(d.path().join("migration-demo.kdl").exists());
    keys(
        cx,
        "escape ctrl-shift-p r e c o r d space v i s i t enter a c t u a l space d r a i n e d space r e t r y enter",
    );
    v.read_with(cx, |v, _| {
        let r = v.review.as_ref().unwrap();
        assert_eq!(r.migration.paths[r.path].key, "actual");
        assert_eq!(r.migration.paths[r.path].visits[0].outcome, "retry");
        assert_eq!(r.frame().0.links[0].to.node, "d");
    });
}

// r[verify integrations.flags.live]
// r[verify integrations.flags.mapping]
// r[verify integrations.flags.allocation]
#[gpui::test]
fn changing_allocation_snapshot_repaints_without_moving_routes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("live.flags");
    fs::write(&file, "flag handler new=1 old=99\n").unwrap();
    let project = Project::open("../../example/rollout").unwrap();
    let (v, cx) = cx.add_window_view(|w, cx| {
        let mut v = Editor::new(project, w, cx);
        v.review_action(review::Command::Open(0), w);
        v.review_action(review::Command::Next, w);
        allocations::watch(file.clone(), cx);
        v
    });
    cx.run_until_parked();
    let scene = v.read_with(cx, |v, _| {
        assert_eq!(
            v.allocation_labels().unwrap()["canary"],
            "1% of eligible requests"
        );
        v.review.as_ref().unwrap().frame().1.scene.clone()
    });
    for (value, expected) in [
        (
            "flag handler new=35 old=65",
            Some("35% of eligible requests"),
        ),
        ("flag handler old=10", None),
        (
            "flag handler old=0 new=100",
            Some("100% of eligible requests"),
        ),
    ] {
        fs::write(&file, value).unwrap();
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(1100));
        cx.run_until_parked();
        v.read_with(cx, |v, _| {
            let labels = v.allocation_labels();
            if let Some(share) = expected {
                assert_eq!(labels.unwrap()["canary"], share)
            } else {
                assert!(labels.is_err());
            }
            assert_eq!(v.review.as_ref().unwrap().frame().1.scene, scene);
            assert!(!v.project.dirty());
        });
    }
}

// r[verify model.extract.layout]
#[gpui::test]
fn extract_preserves_canvas_and_moves_placement_into_template_tab(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(
        dir.path().join("model.kdl"),
        r#"nuanced draft-1
component proxy {
    component auth { out accepted }
    component pool { in open }
    edge forward auth.accepted pool.open
}
layout review {
    expand proxy
    place proxy 140 100
    place proxy.auth 24 68
    place proxy.pool 270 68
}
"#,
    )
    .unwrap();
    let project = Project::open(dir.path()).unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    let before = view.update(cx, |v, _| {
        v.selected = Some("proxy".into());
        v.scene.boxes.clone()
    });
    keys(cx, "ctrl-shift-p e x t r a c t enter g a t e enter");
    view.read_with(cx, |v, _| {
        assert_eq!(v.scene.boxes, before);
        assert_eq!(v.project.layout.places.len(), 1);
        assert!(v.project.layout.expanded.contains("proxy"));
    });
    keys(
        cx,
        "ctrl-s ctrl-shift-p e d i t space t e m p l a t e space g a t e enter",
    );
    view.read_with(cx, |v, _| {
        assert_eq!(v.project.name, "@gate");
        assert_eq!(v.project.layout.places["auth"], pt(24., 68.));
        assert_eq!(v.project.layout.places["pool"], pt(270., 68.));
    });
    keys(cx, "ctrl-shift-p g o space b a c k enter ctrl-z");
    view.read_with(cx, |v, _| {
        assert_eq!(v.scene.boxes, before);
        assert_eq!(v.project.layout.places.len(), 3);
        assert!(v.project.model.nodes["proxy"].template.is_none());
    });
}

// r[verify creation.place]
// r[verify creation.library]
#[gpui::test]
fn library_drop(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let project = Project::create(dir.path()).unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    cx.run_until_parked();
    let start = xy(click_target(cx, "library-client"));
    drag(cx, start, pt(240., 300.));
    view.read_with(cx, |v, _| {
        let at = v
            .camera
            .screen(v.project.layout.places["client"] + pt(82., 32.));
        assert!((at.x - 240.).abs() < 1. && (at.y - 300.).abs() < 1.);
    });
    cx.simulate_event(MouseDownEvent {
        position: pixel(pt(240., 300.)),
        button: MouseButton::Left,
        click_count: 2,
        ..Default::default()
    });
    cx.simulate_mouse_up(
        pixel(pt(240., 300.)),
        MouseButton::Left,
        Modifiers::default(),
    );
    keys(cx, "s h o p enter");
    view.read_with(cx, |v, _| {
        assert_eq!(v.project.model.nodes["client"].label, "shop")
    });
    let tab = click_target(cx, "source-Built-in");
    cx.simulate_click(tab, Modifiers::default());
    cx.run_until_parked();
    let start = xy(click_target(cx, "library-http-service"));
    drag(cx, start, pt(620., 300.));
    view.read_with(cx, |v, _| {
        assert!(
            v.project.model.nodes.contains_key("http-service.router"),
            "{}",
            v.status
        )
    });
    keys(cx, "ctrl-z");
    view.read_with(cx, |v, _| {
        assert!(!v.project.model.nodes.contains_key("http-service"));
        assert!(v.project.model.nodes.contains_key("client"));
    });
}

fn created_project(root: &std::path::Path) -> anyhow::Result<Project> {
    let mut p = Project::create(root)?;
    let library = nuanced_kdl::Library::builtin()?;
    p.insert_at(
        ModelEdit::Primitive {
            key: "web".into(),
            kind: "browser".into(),
        },
        pt(0., 110.),
        None,
    )?;
    for (key, name, x) in [
        ("api", "http-service", 260.),
        ("orders", "pooled-postgres", 570.),
    ] {
        p.insert_at(
            ModelEdit::Add {
                key: key.into(),
                template: Some(name.into()),
            },
            pt(x, 110.),
            Some(&library),
        )?;
    }
    for (key, from, to) in [
        ("request", "web.http", "api.http"),
        ("query", "api.query", "orders.sql"),
    ] {
        p.edit_model(ModelEdit::Connect {
            key: key.into(),
            from: from.into(),
            to: to.into(),
        })?;
    }
    Ok(p)
}

// r[verify creation.presentation]
#[test]
fn slide_export() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let p = created_project(dir.path())?;
    let mut options = export::Options {
        transparent: true,
        dark: true,
        ..Default::default()
    };
    assert!(options.set_size("4097x100").is_err());
    options.set_size("1920x1080")?;
    let file = dir.path().join("slide.svg");
    export::headless(&p, &file, None, options)?;
    let doc = fs::read_to_string(file)?;
    assert!(doc.contains("stroke-linejoin=\"round\"") && doc.contains("#283f58"));
    let png = image::load_from_memory(&export::png(&doc)?)?.into_rgba8();
    assert_eq!(png.dimensions(), (1920, 1080));
    assert_eq!(png.get_pixel(0, 0)[3], 0);
    assert!(png.pixels().any(|p| p[3] == 255));
    Ok(())
}

// r[verify creation.ports]
// r[verify creation.context]
#[gpui::test]
fn named_handles_and_context_actions(cx: &mut TestAppContext) {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("model.kdl"),"nuanced draft-1\ncomponent client { out web rpc }\ncomponent api { in get post }\nlayout diagram\n").unwrap();
    let (v, cx) = cx.add_window_view(|w, cx| Editor::new(Project::open(d.path()).unwrap(), w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    keys(cx, "ctrl-shift-p f i t enter");
    let (a, b, body) = v.read_with(cx, |v, _| {
        let l = v.scene.boxes["client"];
        let r = v.scene.boxes["api"];
        (
            v.camera.screen(l.pos + pt(l.size.x, l.size.y * 0.5)),
            v.camera.screen(r.pos + pt(0., r.size.y * 0.5)),
            v.camera.screen(l.pos + l.size * 0.5),
        )
    });
    let click = |cx: &mut VisualTestContext, label: &str| {
        let p = click_target(cx, &format!("popup-{label}"));
        cx.simulate_click(p, Modifiers::default());
        cx.run_until_parked();
    };
    drag(cx, a, b);
    click(cx, "post");
    keys(cx, "escape");
    v.read_with(cx, |v, _| {
        assert!(v.palette.is_none());
        assert!(!v.project.dirty());
    });
    drag(cx, b, a);
    click(cx, "post");
    click(cx, "rpc");
    keys(cx, "enter");
    v.read_with(cx, |v, _| {
        let e = &v.project.model.links[0];
        assert_eq!(e.name, "client-rpc-to-api-post");
        assert_eq!((&*e.from.name, &*e.to.name), ("rpc", "post"));
    });
    keys(cx, "ctrl-z");
    let right = |cx: &mut VisualTestContext, p: XY| {
        cx.simulate_mouse_down(pixel(p), MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(pixel(p), MouseButton::Right, Modifiers::default());
        cx.run_until_parked();
    };
    // Returning to the starting point still counts as a pan.
    cx.simulate_mouse_down(pixel(body), MouseButton::Right, Modifiers::default());
    cx.simulate_mouse_move(
        pixel(body + pt(25., 0.)),
        MouseButton::Right,
        Modifiers::default(),
    );
    cx.simulate_mouse_up(pixel(body), MouseButton::Right, Modifiers::default());
    v.read_with(cx, |v, _| assert!(v.palette.is_none()));
    right(cx, body);
    click(cx, "Rename");
    keys(cx, "enter");
    v.read_with(cx, |v, _| assert!(!v.project.dirty()));
    right(cx, body);
    click(cx, "Add input port");
    keys(cx, "enter");
    v.read_with(cx, |v, _| {
        assert_eq!(v.project.model.nodes["client"].inputs, ["request"])
    });
    right(cx, body);
    click(cx, "Add output port");
    keys(cx, "enter");
    right(cx, body);
    click(cx, "Add output port");
    keys(cx, "enter");
    v.read_with(cx, |v, _| {
        assert_eq!(
            v.project.model.nodes["client"].outputs,
            ["web", "rpc", "response", "response-2"]
        )
    });
    right(cx, body);
    click(cx, "Rename");
    keys(cx, "s h o p enter");
    v.read_with(cx, |v, _| {
        assert_eq!(v.project.model.nodes["client"].label, "shop")
    });
    right(cx, pt(1260., 720.));
    click(cx, "Open component library");
    v.read_with(cx, |v, _| assert!(v.library.open));
}

// r[verify creation.naming]
#[gpui::test]
fn cursor_naming(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("system.kdl"),"nuanced draft-1\ncomponent web { out http }\ncomponent api { in request }\ncomponent web-to-api\nlayout overview\n").unwrap();
    let (v, cx) =
        cx.add_window_view(|w, cx| Editor::new(Project::open(dir.path()).unwrap(), w, cx));
    cx.simulate_resize(size(px(1280.), px(780.)));
    keys(cx, "ctrl-shift-p f i t enter");
    let (a, b) = v.read_with(cx, |v, _| {
        let l = v.scene.boxes["web"];
        let r = v.scene.boxes["api"];
        (
            v.camera.screen(l.pos + pt(l.size.x, l.size.y * 0.5)),
            v.camera.screen(r.pos + pt(0., r.size.y * 0.5)),
        )
    });
    drag(cx, a, b);
    let field = xy(click_target(cx, "naming-input"));
    assert!(
        (field.x - b.x).abs() < 300. && (field.y - b.y).abs() < 110.,
        "{field:?} vs {b:?}"
    );
    keys(cx, "enter");
    v.read_with(cx, |v, _| {
        assert_eq!(v.project.model.links[0].name, "web-to-api-2")
    });
    keys(cx, "ctrl-z");
    drag(cx, b, a);
    keys(cx, "a backspace enter");
    v.read_with(cx, |v, _| {
        assert!(v.palette.is_some());
        assert!(!v.project.dirty());
    });
    keys(cx, "g e t enter");
    v.read_with(cx, |v, _| assert_eq!(v.project.model.links[0].name, "get"));
    keys(cx, "ctrl-z");
    let corner = pt(1277., 777.);
    cx.simulate_mouse_move(pixel(corner), None, Modifiers::default());
    keys(cx, "ctrl-shift-p d u p l i c a t e enter");
    cx.run_until_parked();
    let field = xy(click_target(cx, "naming-input"));
    assert!(
        field.x > 920. && field.x < 1280. && field.y > 590. && field.y < 780.,
        "{field:?}"
    );
    keys(cx, "enter");
    v.read_with(cx, |v, _| assert_eq!(v.project.name, "overview-copy"));
}
