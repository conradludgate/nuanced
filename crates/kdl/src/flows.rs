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
