//! Per-document undo and redo, with a common ordering for shared model
//! operations. Choosing an entry and advancing the cursor are separate:
//! workspace validation can reject a step without consuming it.
use super::*;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Undo,
    Redo,
}

#[derive(Debug)]
struct Delta<K, V>(Vec<(K, Option<V>, Option<V>)>);

impl<K: Ord + Clone, V: Clone + PartialEq> Delta<K, V> {
    fn between(a: &BTreeMap<K, V>, b: &BTreeMap<K, V>) -> Self {
        let mut changes = Vec::new();
        for (k, old) in a {
            if b.get(k) != Some(old) {
                changes.push((k.clone(), Some(old.clone()), b.get(k).cloned()));
            }
        }
        for (k, value) in b {
            if !a.contains_key(k) {
                changes.push((k.clone(), None, Some(value.clone())));
            }
        }
        Self(changes)
    }

    fn apply(&self, map: &mut BTreeMap<K, V>, direction: Direction) {
        for (k, old, new) in &self.0 {
            let value = if direction == Direction::Undo {
                old
            } else {
                new
            };
            match value {
                Some(v) => {
                    map.insert(k.clone(), v.clone());
                }
                None => {
                    map.remove(k);
                }
            }
        }
    }
}

#[derive(Debug)]
struct SetChange<T>(Vec<T>);
impl<T: Clone + Ord> SetChange<T> {
    fn between(a: &BTreeSet<T>, b: &BTreeSet<T>) -> Self {
        Self(a.symmetric_difference(b).cloned().collect())
    }
    fn apply(&self, set: &mut BTreeSet<T>) {
        for id in &self.0 {
            if !set.remove(id) {
                set.insert(id.clone());
            }
        }
    }
}

/// Authored changes only. Resolved template defaults are never captured.
#[derive(Debug)]
pub struct LayoutChange {
    expanded: SetChange<String>,
    hidden: SetChange<String>,
    hidden_links: SetChange<LinkId>,
    places: Delta<String, Point>,
    priority: Delta<String, [i64; 2]>,
    rules: Delta<String, Rule>,
    overrides: Delta<String, Patch>,
    anchors: Delta<Port, f32>,
    routes: Delta<String, Guide>,
    focus: Option<(Vec<String>, Vec<String>)>,
}

impl LayoutChange {
    pub fn between(before: &Layout, after: &Layout) -> Option<Self> {
        if before.same_authored(after) {
            return None;
        }
        Some(Self {
            expanded: SetChange::between(&before.expanded, &after.expanded),
            hidden: SetChange::between(&before.hidden, &after.hidden),
            hidden_links: SetChange::between(&before.hidden_links, &after.hidden_links),
            places: Delta::between(&before.places, &after.places),
            priority: Delta::between(&before.priority, &after.priority),
            rules: Delta::between(&before.rules, &after.rules),
            overrides: Delta::between(&before.overrides, &after.overrides),
            anchors: Delta::between(&before.anchors, &after.anchors),
            routes: Delta::between(&before.routes, &after.routes),
            focus: (before.focus != after.focus)
                .then(|| (before.focus.clone(), after.focus.clone())),
        })
    }

    /// Agent batches only change placement, drag priority and expansion.
    /// Never reverse a delta against a different authored value.
    pub fn matches_agent_result(&self, l: &Layout, expanded: &BTreeSet<String>) -> bool {
        self.places
            .0
            .iter()
            .all(|(id, _, after)| l.places.get(id) == after.as_ref())
            && self
                .priority
                .0
                .iter()
                .all(|(id, _, after)| l.priority.get(id) == after.as_ref())
            && self
                .expanded
                .0
                .iter()
                .all(|id| l.expanded.contains(id) == expanded.contains(id))
            && self.hidden.0.is_empty()
            && self.hidden_links.0.is_empty()
            && self.rules.0.is_empty()
            && self.overrides.0.is_empty()
            && self.anchors.0.is_empty()
            && self.routes.0.is_empty()
            && self.focus.is_none()
    }

    pub fn apply(&self, l: &mut Layout, direction: Direction) {
        self.expanded.apply(&mut l.expanded);
        self.hidden.apply(&mut l.hidden);
        self.hidden_links.apply(&mut l.hidden_links);
        self.places.apply(&mut l.places, direction);
        self.priority.apply(&mut l.priority, direction);
        self.rules.apply(&mut l.rules, direction);
        self.overrides.apply(&mut l.overrides, direction);
        self.anchors.apply(&mut l.anchors, direction);
        self.routes.apply(&mut l.routes, direction);
        if let Some((a, b)) = &self.focus {
            l.focus
                .clone_from(if direction == Direction::Undo { a } else { b });
        }
    }
}

impl Layout {
    pub fn same_authored(&self, other: &Self) -> bool {
        self.expanded == other.expanded
            && self.hidden == other.hidden
            && self.hidden_links == other.hidden_links
            && self.places == other.places
            && self.priority == other.priority
            && self.rules == other.rules
            && self.overrides == other.overrides
            && self.anchors == other.anchors
            && self.routes == other.routes
            && self.focus == other.focus
    }
}

#[derive(Clone, Debug)]
pub enum Entry {
    Layout(Arc<LayoutChange>),
    Model(usize),
}

#[derive(Clone, Default, Debug)]
struct Track {
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    dirty: usize,
}

impl Track {
    fn stacks(&mut self, dir: Direction) -> (&mut Vec<Entry>, &mut Vec<Entry>) {
        match dir {
            Direction::Undo => (&mut self.undo, &mut self.redo),
            Direction::Redo => (&mut self.redo, &mut self.undo),
        }
    }
}

