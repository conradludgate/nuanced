use super::*;
use nuanced_kdl::{Consumer, Location, Template};

pub(super) enum Target {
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

    pub(super) fn visit(&mut self, target: Target, w: &Window) {
        match target {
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
                let mut key = usage.component.as_str();
                while !key.is_empty() && !self.scene.boxes.contains_key(key) {
                    if self.project.layout.hidden.contains(key) {
                        self.status = format!("{location}   ·   {key} is hidden in this layout");
                        return;
                    }
                    key = parent(key);
                }
                if let Some(r) = self.scene.boxes.get(key) {
                    self.selected = Some(key.into());
                    let size =
                        viewport(w) - pt(if self.inspect { inspector::WIDTH } else { 0. }, 0.);
                    self.camera.origin =
                        size * 0.5 + pt(0., 14.) - (r.pos + r.size * 0.5) * self.camera.scale;
                }
                self.status = format!("{}   ·   {location}", usage.component);
            }
        }
    }
}

impl Palette {
    fn add_target(&mut self, label: String, target: Target) {
        self.commands
            .push((Choice::Target(self.targets.len()), label));
        self.targets.push(target);
    }
}
