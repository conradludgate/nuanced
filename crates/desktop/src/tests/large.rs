//! Headless GPUI CPU probe. Includes editor updates and drawing command
//! generation. No GPU readback or display synchronisation inside the timer.
use super::*;
use std::{fmt::Write, time::Instant};

fn fixture(unrelated: usize) -> anyhow::Result<tempfile::TempDir> {
    let dir = tempfile::tempdir()?;
    let mut model = String::from("nuanced draft-1\ntemplate lane {\n");
    for i in 0..40 {
        writeln!(
            model,
            "    component s{i} \"Stage {i}\" {{ in request; out forward }}"
        )?;
        if i > 0 {
            writeln!(model, "    edge e{i} s{}.forward s{i}.request", i - 1)?;
        }
    }
    model.push_str("}\nmodel system {\n");
    let mut layout = String::from("nuanced draft-1\nlayout load model=system {\n");
    for i in 0..50 {
        writeln!(model, "    component lane{i} template=lane")?;
        writeln!(layout, "    expand lane{i}")?;
    }
    model.push_str("}\n");
    layout.push_str("}\n");
    fs::write(dir.path().join("model.kdl"), model)?;
    fs::write(dir.path().join("layout.kdl"), layout)?;
    // A small declaration expands to 25 lanes and 1,000 leaf components.
    // Keep all these graphs in the workspace, outside the active view.
    for i in 0..unrelated {
        let mut text = format!("nuanced draft-1\nmodel team{i} {{\n");
        for lane in 0..25 {
            writeln!(text, "    component lane{lane} template=lane")?;
        }
        writeln!(text, "}}\nlayout team{i} model=team{i}")?;
        fs::write(dir.path().join(format!("team{i}.kdl")), text)?;
    }
    Ok(dir)
}

#[test]
#[ignore = "requires a headless GPUI renderer and fonts"]
fn large_canvas() -> anyhow::Result<()> {
    let unrelated = std::env::var("NUANCED_SCALE_MODELS").map_or(Ok(0), |s| s.parse::<usize>())?;
    let dir = fixture(unrelated)?;
    let mut cx = HeadlessAppContext::with_platform(
        gpui_platform::current_platform(true).text_system(),
        std::sync::Arc::new(()),
        gpui_platform::current_headless_renderer,
    );
    let start = Instant::now();
    let mut project = Project::open(dir.path())?;
    eprintln!(
        "Open {} additional instances in {unrelated} other models: {:?}",
        unrelated * 1025,
        start.elapsed()
    );
    if unrelated > 0 {
        assert_eq!(project.names().len(), unrelated + 2);
        project.switch(&format!("team{}", unrelated - 1))?;
        assert_eq!(project.model.nodes.len(), 1026);
        project.switch("load")?;
        for i in 0..3 {
            project.edit_layout(|l| {
                l.places.insert("lane0".into(), pt(i as f32, 80.));
            })?;
            let start = Instant::now();
            project.save()?;
            eprintln!("Layout save {}: {:?}", i + 1, start.elapsed());
        }
        for _ in 0..3 {
            project.step_history(nuanced_core::Direction::Undo)?;
        }
        project.save()?;
    }
    let win = cx.open_window(size(px(1280.), px(780.)), |w, cx| {
        cx.new(|cx| Editor::new(project, w, cx))
    })?;
    cx.run_until_parked();
    cx.simulate_window_scale_factor_change(win.into(), 1.);
    let camera = Camera {
        origin: pt(8., 64.),
        scale: 0.3,
    };
    let id = "lane1.s3";
    let base = win.update(&mut cx, |v, _, _| {
        let visible = v
            .scene
            .boxes
            .values()
            .filter(|r| {
                let start = camera.screen(r.pos);
                start.x < 1280. && start.y < 744.
            })
            .count();
        assert!(visible > 200);
        eprintln!(
            "{} of {} boxes on screen, {} total links",
            visible,
            v.scene.order.len(),
            v.scene.links.len()
        );
        v.scene.clone()
    })?;
    for task in ["pan", "zoom", "drag"] {
        win.update(&mut cx, |v, _, _| {
            v.camera = camera;
            if task == "drag" {
                let start = base.boxes[id].pos;
                v.before_drag = Some(base.clone());
                v.gesture = Some(Gesture::Move {
                    id: id.into(),
                    at: camera.screen(start),
                    start,
                });
            }
        })?;
        let mut samples = vec![];
        for i in 0..26 {
            let start = Instant::now();
            win.update(&mut cx, |v, _, cx| {
                match task {
                    "drag" => v.motion(camera.screen(base.boxes[id].pos + pt(0., i as f32))),
                    "zoom" => v
                        .camera
                        .zoom(pt(640., 390.), if i % 2 == 0 { 1.02 } else { 1. / 1.02 }),
                    _ => v.camera.origin.x -= 1.,
                }
                cx.notify();
            })?;
            cx.update_window(win.into(), |_, w, cx| w.draw(cx).clear(cx))?;
            if i >= 5 {
                samples.push(start.elapsed().as_secs_f64() * 1000.);
            }
        }
        if task == "pan" {
            let out = std::path::Path::new("../../target/frames");
            fs::create_dir_all(out)?;
            cx.capture_screenshot(win.into())?
                .save(out.join("overview.png"))?;
        }
        samples.sort_by(f64::total_cmp);
        eprintln!(
            "{task}: p50 {:.2} ms p95 {:.2} ms",
            samples[10], samples[19]
        );
        win.update(&mut cx, |v, _, _| {
            assert!(!v.project.dirty());
            if task == "drag" {
                assert!((v.scene.boxes[id].pos.y - base.boxes[id].pos.y - 25.).abs() < 0.01);
            } else {
                assert_eq!(v.scene, base);
            }
        })?;
    }
    Ok(())
}

// r[verify view.zoom.detail]
#[gpui::test]
fn zoom_restores_port_handles_without_layout_changes(cx: &mut TestAppContext) {
    let project = Project::open("../../example/reactive").unwrap();
    let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
    view.update(cx, |v, _| {
        v.inspect = true;
        let m = &v.project.model;
        let e = m.links.iter().find(|e| e.name == "direct").unwrap();
        let anchor = v.scene.anchor(m, &e.to);
        let scene = v.scene.clone();
        v.camera.zoom(pt(640., 390.), 0.01);
        assert!(!paint::show_ports(v.camera.scale));
        assert!(!v.inspect_click(anchor, false));
        assert!(v.gesture.is_none());
        v.camera.zoom(pt(640., 390.), 10.);
        assert!(paint::show_ports(v.camera.scale));
        assert!(v.inspect_click(anchor, false));
        assert!(matches!(v.gesture, Some(Gesture::Anchor(..))));
        assert_eq!(v.scene, scene);
        assert!(!v.project.dirty());
    });
}
