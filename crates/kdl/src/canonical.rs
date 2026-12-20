//! The checkout's reference architecture is independent of editable views.
//! Publishing a pointer must never inline a template into a live model.
use super::*;

pub(super) fn declaration(files: &Sources) -> Result<Option<Def<'_>>> {
    let mut found = None;
    for (path, doc) in &files.syntax {
        for n in doc
            .nodes()
            .iter()
            .filter(|n| n.name().value() == "canonical")
        {
            ensure!(
                found.is_none(),
                "duplicate canonical declaration in {}",
                path.display()
            );
            ensure!(
                n.entries().len() == 2 && n.children().is_none(),
                "expected canonical MIGRATION CHECKPOINT in {}",
                path.display()
            );
            for i in 0..2 {
                ensure!(
                    !arg(n, i)?.is_empty(),
                    "empty canonical reference in {}",
                    path.display()
                );
            }
            found = Some((path.as_path(), n));
        }
    }
    Ok(found)
}

impl Project {
    pub fn canonical(&self) -> Option<(&str, &str)> {
        // Syntax and uniqueness are checked on every source revision.
        let (_, node) = declaration(&self.files).ok()??;
        Some((arg(node, 0).ok()?, arg(node, 1).ok()?))
    }

    /// The editor keeps the working graph separately in Project::model.
    /// Never silently substitute that graph for a dangling published reference.
    pub fn reference_model(&self) -> Result<Arc<Model>> {
        let Some((name, key)) = self.canonical() else {
            return Ok(self.model.clone());
        };
        self.migration(name)?
            .checkpoints
            .into_iter()
            .find(|c| c.key == key)
            .map(|c| c.model)
            .with_context(|| format!("missing canonical checkpoint {name}/{key}"))
    }

    // r[impl migration.promotion]
    pub fn promote(&mut self, name: &str, key: &str) -> Result<()> {
        let m = self.migration(name)?;
        let stage = m
            .checkpoints
            .iter()
            .find(|c| c.key == key)
            .context("unknown checkpoint")?;
        ensure!(stage.target, "{key} is not a migration target");
        if self.canonical() == Some((name, key)) {
            return Ok(());
        }
        self.set_reference(Some((name, key)))
    }

    pub fn clear_canonical(&mut self) -> Result<()> {
        if self.canonical().is_none() {
            return Ok(());
        }
        self.set_reference(None)
    }

    fn set_reference(&mut self, value: Option<(&str, &str)>) -> Result<()> {
        let path = declaration(&self.files)?
            .map(|(path, _)| path.to_owned())
            .unwrap_or_else(|| self.root.join("canonical.kdl"));
        self.publish_document(
            &path,
            |files| {
                let mut text = files
                    .text
                    .get(&path)
                    .cloned()
                    .unwrap_or_else(|| "nuanced \"draft-1\"\n".into());
                let old = declaration(files)?;
                match (old, value) {
                    (Some((_, node)), Some((migration, key))) => {
                        for (i, v) in [(1, key), (0, migration)] {
                            let range = editing::value_range(
                                &text,
                                node.entry(i).context("missing reference")?,
                            )?;
                            text.replace_range(range, &save::token(v));
                        }
                    }
                    (None, Some((migration, key))) => {
                        let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
                        if !text.ends_with('\n') {
                            text.push_str(eol);
                        }
                        text.push_str(&format!(
                            "canonical {} {}{eol}",
                            save::token(migration),
                            save::token(key)
                        ));
                    }
                    (Some((_, node)), None) => {
                        let mut edits = vec![];
                        save::remove(&text, node, &mut edits);
                        for (range, change) in edits {
                            text.replace_range(range, &change);
                        }
                    }
                    (None, None) => {}
                }
                Ok(text)
            },
            |candidate| {
                ensure!(
                    candidate.canonical() == value,
                    "canonical reference did not round trip"
                );
                candidate.reference_model()?;
                Ok(())
            },
        )
    }
}
