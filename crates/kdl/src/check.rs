//! Validate declarations normally loaded on demand, independently of which
//! model or view is selected. An unavailable route on one consumer is valid.
use super::*;

impl Project {
    pub fn issues(&self) -> Vec<String> {
        let mut issues = self.flow_issues();
        for path in self.recovery_paths() {
            issues.push(format!("Pending save recovery at {}", path.display()));
        }
        for (path, doc) in &self.files.syntax {
            for n in doc
                .nodes()
                .iter()
                .filter(|n| n.name().value() == "migration")
            {
                if let Err(e) = key(n) {
                    issues.push(format!("{} · migration · {e:#}", path.display()));
                }
            }
        }
        for name in self.procedure_names() {
            if let Err(e) = self.roles(&name) {
                issues.push(format!("Procedure {name} · {e:#}"));
            }
        }
        for name in self.migration_names() {
            match self.migration(&name) {
                Err(e) => issues.push(format!("Migration {name} · {e:#}")),
                Ok(m) => {
                    for (key, steps) in &m.flows {
                        if !m
                            .checkpoints
                            .iter()
                            .any(|stage| stage.model.resolve_steps(steps).is_ok())
                        {
                            issues.push(format!(
                                "Migration {name} · flow {key} cannot run at any checkpoint"
                            ));
                        }
                    }
                }
            }
        }
        if let Some((name, key)) = self.canonical() {
            match self.migration(name) {
                Ok(m)
                    if m.checkpoints
                        .iter()
                        .any(|stage| stage.key == key && stage.target) => {}
                _ => issues.push(format!("Invalid canonical target {name}/{key}")),
            }
        }
        for scope in self.models.keys().filter(|s| s.starts_with('@')) {
            let Some(def) = self.catalog.definition(scope) else {
                continue;
            };
            let model = &self.models[scope];
            for (key, steps) in &def.paths {
                if let Err(e) = model.resolve_steps(steps) {
                    issues.push(format!("{scope} path {key} · {e}"))
                }
            }
            for (key, example) in &def.examples {
                if let Err(e) = check_example(model, def, example) {
                    issues.push(format!("{scope} example {key} · {e:#}"))
                }
            }
        }
        issues
    }
}

fn check_example(m: &Model, def: &Definition, e: &FlowExample) -> Result<()> {
    ensure!(def.inputs.contains(&e.enter), "unknown input {}", e.enter);
    if let Some(name) = &e.leave {
        ensure!(def.outputs.contains(name), "unknown output {name}");
    }
    let steps = e.local_steps(def).map_err(anyhow::Error::msg)?;
    if !steps.is_empty() {
        m.resolve_steps(&steps).map_err(anyhow::Error::msg)?;
    }
    Ok(())
}
