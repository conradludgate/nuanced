//! Window-local agent sessions. Only the GPUI thread can mutate the editor.
use super::*;
use anyhow::{Context as _, Result, bail, ensure};
use serde_json::{Value, json};

mod daemon;
mod protocol;
pub use daemon::daemon;
#[cfg(unix)]
mod acp;
#[cfg(unix)]
mod chat;
#[cfg(unix)]
mod settings;
#[cfg(unix)]
mod socket;
#[cfg(unix)]
pub use socket::bridge;

#[derive(Default)]
pub struct Agents {
    #[cfg(unix)]
    pub chat: chat::Chat,
    #[cfg(unix)]
    pub settings: Option<settings::Page>,
    pub peers: BTreeMap<u64, Peer>,
    pub changes: Vec<Change>,
    pub revision: u64,
}

pub struct Peer {
    pub name: String,
    pub view: String,
    pub selection: BTreeSet<String>,
}

pub struct Change {
    pub author: String,
    pub view: String,
    pub reason: String,
    pub diff: String,
    pub receipt: nuanced_kdl::Receipt,
}

pub enum Reply {
    Text(Value),
    Render(String, bool),
}

fn field<'a>(value: &'a Value, key: &str) -> Result<&'a str> {
    let s = value[key]
        .as_str()
        .with_context(|| format!("Expected {key}"))?;
    ensure!(
        !s.trim().is_empty() && s.len() <= 512 && !s.chars().any(char::is_control),
        "Invalid {key}"
    );
    Ok(s)
}

fn inspect(project: &Project, scene: &Scene, revision: u64) -> Value {
    let m = &project.model;
    let components: Vec<_> = scene.order.iter().map(|key| {
            let node = &m.nodes[key];
            let local = scene.local(key);
            let r = scene.boxes[key];
            json!({
                "id":key, "label":node.label, "inputs":node.inputs, "outputs":node.outputs,
                "template":node.template, "parent":parent(key), "expandable":!node.children.is_empty(),
                "expanded":project.layout.expanded.contains(key),
                "x":local.x, "y":local.y, "width":r.size.x, "height":r.size.y
            })
        }).collect();
    let links: Vec<_> = scene
        .links
        .iter()
        .map(|i| {
            let link = &m.links[*i];
            json!({
                "name":link.name, "scope":link.scope,
                "from":format!("{}.{}",link.from.node,link.from.name),
                "to":format!("{}.{}",link.to.node,link.to.name)
            })
        })
        .collect();
    let templates: Vec<_> = project
        .names()
        .into_iter()
        .filter(|n| n.starts_with('@'))
        .collect();
    let primitives: Vec<_> = nuanced_core::PRIMITIVES.iter().map(|p| p.key).collect();
    json!({
        "view":project.name, "model":project.model_name(), "revision":revision,
        "views":project.names(),
         "components":components,
        "connections":links, "dirty":project.dirty(), "templates":templates, "primitives":primitives
    })
}

