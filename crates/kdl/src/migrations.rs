use super::*;
use nuanced_core::migration::{Checkpoint, Migration};

impl Project {
    fn migrations(&self) -> impl Iterator<Item = Def<'_>> {
        self.files.syntax.iter().flat_map(|(path, doc)| {
            doc.nodes()
                .iter()
                .filter(|n| n.name().value() == "migration")
                .map(|n| (path.as_path(), n))
        })
    }

    pub fn migration_names(&self) -> Vec<String> {
        self.migrations()
            .filter_map(|(_, n)| key(n).ok().map(str::to_owned))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// Resolve historical definitions in isolation. Today's templates must
    /// never silently change a saved checkpoint.
    pub fn migration(&self, name: &str) -> Result<Migration> {
        let mut matching = self.migrations().filter(|(_, n)| key(n).ok() == Some(name));
        let (path, n) = matching.next().context("unknown migration")?;
        ensure!(matching.next().is_none(), "duplicate migration {name}");
        let mut checkpoints = vec![];
        let mut keys = BTreeSet::new();
        for stage in body(n) {
            ensure!(
                stage.name().value() == "checkpoint",
                "expected checkpoint in {name}"
            );
            let id = key(stage)?;
            ensure!(keys.insert(id), "duplicate checkpoint {id}");
            let def = definition(body(stage).iter().map(|n| (path, n)).collect())?;
            let catalog = Catalog::new(BTreeMap::from([(String::new(), def)]))
                .map_err(anyhow::Error::msg)
                .with_context(|| format!("checkpoint {id} in {}", path.display()))?;
            let model = catalog.graph("").unwrap().clone();
            let mut links = BTreeSet::new();
            ensure!(
                model.links.iter().all(|e| links.insert(e.id())),
                "duplicate connection in {id}"
            );
            checkpoints.push(Checkpoint {
                key: id.into(),
                title: stage
                    .get(1)
                    .and_then(|v| v.as_string())
                    .unwrap_or(id)
                    .into(),
                model,
            });
        }
        ensure!(!checkpoints.is_empty(), "empty migration {name}");
        Ok(Migration {
            title: n.get(1).and_then(|v| v.as_string()).unwrap_or(name).into(),
            checkpoints,
        })
    }
}
