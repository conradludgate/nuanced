use super::*;

/// One level of visible siblings in declaration order. Boundary wires are
/// routed by Scene after the parent and all descendants have been placed.
pub struct Level<'a> {
    pub ids: &'a [String],
    pub sizes: Vec<Point>,
    pub edges: Vec<(usize, usize)>,
    pub root: bool,
}

pub struct Layered;
impl LayoutEngine for Layered {
    fn name(&self) -> &'static str {
        "Layered"
    }
    fn seed(&self, level: &Level) -> Vec<Point> {
        let n = level.ids.len();
        let mut degree = vec![0; n];
        let mut outgoing = vec![vec![]; n];
        for &(a, b) in &level.edges {
            outgoing[a].push(b);
            degree[b] += 1;
        }
        let mut pending: BTreeSet<_> = (0..n).collect();
        let mut ready: BTreeSet<_> = (0..n).filter(|&i| degree[i] == 0).collect();
        let mut result = vec![Point::default(); n];
        let mut x = 0.;
        while let Some(&first) = pending.first() {
            // Break cycles at the first remaining declaration.
            if ready.is_empty() {
                ready.insert(first);
            }
            let mut width = 0f32;
            let mut y = 0.;
            for i in std::mem::take(&mut ready) {
                pending.remove(&i);
                result[i] = pt(x, y);
                width = width.max(level.sizes[i].x);
                y += level.sizes[i].y + 68.;
                for &next in &outgoing[i] {
                    degree[next] -= 1;
                    if degree[next] == 0 && pending.contains(&next) {
                        ready.insert(next);
                    }
                }
            }
            x += width + if level.root { 76. } else { 26. };
        }
        result
    }
}

pub struct Graphlay;
impl LayoutEngine for Graphlay {
    fn name(&self) -> &'static str {
        "Graphlay"
    }
    fn seed(&self, level: &Level) -> Vec<Point> {
        let mut graph = graphlay::GraphBuilder::new();
        let nodes: Vec<_> = level
            .sizes
            .iter()
            .map(|s| graph.add_box(graphlay::Size::new(s.x.into(), s.y.into())))
            .collect();
        for &(a, b) in &level.edges {
            graph.connect(nodes[a], nodes[b]);
        }
        match graphlay::layout(&graph.build(), &graphlay::LayoutOptions::layered_default()) {
            Ok(scene) => scene
                .nodes
                .iter()
                .zip(&level.sizes)
                .map(|(n, size)| pt(n.center.x as f32, n.center.y as f32) - *size * 0.5)
                .collect(),
            Err(err) => {
                eprintln!("Graphlay failed, using layered placement: {err}");
                Layered.seed(level)
            }
        }
    }
}
