use super::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Command {
    Add,
    Instance,
    Label,
    Attribute,
    RemoveAttribute,
    Input,
    Output,
    Connect,
    Wire,
    TemplateIn,
    TemplateOut,
    Fork,
    Extract,
}

impl Command {
    pub fn hint(self) -> &'static str {
        match self {
            Self::Add => "Component key, e.g. cache",
            Self::Instance => "Instance key and template, e.g. proxy-c gateway",
            Self::Attribute => "KDL key=value, e.g. enabled=#true or shard=blue",
            Self::RemoveAttribute => "Name of the attribute to remove",
            Self::Label => "New display label",
            Self::Wire => "Endpoints, e.g. self.request auth.request or pool.session self.session",
            Self::Input | Self::Output | Self::TemplateIn | Self::TemplateOut => {
                "Logical port name, e.g. request"
            }
            Self::Connect => "Edge key, output and input, e.g. lookup proxy-a.session db.direct",
            Self::Extract => "New reusable template name, e.g. worker",
            Self::Fork => "New independent template name, e.g. gateway-v2",
        }
    }

    fn parse(self, text: &str, selected: Option<&str>) -> anyhow::Result<ModelEdit> {
        let words = text.split_whitespace().collect::<Vec<_>>();
        let component = selected.unwrap_or_default().to_owned();
        Ok(match (self, words.as_slice()) {
            (Self::Add, [key]) => ModelEdit::Add {
                key: key.to_string(),
                template: None,
            },
            (Self::Instance, [key, t]) => ModelEdit::Add {
                key: key.to_string(),
                template: Some(t.to_string()),
            },
            (Self::Attribute, _) => {
                let Some((key, value)) = text.split_once('=') else {
                    anyhow::bail!("{}", self.hint())
                };
                ModelEdit::Attribute {
                    component,
                    key: key.trim().into(),
                    value: Some(value.trim().into()),
                }
            }
            (Self::RemoveAttribute, [_, ..]) => ModelEdit::Attribute {
                component,
                key: text.trim().into(),
                value: None,
            },
            (Self::Label, [_, ..]) => ModelEdit::Label {
                component,
                label: text.trim().into(),
            },
            (Self::Input | Self::Output, [name]) => ModelEdit::Port {
                component,
                name: name.to_string(),
                output: matches!(self, Self::Output),
            },
            (Self::Wire, [from, to]) => ModelEdit::Wire {
                from: from.to_string(),
                to: to.to_string(),
            },
            (Self::TemplateIn | Self::TemplateOut, [name]) => ModelEdit::Port {
                component: "self".into(),
                name: name.to_string(),
                output: matches!(self, Self::TemplateOut),
            },
            (Self::Connect, [key, from, to]) => ModelEdit::Connect {
                key: key.to_string(),
                from: from.to_string(),
                to: to.to_string(),
            },
            (Self::Extract, [name]) => ModelEdit::Extract {
                component,
                template: name.to_string(),
            },
            (Self::Fork, [name]) => ModelEdit::Fork {
                component,
                template: name.to_string(),
            },
            _ => anyhow::bail!("{}", self.hint()),
        })
    }
}

impl Editor {
    pub fn submit_model(&mut self, command: Command, text: &str, w: &Window) -> anyhow::Result<()> {
        let edit = command.parse(text, self.selected.as_deref())?;
        if let ModelEdit::Label { component, label } = &edit
            && self
                .project
                .model
                .nodes
                .get(component)
                .is_some_and(|n| n.label == *label)
        {
            return Ok(());
        }
        self.project.edit_model(edit.clone())?;

        self.rebuild();
        match edit {
            ModelEdit::Add { key, .. } => {
                self.selected = Some(key);
                self.action(Action::Fit, w);
            }
            ModelEdit::Extract { template, .. } => {
                self.status = format!("Extracted {template}   ·   Ctrl-click to edit the template")
            }
            ModelEdit::Fork { template, .. } => {
                self.status = format!(
                    "Forked to {template}   ·   Ctrl-click the instance to edit its template"
                );
            }
            _ => self.status = "Model updated   ·   Save to write changes".into(),
        }
        Ok(())
    }

    pub fn step_history(&mut self, undo: bool) {
        let dir = if undo {
            HistoryDirection::Undo
        } else {
            HistoryDirection::Redo
        };
        match self.project.step_history(dir) {
            Ok(true) => {
                self.prune_tabs();
                self.status.clear();
                self.rebuild();
            }
            Ok(false) => (),
            Err(e) => {
                let action = if undo { "undo" } else { "redo" };
                self.status = format!("Cannot {action} · {e:#}");
            }
        }
    }
}
