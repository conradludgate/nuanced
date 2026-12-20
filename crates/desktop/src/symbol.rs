//! A 24-unit line drawing shared by the library, diagram and standalone SVG.
use super::*;
use std::fmt::Write;

pub struct Symbol {
    color: u32,
    strokes: &'static [&'static [(u8, u8)]],
}

// r[impl creation.primitives]
pub fn get(name: &str) -> Symbol {
    let blue = 0x3266ae;
    let teal = 0x007d72;
    let purple = 0x7752b1;
    let amber = 0xb05c1d;
    let (color, strokes): (u32, &[&[(u8, u8)]]) = match name {
        "client" => (
            blue,
            &[
                &[(2, 4), (22, 4), (22, 18), (2, 18), (2, 4)],
                &[(2, 9), (22, 9)],
                &[(8, 21), (16, 21)],
            ],
        ),
        "mobile" => (
            blue,
            &[
                &[(6, 2), (18, 2), (18, 22), (6, 22), (6, 2)],
                &[(10, 18), (14, 18)],
            ],
        ),
        "terminal" => (
            blue,
            &[
                &[(2, 4), (22, 4), (22, 20), (2, 20), (2, 4)],
                &[(6, 9), (9, 12), (6, 15)],
                &[(12, 15), (17, 15)],
            ],
        ),
        "database" => (
            purple,
            &[
                &[
                    (3, 6),
                    (5, 4),
                    (9, 3),
                    (15, 3),
                    (19, 4),
                    (21, 6),
                    (19, 8),
                    (15, 9),
                    (9, 9),
                    (5, 8),
                    (3, 6),
                    (3, 18),
                    (5, 20),
                    (9, 21),
                    (15, 21),
                    (19, 20),
                    (21, 18),
                    (21, 6),
                ],
                &[(3, 12), (5, 14), (9, 15), (15, 15), (19, 14), (21, 12)],
            ],
        ),
        "service" => (
            teal,
            &[
                &[(2, 3), (22, 3), (22, 10), (2, 10), (2, 3)],
                &[(2, 14), (22, 14), (22, 21), (2, 21), (2, 14)],
                &[(5, 6), (8, 6)],
                &[(5, 17), (8, 17)],
            ],
        ),
        "gateway" => (
            teal,
            &[
                &[(1, 12), (9, 12), (13, 5), (22, 5)],
                &[(9, 12), (13, 19), (22, 19)],
                &[(18, 2), (22, 5), (18, 8)],
                &[(18, 16), (22, 19), (18, 22)],
            ],
        ),
        "queue" => (
            amber,
            &[
                &[(1, 5), (23, 5)],
                &[(1, 19), (23, 19)],
                &[(5, 9), (5, 15)],
                &[(10, 9), (10, 15)],
                &[(15, 9), (15, 15)],
                &[(19, 9), (22, 12), (19, 15)],
            ],
        ),
        "search" => (
            purple,
            &[
                &[(16, 16), (22, 22)],
                &[
                    (3, 10),
                    (5, 5),
                    (10, 3),
                    (15, 5),
                    (17, 10),
                    (15, 15),
                    (10, 17),
                    (5, 15),
                    (3, 10),
                ],
            ],
        ),
        "clock" => (
            amber,
            &[
                &[
                    (2, 12),
                    (5, 5),
                    (12, 2),
                    (19, 5),
                    (22, 12),
                    (19, 19),
                    (12, 22),
                    (5, 19),
                    (2, 12),
                ],
                &[(12, 6), (12, 12), (17, 15)],
            ],
        ),
        "function" => (
            teal,
            &[
                &[(7, 6), (2, 12), (7, 18)],
                &[(17, 6), (22, 12), (17, 18)],
                &[(14, 3), (10, 21)],
            ],
        ),
        "cluster" => (
            purple,
            &[
                &[(9, 2), (15, 2), (15, 8), (9, 8), (9, 2)],
                &[(12, 8), (12, 12)],
                &[(5, 16), (5, 12), (19, 12), (19, 16)],
                &[(2, 16), (8, 16), (8, 22), (2, 22), (2, 16)],
                &[(16, 16), (22, 16), (22, 22), (16, 22), (16, 16)],
            ],
        ),
        "external" => (
            blue,
            &[
                &[(10, 5), (3, 5), (3, 21), (19, 21), (19, 14)],
                &[(10, 14), (21, 3), (13, 3)],
                &[(21, 3), (21, 11)],
            ],
        ),
        _ => (
            blue,
            &[
                &[
                    (12, 2),
                    (22, 7),
                    (22, 17),
                    (12, 22),
                    (2, 17),
                    (2, 7),
                    (12, 2),
                ],
                &[(2, 7), (12, 12), (22, 7)],
                &[(12, 12), (12, 22)],
            ],
        ),
    };
    Symbol { color, strokes }
}

impl Symbol {
    pub fn paint(&self, w: &mut Window, at: XY, scale: f32, dim: bool) {
        let mut path = PathBuilder::stroke(px(1.9 * scale));
        for stroke in self.strokes {
            for (i, &(x, y)) in stroke.iter().enumerate() {
                let p = paint::pixel(at + pt(x.into(), y.into()) * scale);
                if i == 0 {
                    path.move_to(p);
                } else {
                    path.line_to(p);
                }
            }
        }
        if let Ok(line) = path.build() {
            w.paint_path(line, rgb(if dim { 0xa9bacc } else { self.color }));
        }
    }
    pub fn svg(&self, out: &mut String, at: XY, dim: bool) {
        let color = if dim { 0xa9bacc } else { self.color };
        write!(out,r##"<path transform="translate({} {})" stroke="#{color:06x}" stroke-width="1.9" stroke-linejoin="round" fill="none" d=""##,at.x,at.y).unwrap();
        for stroke in self.strokes {
            for (i, (x, y)) in stroke.iter().enumerate() {
                write!(out, "{}{x} {y}", if i == 0 { 'M' } else { 'L' }).unwrap();
            }
        }
        out.push_str("\"/>\n");
    }
}
