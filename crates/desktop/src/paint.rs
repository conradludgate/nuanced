use super::*;
use nuanced_core::Port;
const INK: u32 = 0x15273b;
const SUB: u32 = 0x586b83;
const TEAL: u32 = 0x007d72;
const PURPLE: u32 = 0x7351c5;
const PAPER: u32 = 0xf5f7fa;
const WHITE: u32 = 0xffffff;

pub fn pixel(p: XY) -> Point<Pixels> {
    point(px(p.x), px(p.y))
}
struct Brush<'a> {
    w: &'a mut Window,
    cx: &'a mut App,
}
impl Brush<'_> {
    fn dash(&mut self, a: XY, b: XY, color: u32) {
        let d = b - a;
        let length = d.x.hypot(d.y);
        if length < 1. {
            return;
        }
        let mut path = PathBuilder::stroke(px(1.5));
        let mut i = 0.;
        while i < length {
            path.move_to(pixel(a + d * (i / length)));
            path.line_to(pixel(a + d * ((i + 5.).min(length) / length)));
            i += 9.;
        }
        if let Ok(line) = path.build() {
            self.w.paint_path(line, rgb(color));
        }
    }
    fn rect(&mut self, p: XY, s: XY, r: f32, bg: u32, line: u32) {
        let bounds = Bounds::new(pixel(p), size(px(s.x), px(s.y)));
        self.w.paint_quad(quad(
            bounds,
            px(r),
            rgb(bg),
            px(if bg == line { 0. } else { 1. }),
            rgb(line),
            BorderStyle::Solid,
        ))
    }
    fn line(&mut self, a: XY, b: XY, c: u32) {
        self.rect(
            pt(a.x.min(b.x) - 1., a.y.min(b.y) - 1.),
            pt((b.x - a.x).abs() + 2., (b.y - a.y).abs() + 2.),
            1.,
            c,
            c,
        )
    }
    fn connection(
        &mut self,
        route: &[XY],
        color: u32,
        arrow: bool,
        smooth: bool,
        branch: bool,
        progress: Option<f32>,
    ) {
        let (mut path, trail) = connection_path(route, smooth, branch, progress.is_some());
        let end = *route.last().unwrap();
        if arrow {
            path.move_to(pixel(end - pt(10., 4.)));
            path.line_to(pixel(end - pt(6., 0.)));
            path.line_to(pixel(end - pt(10., -4.)));
        }
        if let Ok(path) = path.build() {
            self.w.paint_path(path, rgb(color));
        }
        if let (Some(trail), Some(f)) = (trail, progress) {
            let p = marker_position(&trail, f);
            self.rect(p - pt(5., 5.), pt(10., 10.), 5., color, WHITE);
        }
    }
    fn text(&mut self, p: XY, label: &str, font_size: f32, color: u32, width: f32, strong: bool) {
        let mut f = font(".SystemUIFont");
        if strong {
            f.weight = FontWeight::SEMIBOLD;
        }
        let text = label.replace(['\n', '\r'], " ");
        let run = TextRun {
            len: text.len(),
            font: f,
            color: rgb(color).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = self
            .w
            .text_system()
            .shape_line(text.into(), px(font_size), &[run], None);
        let actual: f32 = line.width().into();
        if actual > width && font_size > 8. {
            self.text(
                p,
                label,
                (font_size * width / actual).max(8.).min(font_size - 0.5),
                color,
                width,
                strong,
            );
            return;
        }
        if actual > width + 2. {
            // Keep a recognizable prefix at the minimum text size. Shape
            // boundaries avoid cutting through a multibyte character.
            if strong
                && width >= 16.
                && !label.ends_with('…')
                && let Some(end) = line.index_for_x(px(width - font_size - 1.))
                && let Some(prefix) = label.get(..end)
                && !prefix.is_empty()
            {
                self.text(p, &format!("{prefix}…"), font_size, color, width, strong);
            }
            return;
        }
        let _ = line.paint(
            pixel(p),
            px(font_size * 1.35),
            TextAlign::Left,
            None,
            self.w,
            self.cx,
        );
    }
}
// Approximate arc length only on the animated edge. Long straight runs
// and rounded corners should share the same travel speed.
fn marker_position(trail: &[XY], progress: f32) -> XY {
    let length = |pair: &[XY]| {
        let d = pair[1] - pair[0];
        d.x.hypot(d.y)
    };
    let mut remaining = trail.windows(2).map(length).sum::<f32>() * progress;
    for pair in trail.windows(2) {
        let distance = length(pair);
        if distance > 0. && remaining <= distance {
            return pair[0] + (pair[1] - pair[0]) * (remaining / distance);
        }
        remaining -= distance;
    }
    trail[trail.len() - 1]
}