fn apply(
    project: &mut Project,
    scene: &Scene,
    tool: &str,
    args: &Value,
    selection: &mut BTreeSet<String>,
) -> Result<String> {
    let diff = if tool == "nuanced_layout" {
        let updates = args["updates"].as_array().context("Expected updates")?;
        ensure!(
            !updates.is_empty() && updates.len() <= 512,
            "Expected 1–512 updates"
        );
        let mut next = project.layout.clone();
        let mut lines = vec![];
        for update in updates {
            let key = field(update, "id")?;
            ensure!(scene.boxes.contains_key(key), "No visible component {key}");
            ensure!(
                selection.insert(key.to_string()),
                "Duplicate component {key}"
            );
            ensure!(
                update.get("x").is_some()
                    || update.get("y").is_some()
                    || update.get("expanded").is_some(),
                "Provide x and y, or expanded"
            );
            if update.get("x").is_some() || update.get("y").is_some() {
                let coord = |name: &str| {
                    update[name]
                        .as_i64()
                        .filter(|c| (-16000000..=16000000).contains(c))
                        .map(|c| c as f32)
                        .context("Use integer x and y within ±16000000")
                };
                let end = pt(coord("x")?, coord("y")?);
                let start = scene.local(key);
                if start != end {
                    next.set_position(key.to_string(), start, end);
                    lines.push(format!(
                        "{key}   ({}, {}) → ({}, {})",
                        start.x, start.y, end.x, end.y
                    ));
                }
            }
            if let Some(expanded) = update.get("expanded") {
                let open = expanded.as_bool().context("Expected boolean expanded")?;
                ensure!(
                    !project.model.nodes[key].children.is_empty(),
                    "Not a group: {key}"
                );
                if next.expanded.contains(key) != open {
                    next.toggle(key);
                    lines.push(format!(
                        "{key}   {}",
                        if open {
                            "collapsed → expanded"
                        } else {
                            "expanded → collapsed"
                        }
                    ));
                }
            }
        }
        ensure!(!project.layout.same_authored(&next), "No layout change");
        project.edit_layout(|l| *l = next)?;
        lines.join("\n")
    } else {
        let key = field(args, "id")?.to_string();
        let (edit, description) = match tool {
            "nuanced_rename" => {
                ensure!(parent(&key).is_empty(), "Open the owning template first");
                let old = &project
                    .model
                    .nodes
                    .get(&key)
                    .context("Unknown component")?
                    .label;
                let label = field(args, "label")?.to_string();
                ensure!(old != &label, "Label unchanged");
                let diff = format!("{key}   {old} → {label}");
                (
                    ModelEdit::Label {
                        component: key.clone(),
                        label,
                    },
                    diff,
                )
            }
            "nuanced_add" => {
                let kind = field(args, "kind")?.to_string();
                let edit = if let Some(template) = kind.strip_prefix('@') {
                    ModelEdit::Add {
                        key: key.clone(),
                        template: Some(template.into()),
                    }
                } else {
                    ModelEdit::Primitive {
                        key: key.clone(),
                        kind: kind.clone(),
                    }
                };
                (edit, format!("+ {key}   {kind}"))
            }
            "nuanced_port" => {
                let name = field(args, "name")?.to_owned();
                let direction = field(args, "direction")?;
                ensure!(
                    matches!(direction, "input" | "output"),
                    "Choose input or output"
                );
                let diff = format!("+ {direction}   {key}.{name}");
                (
                    ModelEdit::Port {
                        component: key.clone(),
                        name,
                        output: direction == "output",
                    },
                    diff,
                )
            }
            "nuanced_connect" => {
                let from = field(args, "from")?.to_string();
                let to = field(args, "to")?.to_string();
                for port in [&from, &to] {
                    selection.insert(
                        port.split_once('.')
                            .context("Expected component.port")?
                            .0
                            .to_string(),
                    );
                }
                let diff = format!("+ {key}   {from} → {to}");
                (
                    ModelEdit::Connect {
                        key: key.clone(),
                        from,
                        to,
                    },
                    diff,
                )
            }
            _ => bail!("Unknown tool"),
        };
        if selection.is_empty() {
            selection.insert(key);
        }
        project.edit_model(edit)?;
        description
    };
    Ok(diff)
}

impl Editor {
    fn inspect_agent(&self, id: u64) -> Value {
        let peers: Vec<_> = self
            .agents
            .peers
            .iter()
            .map(|(key, p)| json!({"id":key,"name":p.name,"view":p.view,"selection":p.selection}))
            .collect();
        let user: BTreeSet<_> = self.group.iter().chain(self.selected.iter()).collect();
        let mut result = inspect(&self.project, &self.scene, self.agents.revision);
        result["participants"] = json!(peers);
        result["userSelection"] = json!(user);
        result["agent"] = json!(id);
        result["flow"] = json!(self.reader.as_ref().map(|r| r.name()));
        result
    }

