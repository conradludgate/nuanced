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
        let mut defs = BTreeMap::new();
        for n in self.declarations() {
            let k = key(n)?;
            ensure!(defs.insert(k, n).is_none(), "duplicate flow {k}");
        }
        let n = defs
            .get(name)
            .with_context(|| format!("unknown flow {name}"))?;
        let mut stop = None;
        let mut steps = Vec::new();
        self.expand_flow(name, &defs, &mut Vec::new(), &mut steps, &mut stop)?;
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
        ensure!(
            !name.is_empty()
                && name != "self"
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')),
            "use letters, numbers, hyphens or underscores for the flow name"
        );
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
        let mut files = self.files.as_ref().clone();
        files.replace(path.clone(), text.clone())?;
        let mut baseline = self.initial_files.as_ref().clone();
        baseline.replace(path.clone(), text)?;
        let mut saved = Self::load(&self.root, files.clone())?;
        saved.switch(&self.name)?;
        let flow = saved
            .flow(name)
            .context("Save the model dependencies before publishing")?;
        ensure!(
            live.len() == flow.steps.len()
                && live.iter().zip(&flow.steps).all(|(a, b)| {
                    self.model.links[a.edge] == saved.model.links[b.edge]
                        && a.wires
                            .iter()
                            .map(|&i| &self.model.links[i])
                            .eq(b.wires.iter().map(|&i| &saved.model.links[i]))
                }),
            "Save the changed connections before publishing"
        );
        storage::publish(&self.root, &self.files.text, &files.text)?;
        self.files = Arc::new(files);
        self.initial_files = Arc::new(baseline);
        Ok(path)
    }
}