fn connection_path(
    route: &[XY],
    smooth: bool,
    branch: bool,
    sample: bool,
) -> (PathBuilder, Option<Vec<XY>>) {
    use Segment::*;
    let mut path = PathBuilder::stroke(px(2.));
    path.move_to(pixel(route[0]));
    let mut trail = sample.then(|| vec![route[0]]);
    let mut from = route[0];
    segments(route, smooth, branch, |segment| {
        match segment {
            Line(end) => path.line_to(pixel(end)),
            Quad(a, end) => path.curve_to(pixel(end), pixel(a)),
            Cubic(a, b, end) => path.cubic_bezier_to(pixel(end), pixel(a), pixel(b)),
        }
        if let Some(points) = &mut trail {
            match segment {
                Line(end) => points.push(end),
                Quad(a, end) => {
                    for i in 1..=8 {
                        let t = i as f32 / 8.;
                        let u = 1. - t;
                        points.push(from * (u * u) + a * (2. * u * t) + end * (t * t));
                    }
                }
                Cubic(a, b, end) => {
                    for i in 1..=32 {
                        let t = i as f32 / 32.;
                        let u = 1. - t;
                        points.push(
                            from * (u * u * u)
                                + a * (3. * u * u * t)
                                + b * (3. * u * t * t)
                                + end * (t * t * t),
                        );
                    }
                }
            }
            from = *points.last().unwrap();
        }
    });
    (path, trail)
}

#[derive(Clone, Copy)]
pub enum Segment {
    Line(XY),
    Quad(XY, XY),
    Cubic(XY, XY, XY),
}

/// Keep native painting, hit testing, playback and vector export on one curve.
pub fn segments(route: &[XY], smooth: bool, branch: bool, mut emit: impl FnMut(Segment)) {
    use Segment::*;
    let start = route[0];
    let end = *route.last().unwrap();
    if smooth {
        let lead = ((end.x - start.x) * 0.18).min(12.);
        let mid = (start.x + end.x) * 0.5;
        emit(Line(start + pt(lead, 0.)));
        emit(Cubic(pt(mid, start.y), pt(mid, end.y), end - pt(lead, 0.)));
    } else {
        for triple in route.windows(3) {
            let turn = triple[1];
            let incoming = triple[0] - turn;
            let outgoing = triple[2] - turn;
            let a = incoming.x.abs() + incoming.y.abs();
            let b = outgoing.x.abs() + outgoing.y.abs();
            let radius = if branch && turn == route[1] {
                0.
            } else {
                10f32.min(a * 0.5).min(b * 0.5)
            };
            if radius > 0. {
                emit(Line(turn + incoming * (radius / a)));
                emit(Quad(turn, turn + outgoing * (radius / b)));
            } else {
                emit(Line(turn));
            }
        }
    }
    emit(Line(end));
}

pub fn distance(route: &[XY], smooth: bool, branch: bool, p: XY) -> f32 {
    if route.len() < 2 {
        return f32::INFINITY;
    }
    let (_, trail) = connection_path(route, smooth, branch, true);
    trail
        .unwrap()
        .windows(2)
        .map(|pair| {
            let d = pair[1] - pair[0];
            let v = p - pair[0];
            let t =
                ((d.x * v.x + d.y * v.y) / (d.x * d.x + d.y * d.y).max(f32::EPSILON)).clamp(0., 1.);
            let gap = v - d * t;
            gap.x.hypot(gap.y)
        })
        .fold(f32::INFINITY, f32::min)
}

pub fn tint(name: &str) -> u32 {
    match name {
        "direct" => PURPLE,
        "pooled" => TEAL,
        _ => 0x5478a0,
    }
}
// r[impl view.zoom.detail]
// Keep marker painting and inspector hit testing on the same scale.
pub(super) fn show_ports(scale: f32) -> bool {
    scale >= 0.45
}

