//! Bind role names once, producing ordinary historical checkpoints. Later
//! edits to a procedure or its source instances cannot rewrite a past run.
use super::*;
use save::token;

impl Project {
    fn procedures(&self) -> impl Iterator<Item = &KdlNode> {
        self.files
            .syntax
            .values()
            .flat_map(|d| d.nodes())
            .filter(|n| n.name().value() == "procedure")
    }
    pub fn procedure_names(&self) -> Vec<String> {
        self.procedures()
            .filter_map(|n| key(n).ok().map(str::to_owned))
            .collect()
    }

    fn procedure(&self, name: &str) -> Result<&KdlNode> {
        let mut matches = self.procedures().filter(|n| key(n).ok() == Some(name));
        let result = matches.next().context("Unknown procedure")?;
        ensure!(matches.next().is_none(), "Duplicate procedure {name}");
        Ok(result)
    }

    // r[impl migration.procedure]
    pub fn roles(&self, name: &str) -> Result<Vec<String>> {
        let mut roles = vec![];
        let mut used = BTreeSet::new();
        for n in body(self.procedure(name)?) {
            match n.name().value() {
                "role" => {
                    let role = key(n)?.to_owned();
                    ensure!(!roles.contains(&role), "Duplicate role {role}");
                    roles.push(role);
                }
                "checkpoint" => {
                    for member in body(n).iter().filter(|m| m.name().value() == "component") {
                        used.insert(key(member)?);
                    }
                }
                "path" | "flow" => {}
                other => bail!("Unexpected {other} in procedure {name}"),
            }
        }
        ensure!(!roles.is_empty(), "Missing roles");
        for role in &roles {
            ensure!(used.contains(role.as_str()), "Unused role {role}");
        }
        Ok(roles)
    }

    // r[impl migration.run]
    pub fn start_run(
        &mut self,
        procedure: &str,
        name: &str,
        instances: &[&str],
    ) -> Result<PathBuf> {
        save::artifact_name(name)?;
        ensure!(!self.name.starts_with('@'), "Start a run from a model view");
        ensure!(
            !self.migration_names().iter().any(|m| m == name),
            "Migration {name} already exists"
        );
        let roles = self.roles(procedure)?;
        ensure!(
            instances.len() == roles.len(),
            "Expected one instance per role · {}",
            roles.join(" ")
        );
        let mut assigned = BTreeSet::new();
        for &id in instances {
            ensure!(
                !id.is_empty() && !id.contains('.') && self.model.nodes.contains_key(id),
                "Unknown top-level component {id}"
            );
            ensure!(assigned.insert(id), "Use distinct components for each role");
        }
        let bindings = roles
            .iter()
            .map(String::as_str)
            .zip(instances.iter().copied())
            .collect::<BTreeMap<_, _>>();
        let replace = |value: &str| {
            if let Some((head, rest)) = value.split_once('.')
                && let Some(id) = bindings.get(head)
            {
                return format!("{id}.{rest}");
            }
            value.to_string()
        };
        let mut run = KdlNode::new("migration");
        run.push(name);
        run.push(format!("{procedure} · {name}"));
        if !self.model_name().is_empty() {
            run.insert("model", self.model_name());
        }
        let mut content = KdlDocument::new();
        for part in body(self.procedure(procedure)?) {
            let mut part = part.clone();
            match part.name().value() {
                "role" => continue,
                "checkpoint" => {
                    let members = part
                        .children_mut()
                        .as_mut()
                        .context("Missing checkpoint body")?;
                    for member in members.nodes_mut() {
                        match member.name().value() {
                            "component" => {
                                let role = key(member)?;
                                if let Some(&id) = bindings.get(role) {
                                    let node = &self.model.nodes[id];
                                    for ports in body(member) {
                                        let declared = match ports.name().value() {
                                            "in" => &node.inputs,
                                            "out" => &node.outputs,
                                            _ => continue,
                                        };
                                        for i in 0..ports.entries().len() {
                                            let port = arg(ports, i)?;
                                            ensure!(
                                                declared.iter().any(|s| s == port),
                                                "{id} lacks {} {port} for {role}",
                                                ports.name()
                                            );
                                        }
                                    }
                                    member.entry_mut(0).unwrap().set_value(id);
                                    if member.get(1).is_some() {
                                        member.remove(1);
                                    }
                                    member.remove("label");
                                    member.insert(1, node.label.as_str());
                                    member.remove("id");
                                    if let Some(identity) = &node.persistent_id {
                                        member.insert("id", identity.as_str());
                                    }
                                } else {
                                    ensure!(
                                        !assigned.contains(role),
                                        "Binding collides with fixed component {role}"
                                    );
                                }
                            }
                            "edge" => {
                                for i in [1, 2] {
                                    let value = replace(arg(member, i)?);
                                    member.entry_mut(i).unwrap().set_value(value);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                "flow" => {
                    if let Some(steps) = part.children_mut() {
                        for step in steps.nodes_mut() {
                            let value = replace(arg(step, 0)?);
                            step.entry_mut(0).unwrap().set_value(value);
                        }
                    }
                }
                _ => {}
            }
            content.nodes_mut().push(part);
        }
        run.set_children(content);
        run.autoformat();
        let path = self.root.join(format!("migration-{name}.kdl"));
        ensure!(
            !self.files.text.contains_key(&path),
            "{} already exists",
            path.display()
        );
        let mapping = bindings
            .iter()
            .map(|(k, v)| format!("{}={}", token(k), token(v)))
            .collect::<Vec<_>>()
            .join(" ");
        let doc = format!(
            "nuanced draft-1\n// Procedure {} · {mapping}\n{run}\n",
            token(procedure)
        );
        self.publish_document(
            &path,
            |_| Ok(doc.clone()),
            |saved| {
                saved.migration(name)?;
                Ok(())
            },
        )?;
        Ok(path)
    }
}
