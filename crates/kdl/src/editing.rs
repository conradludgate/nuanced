//! Structural edits are replayed against the owning KDL declaration. Resolve
//! the candidate workspace before publishing it to the editor or to disk.
use super::*;
use save::token;

type Documents = BTreeMap<PathBuf, String>;

#[derive(Debug, Clone)]
pub(crate) struct Change {
    pub owner: String,
    scope: String,
    edit: ModelEdit,
    created: Documents,
}

// The empty scope covers draft-1 projects with loose top-level declarations.
fn locate(
    files: &Documents,
    scope: &str,
    component: Option<&str>,
) -> Result<(PathBuf, Option<KdlNode>)> {
    let (kind, name) = scope
        .strip_prefix('@')
        .map_or(("model", scope), |t| ("template", t));
    // New members append to the last fragment, preserving declaration order.
    for (path, text) in files.iter().rev() {
        let doc = parse(text)?;
        for n in doc.nodes().iter().rev() {
            if scope.is_empty() {
                if n.name().value() == "component"
                    && component.is_none_or(|c| arg(n, 0).ok() == Some(c))
                {
                    return Ok((path.clone(), component.map(|_| n.clone())));
                }
            } else if n.name().value() == kind && arg(n, 0)? == name {
                if let Some(c) = component {
                    if let Some(child) = body(n).iter().find(|child| {
                        child.name().value() == "component" && arg(child, 0).ok() == Some(c)
                    }) {
                        return Ok((path.clone(), Some(child.clone())));
                    }
                } else {
                    return Ok((path.clone(), Some(n.clone())));
                }
            }
        }
    }
    bail!("No matching declaration in this document. Open the owning template to edit its children")
}

fn value_range(text: &str, entry: &kdl::KdlEntry) -> Result<std::ops::Range<usize>> {
    let span = entry.span();
    let end = span.offset() + span.len();
    let repr = &entry.format().context("missing entry format")?.value_repr;
    ensure!(
        text[span.offset()..end].ends_with(repr),
        "unexpected token span"
    );
    Ok(end - repr.len()..end)
}

fn append(text: &mut String, node: Option<&KdlNode>, line: String) -> Result<()> {
    if let Some(n) = node {
        // Preserve compact one-line port declarations and their indentation.
        let span = n.span();
        let raw = &text[span.offset()..span.offset() + span.len()];
        if n.children().is_some()
            && !raw.contains('\n')
            && let Some(prefix) = raw.strip_suffix('}')
        {
            let before = prefix.trim_end();
            let separator = if before.ends_with('{') || before.ends_with(';') {
                " "
            } else {
                "; "
            };
            text.insert_str(span.offset() + before.len(), &format!("{separator}{line}"));
            return Ok(());
        }
        let mut edits = vec![];
        save::append(text, n, vec![line], &mut edits)?;
        for (range, value) in edits {
            text.replace_range(range, &value)
        }
    } else {
        let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
        if !text.ends_with('\n') {
            text.push_str(eol)
        }
        text.push_str(&line);
        text.push_str(eol);
    }
    Ok(())
}

// The selected instance keeps its identity. The new template and its
// copied declarations must not claim identifiers from the source.
fn drop_copied_ids(n: &KdlNode, offset: usize, text: &mut String) {
    for c in body(n)
        .iter()
        .rev()
        .filter(|c| c.name().value() == "component")
    {
        drop_copied_ids(c, offset, text);
    }
    if let Some(field) = n.entry("id") {
        let span = field.span();
        let at = span.offset() - offset;
        let start = at - usize::from(text[..at].ends_with(' '));
        text.replace_range(start..at + span.len(), "");
    }
}

impl Change {
    fn apply(&self, files: &mut Documents) -> Result<()> {
        for (path, data) in &self.created {
            ensure!(
                !files.contains_key(path),
                "{} already exists",
                path.display()
            );
            files.insert(path.clone(), data.clone());
        }
        let component = match &self.edit {
            ModelEdit::Port { component, .. }
                if component == "self" && self.scope.starts_with('@') =>
            {
                None
            }
            ModelEdit::Label { component, .. }
            | ModelEdit::Port { component, .. }
            | ModelEdit::Fork { component, .. } => Some(component.as_str()),
            _ => None,
        };
        let (path, n) = locate(files, &self.scope, component)?;
        let text = files.get_mut(&path).unwrap();
        match &self.edit {
            ModelEdit::Add { key, template } => {
                let suffix = template
                    .as_ref()
                    .map(|t| format!(" template={}", token(t)))
                    .unwrap_or_default();
                append(
                    text,
                    n.as_ref(),
                    format!("component {}{suffix}", token(key)),
                )?;
            }
            ModelEdit::Wire { from, to } => {
                ensure!(
                    self.scope.starts_with('@'),
                    "Open a template to wire its boundary"
                );
                append(
                    text,
                    n.as_ref(),
                    format!("wire {} {}", token(from), token(to)),
                )?;
            }
            ModelEdit::Connect { key, from, to } => {
                append(
                    text,
                    n.as_ref(),
                    format!("edge {} {} {}", token(key), token(from), token(to)),
                )?;
            }
            ModelEdit::Port { name, output, .. } => {
                let n = n.as_ref().unwrap();
                ensure!(
                    n.get("template").is_none(),
                    "Open the template to edit its interface"
                );
                ensure!(!name.is_empty() && !name.contains('.'), "invalid port name");
                append(
                    text,
                    Some(n),
                    format!("{} {}", if *output { "out" } else { "in" }, token(name)),
                )?;
            }
            ModelEdit::Label { label, .. } => {
                let n = n.as_ref().unwrap();
                ensure!(!label.trim().is_empty(), "empty label");
                if let Some(e) = n.entry(1).or_else(|| n.entry("label")) {
                    text.replace_range(value_range(text, e)?, &token(label));
                } else {
                    let at = value_range(text, n.entry(0).unwrap())?.end;
                    text.insert_str(at, &format!(" {}", token(label)));
                }
            }
            ModelEdit::Fork { template, .. } => {
                let e = n
                    .as_ref()
                    .unwrap()
                    .entry("template")
                    .context("select a template instance")?;
                text.replace_range(value_range(text, e)?, &token(template));
            }
        }
        Ok(())
    }
}

