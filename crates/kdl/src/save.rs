use super::*;
use kdl::KdlValue;
use tempfile::NamedTempFile;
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
        "place" | "expand" | "anchor" | "route" => n.name().value(),
        _ => "rule",
    };
    Ok((kind.into(), id))
}
pub(crate) fn records(l: &Layout) -> Records {
    let mut rows = Records::new();
    let mut push = |kind: &str, id: &str, text: String| {
        rows.insert((kind.into(), id.into()), text);
    };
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
        let (scope, name) = id.rsplit_once('.').unwrap();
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
    rows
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
    let end = n.span().offset() + n.span().len();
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
                added.join(&format!("{eol}{inner}"))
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
        extra.push_str(&format!("{indent}{entry}{eol}"))
    }
    edits.push((at..at, extra));
    Ok(())
}
impl Project {
    pub(crate) fn views(&self) -> BTreeMap<String, Layout> {
        let mut views = self.others.clone();
        views.insert(self.name.clone(), self.layout.clone());
        views
    }
    // r[impl repository.ownership]
    pub(crate) fn edited(
        &self,
        views: &BTreeMap<String, Layout>,
    ) -> Result<BTreeMap<PathBuf, String>> {
        let mut files = self.files.clone();
        let mut changes: BTreeMap<PathBuf, Edits> = BTreeMap::new();
        for (name, l) in views {
            let (kind, id) = name
                .strip_prefix('@')
                .map_or(("layout", name.as_str()), |t| ("template-layout", t));
            if l == &self.originals[name] {
                continue;
            }
            let old = records(&self.originals[name]);
            let new = records(l);
            let mut added: Vec<_> = new
                .iter()
                .filter(|(k, _)| !old.contains_key(*k))
                .map(|(_, v)| v.clone())
                .collect();
            let mut found = false;
            for (path, text) in &self.files {
                let doc = parse(text)?;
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
                if files.contains_key(&file) {
                    file = self.root.join(format!("{id}.view.kdl"))
                }
                ensure!(!files.contains_key(&file), "no free layout filename");
                files.insert(
                    file,
                    format!(
                        "nuanced \"draft-1\"\n{kind} {} {{\n    {}\n}}\n",
                        token(id),
                        added.join("\n    ")
                    ),
                );
            }
        }
        for (path, mut edits) in changes {
            edits.sort_by_key(|(range, _)| range.start);
            let text = files.get_mut(&path).unwrap();
            for (range, value) in edits.into_iter().rev() {
                text.replace_range(range, &value)
            }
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
        let (saving, remaining): (Vec<_>, Vec<_>) = self
            .pending
            .iter()
            .cloned()
            .partition(|c| all || c.owner == self.name);
        let prepare = || -> Result<_> {
            let base = Self::load(&self.root, Self::replay(&self.files, &saving)?)?;
            let mut views = base.originals.clone();
            for (name, mut layout) in self.views() {
                if all || name == self.name {
                    layout.defaults.clear();
                    ensure!(views.contains_key(&name), "save the new template first");
                    views.insert(name, layout);
                }
            }
            let files = base.edited(&views)?;
            let (verified, _) = layouts::read(&files, &base.models)?;
            ensure!(verified == views, "layout did not round trip");
            // Saving one tab may reorder structural edits from different tabs.
            // Only allow this if replay produces the same architecture.
            if !remaining.is_empty() && !saving.is_empty() {
                let mut ordered = saving.clone();
                ordered.extend(remaining.iter().cloned());
                ensure!(
                    Self::replay(&self.files, &ordered)?
                        == Self::replay(&self.files, &self.pending)?,
                    "dependent model edits require Save all"
                );
            }
            let next = self.rebase(files.clone(), remaining)?;
            ensure!(
                next.catalog.same_graphs(&self.catalog),
                "model did not round trip"
            );
            Ok((files, next))
        };
        let (files, next) = prepare().map_err(|error| {
            if !all && self.others.keys().any(|name| self.is_dirty(name)) {
                error.context("Cannot save independently. Check dependencies or use Save all")
            } else {
                error
            }
        })?;
        let mut pending = vec![];
        for (path, text) in &files {
            if self.files.get(path) == Some(text) {
                continue;
            }
            let mut tmp = NamedTempFile::new_in(path.parent().unwrap())?;
            tmp.write_all(text.as_bytes())?;
            let backup = if let Some(old) = self.files.get(path) {
                let mut backup = NamedTempFile::new_in(path.parent().unwrap())?;
                backup.write_all(old.as_bytes())?;
                let mode = fs::metadata(path)?.permissions();
                backup.as_file().set_permissions(mode.clone())?;
                tmp.as_file().set_permissions(mode)?;
                Some(backup)
            } else {
                None
            };
            pending.push((path, tmp, backup));
        }
        let mut current = vec![];
        super::files(&self.root, &mut current)?;
        ensure!(
            current.len() == self.files.len() && current.iter().all(|p| self.files.contains_key(p)),
            "project files changed on disk"
        );
        for (path, old) in &self.files {
            ensure!(
                &fs::read_to_string(path)? == old,
                "{} changed on disk. Reopen before saving.",
                path.display()
            );
        }
        let mut done: Vec<(&Path, Option<NamedTempFile>)> = vec![];
        for (path, tmp, backup) in pending {
            let result = if backup.is_some() {
                tmp.persist(path).map_err(|e| e.error)
            } else {
                tmp.persist_noclobber(path).map_err(|e| e.error)
            };
            if let Err(err) = result {
                let mut failures = vec![];
                for (path, backup) in done.into_iter().rev() {
                    if let Err(e) = restore(path, backup) {
                        failures.push(format!("{}: {e}", path.display()))
                    }
                }
                bail!("{}: {err}. Rollback errors: {failures:?}", path.display());
            }
            done.push((path, backup));
        }
        *self = next;
        Ok(())
    }
}
fn restore(path: &Path, backup: Option<NamedTempFile>) -> Result<()> {
    if let Some(b) = backup {
        b.persist(path)?;
    } else {
        fs::remove_file(path)?
    }
    Ok(())
}
fn remove(text: &str, n: &KdlNode, edits: &mut Vec<(std::ops::Range<usize>, String)>) {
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
