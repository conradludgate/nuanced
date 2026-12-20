//! A provider adapter publishes one complete snapshot outside project KDL.
//! Refuse partial updates so the last received values cannot be mistaken
//! for the remaining percentage of a newer generation.
use super::*;
use std::io::Read;

#[derive(Debug, Clone, PartialEq)]
pub struct Allocations(BTreeMap<String, BTreeMap<String, f64>>);

impl Allocations {
    pub fn read(path: &Path) -> Result<Self> {
        let mut source = String::new();
        ensure!(path.metadata()?.is_file(), "Expected an allocation file");
        fs::File::open(path)?
            .take(65537)
            .read_to_string(&mut source)?;
        ensure!(source.len() <= 65536, "Allocation snapshot exceeds 64 KiB");
        let doc: KdlDocument = source.parse().context("Invalid allocation KDL")?;
        let mut flags = BTreeMap::new();
        for n in doc.nodes() {
            ensure!(
                n.name().value() == "flag" && n.children().is_none(),
                "Expected flag"
            );
            let name = key(n)?;
            let mut values = BTreeMap::new();
            for entry in &n.entries()[1..] {
                let label = entry.name().context("Expected outcome name")?.value();
                let v = entry.value();
                let value = v
                    .as_float()
                    .or_else(|| v.as_integer().map(|n| n as f64))
                    .context("Expected numeric percentage")?;
                ensure!((0.0..=100.).contains(&value), "Out of range percentage");
                ensure!(
                    values.insert(label.into(), value).is_none(),
                    "Duplicate outcome {label}"
                );
            }
            ensure!(
                (values.values().sum::<f64>() - 100.).abs() < 0.000001,
                "Expected 100% in {name}"
            );
            ensure!(
                flags.insert(name.into(), values).is_none(),
                "Duplicate flag {name}"
            );
        }
        Ok(Self(flags))
    }
    // r[impl integrations.flags.allocation]
    pub fn labels(
        &self,
        migration: &nuanced_core::migration::Migration,
    ) -> Result<BTreeMap<String, String>> {
        let mut labels = BTreeMap::new();
        for (key, rollout) in &migration.rollouts {
            let values = self
                .0
                .get(key)
                .with_context(|| format!("Missing flag {key}"))?;
            ensure!(
                values.keys().eq(rollout.routes.keys()),
                "Unexpected outcomes for {key}"
            );
            for (name, edge) in &rollout.routes {
                labels.insert(
                    edge.clone(),
                    format!("{}% of {}", values[name], rollout.unit),
                );
            }
        }
        Ok(labels)
    }
}
