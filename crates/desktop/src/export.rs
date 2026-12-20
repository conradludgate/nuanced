//! Standalone diagram documents. Geometry comes from the same resolved
//! scene as the editor, with no UI controls or external resources.
use super::*;
use anyhow::{Context as _, Result, ensure};
use nuanced_core::{Model, Port, Routes};
use resvg::{tiny_skia, usvg};
use std::{fmt::Write as _, io::Write as _, path::Path};

fn escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '&' => out.push_str("&amp;"),
            '\u{0}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}' => out.push(' '),
            _ => out.push(c),
        }
    }
    out
}

fn text(svg: &mut String, at: XY, label: &str, width: f32, size: f32, ink: u32) {
    if width < 14. || label.is_empty() {
        return;
    }
    let weight = if size > 12. { 600 } else { 400 };
    let unit = if weight == 600 { 0.68 } else { 0.59 };
    let count = label.chars().count();
    let size = size.min((width / (unit * count as f32)).max(10.));
    let limit = (width / (size * unit)) as usize;
    let label = if count > limit + 1 {
        format!(
            "{}…",
            label
                .chars()
                .take(limit.saturating_sub(2))
                .collect::<String>()
        )
    } else {
        label.into()
    };
    writeln!(svg,r##"<text x="{}" y="{}" fill="#{ink:06x}" font-weight="{weight}" font-size="{size}">{}</text>"##,at.x,at.y,escape(&label)).unwrap();
}

mod live;
pub use live::serve;

// r[impl creation.presentation]
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub size: Option<(u32, u32)>,
    pub dark: bool,
    pub transparent: bool,
}
impl Options {
    pub fn set_size(&mut self, value: &str) -> Result<()> {
        let (x, y) = value
            .split_once(['x', '×'])
            .context("Expected WIDTHxHEIGHT")?;
        let (x, y) = (x.parse()?, y.parse()?);
        ensure!(
            (1..=4096).contains(&x) && (1..=4096).contains(&y),
            "Each side must be 1–4096 pixels"
        );
        self.size = Some((x, y));
        Ok(())
    }
}

#[derive(Default)]
struct Highlights<'a> {
    options: Options,
    reader: Option<&'a flows::Reader>,
    editor: Option<&'a Editor>,
    review: Option<&'a review::Review>,
}

