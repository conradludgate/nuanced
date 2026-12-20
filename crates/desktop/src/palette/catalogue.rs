use super::*;
use nuanced_kdl::{Consumer, Location, Template};

pub(super) enum Target {
    Diagnostic(String),
    Component(String),
    Template(String),
    Use(Consumer),
}

fn site(location: &Location) -> String {
    let draft = if location.draft { "   ·   draft" } else { "" };
    format!("{}:{}{draft}", location.path.display(), location.line)
}

impl Editor {
    pub(super) fn selected_template(&self) -> Option<&str> {
        self.selected
            .as_ref()
            .and_then(|id| self.project.model.nodes[id].template.as_deref())
            .or_else(|| self.project.name.strip_prefix('@'))
    }

    pub(crate) fn catalogue(&mut self, uses: bool) {
        let entries = match self.project.catalogue() {
            Ok(entries) => entries,
            Err(e) => {
                self.status = format!("Cannot read catalogue · {e:#}");
                return;
            }
        };
        let mut menu = Palette {
            title: "Local templates".into(),
            ..Palette::empty()
        };
        if uses {
            let Some(template) = self.selected_template() else {
                return;
            };
            menu.title = format!("Direct consumers of {template}");
            if let Some(entry) = entries.into_iter().find(|t| t.name == template) {
                for usage in entry.consumers {
                    let scope = match usage.scope.as_str() {
                        "" => "system",
                        other => other,
                    };
                    let label = format!(
                        "{scope}   /   {}\n{}",
                        usage.component,
                        site(&usage.location)
                    );
                    menu.add_target(label, Target::Use(usage));
                }
            }
        } else {
            for Template {
                name,
                label,
                inputs,
                outputs,
                location,
                consumers,
                ..
            } in entries
            {
                let title = label
                    .filter(|l| !l.eq_ignore_ascii_case(&name))
                    .map_or_else(|| name.clone(), |label| format!("{name}   ·   {label}"));
                let signature = match (inputs.is_empty(), outputs.is_empty()) {
                    (true, true) => String::new(),
                    (true, false) => format!("   ·   Out   {}", outputs.join(", ")),
                    (false, true) => format!("   ·   In   {}", inputs.join(", ")),
                    (false, false) => {
                        format!("   ·   {} → {}", inputs.join(", "), outputs.join(", "))
                    }
                };
                let count = consumers.len();
                let suffix = if count == 1 { "" } else { "s" };
                menu.add_target(
                    format!(
                        "{title}{signature}\n{}   ·   {count} use{suffix}",
                        site(&location)
                    ),
                    Target::Template(name),
                );
            }
        }
        self.palette = Some(menu);
    }

    // r[impl component.attributes]
    // r[impl component.metadata]
    pub(super) fn find_components(&mut self) {
        let mut menu = Palette {
            title: "Components   ·   Filter by name, key=value or ID".into(),
            ..Palette::empty()
        };
        for (id, node) in &self.project.model.nodes {
            if id.is_empty() {
                continue;
            }
            let mut details: Vec<_> = node
                .attributes
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect();
            if let Some(identity) = &node.persistent_id {
                details.push(identity.clone());
            }
            let mut label = format!("{id}   ·   {}", node.label);
            if !details.is_empty() {
                label.push('\n');
                label.push_str(&details.join("   ·   "));
            }
            menu.add_target(label, Target::Component(id.clone()));
        }
        self.palette = Some(menu);
    }

    fn reveal_component(&mut self, id: &str, detail: String, w: &Window) {
        let mut key = id;
        while !key.is_empty() && !self.scene.boxes.contains_key(key) {
            if self.resolved.hidden.contains(key) {
                self.status = format!("{key} is hidden   ·   {detail}");
                return;
            }
            key = parent(key);
        }
        if let Some(r) = self.scene.boxes.get(key) {
            self.selected = Some(key.into());
            self.camera.origin = self.canvas_size(w) * 0.5 + pt(0., 14.)
                - (r.pos + r.size * 0.5) * self.camera.scale;
        }
        self.status = detail;
    }

    pub(super) fn visit(&mut self, target: Target, w: &Window) {
        match target {
            Target::Diagnostic(issue) => self.status = issue,
            Target::Component(id) => {
                let node = &self.project.model.nodes[&id];
                let mut detail = id.clone();
                for (k, v) in &node.attributes {
                    detail.push_str(&format!("   ·   {k}={v}"));
                }
                self.reveal_component(&id, detail, w);
            }
            Target::Template(name) => {
                self.open(&format!("@{name}"), w);
                self.selected = None;
                self.status = format!("{name}   ·   Search for consumers in Commands");
            }
            Target::Use(usage) => {
                let location = site(&usage.location);
                let Some(name) = self.project.consumer_view(&usage.scope).map(str::to_owned) else {
                    self.status = format!("{location}   ·   No layout for this model");
                    return;
                };
                self.open(&name, w);
                self.reveal_component(
                    &usage.component,
                    format!("{}   ·   {location}", usage.component),
                    w,
                );
            }
        }
    }
}

impl Palette {
    pub(super) fn add_target(&mut self, label: String, target: Target) {
        self.commands
            .push((Choice::Target(self.targets.len()), label));
        self.targets.push(target);
    }
}
