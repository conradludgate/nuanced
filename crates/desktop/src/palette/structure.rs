use super::*;
use nuanced_core::LinkId;

/// Indices belong to this palette's fixed model revision.
#[derive(Clone, Copy)]
pub(super) enum Operation {
    Source(usize),
    Destination(usize),
    Disconnect(usize),
    Remove,
}
use Operation::*;

impl Editor {
    pub(super) fn structure_choices(&self, p: &mut Palette) {
        p.commands
            .push((Choice::CheckFlows, "Check all request flows".into()));
        let Some(id) = &self.selected else { return };
        if !parent(id).is_empty() {
            return;
        }
        let mut push = |op, label| p.commands.push((Choice::Structure(op), label));
        for (i, link) in self.project.model.links.iter().enumerate() {
            if !link.scope.is_empty() || (&link.from.node != id && &link.to.node != id) {
                continue;
            }
            if let LinkId::Edge(name) = link.id() {
                let detail = format!(
                    "{name}\n{}.{} → {}.{}",
                    link.from.node, link.from.name, link.to.node, link.to.name
                );
                push(Source(i), format!("Change source of {detail}"));
                push(Destination(i), format!("Change destination of {detail}"));
                push(Disconnect(i), format!("Disconnect edge {detail}"));
            }
        }
        push(Remove, format!("Remove component {id} from model"));
    }

    pub(super) fn check_flows(&mut self) {
        let issues = self.project.flow_issues();
        if issues.is_empty() {
            self.status = "All declared request flows resolve".into();
            return;
        }
        let mut p = Palette {
            title: format!("Request flow problems   ·   {}", issues.len()),
            ..Palette::empty()
        };
        for issue in issues {
            p.add_target(issue.clone(), catalogue::Target::Diagnostic(issue));
        }
        self.palette = Some(p);
    }

    // r[impl model.remove]
    pub(super) fn structure(&mut self, operation: Operation) {
        let edit = match operation {
            Remove => ModelEdit::Remove {
                component: self.selected.clone().unwrap(),
            },
            Disconnect(i) => ModelEdit::Disconnect {
                key: self.project.model.links[i].name.clone(),
            },
            Source(i) | Destination(i) => {
                let link = &self.project.model.links[i];
                let source = matches!(operation, Source(_));
                let (part, port) = if source {
                    ("source", &link.from)
                } else {
                    ("destination", &link.to)
                };
                self.palette = Some(Palette {
                    title: format!(
                        "Change {part} of {}   ·   {}.{}",
                        link.name, port.node, port.name
                    ),
                    prompt: Some(Prompt::Endpoint(i, source)),
                    ..Palette::empty()
                });
                return;
            }
        };
        if let Err(e) = self.apply_structure(edit) {
            self.status = format!("{e:#}");
        }
    }
    // r[impl model.reconnect]
    pub(super) fn retarget(&mut self, i: usize, source: bool, value: &str) -> anyhow::Result<()> {
        let link = &self.project.model.links[i];
        self.apply_structure(ModelEdit::Reconnect {
            key: link.name.clone(),
            from: if source {
                value.into()
            } else {
                format!("{}.{}", link.from.node, link.from.name)
            },
            to: if source {
                format!("{}.{}", link.to.node, link.to.name)
            } else {
                value.into()
            },
        })
    }

    fn apply_structure(&mut self, edit: ModelEdit) -> anyhow::Result<()> {
        self.project.edit_model(edit)?;
        self.rebuild();
        let issues = self.project.flow_issues();
        self.status = if issues.is_empty() {
            "Model updated   ·   Undo available".into()
        } else {
            format!(
                "{} flow problem(s)   ·   Check all request flows   ·   {}",
                issues.len(),
                issues[0]
            )
        };
        Ok(())
    }
}