fn svg(model: &Model, scene: &Scene, routes: &Routes, highlights: Highlights<'_>) -> String {
    let Highlights {
        reader,
        editor,
        review,
        options,
    } = highlights;
    let comparison = review.and_then(|r| r.comparison.as_ref());
    let bounds = routes.bounds;
    let mut origin = bounds.pos - pt(28., 28.);
    let mut w = (bounds.size.x + 56.).ceil();
    let mut h = (bounds.size.y + 56.).ceil();
    let (width, height) = options.size.unwrap_or((w as u32, h as u32));
    if options.size.is_some() {
        let scale = (w / width as f32).max(h / height as f32);
        let framed = pt(width as f32, height as f32) * scale;
        origin = origin - (framed - pt(w, h)) * 0.5;
        w = framed.x;
        h = framed.y;
    }
    let mut doc = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="{} {} {w} {h}" font-family="DejaVu Sans, sans-serif">
"##,
        origin.x, origin.y
    );
    if !options.transparent {
        let page = if options.dark { "101c2b" } else { "f5f7fa" };
        writeln!(
            doc,
            r##"<rect x="{}" y="{}" width="{w}" height="{h}" fill="#{page}"/>"##,
            origin.x, origin.y
        )
        .unwrap();
    }
    for id in &scene.order {
        let node = &model.nodes[id];
        let r = scene.boxes[id];
        let dim = reader.is_some_and(|r| r.dim(id));
        let open = node.children.iter().any(|k| scene.boxes.contains_key(k));
        let bg = if options.dark {
            if dim {
                "1b2b3d"
            } else if open {
                "20344a"
            } else {
                "283f58"
            }
        } else if dim {
            "eff3f7"
        } else if open {
            "e7eef7"
        } else {
            "ffffff"
        };
        let key = id.rsplit('.').next().unwrap();
        let mut key_label = key.to_owned();
        let mut fill = bg.to_owned();
        if let Some(kind) = comparison.and_then(|c| c.diff.nodes.get(id)) {
            let (mark, _, color) = review::style(Some(*kind));
            key_label = format!("{mark} {key}");
            fill = format!("{color:06x}");
        }
        let dark = options.dark && fill == bg;
        let ink = if dim {
            0x8a9bae
        } else if dark {
            0xf4f8ff
        } else {
            0x15273b
        };
        writeln!(doc,r##"<g data-component="{}"><title>{}</title><rect x="{}" y="{}" width="{}" height="{}" rx="10" fill="#{fill}" stroke="#a4b6ca"/>"##,escape(id),escape(&node.label),r.pos.x,r.pos.y,r.size.x,r.size.y).unwrap();
        let offset = if let Some(shape) = &node.shape {
            symbol::get(shape).svg(
                &mut doc,
                r.pos + pt(10., if open { 12. } else { 20. }),
                dim || dark,
            );
            30.
        } else {
            0.
        };
        text(
            &mut doc,
            r.pos + pt(12. + offset, 19.),
            &key_label,
            r.size.x - 24. - offset,
            11.,
            if dark { 0xb4cae2 } else { 0x586b83 },
        );
        let width = r.size.x - 24. - offset;
        let split = node
            .label
            .match_indices(' ')
            .min_by_key(|(offset, _)| offset.abs_diff(node.label.len() / 2));
        if !open
            && node.label.chars().count() as f32 * 8.7 > width
            && let Some((i, _)) = split
        {
            text(
                &mut doc,
                r.pos + pt(12. + offset, 36.),
                &node.label[..i],
                width,
                13.,
                ink,
            );
            text(
                &mut doc,
                r.pos + pt(12. + offset, 51.),
                &node.label[i + 1..],
                width,
                13.,
                ink,
            );
        } else {
            text(
                &mut doc,
                r.pos + pt(12. + offset, 40.),
                &node.label,
                width,
                14.,
                ink,
            );
        }
        doc.push_str("</g>\n");
    }
    for link in &routes.links {
        use paint::Segment::*;
        let edge = &model.links[link.index];
        let name = if matches!(edge.from.name.as_str(), "direct" | "pooled") {
            &edge.from.name
        } else {
            &edge.to.name
        };
        let color = if let Some(c) = comparison {
            let change = if c.previous.contains(&link.index) {
                Some(nuanced_core::migration::Change::Removed)
            } else {
                c.diff.links.get(&edge.id()).copied()
            };
            review::style(change).1
        } else if let Some(included) = review.and_then(|r| r.request_link(link.index)) {
            if included { 0x007d72 } else { 0xbfcbd8 }
        } else if let Some(color) = editor.and_then(|e| e.sketch_color(link.index)) {
            color
        } else {
            reader.map_or_else(|| paint::tint(name), |r| r.color(link.index))
        };
        // Lift the link and its label together on a dark surface.
        let color = if options.dark {
            let half = (color >> 1) & 0x7f7f7f;
            half + 0x808080
        } else {
            color
        };
        let points = &link.points;
        if points.len() < 2 {
            continue;
        }
        let a = points[0];
        let end = *points.last().unwrap();
        write!(doc,r##"<g stroke="#{color:06x}" stroke-width="2" fill="none"><title>{} · {}.{} → {}.{}</title><path d="M{} {}"##,escape(&edge.name),escape(&edge.from.node),escape(&edge.from.name),escape(&edge.to.node),escape(&edge.to.name),a.x,a.y).unwrap();
        paint::segments(points, link.smooth, link.branch, |segment| {
            match segment {
                Line(p) => write!(doc, " L{} {}", p.x, p.y),
                Quad(q, p) => write!(doc, " Q{} {} {} {}", q.x, q.y, p.x, p.y),
                Cubic(q, r, p) => write!(doc, " C{} {} {} {} {} {}", q.x, q.y, r.x, r.y, p.x, p.y),
            }
            .unwrap()
        });
        doc.push_str("\"/>");
        if !scene.boundary(&edge.to) {
            write!(
                doc,
                r#"<path d="M{} {} l-7 -5 m7 5 l-7 5"/>"#,
                end.x - 4.,
                end.y
            )
            .unwrap();
        }
        if link.branch {
            write!(
                doc,
                r##"<circle cx="{}" cy="{}" r="2" fill="#{color:06x}"/>"##,
                points[1].x, points[1].y
            )
            .unwrap();
        }
        doc.push_str("</g>\n");
        if edge.scope.is_empty() {
            text(
                &mut doc,
                a + pt(10., -6.),
                &edge.from.name,
                points[1].x - a.x - 16.,
                11.,
                color,
            );
        }
    }
    for id in &scene.order {
        let n = &model.nodes[id];
        for (output, names) in [(false, &n.inputs), (true, &n.outputs)] {
            for name in names {
                let port = Port {
                    node: id.clone(),
                    output,
                    name: name.clone(),
                };
                let at = scene.anchor(model, &port);
                let tint = if reader.is_some_and(|r| r.dim(id)) {
                    0xc6d0dc
                } else {
                    paint::tint(name)
                };
                writeln!(doc,r##"<circle cx="{}" cy="{}" r="4" fill="#{tint:06x}" stroke="white"><title>{}.{}</title></circle>"##,at.x,at.y,escape(id),escape(name)).unwrap();
            }
        }
    }
    doc.push_str("</svg>\n");
    doc
}

pub fn png(doc: &str) -> Result<Vec<u8>> {
    let mut opts = usvg::Options::default();
    opts.fontdb_mut().load_system_fonts();
    let tree = usvg::Tree::from_str(doc, &opts)?;
    let size = tree.size();
    let scale = (4096. / size.width().max(size.height())).min(1.);
    let mut bitmap = tiny_skia::Pixmap::new(
        (size.width() * scale).ceil() as u32,
        (size.height() * scale).ceil() as u32,
    )
    .context("Invalid diagram dimensions")?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut bitmap.as_mut(),
    );
    Ok(bitmap.encode_png()?)
}

pub fn write(path: &Path, doc: &str) -> Result<()> {
    let ext = path.extension().and_then(|s| s.to_str());
    ensure!(
        matches!(ext, Some("svg" | "png")),
        "Choose an .svg or .png file"
    );
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    if ext == Some("png") {
        temp.write_all(&png(doc)?)?
    } else {
        temp.write_all(doc.as_bytes())?
    }
    temp.persist_noclobber(path)
        .with_context(|| format!("Cannot create {} without overwriting", path.display()))?;
    Ok(())
}

pub fn diagram(project: &Project, scene: &Scene) -> String {
    svg(
        &project.model,
        scene,
        &scene.routes(&project.model),
        Highlights::default(),
    )
}

pub fn headless(
    project: &Project,
    path: &Path,
    flow: Option<&str>,
    options: Options,
) -> Result<()> {
    let scene = Layered.arrange(&project.model, &project.resolved());
    let routes = scene.routes(&project.model);
    let mut reader = flow
        .map(|name| {
            project
                .flow(name)
                .map(|f| flows::Reader::new(project.model.clone(), f))
        })
        .transpose()?;
    if let Some(r) = &mut reader {
        r.project(&scene)
    }
    write(
        path,
        &svg(
            &project.model,
            &scene,
            &routes,
            Highlights {
                reader: reader.as_ref(),
                options,
                ..Default::default()
            },
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;
    #[test]
    fn headless_exports_use_the_live_projection_and_never_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = Project::open("../../example/neon/format").unwrap();
        p.edit_model(ModelEdit::Label {
            component: "proxy-a".into(),
            label: "A <tag> & B".into(),
        })
        .unwrap();
        let path = dir.path().join("one.svg");
        headless(&p, &path, Some("proxy-b.direct"), Options::default()).unwrap();
        let encoded = std::fs::read_to_string(&path).unwrap();
        assert!(encoded.contains("A &lt;tag&gt; &amp; B"));
        assert!(encoded.contains("#c94d11"));
        assert!(!encoded.contains("proxy-b.connector"));
        assert!(headless(&p, &path, None, Options::default()).is_err());
        assert_eq!(encoded, std::fs::read_to_string(&path).unwrap());
        let out = dir.path().join("two.png");
        headless(&p, &out, None, Options::default()).unwrap();
        let raster = image::open(&out).unwrap();
        assert!(raster.width() > 1000 && raster.height() > 200);
        assert!(p.dirty());
    }
}
