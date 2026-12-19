use super::*;
use kdl::KdlValue;

fn integer(v: &KdlValue) -> Result<i32> {
    v.as_integer()
        .filter(|v| v.abs_diff(0) <= 16_000_000)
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
                l.defaults.contains_key(&k),
                "unknown inherited constraint {k}"
            );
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
pub fn read(
    files: &BTreeMap<PathBuf, String>,
    m: &Model,
) -> Result<(BTreeMap<String, Layout>, String)> {
    let mut docs = vec![];
    let mut templates = BTreeSet::new();
    for (file, text) in files {
        let doc = parse(text).with_context(|| file.display().to_string())?;
        for n in doc
            .nodes()
            .iter()
            .filter(|n| n.name().value() == "template")
        {
            templates.insert(key(n)?.to_string());
        }
        docs.push((file, doc));
    }
    let mut base = Layout::default();
    for (file, doc) in &docs {
        for n in doc
            .nodes()
            .iter()
            .filter(|n| n.name().value() == "template-layout")
        {
            let t = key(n)?;
            ensure!(
                templates.contains(t),
                "{}: unknown template {t}",
                file.display()
            );
            for (scope, _) in m
                .nodes
                .iter()
                .filter(|(_, c)| c.template.as_deref() == Some(t))
            {
                for line in body(n) {
                    let (id, r) = rule(line, scope, m)
                        .with_context(|| format!("{}: {scope}", file.display()))?;
                    ensure!(
                        base.defaults.insert(id.clone(), r).is_none(),
                        "{}: duplicate default {id}",
                        file.display()
                    );
                }
            }
        }
    }
    let mut layouts = BTreeMap::new();
    let mut first = None;
    for (file, doc) in &docs {
        for n in doc.nodes().iter().filter(|n| n.name().value() == "layout") {
            let name = key(n)?.to_string();
            first.get_or_insert(name.clone());
            let l = layouts.entry(name.clone()).or_insert_with(|| base.clone());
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
    layouts.entry(name.clone()).or_insert(base);
    Ok((layouts, name))
}
