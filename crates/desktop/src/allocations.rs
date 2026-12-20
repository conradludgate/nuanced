//! The provider owns the external snapshot. Poll it off the UI thread.
//! Replace the entire generation, including errors, to avoid stale labels.
use super::*;
use nuanced_kdl::Allocations;
use std::{path::PathBuf, time::Duration};

// r[impl integrations.flags.live]
pub fn watch(path: PathBuf, cx: &mut Context<Editor>) {
    let executor = cx.background_executor().clone();
    cx.spawn(async move |view, cx| {
        loop {
            let source = path.clone();
            let data = executor
                .spawn(async move { Allocations::read(&source).map_err(|e| e.to_string()) })
                .await;
            if view
                .update(cx, |v, cx| {
                    if v.feed.as_ref() != Some(&data) {
                        v.feed = Some(data);
                        if v.review.is_some() {
                            cx.notify();
                        }
                    }
                })
                .is_err()
            {
                break;
            }
            executor.timer(Duration::from_secs(1)).await;
        }
    })
    .detach();
}

impl Editor {
    pub fn allocation_labels(&self) -> Result<BTreeMap<String, String>, String> {
        let Some(review) = &self.review else {
            return Ok(BTreeMap::new());
        };
        if review.migration.rollouts.is_empty() {
            return Ok(BTreeMap::new());
        }
        let Some(feed) = &self.feed else {
            return Ok(BTreeMap::new());
        };
        let labels = feed
            .as_ref()
            .map_err(Clone::clone)?
            .labels(&review.migration)
            .map_err(|e| e.to_string())?;
        if review.comparison.is_some()
            || !labels
                .keys()
                .all(|key| review.frame().0.links.iter().any(|link| link.name == *key))
        {
            return Err("Select a checkpoint containing all rollout routes".into());
        }
        Ok(labels)
    }
}
