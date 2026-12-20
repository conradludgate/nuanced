use super::*;
use kdl::KdlValue;
type Edits = Vec<(std::ops::Range<usize>, String)>;
type Records = BTreeMap<(String, String), String>;

pub(crate) fn token(s: &str) -> String {
    KdlValue::String(s.to_string()).to_string()
}
fn identity(n: &KdlNode) -> Result<(String, String)> {
    let mut id = arg(n, 0)?.to_owned();
    let kind = match n.name().value() {
        "override" => {
            id = child(&id, arg(n, 1)?);
            "override"
        }
        "hide-wire" => {
            id = wire_args(&id, arg(n, 1)?, arg(n, 2)?);
            "hide-wire"
        }
        "place" | "expand" | "anchor" | "route" | "hide" | "hide-edge" => n.name().value(),
        _ => "rule",
    };
    Ok((kind.into(), id))
}
fn wire_args(scope: &str, from: &str, to: &str) -> String {
    format!("{} {} {}", token(scope), token(from), token(to))
}
pub(crate) fn records(l: &Layout) -> Result<Records> {
    layouts::validate_values(l)?;
    let mut rows = Records::new();
    let mut push = |kind: &str, id: &str, text: String| {
        rows.insert((kind.into(), id.into()), text);
    };
    for id in &l.hidden {
        push("hide", id, format!("hide {}", token(id)));
    }
    for link in &l.hidden_links {
        match link {
            LinkId::Edge(id) => push("hide-edge", id, format!("hide-edge {}", token(id))),
            LinkId::Wire { scope, from, to } => {
                let args = wire_args(scope, from, to);
                push("hide-wire", &args, format!("hide-wire {args}"));
            }
        }
    }
    for id in &l.expanded {
        push("expand", id, format!("expand {}", token(id)));
    }
    for (id, p) in &l.places {
        let mut line = format!("place {} {} {}", token(id), p.x, p.y);
        if let Some(v) = l.priority.get(id) {
            for (i, k) in ["priority-x", "priority-y"].into_iter().enumerate() {
                if v[i] > 0 {
                    line.push_str(&format!(" {k}={}", v[i]))
                }
            }
        }
        push("place", id, line);
    }
    for (id, r) in &l.rules {
        let args = if r.kind == Relation::Pin {
            format!("{} {}", r.pin.x, r.pin.y)
        } else {
            token(&r.b)
        };
        let mut line = format!("{} {} {} {args}", r.kind.name(), token(id), token(&r.a));
        if r.gap != 0 {
            line.push_str(&format!(" gap={}", r.gap))
        }
        if r.weight != Weight::Required {
            line.push_str(&format!(" strength={}", r.weight.name()))
        }
        if r.disabled {
            line.push_str(" disabled=#true")
        }
        push("rule", id, line);
    }
    for (id, p) in &l.overrides {
        let (scope, name) = id
            .rsplit_once('.')
            .with_context(|| format!("expected instance.constraint for override {id}"))?;
        let mut line = format!("override {} {}", token(scope), token(name));
        if let Some(g) = p.gap {
            line.push_str(&format!(" gap={g}"))
        }
        if let Some(w) = p.weight {
            line.push_str(&format!(" strength={}", w.name()))
        }
        if let Some(d) = p.disabled {
            line.push_str(&format!(" disabled=#{d}"))
        }
        push("override", id, line);
    }
    for (port, fraction) in &l.anchors {
        let id = child(&port.node, &port.name);
        push("anchor", &id, format!("anchor {} {fraction}", token(&id)));
    }
    for (id, g) in &l.routes {
        push(
            "route",
            id,
            format!(
                "route {} {}={} gap={}",
                token(id),
                g.side.name(),
                token(&g.obstacle),
                g.gap
            ),
        );
    }
    Ok(rows)
}

// r[impl authoring.diff]
// r[impl layout.git]
fn patch_line(text: &str, n: &KdlNode, before: &str, after: &str, edits: &mut Edits) -> Result<()> {
    let old = before.parse::<KdlNode>()?;
    let new = after.parse::<KdlNode>()?;
    ensure!(
        old.name().value() == new.name().value(),
        "remove the old rule before changing its type"
    );
    // The node span includes whitespace before a trailing line comment.
    let last = n.entries().last().context("missing layout key")?.span();
    let end = last.offset() + last.len();
    for (i, e) in new.entries().iter().enumerate() {
        let (old_entry, actual) = if let Some(k) = e.name() {
            (old.entry(k.value()), n.entry(k.value()))
        } else {
            (old.entry(i), n.entry(i))
        };
        if old_entry.is_some_and(|v| v.value() == e.value()) {
            continue;
        }
        if let Some(field) = actual {
            let span = field.span();
            let stop = span.offset() + span.len();
            let repr = &field.format().context("missing entry format")?.value_repr;
            ensure!(
                text[span.offset()..stop].ends_with(repr),
                "unexpected token span"
            );
            edits.push((stop - repr.len()..stop, e.value().to_string()));
        } else {
            let name = e.name().context("cannot insert positional argument")?;
            edits.push((end..end, format!(" {name}={}", e.value())));
        }
    }
    for e in old.entries() {
        if let Some(k) = e.name()
            && new.get(k.value()).is_none()
            && let Some(actual) = n.entry(k.value())
        {
            let s = actual.span();
            let start = if text[..s.offset()].ends_with(' ') {
                s.offset() - 1
            } else {
                s.offset()
            };
            edits.push((start..s.offset() + s.len(), String::new()));
        }
    }
    Ok(())
}

