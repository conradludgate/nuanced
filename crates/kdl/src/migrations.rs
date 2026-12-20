use super::*;
use nuanced_core::migration::{Checkpoint, Itinerary, Migration, Visit};

impl Project {
    fn migrations(&self) -> impl Iterator<Item = Def<'_>> {
        self.files.syntax.iter().flat_map(|(path, doc)| {
            doc.nodes()
                .iter()
                .filter(|n| n.name().value() == "migration")
                .map(|n| (path.as_path(), n))
        })
    }

    pub fn migration_names(&self) -> Vec<String> {
        self.migrations()
            .filter_map(|(_, n)| key(n).ok().map(str::to_owned))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Resolve historical definitions in isolation. Today's templates must
    /// never silently change a saved checkpoint.
    pub fn migration(&self, name: &str) -> Result<Migration> {
        let mut matching = self.migrations().filter(|(_, n)| key(n).ok() == Some(name));
        let (path, n) = matching.next().context("unknown migration")?;
        ensure!(matching.next().is_none(), "duplicate migration {name}");
        let mut checkpoints = vec![];
        let mut keys = BTreeSet::new();
        for stage in body(n) {
            if matches!(stage.name().value(), "path" | "run" | "flow" | "allocation") {
                continue;
            }
            ensure!(
                stage.name().value() == "checkpoint",
                "expected checkpoint in {name}"
            );
            let id = key(stage)?;
            ensure!(keys.insert(id), "duplicate checkpoint {id}");
            let def = definition(body(stage).iter().map(|n| (path, n)).collect())?;
            let catalog = Catalog::new(BTreeMap::from([(String::new(), def)]))
                .map_err(anyhow::Error::msg)
                .with_context(|| format!("checkpoint {id} in {}", path.display()))?;
            let model = catalog.graph("").unwrap().clone();
            let mut links = BTreeSet::new();
            ensure!(
                model.links.iter().all(|e| links.insert(e.id())),
                "duplicate connection in {id}"
            );
            let target = stage
                .get("target")
                .map(|v| v.as_bool().context("expected target=#true or #false"))
                .transpose()?
                .unwrap_or(false);
            checkpoints.push(Checkpoint {
                target,
                key: id.into(),
                title: stage
                    .get(1)
                    .and_then(|v| v.as_string())
                    .unwrap_or(id)
                    .into(),
                model,
            });
        }
        ensure!(!checkpoints.is_empty(), "empty migration {name}");
        let indices: BTreeMap<_, _> = checkpoints
            .iter()
            .enumerate()
            .map(|(i, c)| (c.key.as_str(), i))
            .collect();
        let mut paths = vec![];
        let mut rollouts = BTreeMap::new();
        let mut allocated = BTreeSet::new();
        let mut flows = BTreeMap::new();
        let mut names = BTreeSet::new();
        // r[impl runbook.paths]
        for item in body(n) {
            let kind = item.name().value();
            if kind == "checkpoint" {
                continue;
            }
            let id = key(item)?;
            ensure!(!body(item).is_empty(), "empty {kind} {id}");
            // r[impl integrations.flags.mapping]
            if kind == "allocation" {
                let unit = arg(item, 1)?.to_owned();
                ensure!(!unit.trim().is_empty(), "Expected allocation unit");
                let mut routes = BTreeMap::new();
                for route in body(item) {
                    ensure!(
                        route.name().value() == "outcome",
                        "Expected outcome in {id}"
                    );
                    let outcome = key(route)?;
                    let edge = arg(route, 1)?;
                    ensure!(
                        checkpoints.iter().any(|stage| stage
                            .model
                            .links
                            .iter()
                            .any(|e| e.name == edge
                                && e.scope != e.from.node
                                && e.scope != e.to.node)),
                        "Unknown allocation edge {edge}"
                    );
                    ensure!(allocated.insert(edge), "Duplicate allocation for {edge}");
                    ensure!(
                        routes.insert(outcome.into(), edge.into()).is_none(),
                        "Duplicate outcome {outcome}"
                    );
                }
                ensure!(
                    rollouts
                        .insert(id.into(), nuanced_core::migration::Rollout { unit, routes })
                        .is_none(),
                    "Duplicate allocation {id}"
                );
                continue;
            }
            if kind == "flow" {
                let mut steps = vec![];
                for step in body(item) {
                    ensure!(step.name().value() == "step", "expected step in {id}");
                    steps.push(arg(step, 0)?.to_owned());
                }
                ensure!(
                    flows.insert(id.to_owned(), steps).is_none(),
                    "duplicate flow {id}"
                );
                continue;
            }
            ensure!(names.insert(id), "duplicate path or run {id}");
            let mut visits = vec![];
            for visit in body(item) {
                ensure!(visit.name().value() == "visit", "expected visit in {id}");
                let stage = arg(visit, 0)?;
                let checkpoint = *indices
                    .get(stage)
                    .with_context(|| format!("{id} refers to missing checkpoint {stage}"))?;
                let outcome = visit
                    .get(1)
                    .map(|v| v.as_string().context("expected visit outcome"))
                    .transpose()?
                    .unwrap_or_default()
                    .to_owned();
                visits.push(Visit {
                    checkpoint,
                    outcome,
                });
            }
            paths.push(Itinerary {
                key: id.into(),
                recorded: kind == "run",
                visits,
            });
        }
        // Linear migrations end at the last checkpoint unless the author
        // specifies targets. A runbook may end in failure or rollback.
        let linear = paths.iter().all(|p| p.recorded);
        if linear
            && !body(n)
                .iter()
                .any(|stage| stage.name().value() == "checkpoint" && stage.get("target").is_some())
        {
            checkpoints.last_mut().unwrap().target = true;
        }
        // Keep snapshots outside a named path accessible for direct review.
        if linear
            || (0..checkpoints.len()).any(|i| {
                !paths
                    .iter()
                    .any(|p| p.visits.iter().any(|v| v.checkpoint == i))
            })
        {
            paths.insert(
                if linear { 0 } else { paths.len() },
                Itinerary {
                    key: "All checkpoints".into(),
                    recorded: false,
                    visits: (0..checkpoints.len())
                        .map(|checkpoint| Visit {
                            checkpoint,
                            outcome: String::new(),
                        })
                        .collect(),
                },
            );
        }
        Ok(Migration {
            rollouts,
            paths,
            flows,
            title: n.get(1).and_then(|v| v.as_string()).unwrap_or(name).into(),
            checkpoints,
        })
    }
}

