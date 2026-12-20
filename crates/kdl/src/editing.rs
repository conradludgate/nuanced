//! Structural edits are replayed against the owning KDL declaration. Resolve
//! the candidate workspace before publishing it to the editor or to disk.
use super::*;
use save::token;

/// Stable within one open project. An entry remains identifiable when
/// other participants add, undo, or branch away from later changes.
pub struct Receipt {
    owner: String,
    entry: Entry,
    expanded: BTreeSet<String>,
}

type Documents = BTreeMap<PathBuf, String>;

#[derive(Debug, Clone)]
pub(crate) struct Change {
    fork: Option<(Arc<Definition>, Box<Layout>)>,
    layout_change: Option<Arc<LayoutChange>>,
    imports: Option<Box<library::Imports>>,
    scope: String,
    edit: ModelEdit,
    created: Documents,
}

// The empty scope covers draft-1 projects with loose top-level declarations.
fn locate(
    files: &Sources,
    scope: &str,
    member: Option<(&str, &str)>,
) -> Result<(PathBuf, Option<KdlNode>)> {
    let member_kind = member.map_or("component", |(ty, _)| ty);
    let component = member.map(|(_, id)| id);
    let (kind, name) = scope
        .strip_prefix('@')
        .map_or(("model", scope), |t| ("template", t));
    // New members append to the last fragment, preserving declaration order.
    for (path, doc) in files.syntax.iter().rev() {
        for n in doc.nodes().iter().rev() {
            if scope.is_empty() {
                if n.name().value() == member_kind
                    && component.is_none_or(|c| arg(n, 0).ok() == Some(c))
                {
                    return Ok((path.clone(), component.map(|_| n.clone())));
                }
            } else if n.name().value() == kind && arg(n, 0)? == name {
                if let Some(c) = component {
                    if let Some(child) = body(n).iter().find(|child| {
                        child.name().value() == member_kind && arg(child, 0).ok() == Some(c)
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

pub(super) fn value_range(text: &str, entry: &kdl::KdlEntry) -> Result<std::ops::Range<usize>> {
    let span = entry.span();
    let end = span.offset() + span.len();
    let repr = &entry.format().context("missing entry format")?.value_repr;
    ensure!(
        text[span.offset()..end].ends_with(repr),
        "unexpected token span"
    );
    Ok(end - repr.len()..end)
}

fn append(text: &mut String, node: Option<&KdlNode>, lines: Vec<String>) -> Result<()> {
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
            let line = lines.join("; ");
            text.insert_str(span.offset() + before.len(), &format!("{separator}{line}"));
            return Ok(());
        }
        let mut edits = vec![];
        save::append(text, n, lines, &mut edits)?;
        for (range, value) in edits {
            text.replace_range(range, &value)
        }
    } else {
        let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
        if !text.ends_with('\n') {
            text.push_str(eol)
        }
        text.push_str(&lines.join(eol));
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

fn attribute(text: &mut String, component: &KdlNode, key: &str, value: Option<&str>) -> Result<()> {
    let mut last = None;
    for attrs in body(component)
        .iter()
        .filter(|n| n.name().value() == "attributes")
    {
        last = Some(attrs);
        if let Some(entry) = attrs.entry(key) {
            if let Some(value) = value {
                text.replace_range(value_range(text, entry)?, value);
            } else if attrs.entries().len() == 1 {
                let mut changes = vec![];
                save::remove(text, attrs, &mut changes);
                for (range, replacement) in changes {
                    text.replace_range(range, &replacement)
                }
            } else {
                let span = entry.span();
                let start = span.offset() - usize::from(text[..span.offset()].ends_with(' '));
                text.replace_range(start..span.offset() + span.len(), "");
            }
            return Ok(());
        }
    }
    let field = format!("{}={}", token(key), value.context("Missing attribute")?);
    if let Some(n) = last {
        let end = n.span().offset() + n.span().len();
        text.insert_str(end, &format!(" {field}"));
    } else {
        append(text, Some(component), vec![format!("attributes {field}")])?;
    }
    Ok(())
}

impl Change {
    fn declaration(&self) -> Option<(&str, &str)> {
        match &self.edit {
            ModelEdit::Port { component, .. }
                if component == "self" && self.scope.starts_with('@') =>
            {
                None
            }
            ModelEdit::Disconnect { key } | ModelEdit::Reconnect { key, .. } => Some(("edge", key)),
            ModelEdit::Remove { component }
            | ModelEdit::Attribute { component, .. }
            | ModelEdit::AssignId { component, .. }
            | ModelEdit::Label { component, .. }
            | ModelEdit::Port { component, .. }
            | ModelEdit::Extract { component, .. }
            | ModelEdit::Fork { component, .. } => Some(("component", component)),
            _ => None,
        }
    }

    fn addition(&self) -> Option<String> {
        Some(match &self.edit {
            ModelEdit::Primitive { key, kind } => {
                let preset = primitive(kind)?;
                let mut declarations = vec![];
                for (name, ports) in [("in", preset.inputs), ("out", preset.outputs)] {
                    if !ports.is_empty() {
                        declarations.push(format!("{} {}", name, ports.join(" ")));
                    }
                }
                format!(
                    "component {} {} shape={} {{ {} }}",
                    token(key),
                    token(preset.label),
                    preset.shape,
                    declarations.join("; ")
                )
            }
            ModelEdit::Add { key, template } => {
                let suffix = template
                    .as_ref()
                    .map(|t| format!(" template={}", token(t)))
                    .unwrap_or_default();
                format!("component {}{suffix}", token(key))
            }
            ModelEdit::Wire { from, to } => format!("wire {} {}", token(from), token(to)),
            ModelEdit::Connect { key, from, to } => {
                format!("edge {} {} {}", token(key), token(from), token(to))
            }
            ModelEdit::Port { name, output, .. } => {
                format!("{} {}", if *output { "out" } else { "in" }, token(name))
            }
            _ => return None,
        })
    }

    fn apply<'a>(
        &self,
        files: &mut Sources,
        remaining: &mut std::iter::Peekable<impl Iterator<Item = &'a Change>>,
    ) -> Result<()> {
        for (path, data) in &self.created {
            ensure!(
                !files.text.contains_key(path),
                "{} already exists",
                path.display()
            );
            files.replace(path.clone(), data.clone())?;
        }
        let component = self.declaration();
        let (path, n) = locate(files, &self.scope, component)?;
        let mut updated = files.text[&path].clone();
        let text = &mut updated;
        match &self.edit {
            // r[impl model.reconnect]
            ModelEdit::Reconnect { from, to, .. } => {
                let node = n.as_ref().unwrap();
                for (i, name) in [(2, to), (1, from)] {
                    let e = node.entry(i).context("expected edge endpoint")?;
                    if e.value().as_string() != Some(name) {
                        text.replace_range(value_range(text, e)?, &token(name));
                    }
                }
            }
            ModelEdit::Disconnect { .. } | ModelEdit::Remove { .. } => {
                let mut changes = vec![];
                save::remove(text, n.as_ref().unwrap(), &mut changes);
                for (range, value) in changes {
                    text.replace_range(range, &value)
                }
            }
            ModelEdit::Attribute { key, value, .. } => {
                attribute(text, n.as_ref().unwrap(), key, value.as_deref())?
            }
            ModelEdit::AssignId { id, .. } => {
                let n = n.as_ref().unwrap();
                ensure!(n.get("id").is_none(), "identity already exists");
                let at =
                    value_range(text, n.entries().last().context("missing component key")?)?.end;
                text.insert_str(at, &format!(" id={}", token(id)));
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
            ModelEdit::Extract { template, .. } => {
                let node = n.as_ref().unwrap();
                let start = value_range(text, node.entries().last().context("Missing key")?)?.end;
                let end = node.span().offset() + node.span().len();
                let mut replacement = format!(" template={}", token(template));
                if let Some(mut attrs) = node.children().cloned() {
                    attrs
                        .nodes_mut()
                        .retain(|n| n.name().value() == "attributes");
                    if !attrs.nodes().is_empty() {
                        replacement.push_str(&format!(" {{{attrs}}}"));
                    }
                }
                text.replace_range(start..end, &replacement);
                // The symbol now belongs to the new template.
                if let Some(shape) = node.entry("shape") {
                    let span = shape.span();
                    let start = text[..span.offset()].trim_end_matches([' ', '\t']).len();
                    text.replace_range(start..span.offset() + span.len(), "");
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
            _ => {
                // Adjacent additions to the same declaration are one text
                // insertion. A label or fork needs a fresh span, so it ends
                // the batch even if it concerns the same component.
                let mut lines = vec![self.addition().unwrap()];
                while let Some(next) = remaining.peek()
                    && next.created.is_empty()
                    && next.scope == self.scope
                    && next.declaration() == component
                    && let Some(line) = next.addition()
                {
                    lines.push(line);
                    remaining.next();
                }
                append(text, n.as_ref(), lines)?;
            }
        }
        files.replace(path, updated)
    }
}

impl Project {
    /// Only a direct declaration can acquire an ID here. A child copied
    /// from a template is not unique across that template's instances.
    // r[impl component.uuid]
    // r[impl component.identity]
    pub fn instance_id(&mut self, key: &str) -> Result<String> {
        ensure!(
            !self.name.starts_with('@') && !key.is_empty() && parent(key).is_empty(),
            "select a top-level model component"
        );
        let node = self.model.nodes.get(key).context("unknown component")?;
        if let Some(id) = &node.persistent_id {
            return Ok(id.clone());
        }
        let mut value = uuid::Uuid::now_v7().as_u128();
        let mut digits = [0; 26];
        let alphabet = b"0123456789abcdefghjkmnpqrstvwxyz";
        for digit in digits.iter_mut().rev() {
            *digit = alphabet[(value & 31) as usize];
            value >>= 5;
        }
        let id = format!("inst_{}", std::str::from_utf8(&digits)?);
        self.edit_model(ModelEdit::AssignId {
            component: key.into(),
            id: id.clone(),
        })?;
        Ok(id)
    }

    pub fn model_name(&self) -> &str {
        self.bindings
            .get(&self.name)
            .map_or(self.name.as_str(), String::as_str)
    }

    // Labels have no effect on reference resolution and forks carry their
    // own snapshots. Patch only the final label per declaration in this
    // revision. All intermediate values remain individually undoable.
    fn changes<'a>(&'a self, revision: Revision<'a>) -> impl Iterator<Item = &'a Change> {
        let mut labels = BTreeSet::new();
        let mut changes: Vec<_> = self.history.operations(revision).collect();
        changes.reverse();
        changes.retain(|change| match &change.edit {
            ModelEdit::Remove { component } => {
                labels.remove(&(&change.scope, component));
                true
            }
            ModelEdit::Label { component, .. } => labels.insert((&change.scope, component)),
            _ => true,
        });
        changes.into_iter().rev()
    }

    pub(super) fn replay(&self, revision: Revision<'_>) -> Result<Sources> {
        let mut result = self.initial_files.as_ref().clone();
        let mut changes = self.changes(revision).peekable();
        while let Some(change) = changes.next() {
            change.apply(&mut result, &mut changes)?;
        }
        Ok(result)
    }

    // r[impl model.fork]
    fn fork_files(&self, component: &str, template: &str, layout: &Layout) -> Result<Documents> {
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
        let files = self.replay(Revision::Current)?;
        let (path, definition) = if let Some(t) = &self.model.nodes[component].template {
            let (path, n) = locate(&files, &format!("@{t}"), None)?;
            let n = n.unwrap();
            let text = &files.text[&path];
            let span = n.span();
            let name = value_range(text, n.entry(0).unwrap())?;
            let mut definition = text[span.offset()..span.offset() + span.len()].to_string();
            drop_copied_ids(&n, span.offset(), &mut definition);
            definition.replace_range(
                name.start - span.offset()..name.end - span.offset(),
                &token(template),
            );
            (path, definition)
        } else {
            let (path, node) = locate(&files, self.model_name(), Some(("component", component)))?;
            let mut children = node.unwrap().children().cloned().unwrap_or_default();
            children
                .nodes_mut()
                .retain(|n| n.name().value() != "attributes");
            let shape = self.model.nodes[component]
                .shape
                .as_ref()
                .map(|s| format!(" shape={}", token(s)))
                .unwrap_or_default();
            let definition = format!("template {}{shape} {{{children}}}", token(template));
            let _: KdlDocument = definition
                .parse()
                .context("Cannot extract this declaration")?;
            (path, definition)
        };
        let dir = path.parent().unwrap();
        let mut created = BTreeMap::from([(
            dir.join(format!("{template}.template.kdl")),
            format!("nuanced \"draft-1\"\n{definition}\n"),
        )]);
        let mut lines: Vec<_> = save::records(layout)?.into_values().collect();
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
        for path in created.keys() {
            ensure!(
                !files.text.contains_key(path),
                "{} already exists",
                path.display()
            );
        }
        Ok(created)
    }

    // r[impl authoring.graphical]
    // r[impl model.edit]
    // r[impl model.template.edit]
    pub fn edit_model(&mut self, edit: ModelEdit) -> Result<()> {
        self.apply_edit(edit, None, Default::default())
    }

    pub(crate) fn apply_edit(
        &mut self,
        mut edit: ModelEdit,
        at: Option<Point>,
        mut imports: library::Imports,
    ) -> Result<()> {
        // Accept one KDL scalar. Only its canonical spelling reaches the
        // replay log so input cannot introduce additional declarations.
        if let ModelEdit::Attribute {
            value: Some(value), ..
        } = &mut edit
        {
            let field = format!("attribute {value}")
                .parse::<KdlNode>()
                .context("Expected a KDL value")?;
            ensure!(
                field.entries().len() == 1
                    && field.children().is_none()
                    && field.entry(0).is_some_and(|e| e.ty().is_none()),
                "Expected a single KDL value"
            );
            *value = field.get(0).unwrap().to_string();
        }
        let scope = self.model_name().to_string();
        let imported;
        let base = if imports.definitions.is_empty() {
            &self.catalog
        } else {
            imported = self
                .catalog
                .with_templates(&imports.definitions)
                .map_err(anyhow::Error::msg)?;
            &imported
        };
        let next = base.edited(&scope, &edit).map_err(anyhow::Error::msg)?;
        let models = next.views(&self.bindings).map_err(anyhow::Error::msg)?;
        // With loose declarations the final component owns the model.
        // Removing it would leave the checkout impossible to reopen.
        if matches!(edit, ModelEdit::Remove { .. }) && scope.is_empty() {
            ensure!(
                next.graph("").is_some_and(|m| m.nodes.len() > 1),
                "Keep at least one component in an anonymous model"
            );
        }
        // r[impl model.remove]
        if matches!(
            edit,
            ModelEdit::Disconnect { .. } | ModelEdit::Remove { .. } | ModelEdit::Reconnect { .. }
        ) {
            for key in self.originals.keys() {
                let Some(model) = models.get(key) else {
                    continue;
                };
                if self
                    .models
                    .get(key)
                    .is_some_and(|before| Arc::ptr_eq(before, model))
                {
                    continue;
                }
                self.document(key)
                    .validate_references(model, |t, id| {
                        self.document(&format!("@{t}")).rules.contains_key(id)
                    })
                    .map_err(anyhow::Error::msg)
                    .with_context(|| format!("Layout {key}"))?;
            }
        }
        let mut fork = None;
        let mut created = std::mem::take(&mut imports.files);
        let mut layout_change = None;
        if let (Some(at), ModelEdit::Add { key, .. } | ModelEdit::Primitive { key, .. }) =
            (at, &edit)
        {
            let mut layout = self.layout.clone();
            layout.places.insert(key.clone(), at);
            layout_change = LayoutChange::between(&self.layout, &layout).map(Arc::new);
        }
        // r[impl model.extract]
        if let ModelEdit::Extract {
            component,
            template,
        }
        | ModelEdit::Fork {
            component,
            template,
        } = &edit
        {
            // A fork must also snapshot source-only declarations such as
            // attributes and paths. Ordinary edits do not touch KDL here.
            let mut defaults = if let Some(source) = &self.model.nodes[component].template {
                self.document(&format!("@{source}")).clone()
            } else {
                let mut remaining = self.layout.clone();
                let defaults = remaining.take_internal(component);
                self.check_layout(&remaining)?;
                layout_change = LayoutChange::between(&self.layout, &remaining).map(Arc::new);
                defaults
            };
            defaults.defaults.clear();
            created = self.fork_files(component, template, &defaults)?;
            let key = format!("@{template}");
            ensure!(
                !self.files.text.keys().any(|p| created.contains_key(p)),
                "save the previous fork removal first"
            );
            self.history.forget_empty_track(&key);
            fork = Some((
                next.definition(&key).unwrap().clone(),
                Box::new(defaults.clone()),
            ));
            self.originals
                .insert(format!("@{template}"), defaults.clone());
            self.others.insert(format!("@{template}"), defaults);
        }
        for (key, l) in &imports.layouts {
            self.history.forget_empty_track(key);
            self.originals.insert(key.clone(), l.clone());
            self.others.insert(key.clone(), l.clone());
        }
        if let Some(delta) = &layout_change {
            delta.apply(&mut self.layout, Direction::Redo);
        }
        self.model = models[&self.name].clone();
        self.catalog = next;
        self.models = models;
        self.history.model(
            &self.name,
            Change {
                fork,
                layout_change,
                imports: (!imports.definitions.is_empty()).then(|| Box::new(imports)),
                scope,
                edit,
                created,
            },
        );
        self.refresh();
        Ok(())
    }

    pub(crate) fn catalog_for(&self, revision: Revision<'_>) -> Result<Catalog> {
        self.changes(revision)
            .try_fold(self.initial_catalog.clone(), |catalog, c| {
                let catalog = match &c.imports {
                    Some(imports) => catalog
                        .with_templates(&imports.definitions)
                        .map_err(anyhow::Error::msg)?,
                    None => catalog,
                };
                catalog
                    .edited_with_snapshot(
                        &c.scope,
                        &c.edit,
                        c.fork.as_ref().map(|(d, _)| d.as_ref()),
                    )
                    .map_err(anyhow::Error::msg)
            })
    }

    /// Apply one undoable transaction. A successful return value indicates
    /// whether the expanded set changed and the renderer should animate.
    pub fn edit_layout(&mut self, f: impl FnOnce(&mut Layout)) -> Result<bool> {
        let mut next = self.layout.clone();
        f(&mut next);
        ensure!(
            next.defaults == self.layout.defaults,
            "edit inherited rules in their template or use an override"
        );
        let Some(change) = LayoutChange::between(&self.layout, &next) else {
            return Ok(false);
        };
        self.check_layout(&next)?;
        let expanded = next.expanded != self.layout.expanded;
        self.history.layout(&self.name, change);
        self.layout = next;
        Ok(expanded)
    }

    /// Move visible components in parent-local diagram units as one action.
    /// The batch uses the same priority rules as pointer drags. Coordinates
    /// are preferences. Inspect the new scene for constraint corrections.
    // r[impl layout.agent]
    pub fn place_components(
        &mut self,
        engine: &dyn LayoutEngine,
        moves: &[(String, Point)],
    ) -> Result<Scene> {
        let base = engine.arrange(&self.model, &self.resolved());
        let mut seen = BTreeSet::new();
        for (id, target) in moves {
            ensure!(
                layouts::valid_point(*target),
                "Invalid coordinates for {id}. Use integer coordinates within ±16000000"
            );
            ensure!(base.boxes.contains_key(id), "No visible component {id}");
            ensure!(seen.insert(id), "Duplicate move for {id}");
        }
        self.edit_layout(|layout| {
            for (id, target) in moves {
                let start = base.local(id);
                if *target != start {
                    layout.set_position(id.clone(), start, *target);
                }
            }
        })?;
        Ok(engine.arrange(&self.model, &self.resolved()))
    }

    pub fn history_len(&self, dir: Direction) -> usize {
        self.history.stack(&self.name, dir).len()
    }

    pub fn undo_model(&mut self, edit: &ModelEdit) -> Result<()> {
        ensure!(
            matches!(self.history.stack(&self.name,Direction::Undo).last(),Some(Entry::Model(i)) if &self.history.operation(*i).edit==edit),
            "model history changed"
        );
        self.step_history(Direction::Undo)?;
        Ok(())
    }

    pub fn receipt(&self) -> Option<Receipt> {
        let entry = self
            .history
            .stack(&self.name, Direction::Undo)
            .last()?
            .clone();
        Some(Receipt {
            owner: self.name.clone(),
            entry,
            expanded: self.layout.expanded.clone(),
        })
    }

    pub fn request_index(&self, receipt: &Receipt) -> Option<usize> {
        self.history
            .stack(&receipt.owner, Direction::Undo)
            .iter()
            .position(|entry| match (entry, &receipt.entry) {
                (Entry::Model(a), Entry::Model(b)) => a == b,
                (Entry::Layout(a), Entry::Layout(b)) => Arc::ptr_eq(a, b),
                _ => false,
            })
    }

    // r[impl agent.undo]
    // r[impl agent.undo.conflict]
    pub fn undo_request(&mut self, receipt: &Receipt) -> Result<()> {
        ensure!(
            receipt.owner == self.name,
            "Open {} to undo this request",
            receipt.owner
        );
        let index = self
            .request_index(receipt)
            .context("Request is no longer active")?;
        match &receipt.entry {
            Entry::Layout(delta) => ensure!(
                delta.matches_agent_result(&self.layout, &receipt.expanded),
                "A later layout edit conflicts with this request"
            ),
            Entry::Model(i) => {
                let change = self.history.operation(*i);
                match &change.edit {
                    ModelEdit::Label { component, label } => ensure!(
                        self.model
                            .nodes
                            .get(component)
                            .is_some_and(|n| n.label == *label),
                        "The label has since changed"
                    ),
                    ModelEdit::Port { .. }
                    | ModelEdit::Add { .. }
                    | ModelEdit::Primitive { .. }
                    | ModelEdit::Connect { .. } => {}
                    _ => bail!("This change does not support selective undo"),
                }
                ensure!(
                    change.imports.is_none() && change.layout_change.is_none(),
                    "Cannot detach a compound edit"
                );
            }
        }
        self.step_at(Direction::Undo, index, true)?;
        Ok(())
    }

    // r[impl workspace.history.references]
    pub fn step_history(&mut self, dir: Direction) -> Result<bool> {
        let Some(index) = self.history.stack(&self.name, dir).len().checked_sub(1) else {
            return Ok(false);
        };
        self.step_at(dir, index, false)
    }

    fn step_at(&mut self, dir: Direction, index: usize, selective: bool) -> Result<bool> {
        let entry = &self.history.stack(&self.name, dir)[index];
        match entry {
            Entry::Layout(change) => {
                let mut next = self.layout.clone();
                change.apply(&mut next, dir);
                self.check_layout(&next)?;
                self.layout = next;
            }
            Entry::Model(i) => {
                let change = self.history.operation(*i);
                let next = self.catalog_for(Revision::Toggle(*i))?;
                if selective {
                    let before = self.flow_issues();
                    if let Some(issue) = self
                        .flow_issues_for(&next)
                        .into_iter()
                        .find(|issue| !before.contains(issue))
                    {
                        bail!("Undo would break {issue}");
                    }
                }
                let models = next.views(&self.bindings).map_err(anyhow::Error::msg)?;
                let mut created = BTreeMap::new();
                if let Some(imports) = &change.imports {
                    created.extend(imports.layouts.iter().map(|(k, v)| (k.clone(), v)));
                }
                if let ModelEdit::Extract { template, .. } | ModelEdit::Fork { template, .. } =
                    &change.edit
                {
                    created.insert(
                        format!("@{template}"),
                        change.fork.as_ref().unwrap().1.as_ref(),
                    );
                }
                if dir == Direction::Undo {
                    for (key, layout) in &created {
                        ensure!(
                            !self.is_dirty(key)
                                && self.history.stack(key, Direction::Undo).is_empty()
                                && self.document(key).same_authored(layout),
                            "undo edits in {key} and save them first"
                        );
                    }
                }
                // Check dormant tabs too. A redo may bring back a template
                // that is not yet in the open document map.
                let adjusted = change.layout_change.as_ref().map(|delta| {
                    let mut layout = self.layout.clone();
                    delta.apply(&mut layout, dir);
                    layout
                });
                let lookup = |name: &str| {
                    if name == self.name {
                        adjusted.as_ref().unwrap_or(&self.layout)
                    } else {
                        created
                            .get(name)
                            .copied()
                            .unwrap_or_else(|| self.document(name))
                    }
                };
                for key in self
                    .originals
                    .keys()
                    .chain(created.keys().filter(|_| dir == Direction::Redo))
                {
                    let Some(model) = models.get(key) else {
                        continue;
                    };
                    let layout = lookup(key);
                    layout
                        .validate_references(model, |t, id| {
                            lookup(&format!("@{t}")).rules.contains_key(id)
                        })
                        .map_err(anyhow::Error::msg)
                        .with_context(|| format!("Layout {key}"))?;
                }
                if let Some(layout) = adjusted {
                    self.layout = layout;
                }
                for (key, l) in created {
                    if dir == Direction::Undo {
                        self.others.remove(&key);
                        self.originals.remove(&key);
                    } else {
                        self.others.insert(key.clone(), l.clone());
                        self.originals.insert(key, l.clone());
                    }
                }
                self.model = models[&self.name].clone();
                self.catalog = next;
                self.models = models;
                self.refresh();
            }
        }
        self.history.advance_at(&self.name, dir, index);
        Ok(true)
    }
}
