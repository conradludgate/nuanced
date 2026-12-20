//! Suggested names live outside the editable buffer. The first edit dismisses
//! the suggestion for this prompt, even if the user later clears the text.
use super::*;

fn available(base: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut candidate = base.to_owned();
    let mut n = 1;
    while taken(&candidate) {
        n += 1;
        candidate = format!("{base}-{n}");
    }
    candidate
}

// Generated artifact names must also work as filenames in a checkout.
fn stem(name: &str) -> String {
    let key = name
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if key.is_empty() || key == "self" {
        "item".into()
    } else {
        key
    }
}

impl Editor {
    pub fn free_key(&self, base: &str) -> String {
        let m = &self.project.model;
        available(base, |key| {
            m.nodes.contains_key(key) || m.links.iter().any(|e| e.scope.is_empty() && e.name == key)
        })
    }

    fn suggest_name(&self, p: &Palette) -> Option<String> {
        use Command::*;
        let project = &self.project;
        let nodes = &project.model.nodes;
        let selected = self.selected.as_deref();
        Some(match p.prompt? {
            Prompt::Edge => {
                let (from, to) = p.endpoints.as_ref()?;
                let (src, out) = from.split_once('.')?;
                let (dst, input) = to.split_once('.')?;
                let mut key = stem(src);
                if nodes[src].outputs.len() > 1 {
                    key.push_str(&format!("-{}", stem(out)));
                }
                key.push_str(&format!("-to-{}", stem(dst)));
                if nodes[dst].inputs.len() > 1 {
                    key.push_str(&format!("-{}", stem(input)));
                }
                self.free_key(&key)
            }
            Prompt::Model(Add) => self.free_key("component"),
            Prompt::Model(Label) => nodes[selected?].label.clone(),
            Prompt::Model(cmd @ (Input | Output | TemplateIn | TemplateOut)) => {
                let id = if matches!(cmd, TemplateIn | TemplateOut) {
                    ""
                } else {
                    selected?
                };
                let node = &nodes[id];
                let base = if matches!(cmd, Input | TemplateIn) {
                    "request"
                } else {
                    "response"
                };
                available(base, |name| {
                    node.inputs
                        .iter()
                        .chain(&node.outputs)
                        .any(|port| port == name)
                })
            }
            Prompt::Model(cmd @ (Extract | Fork)) => {
                let id = selected?;
                let base = if cmd == Fork {
                    format!("{}-copy", stem(nodes[id].template.as_deref()?))
                } else {
                    stem(id)
                };
                let names = project.names();
                available(&base, |name| {
                    names.iter().any(|key| key.strip_prefix('@') == Some(name))
                })
            }
            Prompt::View(duplicate) => {
                let names = project.names();
                let base = if duplicate {
                    format!("{}-copy", stem(&project.name))
                } else if names.iter().any(|n| n == "overview") {
                    "details".into()
                } else {
                    "overview".into()
                };
                available(&base, |key| names.iter().any(|n| n == key))
            }
            Prompt::Publish => {
                let step = self.sketches.get(&project.name)?.steps.first()?;
                let names = project.flow_names();
                available(&format!("{}-flow", stem(step)), |key| {
                    names.iter().any(|n| n == key)
                })
            }
            Prompt::Export(_) => {
                let base = available(&stem(&project.name), |key| {
                    std::path::Path::new(&format!("{key}.svg")).exists()
                });
                format!("{base}.svg")
            }
            Prompt::NewProject => {
                available("nuanced-project", |key| std::path::Path::new(key).exists())
            }
            _ => return None,
        })
    }

    // r[impl creation.naming]
    pub fn open_prompt(&mut self, mut prompt: Palette, at: XY) {
        prompt.suggestion = self.suggest_name(&prompt);
        if prompt.suggestion.is_some() {
            prompt.cursor = Some(at);
        }
        self.palette = Some(prompt);
    }
}