impl Editor {
    pub fn paint(&self, w: &mut Window, cx: &mut App) {
        let size = viewport(w);
        let mut b = Brush { w, cx };
        let cam = self.camera;
        let z = cam.scale;
        let m = &self.project.model;
        let frame = self.transition.as_ref().map(|_| self.frame());
        let s = frame.as_ref().unwrap_or(&self.scene);
        // Allow room for shadows, labels and arrows just outside a box.
        let visible = |r: nuanced_core::Rect| {
            let a = cam.screen(r.pos);
            let b = cam.screen(r.end());
            b.x >= -32. && b.y >= -32. && a.x <= size.x + 32. && a.y <= size.y + 32.
        };
        b.rect(pt(0., 0.), size, 0., PAPER, PAPER);
        if s.order.is_empty() {
            b.text(
                pt(40., 105.),
                if !self.project.layout.hidden.is_empty() {
                    "All components hidden   ·   Search for Show in Commands"
                } else if self.project.name.starts_with('@') {
                    "This template has no internal components."
                } else {
                    if self.library.open {
                        "Drag a component here to get started"
                    } else {
                        "Empty model   ·   Open component library in Commands"
                    }
                },
                15.,
                SUB,
                size.x - 80.,
                true,
            );
        }
        let mut grid = z * 24.;
        while grid < 17. {
            grid *= 2.;
        }
        let mut y = cam.origin.y.rem_euclid(grid);
        while y < size.y {
            let mut x = cam.origin.x.rem_euclid(grid);
            while x < size.x {
                b.rect(pt(x, y), pt(1.5, 1.5), 0., 0xcdd6e1, 0xcdd6e1);
                x += grid;
            }
            y += grid;
        }
        let nodes: Vec<_> = s
            .order
            .iter()
            .filter_map(|id| {
                let r = s.boxes[id];
                visible(r).then_some((id, r))
            })
            .collect();
        for &(id, r) in &nodes {
            let pos = cam.screen(r.pos);
            let extent = r.size * z;
            let expanded = self.project.layout.expanded.contains(id);
            let selected = self.selected.as_ref() == Some(id) || self.group.contains(id);
            let stroke = if self.ctrl && m.nodes[id].template.is_some() {
                0x087eaf
            } else if self
                .before_drag
                .as_ref()
                .is_some_and(|old| old.boxes[id] != r)
                && !selected
            {
                PURPLE
            } else if selected {
                TEAL
            } else if expanded {
                0x92a8c2
            } else {
                0xafbed0
            };
            let dim = self.reader.as_ref().is_some_and(|reader| reader.dim(id));
            let bg = if self.group.contains(id) {
                0xd1f6ee
            } else if dim {
                0xeff3f7
            } else if expanded {
                0xe7eef7
            } else {
                WHITE
            };
            if z >= 0.45 {
                b.rect(pos + pt(0., 3.), extent, 10. * z, 0xdce3eb, 0xdce3eb);
            }
            b.rect(pos, extent, 10. * z, bg, stroke);
            if selected {
                b.rect(pos + pt(1., 1.), extent - pt(2., 2.), 9. * z, bg, TEAL)
            }
        }
        if let Some(old) = &self.before_drag {
            for (id, r) in &old.boxes {
                // A translated group needs one outline. Its children have
                // kept their local positions and would obscure current labels.
                if !visible(*r)
                    || s.boxes.get(id) == Some(r)
                    || (s.boxes[id].size == r.size && s.local(id) == old.local(id))
                {
                    continue;
                }
                let a = cam.screen(r.pos);
                let c = cam.screen(r.end());
                for corner in [pt(a.x, c.y), pt(c.x, a.y)] {
                    b.dash(a, corner, 0x92a8c2);
                    b.dash(corner, c, 0x92a8c2);
                }
            }
        }
        let animated;
        let routes = if frame.is_some() {
            animated = s.routes(m);
            &animated
        } else {
            self.routes()
        };
        let mut route = Vec::new();
        for link in &routes.links {
            if !visible(link.bounds) || link.points.len() < 2 {
                continue;
            }
            let e = &m.links[link.index];
            let (smooth, branch) = (link.smooth, link.branch);
            let color = if let Some(color) = self.sketch_color(link.index) {
                color
            } else if let Some(reader) = &self.reader {
                reader.color(link.index)
            } else if e.from.name == "direct" || e.from.name == "pooled" {
                tint(&e.from.name)
            } else {
                tint(&e.to.name)
            };
            route.clear();
            route.extend(link.points.iter().map(|p| cam.screen(*p)));
            let progress = self.reader.as_ref().and_then(|r| r.marker(link.index));
            if progress.is_none()
                && z < 0.45
                && route.len() == 2
                && route[0].y == route[1].y
                && route[1].x > route[0].x
            {
                b.rect(
                    route[0] - pt(0., 0.5),
                    pt(route[1].x - route[0].x, 1.),
                    0.,
                    color,
                    color,
                );
                continue;
            }
            b.connection(
                &route,
                color,
                !s.boundary(&e.to) && z > 0.55,
                smooth,
                branch,
                progress,
            );
            if branch && z > 0.55 {
                b.rect(route[1] - pt(3., 3.), pt(6., 6.), 3., color, color);
            }
            if e.scope.is_empty() && z > 0.65 {
                let a = route[0];
                let end = route[1];
                let width = (end.x - a.x - 8.).max(0.);
                if let [_, _, right, left, _, _] = route.as_slice()
                    && right.x - left.x > 100.
                    && right.y == left.y
                {
                    let middle = (*right + *left) * 0.5;
                    let mut arrow = PathBuilder::stroke(px(2.));
                    arrow.move_to(pixel(middle + pt(6., -5.)));
                    arrow.line_to(pixel(middle));
                    arrow.line_to(pixel(middle + pt(6., 5.)));
                    if let Ok(path) = arrow.build() {
                        b.w.paint_path(path, rgb(color));
                    }
                    b.text(
                        middle + pt(12., -18.),
                        &e.from.name,
                        11.,
                        color,
                        (right.x - left.x) * 0.5 - 24.,
                        true,
                    );
                } else if width > 24. {
                    let label = &e.from.name;
                    let offset = (width - label.len() as f32 * 6.).clamp(0., 16.) / 2.;
                    b.text(a + pt(5. + offset, -19.), label, 11., color, width, true);
                }
            }
        }
        // r[impl layout.inspector]
        for (key, r) in &s.rules {
            if r.disabled
                || (!self.inspect && !self.selected.as_ref().is_some_and(|id| r.touches(id)))
            {
                continue;
            }
            let (Some(a), Some(other)) = (s.boxes.get(&r.a), s.boxes.get(&r.b)) else {
                continue;
            };
            let color = match s.issues.get(key) {
                Some(nuanced_core::Weight::Required) => 0xc12d40,
                Some(_) => 0xc87912,
                None => PURPLE,
            };
            use nuanced_core::Relation::*;
            let (u, v) = match r.kind {
                Left => (
                    cam.screen(a.pos) - pt(8., 0.),
                    cam.screen(other.pos) - pt(8., 0.),
                ),
                Top => (
                    cam.screen(a.pos) - pt(0., 8.),
                    cam.screen(other.pos) - pt(0., 8.),
                ),
                RightOf => (
                    cam.screen(a.pos) + pt(0., 12.),
                    cam.screen(other.pos + pt(other.size.x, 0.)) + pt(0., 12.),
                ),
                Below => (
                    cam.screen(a.pos) + pt(12., 0.),
                    cam.screen(other.pos + pt(0., other.size.y)) + pt(12., 0.),
                ),
                Pin => {
                    let p = cam.screen(a.pos) + pt(6., 6.);
                    (p, p)
                }
            };
            b.dash(u, v, color);
            for p in [u, v] {
                b.rect(p - pt(3., 3.), pt(6., 6.), 1., color, color);
            }
        }
        if self.inspect {
            for key in s.guides.keys() {
                if let Some(via) = s.waypoint(m, key) {
                    b.rect(
                        cam.screen(via) - pt(5., 5.),
                        pt(10., 10.),
                        2.,
                        WHITE,
                        PURPLE,
                    )
                }
            }
        }
        for &(id, r) in &nodes {
            let n = &m.nodes[id];
            let dim = self.reader.as_ref().is_some_and(|reader| reader.dim(id));
            let ink = if dim { 0x8a9bae } else { INK };
            let pos = cam.screen(r.pos);
            let open = self.project.layout.expanded.contains(id);
            let expandable = !n.children.is_empty();
            let navigable = self.ctrl && n.template.is_some();
            let dirty = self.dirty_instances.contains_key(id);
            if !show_ports(z) {
                // Reserve space for the expansion affordance. Tiny boxes
                // carry colour and position only. Their full names remain
                // available on hover in the status bar.
                // Keep a wide group's title in view while panning along its children.
                let left = if open { pos.x.max(0.) } else { pos.x };
                let offset = if z >= 0.55
                    && let Some(shape) = &n.shape
                {
                    symbol::get(shape).paint(
                        b.w,
                        pos + pt(10., if open { 12. } else { 20. }) * z,
                        z,
                        dim,
                    );
                    30.
                } else {
                    0.
                };
                let width =
                    (r.size.x - offset - if expandable { 48. } else { 16. }) * z - (left - pos.x);
                let height = if open { 48. * z } else { r.size.y * z };
                if width >= 14. && height >= 12. {
                    let key = id.rsplit('.').next().unwrap();
                    let label = if width >= 52. { &n.label } else { key };
                    b.text(
                        pt(left + 8. * z, pos.y + (height - 12.) * 0.5),
                        label,
                        9.,
                        ink,
                        width,
                        true,
                    );
                }
                if expandable {
                    let center = pos + pt(r.size.x - 20., 20.) * z;
                    let arm = pt((8. * z).max(1.), 0.);
                    b.line(center - arm, center + arm, ink);
                    if !open {
                        let arm = pt(0., arm.x);
                        b.line(center - arm, center + arm, ink);
                    }
                }
                if dirty {
                    b.rect(pos - pt(3., 3.), pt(6., 6.), 3., 0xed9416, WHITE);
                }
                continue;
            }
            let badge = pos + pt(r.size.x - if expandable { 42. } else { 14. }, 20.) * z;
            if dirty {
                b.rect(badge - pt(5., 5.), pt(10., 10.), 5., 0xed9416, WHITE);
            }
            if navigable {
                let p = badge - pt(if dirty { 17. } else { 0. }, 0.);
                let mut arrow = PathBuilder::stroke(px(1.8));
                arrow.move_to(pixel(p + pt(-5., 5.)));
                arrow.line_to(pixel(p + pt(5., -5.)));
                arrow.move_to(pixel(p + pt(-3., -5.)));
                arrow.line_to(pixel(p + pt(5., -5.)));
                arrow.line_to(pixel(p + pt(5., 3.)));
                if let Ok(path) = arrow.build() {
                    b.w.paint_path(path, rgb(0x087eaf));
                }
            }
            let offset = if z >= 0.55
                && let Some(shape) = &n.shape
            {
                symbol::get(shape).paint(
                    b.w,
                    pos + pt(10., if open { 12. } else { 20. }) * z,
                    z,
                    dim,
                );
                30.
            } else {
                0.
            };
            let width = (r.size.x - offset - if expandable { 48. } else { 22. }) * z;
            let key = id.rsplit('.').next().unwrap();
            if z >= 0.55 {
                let key_width = width - 17. * (u8::from(dirty) + u8::from(navigable)) as f32;
                if key_width > 10. {
                    b.text(
                        pos + pt(12. + offset, 8.) * z,
                        key,
                        11. * z,
                        SUB,
                        key_width,
                        false,
                    );
                }
            }
            b.text(
                pos + pt(12. + offset, if z < 0.55 { 12. } else { 26. }) * z,
                &n.label,
                (14. * z).max(9.),
                ink,
                width,
                true,
            );
            if expandable {
                let p = pos + pt(r.size.x - 30., 10.) * z;
                b.rect(p, pt(20., 20.) * z, 5. * z, WHITE, 0xb7c8db);
                b.line(p + pt(6., 10.) * z, p + pt(14., 10.) * z, ink);
                if !open {
                    b.line(p + pt(10., 6.) * z, p + pt(10., 14.) * z, ink);
                }
            }
            for (output, ports) in [(false, &n.inputs), (true, &n.outputs)] {
                let grouped = ports.len() > 1 && parent(id).is_empty() && self.connecting_enabled();
                for name in ports {
                    let port = Port {
                        node: id.clone(),
                        output,
                        name: name.clone(),
                    };
                    if grouped && !self.attached_ports().contains(&port) {
                        continue;
                    }
                    let at = cam.screen(s.anchor(m, &port));
                    b.rect(
                        at - pt(4., 4.),
                        pt(8., 8.),
                        4.,
                        if dim { 0xc6d0dc } else { tint(name) },
                        WHITE,
                    );
                }
                if grouped {
                    let at =
                        cam.screen(r.pos + pt(if output { r.size.x } else { 0. }, r.size.y * 0.5));
                    let half = pt(5., 5.) * z.clamp(0.8, 1.);
                    b.rect(at - half, half * 2., 3., TEAL, WHITE);
                    b.line(at - pt(2., 0.), at + pt(2., 0.), WHITE);
                    b.line(at - pt(0., 2.), at + pt(0., 2.), WHITE);
                }
            }
        }
        // r[impl agent.presence]
        // r[impl agent.identity]
        #[cfg(unix)]
        if self.agents.server.is_some() && self.review.is_none() {
            let mut x = 12.;
            if self.agents.peers.is_empty() {
                b.text(pt(x, 72.), "MCP on", 12., TEAL, 80., true);
            }
            let mut slots = BTreeMap::new();
            for (id, peer) in &self.agents.peers {
                const COLORS: [u32; 8] = [
                    0x6742ae, 0xa43b60, 0x305caa, 0x9c5016, 0x316b40, 0x8f3453, 0x225f76, 0x6f5225,
                ];
                let color = COLORS[(*id as usize - 1) % COLORS.len()];
                let width = (peer.name.chars().count() as f32 * 7. + 20.).min(190.);
                b.rect(pt(x, 70.), pt(width, 22.), 5., color, color);
                b.text(pt(x + 6., 72.), &peer.name, 12., WHITE, width - 12., true);
                x += width + 5.;
                if peer.view != self.project.name {
                    continue;
                }
                for key in &peer.selection {
                    if let Some(r) = s.boxes.get(key) {
                        let offset = slots.entry(key).or_insert(4.);
                        let pos = cam.screen(r.pos + pt(0., r.size.y)) + pt(*offset, -9.);
                        *offset += 38.;
                        b.rect(pos, pt(36., 19.), 5., color, WHITE);
                        b.text(pos + pt(4., 1.), &format!("A{id}"), 11., WHITE, 30., true);
                    }
                }
            }
        }
        if let Some(Gesture::Insert(item, _, cursor)) = &self.gesture {
            let pos = *cursor - pt(82., 32.);
            b.rect(pos, pt(164., 64.), 10., WHITE, TEAL);
            symbol::get(&item.shape).paint(b.w, pos + pt(10., 20.), 1., false);
            b.text(pos + pt(42., 22.), &item.label, 13., TEAL, 114., true);
        }
        if let Some(Gesture::Marquee(a, c)) = self.gesture {
            let u = pt(a.x, c.y);
            let v = pt(c.x, a.y);
            for (start, end) in [(a, u), (u, c), (c, v), (v, a)] {
                b.dash(start, end, TEAL);
            }
        }
        let preview = if let Some(Gesture::Connect(drag)) = &self.gesture {
            let source = cam.screen(drag.start.point(s, m));
            let target = drag
                .target
                .as_ref()
                .map_or(drag.cursor, |p| cam.screen(p.point(s, m)));
            let color = if drag.target.is_some() {
                TEAL
            } else {
                0x5478a0
            };
            let (a, end) = if drag.start.output {
                (source, target)
            } else {
                (target, source)
            };
            Some((a, end, color))
        } else {
            self.palette
                .as_ref()
                .and_then(|p| p.pending.as_ref())
                .map(|p| {
                    (
                        cam.screen(p.from.point(s, m)),
                        cam.screen(p.to.point(s, m)),
                        TEAL,
                    )
                })
        };
        if let Some((a, end, color)) = preview {
            let lead = ((end.x - a.x).abs() * 0.45).clamp(22., 130.);
            let mut path = PathBuilder::stroke(px(2.5));
            path.move_to(pixel(a));
            path.cubic_bezier_to(
                pixel(end),
                pixel(a + pt(lead, 0.)),
                pixel(end - pt(lead, 0.)),
            );
            if let Ok(path) = path.build() {
                b.w.paint_path(path, rgb(color));
            }
            for p in [a, end] {
                b.rect(p - pt(6., 6.), pt(12., 12.), 6., color, WHITE);
            }
        }
        if self.palette.is_none() && self.connecting_enabled() {
            let cursor = xy(b.w.mouse_position());
            let hover = match &self.gesture {
                Some(Gesture::Connect(d)) => d.target.clone(),
                None if cursor.x < self.canvas_size(b.w).x => self.nearest_local_port(cursor, None),
                _ => None,
            };
            if let Some(side) = hover {
                let label = side.label(m);
                let width = (label.chars().count() as f32 * 7.5 + 24.).min(self.canvas_size(b.w).x);
                let at = cam.screen(side.point(s, m));
                let pos = pt(
                    (at.x - width * 0.5)
                        .min(self.canvas_size(b.w).x - width)
                        .max(0.),
                    if at.y < 110. { at.y + 16. } else { at.y - 44. },
                );
                b.rect(pos, pt(width, 28.), 6., INK, INK);
                b.text(pos + pt(10., 5.), &label, 12., WHITE, width - 18., false);
            }
        }
        b.rect(pt(0., 0.), pt(size.x, 64.), 0., INK, INK);
        for i in 0..3 {
            let h = [12., 24., 18.][i];
            b.rect(
                pt(24. + 7. * i as f32, 44. - h),
                pt(4., h),
                2.,
                0x52debf,
                0x52debf,
            );
        }
        b.text(pt(58., 18.), "Nuanced", 20., WHITE, 102., true);
        for (i, (action, name)) in BUTTONS.iter().enumerate() {
            let pos = pt(button_x(size.x, i), 14.);
            let save = matches!(action, Action::Save);
            let bg = if save { 0x65e2c6 } else { 0x2b4056 };
            b.rect(pos, pt(78., 36.), 7., bg, bg);
            let label = if save && self.project.is_dirty(&self.project.name) {
                "Save *"
            } else {
                name
            };
            b.text(
                pos + pt(39. - label.len() as f32 * 3.65, 9.),
                label,
                13.,
                if save { INK } else { WHITE },
                68.,
                true,
            )
        }
        b.rect(pt(0., size.y - 36.), pt(size.x, 36.), 0., WHITE, WHITE);
        let help = format!(
            "Right-drag to pan   ·   Scroll to zoom   ·   Double-click to expand   ·   {}",
            palette::HINT
        );
        let warning = s
            .issues
            .iter()
            .find(|(_, weight)| **weight == nuanced_core::Weight::Required)
            .map(|(id, _)| format!("Conflicting constraint   ·   {id}"));
        let hovered = (!self.dirty_instances.is_empty() || !show_ports(z))
            .then(|| s.hit(cam.world(xy(b.w.mouse_position()))))
            .flatten();
        let detail = hovered
            .filter(|_| !show_ports(z) || self.reader.is_some())
            .map(|id| format!("{}   ·   {id}", m.nodes[id].label));
        let dependency = hovered
            .and_then(|id| self.dirty_instances.get(id))
            .map(|names| {
                format!(
                    "Unsaved templates   ·   {}",
                    names.iter().cloned().collect::<Vec<_>>().join(", ")
                )
            });
        let status = if matches!(self.gesture, Some(Gesture::Connect(_))) {
            self.status.as_str()
        } else if self.ctrl {
            "Ctrl-click a highlighted component to open its template"
        } else if let Some(message) = &dependency {
            message
        } else if !self.status.is_empty() {
            self.status.as_str()
        } else if let Some(message) = &warning {
            message
        } else if let Some(message) = &detail {
            message
        } else if let Some(id) = &self.selected {
            id
        } else {
            help.as_str()
        };
        b.text(
            pt(20., size.y - 26.),
            status,
            12.,
            SUB,
            size.x - 222.,
            false,
        );
        b.text(
            pt(size.x - 190., size.y - 26.),
            &format!(
                "{} nodes   /   {} links     {:.0}%",
                s.order.len(),
                s.links.len(),
                z * 100.
            ),
            12.,
            SUB,
            185.,
            true,
        );
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Pass {
    All,
    Geometry,
    Labels,
}

pub fn review(
    r: &review::Review,
    w: &mut Window,
    cx: &mut App,
    endpoint: bool,
    pass: Pass,
    allocations: Option<&BTreeMap<String, String>>,
) {
    let geometry = pass != Pass::Labels;
    let labels = pass != Pass::Geometry;
    let size = viewport(w);
    let mut b = Brush { w, cx };
    if geometry {
        b.rect(pt(0., 0.), size, 0., PAPER, PAPER);
    }
    let (model, frame) = if endpoint { r.endpoint() } else { r.frame() };
    let cam = r.camera;
    let z = cam.scale;
    let diff = r.comparison.as_ref().filter(|_| !endpoint).map(|c| &c.diff);
    for id in &frame.scene.order {
        let rect = frame.scene.boxes[id];
        let node = &model.nodes[id];
        let (symbol, color, bg) = review::style(diff.and_then(|d| d.nodes.get(id).copied()));
        let p = cam.screen(rect.pos);
        let extent = rect.size * z;
        if geometry {
            b.rect(p, extent, 9. * z, bg, color);
        }
        if labels && z >= 0.4 {
            b.text(
                p + pt(12., 8.) * z,
                &format!("{symbol} {id}"),
                11. * z,
                color,
                extent.x - 20. * z,
                true,
            );
            b.text(
                p + pt(12., 26.) * z,
                &node.label,
                14. * z,
                INK,
                extent.x - 20. * z,
                true,
            );
        }
    }
    for link in &frame.routes.links {
        let e = &model.links[link.index];
        let old = !endpoint
            && r.comparison
                .as_ref()
                .is_some_and(|c| c.previous.contains(&link.index));
        let kind = if old {
            Some(nuanced_core::migration::Change::Removed)
        } else {
            diff.and_then(|d| d.links.get(&e.id()).copied())
        };
        let (symbol, mut color, _) = review::style(kind);
        if let Some(included) = r.request_link(link.index) {
            color = if included { TEAL } else { 0xbfcbd8 };
        }
        let route: Vec<_> = link.points.iter().map(|&p| cam.screen(p)).collect();
        if geometry {
            b.connection(
                &route,
                color,
                !frame.scene.boundary(&e.to),
                link.smooth,
                link.branch,
                None,
            );
            for p in [route[0], *route.last().unwrap()] {
                b.rect(p - pt(4., 4.), pt(8., 8.), 4., color, WHITE);
            }
        }
        if labels && let nuanced_core::LinkId::Edge(name) = e.id() {
            let label = if let Some(share) = allocations.and_then(|m| m.get(&name)) {
                let share = share.split_once(' ').unwrap().0;
                format!("{share} {name}")
            } else if old {
                format!("old {name}")
            } else {
                format!("{symbol} {name}")
            };
            if let Some(leg) = route
                .windows(2)
                .filter(|p| p[0].y == p[1].y)
                .max_by(|a, b| (a[1].x - a[0].x).abs().total_cmp(&(b[1].x - b[0].x).abs()))
            {
                let width = (leg[1].x - leg[0].x).abs() - 12.;
                if width > 24. {
                    let label = if allocations.is_some_and(|m| m.contains_key(&name))
                        && width < label.chars().count() as f32 * 6.
                    {
                        label.split_once(' ').map_or(label.as_str(), |(pct, _)| pct)
                    } else {
                        label.as_str()
                    };
                    let offset = (width - label.chars().count() as f32 * 7.).max(0.) * 0.5;
                    let end = route.last().unwrap();
                    let y = if link.smooth {
                        route[0].y.min(end.y) - 22.
                    } else if leg[0].y > route[0].y.max(end.y) {
                        leg[0].y + 5.
                    } else {
                        leg[0].y - 22.
                    };
                    b.text(
                        pt(leg[0].x.min(leg[1].x) + 6. + offset, y),
                        label,
                        12.,
                        color,
                        width,
                        true,
                    );
                }
            }
        }
    }
    if !labels {
        return;
    }
    b.rect(pt(0., size.y - 36.), pt(size.x, 36.), 0., WHITE, WHITE);
    if r.comparison.is_some() {
        let length = review::Review::timeline_length(size);
        let p = r.progress().unwrap_or(0.5);
        let x = review::MARGIN;
        let y = size.y - 18.;
        b.rect(pt(x, y - 2.), pt(length, 4.), 2., 0xd6dfe8, 0xd6dfe8);
        b.rect(pt(x, y - 2.), pt(length * p, 4.), 2., TEAL, TEAL);
        b.rect(
            pt(x + length * p - 7., y - 7.),
            pt(14., 14.),
            7.,
            TEAL,
            WHITE,
        );
        b.text(pt(18., y - 9.), "Before", 12., SUB, 72., true);
        b.text(pt(x + length + 14., y - 9.), "After", 12., SUB, 72., true);
        return;
    }
    b.text(
        pt(20., size.y - 26.),
        "Read only   ·   Right-drag to pan   ·   Scroll to zoom   ·   Escape to return",
        12.,
        SUB,
        size.x - 40.,
        false,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn marker_moves_by_distance_across_short_and_zero_length_legs() {
        let route = [pt(0., 0.), pt(0., 0.), pt(0., 10.), pt(90., 10.)];
        assert_eq!(marker_position(&route, 0.), route[0]);
        assert_eq!(marker_position(&route, 0.5), pt(40., 10.));
        assert_eq!(marker_position(&route, 1.), route[3]);
        assert_eq!(marker_position(&route[..2], 0.5), route[0]);
    }
}
