//! The command palette holds a fixed list while it is open. Link indices
//! refer to that model revision. Only scoped keys cross into the layout.
use super::{Action, Editor};
use nuanced_core::LinkId;

#[derive(Clone, Copy)]
pub enum Visibility {
    HideSelection,
    HideConnection(usize),
    ShowComponent(usize),
    ShowConnection(usize),
    ShowAll,
}

fn describe(link: &LinkId) -> String {
    match link {
        LinkId::Edge(key) => format!("edge {key}"),
        LinkId::Wire { scope, from, to } => format!("wire {scope}   ·   {from} → {to}"),
    }
}

impl Editor {
    // r[impl layout.visibility]
    pub fn visibility_commands(&self, commands: &mut Vec<(Action, String)>) {
        use Visibility::*;
        let mut add = |action, label| commands.push((Action::Visibility(action), label));
        if let Some(id) = &self.selected {
            add(HideSelection, format!("Hide component {id}"));
            for &index in &self.scene.links {
                let link = &self.project.model.links[index];
                if link.from.node == *id || link.to.node == *id {
                    let name = describe(&link.id());
                    let label = if link.scope != link.from.node && link.scope != link.to.node {
                        format!("Hide {name}   ·   {} → {}", link.from.name, link.to.name)
                    } else {
                        format!("Hide {name}")
                    };
                    add(HideConnection(index), label);
                }
            }
        }
        let l = &self.project.layout;
        for (i, id) in l.hidden.iter().enumerate() {
            add(ShowComponent(i), format!("Show component {id}"));
        }
        for (i, link) in l.hidden_links.iter().enumerate() {
            add(ShowConnection(i), format!("Show {}", describe(link)));
        }
        if !l.hidden.is_empty() || !l.hidden_links.is_empty() {
            add(ShowAll, "Show all hidden components and connections".into());
        }
    }

    pub fn visibility(&mut self, action: Visibility) {
        use Visibility::*;
        match action {
            HideSelection => {
                if let Some(id) = self.selected.clone() {
                    self.edit(|l| {
                        l.hidden.insert(id);
                    });
                }
            }
            HideConnection(index) => {
                let key = self.project.model.links[index].id();
                self.edit(|l| {
                    l.hidden_links.insert(key);
                });
            }
            ShowComponent(index) => self.edit(|l| {
                if let Some(key) = l.hidden.iter().nth(index).cloned() {
                    l.hidden.remove(&key);
                }
            }),
            ShowConnection(index) => self.edit(|l| {
                if let Some(key) = l.hidden_links.iter().nth(index).cloned() {
                    l.hidden_links.remove(&key);
                }
            }),
            ShowAll => self.edit(|l| {
                l.hidden.clear();
                l.hidden_links.clear();
            }),
        }
        if self.status.is_empty() && matches!(action, HideSelection | HideConnection(_)) {
            self.status = "Hidden in this view   ·   Search for Show in Commands to restore".into();
        }
    }
}