pub(crate) fn append(text: &str, n: &KdlNode, added: Vec<String>, edits: &mut Edits) -> Result<()> {
    if added.is_empty() {
        return Ok(());
    }
    let end = n.span().offset() + n.span().len();
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let outer = text[..n.span().offset()]
        .rsplit('\n')
        .next()
        .unwrap_or("")
        .chars()
        .take_while(|c| c.is_whitespace())
        .collect::<String>();
    let inner = format!("{outer}    ");
    if n.children().is_none() {
        edits.push((
            end..end,
            format!(
                " {{{eol}{inner}{}{eol}{outer}}}",
                added.join("\n").replace('\n', &format!("{eol}{inner}"))
            ),
        ));
        return Ok(());
    }
    let brace = text[n.span().offset()..end]
        .rfind('}')
        .context("layout needs a child block")?
        + n.span().offset();
    let line = text[..brace].rfind('\n').map_or(0, |i| i + 1);
    let indent = body(n)
        .first()
        .map(|n| text[..n.span().offset()].rsplit('\n').next().unwrap())
        .filter(|s| s.trim().is_empty())
        .unwrap_or(&inner);
    let (at, mut extra) = if text[line..brace].trim().is_empty() {
        (line, String::new())
    } else {
        (brace, eol.into())
    };
    for entry in added {
        for line in entry.lines() {
            extra.push_str(&format!("{indent}{line}{eol}"))
        }
    }
    edits.push((at..at, extra));
    Ok(())
}
// A focus list can span several files. Keep surviving tokens in their
// original fragments and append new references at the last focus node.
struct FocusEdit<'a> {
    keep: Vec<bool>,
    cursor: usize,
    suffix: &'a [String],
}

impl<'a> FocusEdit<'a> {
    fn new(old: &[String], new: &'a [String]) -> Self {
        let mut i = 0;
        let keep = old
            .iter()
            .map(|key| {
                let retained = new.get(i) == Some(key);
                i += usize::from(retained);
                retained
            })
            .collect();
        Self {
            keep,
            cursor: 0,
            suffix: &new[i..],
        }
    }

    fn patch(&mut self, text: &str, n: &KdlNode, edits: &mut Edits) {
        let end = self.cursor + n.entries().len();
        let retained = &self.keep[self.cursor..end];
        self.cursor = end;
        let last = end == self.keep.len();
        if !retained.iter().any(|&keep| keep) && (!last || self.suffix.is_empty()) {
            remove(text, n, edits);
            return;
        }
        for (entry, &keep) in n.entries().iter().zip(retained) {
            if !keep {
                let span = entry.span();
                let start = span.offset() - usize::from(text[..span.offset()].ends_with(' '));
                edits.push((start..span.offset() + span.len(), String::new()));
            }
        }
        if last && !self.suffix.is_empty() {
            let span = n.entries().last().unwrap().span();
            let at = span.offset() + span.len();
            edits.push((at..at, focus_args(self.suffix)));
        }
    }
}

fn focus_args(keys: &[String]) -> String {
    keys.iter().map(|id| format!(" {}", token(id))).collect()
}