#[derive(Clone, Debug)]
struct Record<T> {
    owner: String,
    operation: T,
    active: bool,
    saved: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Revision<'a> {
    Current,
    Toggle(usize),
    SaveOnly(&'a str),
}

#[derive(Clone, Debug)]
pub struct History<T> {
    tracks: BTreeMap<String, Track>,
    records: Vec<Record<T>>,
}

impl<T> Default for History<T> {
    fn default() -> Self {
        Self {
            tracks: BTreeMap::new(),
            records: Vec::new(),
        }
    }
}

// r[impl workspace.history.persistence]
impl<T> History<T> {
    pub fn layout(&mut self, owner: &str, change: LayoutChange) {
        let track = self.tracks.entry(owner.into()).or_default();
        track.undo.push(Entry::Layout(Arc::new(change)));
        track.redo.clear();
    }
    pub fn model(&mut self, owner: &str, operation: T) {
        let track = self.tracks.entry(owner.into()).or_default();
        track.undo.push(Entry::Model(self.records.len()));
        track.redo.clear();
        track.dirty += 1;
        self.records.push(Record {
            owner: owner.into(),
            operation,
            active: true,
            saved: false,
        });
    }

    pub fn stack(&self, owner: &str, dir: Direction) -> &[Entry] {
        let Some(track) = self.tracks.get(owner) else {
            return &[];
        };
        match dir {
            Direction::Undo => &track.undo,
            Direction::Redo => &track.redo,
        }
    }
    pub fn operation(&self, index: usize) -> &T {
        &self.records[index].operation
    }
    pub fn model_dirty(&self, owner: &str) -> bool {
        self.tracks.get(owner).is_some_and(|t| t.dirty != 0)
    }

    pub fn operations<'a>(&'a self, revision: Revision<'a>) -> impl Iterator<Item = &'a T> {
        self.records.iter().enumerate().filter_map(move |(i, r)| {
            let include = match revision {
                Revision::Current => r.active,
                Revision::Toggle(index) => r.active != (i == index),
                Revision::SaveOnly(owner) => {
                    if r.owner == owner {
                        r.active
                    } else {
                        r.saved
                    }
                }
            };
            include.then_some(&r.operation)
        })
    }

    pub fn advance(&mut self, owner: &str, dir: Direction) {
        if let Some(index) = self.stack(owner, dir).len().checked_sub(1) {
            self.advance_at(owner, dir, index);
        }
    }

    /// Call only after validating this exact revision against the workspace.
    pub fn advance_at(&mut self, owner: &str, dir: Direction, index: usize) {
        let track = self.tracks.get_mut(owner).expect("validated history owner");
        let (from, to) = track.stacks(dir);
        let entry = from.remove(index);
        let id = if let Entry::Model(i) = &entry {
            Some(*i)
        } else {
            None
        };
        to.push(entry);
        if let Some(i) = id {
            let record = &mut self.records[i];
            record.active = !record.active;
            if record.saved == record.active {
                track.dirty -= 1;
            } else {
                track.dirty += 1;
            }
        }
    }

    /// A newly created document may reuse a name after its old creation
    /// and all its edits were undone and removed from disk.
    pub fn forget_empty_track(&mut self, owner: &str) {
        if self
            .tracks
            .get(owner)
            .is_some_and(|t| t.undo.is_empty() && t.dirty == 0)
        {
            self.tracks.remove(owner);
        }
    }

    pub fn mark_saved(&mut self, owner: Option<&str>) {
        for record in &mut self.records {
            if owner.is_none_or(|key| key == record.owner) {
                record.saved = record.active;
            }
        }
        for (key, track) in &mut self.tracks {
            if owner.is_none_or(|name| key == name) {
                track.dirty = 0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // r[verify workspace.history.persistence]
    #[test]
    fn partial_save_and_branching_preserve_the_other_tab() {
        let mut h = History::default();
        h.model("a", 1);
        h.model("b", 2);
        h.model("a", 3);
        h.mark_saved(Some("a"));
        h.advance("a", Direction::Undo);
        h.model("a", 4);
        assert!(h.stack("a", Direction::Redo).is_empty());
        assert!(h.operations(Revision::SaveOnly("b")).copied().eq([1, 2, 3]));
        assert!(h.operations(Revision::SaveOnly("a")).copied().eq([1, 4]));
        assert!(h.operations(Revision::Current).copied().eq([1, 2, 4]));
        h.mark_saved(None);
        assert!(!h.model_dirty("a"));
        h.advance("b", Direction::Undo);
        assert!(h.model_dirty("b"));
        h.advance("b", Direction::Redo);
        assert!(!h.model_dirty("b"));
    }

    #[test]
    fn applying_a_delta_preserves_other_authored_values() {
        let mut l = Layout::default();
        l.places.insert("a".into(), pt(0., 10.));
        let old = l.clone();
        l.places.remove("a");
        l.places.insert("b".into(), pt(5., 5.));
        l.toggle("b");
        let delta = LayoutChange::between(&old, &l).unwrap();
        l.places.insert("other".into(), pt(40., 50.));
        delta.apply(&mut l, Direction::Undo);
        assert_eq!(l.places["a"], pt(0., 10.));
        assert!(!l.places.contains_key("b"));
        assert!(!l.expanded.contains("b"));
        delta.apply(&mut l, Direction::Redo);
        assert_eq!(l.places["other"], pt(40., 50.));
        assert_eq!(l.places["b"], pt(5., 5.));
        assert!(l.expanded.contains("b"));
    }
}
