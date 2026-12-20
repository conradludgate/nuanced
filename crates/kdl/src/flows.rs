use super::*;

impl Project {
    fn declarations(&self) -> impl Iterator<Item = &KdlNode> {
        self.files
            .syntax
            .values()
            .flat_map(|doc| doc.nodes())
            .filter(|n| {
                n.name().value() == "flow"
                    && n.get("model").map_or(Some(""), |v| v.as_string()) == Some(self.model_name())
                    && !self.name.starts_with('@')
            })
    }

    pub fn flow_names(&self) -> Vec<String> {
        self.declarations()
            .filter_map(|n| key(n).ok().map(str::to_owned))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Resolve on selection so an unfinished example doesn't block editing
    /// the architecture. Indices belong to this model revision only.
    // r[impl flow.model]
    pub fn flow(&self, name: &str) -> Result<Flow> {
        if let Some((instance, _)) = name.rsplit_once('.') {
            return self
                .examples(instance)
                .remove(name)
                .with_context(|| format!("unknown example {name}"))?
                .map_err(anyhow::Error::msg);
        }
        let mut defs = BTreeMap::new();
        for n in self.declarations() {
            let k = key(n)?;
            ensure!(defs.insert(k, n).is_none(), "duplicate flow {k}");
        }
        Resolver {
            model: &self.model,
            catalog: &self.catalog,
        }
        .resolve(name, &defs)
    }

    /// Validate every declared request, including models without an open
    /// view. An unfinished flow can be diagnosed without preventing edits.
    pub fn flow_issues(&self) -> Vec<String> {
        let mut grouped = BTreeMap::<&str, BTreeMap<&str, &KdlNode>>::new();
        let mut issues = vec![];
        for (path, doc) in &self.files.syntax {
            for node in doc.nodes().iter().filter(|n| n.name().value() == "flow") {
                let Some(scope) = node.get("model").map_or(Some(""), |v| v.as_string()) else {
                    issues.push(format!("{} · invalid flow model", path.display()));
                    continue;
                };
                let Ok(name) = key(node) else {
                    issues.push(format!("{} · invalid flow key", path.display()));
                    continue;
                };
                if grouped
                    .entry(scope)
                    .or_default()
                    .insert(name, node)
                    .is_some()
                {
                    issues.push(format!("Duplicate flow {scope}/{name}"));
                }
            }
        }
        for (scope, defs) in grouped {
            let Some(model) = self
                .catalog
                .graph(scope)
                .filter(|_| !scope.starts_with('@'))
            else {
                issues.push(format!(
                    "Unknown model {scope} for flows {}",
                    defs.keys().copied().collect::<Vec<_>>().join(", ")
                ));
                continue;
            };
            let resolver = Resolver {
                model,
                catalog: &self.catalog,
            };
            for name in defs.keys() {
                if let Err(error) = resolver.resolve(name, &defs) {
                    let key = if scope.is_empty() {
                        name.to_string()
                    } else {
                        format!("{scope}/{name}")
                    };
                    issues.push(format!("Flow {key} · {error:#}"));
                }
            }
        }
        issues
    }
}
struct Resolver<'a> {
    model: &'a Model,
    catalog: &'a Catalog,
}
impl Resolver<'_> {
    fn resolve(&self, name: &str, defs: &BTreeMap<&str, &KdlNode>) -> Result<Flow> {
        let n = defs
            .get(name)
            .with_context(|| format!("unknown flow {name}"))?;
        let mut stop = None;
        let mut steps = Vec::new();
        self.expand_flow(name, defs, &mut Vec::new(), &mut steps, &mut stop)?;
        Ok(Flow {
            name: name.into(),
            title: n.get(1).and_then(|v| v.as_string()).unwrap_or(name).into(),
            steps: self
                .model
                .resolve_steps(&steps)
                .map_err(anyhow::Error::msg)?,
            stop,
        })
    }

    fn expand_flow<'a>(
        &self,
        name: &'a str,
        defs: &BTreeMap<&str, &'a KdlNode>,
        stack: &mut Vec<&'a str>,
        steps: &mut Vec<String>,
        stop: &mut Option<String>,
    ) -> Result<()> {
        ensure!(!stack.contains(&name), "cycle following flow {name}");
        ensure!(stack.len() < 64, "too many nested flows");
        let n = defs
            .get(name)
            .with_context(|| format!("unknown flow {name}"))?;
        stack.push(name);
        for (i, entry) in body(n).iter().enumerate() {
            ensure!(stop.is_none(), "step after stop in {name}");
            let value = arg(entry, 0)?;
            match entry.name().value() {
                "step" => steps.push(value.into()),
                "use" => {
                    let (instance, path) =
                        value.rsplit_once('.').context("expected instance.path")?;
                    let template = self
                        .model
                        .nodes
                        .get(instance)
                        .and_then(|node| node.template.as_ref())
                        .with_context(|| format!("unknown template instance {instance}"))?;
                    let local = self
                        .catalog
                        .definition(&format!("@{template}"))
                        .and_then(|def| def.paths.get(path))
                        .with_context(|| format!("unknown path {value}"))?;
                    ensure!(!local.is_empty(), "empty path {value}");
                    steps.extend(local.iter().map(|step| child(instance, step)));
                }
                "follow" => {
                    ensure!(i == 0, "follow must start flow {name}");
                    let through = entry
                        .get("through")
                        .and_then(|v| v.as_string())
                        .context("follow needs through")?;
                    self.expand_flow(value, defs, stack, steps, &mut None)?;
                    let mut matches = steps.iter().enumerate().filter(|(_, s)| *s == through);
                    let (end, _) = matches
                        .next()
                        .with_context(|| format!("missing step {through} in {value}"))?;
                    ensure!(
                        matches.next().is_none(),
                        "repeated step {through} in {value}"
                    );
                    steps.truncate(end + 1);
                }
                "stop" => *stop = Some(value.into()),
                other => bail!("unknown instruction {other} in flow {name}"),
            }
        }
        stack.pop();
        Ok(())
    }
}

