//! Append-only visit recording. Reviewing a branch never calls this API.
use super::*;
use save::token;

impl Project {
    // r[impl runbook.history]
    pub fn record_visit(
        &mut self,
        migration: &str,
        run: &str,
        checkpoint: &str,
        outcome: &str,
    ) -> Result<()> {
        save::artifact_name(run)?;
        let before = self.migration(migration)?;
        let stage = before
            .checkpoints
            .iter()
            .position(|c| c.key == checkpoint)
            .context("Unknown checkpoint")?;
        let prior = before.paths.iter().find(|p| p.key == run);
        ensure!(
            prior.is_none_or(|p| p.recorded),
            "Choose a run name distinct from a path"
        );
        let path = self
            .files
            .syntax
            .iter()
            .find(|(_, doc)| {
                doc.nodes()
                    .iter()
                    .any(|n| n.name().value() == "migration" && key(n).ok() == Some(migration))
            })
            .context("Missing migration")?
            .0
            .clone();
        let mut entry = format!("visit {}", token(checkpoint));
        if !outcome.is_empty() {
            entry.push(' ');
            entry.push_str(&token(outcome));
        }
        self.publish_document(
            &path,
            |files| {
                let doc = &files.syntax[&path];
                let root = doc
                    .nodes()
                    .iter()
                    .find(|n| n.name().value() == "migration" && key(n).ok() == Some(migration))
                    .context("Missing migration declaration")?;
                let existing = body(root)
                    .iter()
                    .find(|n| n.name().value() == "run" && key(n).ok() == Some(run));
                let insert = if existing.is_some() {
                    entry.clone()
                } else {
                    format!(
                        "run {} {{
    {entry}
}}",
                        token(run)
                    )
                };
                let mut source = files.text[&path].clone();
                let mut edits = vec![];
                save::append(&source, existing.unwrap_or(root), vec![insert], &mut edits)?;
                for (range, text) in edits {
                    source.replace_range(range, &text);
                }
                Ok(source)
            },
            |saved| {
                let after = saved.migration(migration)?;
                let history = after
                    .paths
                    .iter()
                    .find(|p| p.recorded && p.key == run)
                    .context("Missing run")?;
                let (last, previous) = history.visits.split_last().context("Empty run")?;
                ensure!(
                    last.checkpoint == stage
                        && last.outcome == outcome
                        && previous == prior.map_or(&[][..], |p| p.visits.as_slice()),
                    "Visit did not round trip"
                );
                Ok(())
            },
        )
    }
}
