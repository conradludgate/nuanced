use super::*;
use kdl::KdlValue;

const LIMIT: i32 = 16_000_000;

// Programmatic edits bypass KDL parsing. Reject values that the draft
// syntax cannot represent before they reach history or the solver.
pub(super) fn valid_point(p: Point) -> bool {
    [p.x, p.y]
        .into_iter()
        .all(|v| v.fract() == 0. && v.abs() <= LIMIT as f32)
}

pub(super) fn validate_values(layout: &Layout) -> Result<()> {
    let gap = |n: i32| (-LIMIT..=LIMIT).contains(&n);
    for (id, p) in &layout.places {
        ensure!(
            valid_point(*p),
            "Invalid placement for {id}. Use integer coordinates within ±{LIMIT}"
        );
    }
    for (id, ranks) in &layout.priority {
        ensure!(
            layout.places.contains_key(id) && ranks.iter().all(|r| *r >= 0) && *ranks != [0, 0],
            "Invalid placement priority for {id}"
        );
    }
    for (key, r) in &layout.rules {
        let valid = if r.kind == Relation::Pin {
            r.a == r.b && valid_point(r.pin)
        } else {
            r.a != r.b && r.pin == Point::default()
        };
        ensure!(valid && gap(r.gap), "Invalid constraint {key}");
    }
    for (key, p) in &layout.overrides {
        ensure!(p.gap.is_none_or(gap), "Invalid gap for {key}");
    }
    for (key, guide) in &layout.routes {
        ensure!(
            (4..=LIMIT).contains(&guide.gap),
            "Invalid guide gap for {key}"
        );
    }
    for (port, fraction) in &layout.anchors {
        ensure!(
            (0.0..=1.0).contains(fraction),
            "Invalid anchor for {}.{}",
            port.node,
            port.name
        );
    }
    Ok(())
}

fn integer(v: &KdlValue) -> Result<i32> {
    v.as_integer()
        .filter(|v| v.abs_diff(0) <= LIMIT as u128)
        .map(|v| v as i32)
        .context("expected integer within ±16000000")
}
fn point(n: &KdlNode, i: usize) -> Result<Point> {
    let coord = |i: usize| integer(n.get(i).context("missing coordinate")?);
    Ok(pt(coord(i)? as f32, coord(i + 1)? as f32))
}
fn patch(n: &KdlNode) -> Result<Patch> {
    let mut p = Patch::default();
    for entry in n.entries() {
        let Some(k) = entry.name() else { continue };
        let v = entry.value();
        match k.value() {
            "gap" => p.gap = Some(integer(v)?),
            "strength" => {
                p.weight = Some(match v.as_string() {
                    Some("required") => Weight::Required,
                    Some("strong") => Weight::Strong,
                    Some("preferred") => Weight::Preferred,
                    _ => bail!("unknown strength {v}"),
                })
            }
            "disabled" => p.disabled = Some(v.as_bool().context("expected #true or #false")?),
            _ => bail!("unknown constraint property {k}"),
        }
    }
    Ok(p)
}
fn rule(n: &KdlNode, scope: &str, m: &Model) -> Result<(String, Rule)> {
    let kind = match n.name().value() {
        "align-left" => Relation::Left,
        "align-top" => Relation::Top,
        "right-of" => Relation::RightOf,
        "below" => Relation::Below,
        "pin" => Relation::Pin,
        _ => bail!("unknown constraint {}", n.name()),
    };
    let a = child(scope, arg(n, 1)?);
    let (b, pin) = if kind == Relation::Pin {
        (a.clone(), point(n, 2)?)
    } else {
        let b = child(scope, arg(n, 2)?);
        ensure!(
            a != b && parent(&a) == parent(&b),
            "constraints require distinct siblings {a}, {b}"
        );
        (b, Point::default())
    };
    for id in [&a, &b] {
        ensure!(
            !id.is_empty() && m.nodes.contains_key(id),
            "unknown component {id}"
        )
    }
    let p = patch(n)?;
    Ok((
        child(scope, key(n)?),
        Rule {
            kind,
            a,
            b,
            pin,
            gap: p.gap.unwrap_or(0),
            weight: p.weight.unwrap_or_default(),
            disabled: p.disabled.unwrap_or(false),
        },
    ))
}