use save::token;
use std::fmt::Write;

/// Flatten template instances into self-contained inline declarations.
/// No later template revision is needed to open this graph.
fn snapshot(model: &Model, key: &str) -> String {
    let mut links = BTreeMap::<&str, Vec<&Link>>::new();
    for e in &model.links {
        links.entry(&e.scope).or_default().push(e);
    }
    fn emit(
        out: &mut String,
        m: &Model,
        links: &BTreeMap<&str, Vec<&Link>>,
        scope: &str,
        indent: &str,
    ) {
        let n = &m.nodes[scope];
        if !n.attributes.is_empty() {
            write!(out, "{indent}attributes").unwrap();
            for (k, v) in &n.attributes {
                write!(out, " {}={v}", token(k)).unwrap();
            }
            out.push('\n');
        }
        for (kind, ports) in [("in", &n.inputs), ("out", &n.outputs)] {
            if ports.is_empty() {
                continue;
            }
            write!(out, "{indent}{kind}").unwrap();
            for p in ports {
                write!(out, " {}", token(p)).unwrap();
            }
            out.push('\n');
        }
        for id in &n.children {
            let node = &m.nodes[id];
            let key = id.rsplit('.').next().unwrap();
            write!(out, "{indent}component {}", token(key)).unwrap();
            if node.label != key {
                write!(out, " {}", token(&node.label)).unwrap();
            }
            if let Some(identity) = &node.persistent_id {
                write!(out, " id={}", token(identity)).unwrap();
            }
            let mut inner = String::new();
            emit(&mut inner, m, links, id, &format!("{indent}    "));
            if inner.is_empty() {
                out.push('\n')
            } else {
                writeln!(out, " {{\n{inner}{indent}}}").unwrap();
            }
        }
        for e in links.get(scope).into_iter().flatten() {
            let endpoint = |p: &Port| {
                let id = if p.node == scope {
                    "self"
                } else {
                    p.node.rsplit('.').next().unwrap()
                };
                token(&child(id, &p.name))
            };
            let kind = if e.from.node == scope || e.to.node == scope {
                "wire".into()
            } else {
                format!("edge {}", token(e.name.rsplit('.').next().unwrap()))
            };
            writeln!(
                out,
                "{indent}{kind} {} {}",
                endpoint(&e.from),
                endpoint(&e.to)
            )
            .unwrap();
        }
    }
    let mut out = format!("checkpoint {} {{\n", token(key));
    emit(&mut out, model, &links, "", "    ");
    out.push('}');
    out
}

impl Project {
    // r[impl migration.checkpoints]
    pub fn record_checkpoint(&mut self, name: &str, key_name: &str) -> Result<PathBuf> {
        ensure!(!self.name.starts_with('@'), "capture from a model view");
        save::artifact_name(name)?;
        save::artifact_name(key_name)?;
        let path = self
            .migrations()
            .find(|(_, n)| key(n).ok() == Some(name))
            .map(|(path, _)| path.to_owned());
        let existing = path.is_some();
        let path = path.unwrap_or_else(|| self.root.join(format!("migration-{name}.kdl")));
        let entry = snapshot(&self.model, key_name);
        let model_name = self.model_name().to_owned();
        let mut expected = self.model.as_ref().clone();
        for node in expected.nodes.values_mut() {
            node.template = None;
        }
        self.publish_document(
            &path,
            |files| {
                if !existing {
                    ensure!(
                        !files.text.contains_key(&path),
                        "{} already exists",
                        path.display()
                    );
                    let binding = if model_name.is_empty() {
                        String::new()
                    } else {
                        format!(" model={}", token(&model_name))
                    };
                    return Ok(format!(
                        "nuanced \"draft-1\"\nmigration {}{binding} {{\n    {}\n}}\n",
                        token(name),
                        entry.replace('\n', "\n    ")
                    ));
                }
                let doc = files
                    .syntax
                    .get(&path)
                    .context("missing migration source")?;
                let n = doc
                    .nodes()
                    .iter()
                    .find(|n| n.name().value() == "migration" && key(n).ok() == Some(name))
                    .context("missing migration")?;
                if let Some(v) = n.get("model") {
                    ensure!(
                        v.as_string() == Some(model_name.as_str()),
                        "migration belongs to another model"
                    );
                }
                ensure!(
                    !body(n)
                        .iter()
                        .any(|s| s.name().value() == "checkpoint" && key(s).ok() == Some(key_name)),
                    "checkpoint {key_name} already exists"
                );
                let mut text = files.text[&path].clone();
                let mut edits = vec![];
                save::append(&text, n, vec![entry.clone()], &mut edits)?;
                for (range, value) in edits {
                    text.replace_range(range, &value);
                }
                Ok(text)
            },
            |saved| {
                let migration = saved.migration(name)?;
                ensure!(
                    migration
                        .checkpoints
                        .last()
                        .is_some_and(|c| c.key == key_name && *c.model == expected),
                    "checkpoint did not round trip"
                );
                Ok(())
            },
        )?;
        Ok(path)
    }
}
