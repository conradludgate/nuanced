use super::*;

pub enum History {
    Layout(Box<Layout>),
    Model(ModelEdit),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Command {
    Add,
    Instance,
    Label,
    Input,
    Output,
    Connect,
    Wire,
    TemplateIn,
    TemplateOut,
    Fork,
}

impl Command {
    pub fn hint(self) -> &'static str {
        match self {
            Self::Add => "Component key, e.g. cache",
            Self::Instance => "Instance key and template, e.g. proxy-c gateway",
            Self::Label => "New display label",
            Self::Wire => "Endpoints, e.g. self.request auth.request or pool.session self.session",
            Self::Input | Self::Output | Self::TemplateIn | Self::TemplateOut => {
                "Logical port name, e.g. request"
            }
            Self::Connect => "Edge key, output and input, e.g. lookup proxy-a.session db.direct",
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
        self.project.edit_model(edit.clone())?;
        self.history.push(History::Model(edit.clone()));
        self.redo.clear();
        self.rebuild();
        match edit {
            ModelEdit::Add { key, .. } => {
                self.selected = Some(key);
                self.action(Action::Fit, w);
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
        let (from, to) = if undo {
            (&mut self.history, &mut self.redo)
        } else {
            (&mut self.redo, &mut self.history)
        };
        let Some(entry) = from.pop() else { return };
        match entry {
            History::Layout(mut l) => {
                if let Err(message) =
                    l.validate_references(&self.project.model, &self.project.layout.defaults)
                {
                    let action = if undo { "undo" } else { "redo" };
                    self.status = format!("Cannot {action} · {message}. Restore it and retry.");
                    from.push(History::Layout(l));
                    return;
                }
                std::mem::swap(&mut self.project.layout, &mut *l);
                to.push(History::Layout(l));
                self.project.refresh();
            }
            History::Model(edit) => {
                let result = if undo {
                    self.project.undo_model(&edit)
                } else {
                    self.project.edit_model(edit.clone())
                };
                if let Err(error) = result {
                    self.status = format!("{error:#}");
                    from.push(History::Model(edit));
                    return;
                }
                to.push(History::Model(edit));
                self.prune_tabs();
            }
        }
        self.rebuild();
    }
}