    // r[impl agent.live]
    // r[impl agent.interaction]
    fn agent_call(&mut self, id: u64, tool: &str, args: &Value) -> Result<Reply> {
        ensure!(self.agents.peers.contains_key(&id), "Session ended");
        ensure!(self.review.is_none(), "Leave migration review first");
        if tool == "nuanced_render" {
            let format = field(args, "format")?;
            ensure!(matches!(format, "png" | "svg"), "Choose png or svg");
            return Ok(Reply::Render(self.render_svg(), format == "png"));
        }
        ensure!(
            self.gesture.is_none() && self.relaxation.is_none(),
            "Gesture or physics in progress, retry when idle"
        );
        if tool == "nuanced_inspect" {
            return Ok(Reply::Text(self.inspect_agent(id)));
        }
        ensure!(
            args["revision"].as_u64() == Some(self.agents.revision)
                && args["view"].as_str() == Some(&self.project.name),
            "Stale view or revision. Inspect again."
        );
        let mut selection = BTreeSet::new();
        if tool == "nuanced_select" {
            for v in args["ids"].as_array().context("Expected ids")? {
                let key = v.as_str().context("Expected an id")?;
                ensure!(
                    self.scene.boxes.contains_key(key),
                    "No visible component {key}"
                );
                selection.insert(key.to_owned());
            }
            let peer = self.agents.peers.get_mut(&id).unwrap();
            peer.view = self.project.name.clone();
            peer.selection = selection;
            return Ok(Reply::Text(json!({"selection":peer.selection})));
        }
        ensure!(
            self.palette.is_none()
                && !self.sketching
                && self.reader.is_none()
                && self.picking.is_none(),
            "Finish the prompt, sketch, flow or inspector pick before editing"
        );
        let reason = field(args, "reason")?.to_owned();
        let diff = apply(&mut self.project, &self.scene, tool, args, &mut selection)?;
        let peer = self.agents.peers.get_mut(&id).unwrap();
        peer.selection = selection;
        peer.view = self.project.name.clone();
        let author = peer.name.clone();
        let request = self.agents.changes.len() + 1;
        self.agents.changes.push(Change {
            author: author.clone(),
            view: self.project.name.clone(),
            reason: reason.clone(),
            diff: diff.clone(),
            receipt: self.project.receipt().expect("edit recorded"),
        });
        self.rebuild_preserving_user();
        self.status =
            format!("{author}   ·   #{request}   {reason}   ·   Commands → Agent activity");
        Ok(Reply::Text(
            json!({"request":request,"author":author,"diff":diff,"revision":self.agents.revision,"view":self.project.name}),
        ))
    }

    fn rebuild_preserving_user(&mut self) {
        let mut group = std::mem::take(&mut self.group);
        self.rebuild();
        group.retain(|key| self.scene.boxes.contains_key(key));
        self.group = group;
    }

    pub fn undo_agent(&mut self, index: usize) {
        let change = &self.agents.changes[index];
        if self.review.is_some()
            || self.picking.is_some()
            || self.reader.is_some()
            || self.sketching
            || self.gesture.is_some()
            || self.relaxation.is_some()
        {
            self.status = "Finish the current interaction before undoing an agent request".into();
            return;
        }
        let undo = || -> Result<Project> {
            #[cfg(unix)]
            let edits = self.agents.chat.request(index)?;
            #[cfg(not(unix))]
            let edits = vec![index];
            ensure!(
                edits.iter().any(|&i| self
                    .project
                    .request_index(&self.agents.changes[i].receipt)
                    .is_some()),
                "Already undone"
            );
            let mut next = self.project.clone();
            for i in edits.into_iter().rev() {
                let receipt = &self.agents.changes[i].receipt;
                if next.request_index(receipt).is_some() {
                    next.undo_request(receipt)?;
                }
            }
            Ok(next)
        };
        match undo() {
            Ok(next) => {
                self.project = next;
                self.status = format!("Undid {} request #{}", change.author, index + 1);
                self.rebuild_preserving_user();
            }
            Err(e) => self.status = format!("Cannot undo #{}   ·   {e:#}", index + 1),
        }
    }
}

#[cfg(test)]
mod tests;