impl Project {
    // r[impl repository.ownership]
    fn edited(&self, views: &BTreeMap<String, Layout>) -> Result<Sources> {
        let mut files = self.files.as_ref().clone();
        let mut changes: BTreeMap<PathBuf, Edits> = BTreeMap::new();
        for (name, l) in views {
            let (kind, id) = name
                .strip_prefix('@')
                .map_or(("layout", name.as_str()), |t| ("template-layout", t));
            if l == &self.originals[name] {
                continue;
            }
            let old = records(&self.originals[name])?;
            let new = records(l)?;
            let mut added: Vec<_> = new
                .iter()
                .filter(|(k, _)| !old.contains_key(*k))
                .map(|(_, v)| v.clone())
                .collect();
            let mut focus = FocusEdit::new(&self.originals[name].focus, &l.focus);
            if focus.keep.is_empty() && !l.focus.is_empty() {
                added.push(format!("focus{}", focus_args(&l.focus)));
            }
            let mut found = false;
            for (path, doc) in &self.files.syntax {
                let text = &self.files.text[path];
                for block in doc
                    .nodes()
                    .iter()
                    .filter(|n| n.name().value() == kind && arg(n, 0).ok() == Some(id))
                {
                    let edits = changes.entry(path.clone()).or_default();
                    if !found {
                        append(text, block, std::mem::take(&mut added), edits)?;
                        found = true;
                    }
                    for n in body(block) {
                        if n.name().value() == "focus" {
                            focus.patch(text, n, edits);
                            continue;
                        }
                        let k = identity(n)?;
                        let before = old.get(&k).context("unknown layout entry")?;
                        match new.get(&k) {
                            None => remove(text, n, edits),
                            Some(after) if after != before => {
                                patch_line(text, n, before, after, edits)?
                            }
                            _ => {}
                        }
                    }
                }
            }
            if !found {
                let mut file = if kind == "template-layout" {
                    ensure!(
                        id.chars()
                            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_')),
                        "unsafe template filename"
                    );
                    self.root.join(format!("{id}.layout.kdl"))
                } else {
                    self.root.join("layouts.kdl")
                };
                if files.text.contains_key(&file) {
                    file = self.root.join(format!("{id}.view.kdl"))
                }
                ensure!(!files.text.contains_key(&file), "no free layout filename");
                files.replace(
                    file,
                    format!(
                        "nuanced \"draft-1\"\n{kind} {} {{\n    {}\n}}\n",
                        token(id),
                        added.join("\n    ")
                    ),
                )?;
            }
        }
        for (path, mut edits) in changes {
            edits.sort_by_key(|(range, _)| range.start);
            let mut text = files.text[&path].clone();
            for (range, value) in edits.into_iter().rev() {
                text.replace_range(range, &value)
            }
            files.replace(path, text)?;
        }
        Ok(files)
    }
    // r[impl authoring.roundtrip]
    // r[impl layout.multifile]
    // r[impl workspace.save]
    pub fn save(&mut self) -> Result<()> {
        self.persist(false)
    }
    pub fn save_all(&mut self) -> Result<()> {
        self.persist(true)
    }
    fn persist(&mut self, all: bool) -> Result<()> {
        if !(if all {
            self.dirty()
        } else {
            self.is_dirty(&self.name)
        }) {
            return Ok(());
        }
        let revision = if all {
            Revision::Current
        } else {
            Revision::SaveOnly(&self.name)
        };
        let prepare = || -> Result<_> {
            let mut source = self.replay(revision)?;
            self.include_views(&mut source, all)?;
            let base = Self::load(&self.root, source, Some(&self.initial_catalog))?;
            let mut views = base.originals.clone();
            ensure!(
                views.contains_key(&self.name),
                "save the new template first"
            );
            for (name, layout) in &mut views {
                if let Some(saved) = self.originals.get(name) {
                    *layout = if all || *name == self.name {
                        self.document(name)
                    } else {
                        saved
                    }
                    .clone();
                    layout.defaults.clear();
                }
            }
            let files = base.edited(&views)?;
            let (verified, _) = layouts::read(&files, &base.models)?;
            ensure!(verified == views, "layout did not round trip");
            let expected = if all
                || !self
                    .others
                    .keys()
                    .any(|name| self.history.model_dirty(name))
            {
                &self.catalog
            } else {
                &self.catalog_for(revision)?
            };
            ensure!(
                base.catalog.same_graphs(expected),
                "model did not round trip"
            );
            Ok((files, views))
        };
        let (files, views) = prepare().map_err(|error| {
            if !all && self.others.keys().any(|name| self.is_dirty(name)) {
                error.context("Cannot save independently. Check dependencies or use Save all")
            } else {
                error
            }
        })?;
        storage::publish(&self.root, &self.files.text, &files.text)?;
        self.files = Arc::new(files);
        self.history
            .mark_saved((!all).then_some(self.name.as_str()));
        for (name, layout) in views {
            if (all || name == self.name)
                && let Some(saved) = self.originals.get_mut(&name)
            {
                *saved = layout;
            }
        }
        Ok(())
    }
}
pub(super) fn remove(text: &str, n: &KdlNode, edits: &mut Vec<(std::ops::Range<usize>, String)>) {
    let start = n.span().offset();
    let end = start + n.span().len();
    let line = text[..start].rfind('\n').map_or(0, |i| i + 1);
    let next = text[end..].find('\n').map_or(text.len(), |i| end + i + 1);
    let range = if text[line..start].trim().is_empty() && text[end..next].trim().is_empty() {
        line..next
    } else {
        start..end + usize::from(text[end..].starts_with(';'))
    };
    edits.push((range, String::new()));
}

pub(super) fn artifact_name(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty()
            && name != "self"
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')),
        "use letters, numbers, hyphens or underscores for the name"
    );
    Ok(())
}

impl Project {
    /// A published document survives layout and model undo. Patch both the
    /// current disk revision and the source used for replaying session edits.
    pub(super) fn publish_document(
        &mut self,
        path: &Path,
        edit: impl Fn(&Sources) -> Result<String>,
        check: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<()> {
        let patch = |source: &Sources| -> Result<Sources> {
            let mut next = source.clone();
            next.replace(path.to_owned(), edit(source)?)?;
            Ok(next)
        };
        let files = patch(&self.files)?;
        let baseline = patch(&self.initial_files)?;
        let mut saved = Self::load(&self.root, files.clone(), Some(&self.initial_catalog))?;
        check(&mut saved)?;
        storage::publish(&self.root, &self.files.text, &files.text)?;
        self.files = Arc::new(files);
        self.initial_files = Arc::new(baseline);
        self.reference = saved.reference;
        Ok(())
    }
}