impl Project {
    /// Create an independent flow document without committing pending edits
    /// in any tab. Check both the live graph and what a colleague can open.
    // r[impl flow.publish]
    pub fn publish_flow(&mut self, name: &str, steps: &[String]) -> Result<PathBuf> {
        use save::token;
        ensure!(!self.name.starts_with('@'), "publish from a model view");
        save::artifact_name(name)?;
        ensure!(
            !self.flow_names().iter().any(|k| k == name),
            "flow {name} already exists"
        );
        let path = self.root.join(format!("flow-{name}.kdl"));
        ensure!(
            !self.files.text.contains_key(&path),
            "{} already exists",
            path.display()
        );
        let live = self
            .model
            .resolve_steps(steps)
            .map_err(anyhow::Error::msg)?;
        let mut text = format!("nuanced \"draft-1\"\nflow {}", token(name));
        if !self.model_name().is_empty() {
            text.push_str(&format!(" model={}", token(self.model_name())));
        }
        text.push_str(" {\n");
        for step in steps {
            text.push_str(&format!("    step {}\n", token(step)));
        }
        text.push_str("}\n");
        let view = self.name.clone();
        let model = self.model.clone();
        self.publish_document(
            &path,
            |_| Ok(text.clone()),
            |saved| {
                saved.switch(&view)?;
                let flow = saved
                    .flow(name)
                    .context("Save the model dependencies before publishing")?;
                ensure!(
                    live.len() == flow.steps.len()
                        && live.iter().zip(&flow.steps).all(|(a, b)| {
                            model.links[a.edge] == saved.model.links[b.edge]
                                && a.wires
                                    .iter()
                                    .map(|&i| &model.links[i])
                                    .eq(b.wires.iter().map(|&i| &saved.model.links[i]))
                        }),
                    "Save the changed connections before publishing"
                );
                Ok(())
            },
        )?;
        Ok(path)
    }
}

// r[impl flow.template]
pub(super) fn decode_example(n: &KdlNode) -> Result<FlowExample> {
    let mut e = FlowExample {
        title: n
            .get(1)
            .and_then(|v| v.as_string())
            .unwrap_or(key(n)?)
            .into(),
        ..Default::default()
    };
    for item in body(n) {
        let value = arg(item, 0)?;
        ensure!(
            item.entries().len() == 1 && item.children().is_none() && !value.is_empty(),
            "expected one argument for {}",
            item.name()
        );
        ensure!(
            e.leave.is_none() && e.stop.is_none(),
            "step after leave or stop"
        );
        match item.name().value() {
            op @ ("when" | "unless") if e.enter.is_empty() => {
                ensure!(
                    e.conditions.insert(value.into(), op == "when").is_none(),
                    "duplicate condition {value}"
                );
            }
            "enter" if e.enter.is_empty() => e.enter = value.into(),
            "step" if !e.enter.is_empty() => e.steps.push(ExampleStep::Edge(value.into())),
            "use" if !e.enter.is_empty() => e.steps.push(ExampleStep::Path(value.into())),
            "leave" if !e.enter.is_empty() => e.leave = Some(value.into()),
            "stop" if !e.enter.is_empty() => e.stop = Some(value.into()),
            other => bail!("unexpected {other} in example {}", key(n)?),
        }
    }
    ensure!(
        e.stop.is_some() || e.leave.is_some(),
        "expected enter followed by leave or stop in {}",
        key(n)?
    );
    Ok(e)
}

impl Project {
    /// Keep rejection reasons available to authors. The picker only shows successes.
    pub fn examples(&self, id: &str) -> BTreeMap<String, Result<Flow, String>> {
        self.model
            .nodes
            .get(id)
            .and_then(|n| n.template.as_ref())
            .and_then(|name| self.catalog.definition(&format!("@{name}")))
            .map(|def| self.model.examples(id, def))
            .unwrap_or_default()
    }
}