impl Project {
    pub fn model_name(&self) -> &str {
        self.bindings
            .get(&self.name)
            .map_or(self.name.as_str(), String::as_str)
    }

    pub(crate) fn replay(files: &Documents, changes: &[Change]) -> Result<Documents> {
        let mut result = files.clone();
        for change in changes {
            change.apply(&mut result)?;
        }
        Ok(result)
    }

    // r[impl model.fork]
    fn fork_files(&self, component: &str, template: &str) -> Result<Documents> {
        ensure!(
            !template.is_empty()
                && template
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_')),
            "use letters, digits, - or _ for a template name"
        );
        ensure!(
            !self.models.contains_key(&format!("@{template}")),
            "template already exists"
        );
        let t = self
            .model
            .nodes
            .get(component)
            .and_then(|n| n.template.as_ref())
            .context("select a template instance")?;
        let source = format!("@{t}");
        let files = Self::replay(&self.files, &self.pending)?;
        let (path, n) = locate(&files, &source, None)?;
        let n = n.unwrap();
        let text = &files[&path];
        let span = n.span();
        let name = value_range(text, n.entry(0).unwrap())?;
        let mut definition = text[span.offset()..span.offset() + span.len()].to_string();
        drop_copied_ids(&n, span.offset(), &mut definition);
        definition.replace_range(
            name.start - span.offset()..name.end - span.offset(),
            &token(template),
        );
        let dir = path.parent().unwrap();
        let mut created = BTreeMap::from([(
            dir.join(format!("{template}.template.kdl")),
            format!("nuanced \"draft-1\"\n{definition}\n"),
        )]);
        let layout = self.document(&source);
        let mut lines: Vec<_> = save::records(layout).into_values().collect();
        if !layout.focus.is_empty() {
            lines.push(format!(
                "focus {}",
                layout
                    .focus
                    .iter()
                    .map(|id| token(id))
                    .collect::<Vec<_>>()
                    .join(" ")
            ));
        }
        if !lines.is_empty() {
            created.insert(
                dir.join(format!("{template}.layout.kdl")),
                format!(
                    "nuanced \"draft-1\"\ntemplate-layout {} {{\n    {}\n}}\n",
                    token(template),
                    lines.join("\n    ")
                ),
            );
        }
        Ok(created)
    }

    // r[impl authoring.graphical]
    // r[impl model.edit]
    // r[impl model.template.edit]
    pub fn edit_model(&mut self, edit: ModelEdit) -> Result<()> {
        let scope = self.model_name().to_string();
        let next = self
            .catalog
            .edited(&scope, &edit)
            .map_err(anyhow::Error::msg)?;
        let models = next.views(&self.bindings).map_err(anyhow::Error::msg)?;
        let mut created = Documents::new();
        if let ModelEdit::Fork {
            component,
            template,
        } = &edit
        {
            // A fork must also snapshot source-only declarations such as
            // attributes and paths. Ordinary edits do not touch KDL here.
            created = self.fork_files(component, template)?;
            let paths = Self::replay(&self.files, &self.pending)?;
            for path in created.keys() {
                ensure!(
                    !paths.contains_key(path),
                    "{} already exists",
                    path.display()
                );
            }
            let source = self.model.nodes[component].template.as_ref().unwrap();
            let mut defaults = self.document(&format!("@{source}")).clone();
            defaults.defaults.clear();
            self.originals
                .insert(format!("@{template}"), defaults.clone());
            self.others.insert(format!("@{template}"), defaults);
        }
        self.model = models[&self.name].clone();
        self.catalog = next;
        self.models = models;
        self.pending.push(Change {
            owner: self.name.clone(),
            scope,
            edit,
            created,
        });
        self.refresh();
        Ok(())
    }

    pub fn undo_model(&mut self, edit: &ModelEdit) -> Result<()> {
        let mut changes = self.pending.clone();
        let i = changes
            .iter()
            .rposition(|c| c.owner == self.name)
            .context("model change already saved")?;
        ensure!(&changes[i].edit == edit, "model history changed");
        changes.remove(i);
        *self = self.rebase(self.files.clone(), changes)?;
        Ok(())
    }

    pub(crate) fn rebase(&self, disk: Documents, changes: Vec<Change>) -> Result<Self> {
        let mut next = Self::load(&self.root, Self::replay(&disk, &changes)?)?;
        next.switch(&self.name)?;
        for (name, mut layout) in self.views() {
            layout.defaults.clear();
            if name == self.name {
                next.layout = layout;
            } else if let Some(l) = next.others.get_mut(&name) {
                *l = layout;
            } else {
                ensure!(!self.is_dirty(&name), "undo edits in {name} first");
            }
        }
        // A structural undo must not strand placements in a different view.
        let candidate = next.edited(&next.views())?;
        layouts::read(&candidate, &next.models)?;
        next.files = disk;
        next.pending = changes;
        next.refresh();
        Ok(next)
    }
}