fn entry(l: &mut Layout, n: &KdlNode, m: &Model) -> Result<()> {
    let id = arg(n, 0)?;
    let node = || {
        m.nodes
            .get(id)
            .filter(|_| !id.is_empty())
            .with_context(|| format!("unknown component {id}"))
    };
    match n.name().value() {
        // r[impl layout.visibility]
        "hide" => {
            node()?;
            ensure!(
                l.hidden.insert(id.into()),
                "duplicate hidden component {id}"
            );
        }
        "hide-edge" | "hide-wire" => {
            let target = if n.name().value() == "hide-edge" {
                LinkId::Edge(id.into())
            } else {
                LinkId::Wire {
                    scope: id.into(),
                    from: arg(n, 1)?.into(),
                    to: arg(n, 2)?.into(),
                }
            };
            ensure!(
                l.hidden_links.insert(target),
                "duplicate hidden connection in {id}"
            );
        }
        "expand" => {
            node()?;
            ensure!(l.expanded.insert(id.into()), "duplicate expansion {id}")
        }
        "focus" => {
            for i in 0..n.entries().len() {
                let target = arg(n, i)?;
                ensure!(m.nodes.contains_key(target), "unknown focus {target}");
                l.focus.push(target.into());
            }
        }
        "place" => {
            node()?;
            ensure!(
                l.places.insert(id.into(), point(n, 1)?).is_none(),
                "duplicate placement {id}"
            );
            for (axis, k) in ["priority-x", "priority-y"].into_iter().enumerate() {
                if let Some(v) = n.get(k) {
                    let rank = i64::try_from(v.as_integer().context("invalid priority")?)?;
                    ensure!(rank > 0, "priority must be positive");
                    l.priority.entry(id.into()).or_default()[axis] = rank;
                }
            }
        }
        "override" => {
            node()?;
            let k = child(id, arg(n, 1)?);
            ensure!(
                l.overrides.insert(k, patch(n)?).is_none(),
                "duplicate override {id}"
            );
        }
        "anchor" => {
            let (owner, name) = id.rsplit_once('.').context("expected component.port")?;
            let c = m.nodes.get(owner).context("unknown port owner")?;
            let output = c.outputs.iter().any(|p| p == name);
            ensure!(
                output || c.inputs.iter().any(|p| p == name),
                "unknown port {id}"
            );
            let v = n.get(1).context("missing anchor fraction")?;
            let fraction = v
                .as_float()
                .or_else(|| v.as_integer().map(|i| i as f64))
                .context("invalid fraction")?;
            ensure!(
                (0.0..=1.0).contains(&fraction),
                "anchor fraction outside 0..1"
            );
            ensure!(
                l.anchors
                    .insert(
                        Port {
                            node: owner.into(),
                            name: name.into(),
                            output
                        },
                        fraction as f32
                    )
                    .is_none(),
                "duplicate anchor {id}"
            );
        }
        "route" => {
            let e = m
                .links
                .iter()
                .find(|e| e.name == id && e.from.node != e.scope && e.to.node != e.scope)
                .context("unknown edge")?;
            let mut guides = vec![];
            for side in [Side::Above, Side::Below, Side::Left, Side::Right] {
                if let Some(v) = n.get(side.name()) {
                    let obstacle = v.as_string().context("expected obstacle key")?.to_string();
                    ensure!(
                        m.nodes.contains_key(&obstacle)
                            && parent(&obstacle) == e.scope
                            && obstacle != e.from.node
                            && obstacle != e.to.node,
                        "expected sibling obstacle for {id}"
                    );
                    let gap = n.get("gap").map(integer).transpose()?.unwrap_or(16);
                    ensure!(gap >= 4, "routing gap must be at least 4");
                    guides.push(Guide {
                        side,
                        obstacle,
                        gap,
                    });
                }
            }
            ensure!(guides.len() == 1, "expected one side for {id}");
            ensure!(
                l.routes.insert(id.into(), guides.pop().unwrap()).is_none(),
                "duplicate route {id}"
            );
        }
        _ => {
            let (key, r) = rule(n, "", m)?;
            ensure!(l.rules.insert(key, r).is_none(), "duplicate rule {id}");
        }
    }
    Ok(())
}

// r[impl layout.template]
// r[impl layout.composition]
pub(super) fn read(
    files: &Sources,
    models: &BTreeMap<String, Arc<Model>>,
) -> Result<(BTreeMap<String, Layout>, String)> {
    let mut layouts: BTreeMap<String, Layout> = models
        .keys()
        .filter(|k| k.starts_with('@'))
        .map(|k| (k.clone(), Layout::default()))
        .collect();
    let mut first = None;
    for (file, doc) in &files.syntax {
        for n in doc.nodes() {
            let (name, m) = match n.name().value() {
                "template-layout" => {
                    let name = format!("@{}", key(n)?);
                    let m = models
                        .get(&name)
                        .with_context(|| format!("{}: unknown template {name}", file.display()))?;
                    (name, m)
                }
                "layout" => {
                    let name = key(n)?.to_string();
                    ensure!(
                        !name.starts_with('@'),
                        "layout names starting with @ are reserved"
                    );
                    first.get_or_insert(name.clone());
                    let m = models.get(&name).unwrap_or(&models[""]);
                    (name, m)
                }
                _ => continue,
            };
            let l = layouts.entry(name.clone()).or_default();
            for line in body(n) {
                entry(l, line, m).with_context(|| {
                    format!(
                        "{} at byte {} in {name}",
                        file.display(),
                        line.span().offset()
                    )
                })?;
            }
        }
    }
    let name = first.unwrap_or_else(|| "connections".into());
    layouts.entry(name.clone()).or_default();
    for (key, layout) in &layouts {
        let m = models.get(key).unwrap_or(&models[""]);
        layout
            .validate_references(m, |t, id| layouts[&format!("@{t}")].rules.contains_key(id))
            .map_err(anyhow::Error::msg)
            .with_context(|| format!("Layout {key}"))?;
    }
    Ok((layouts, name))
}
