use super::*;

// r[impl workspace.documents]
impl Project {
    pub(crate) fn document(&self, name: &str) -> &Layout {
        if self.name == name {
            &self.layout
        } else {
            &self.others[name]
        }
    }

    pub fn is_dirty(&self, name: &str) -> bool {
        let l = self.document(name);
        let saved = &self.originals[name];
        // Defaults are a cache, never part of the document's edit history.
        self.history.model_dirty(name) || !l.same_authored(saved)
    }

    // r[impl workspace.dirty]
    pub fn dirty_instances(&self) -> BTreeMap<String, BTreeSet<String>> {
        let mut affected = BTreeMap::<String, BTreeSet<String>>::new();
        for (id, node) in &self.model.nodes {
            if let Some(t) = &node.template
                && self.is_dirty(&format!("@{t}"))
            {
                let mut scope = id.as_str();
                while !scope.is_empty() {
                    affected.entry(scope.into()).or_default().insert(t.clone());
                    scope = parent(scope);
                }
            }
        }
        affected
    }

    // r[impl workspace.inheritance]
    // Resolve from the inside out. A template may itself override a nested
    // template. Never copy inherited coordinates into the editable document.
    pub fn refresh(&mut self) {
        let mut inherited = Self::inherit(&self.model, |name| self.document(name));
        self.layout.defaults = std::mem::take(&mut inherited.rules);
        self.inherited = inherited;
    }

    fn inherit<'a>(model: &Model, document: impl Fn(&str) -> &'a Layout) -> Layout {
        let mut inherited = Layout::default();
        for (scope, node) in model.nodes.iter().rev() {
            let Some(t) = &node.template else { continue };
            if scope.is_empty() {
                continue;
            }
            let doc = document(&format!("@{t}"));
            for (id, point) in &doc.places {
                let k = child(scope, id);
                inherited.priority.remove(&k);
                inherited.places.insert(k.clone(), *point);
                if let Some(rank) = doc.priority.get(id) {
                    inherited.priority.insert(k, *rank);
                }
            }
            for (id, rule) in &doc.rules {
                let mut r = rule.clone();
                r.a = child(scope, &r.a);
                r.b = child(scope, &r.b);
                inherited.rules.insert(child(scope, id), r);
            }
            for (id, patch) in &doc.overrides {
                inherited.change(&child(scope, id), patch.clone());
            }
            for (port, value) in &doc.anchors {
                let mut p = port.clone();
                p.node = child(scope, &p.node);
                inherited.anchors.insert(p, *value);
            }
            for (id, guide) in &doc.routes {
                let mut g = guide.clone();
                g.obstacle = child(scope, &g.obstacle);
                inherited.routes.insert(child(scope, id), g);
            }
        }
        inherited
    }

    pub fn resolved(&self) -> Layout {
        let mut l = self.layout.clone();
        // Drag sequence numbers are local to a document. A later drag in
        // a template must never outrank an explicit instance edit.
        if !self.inherited.places.is_empty() {
            let max = self
                .inherited
                .priority
                .values()
                .flatten()
                .copied()
                .max()
                .unwrap_or(0);
            for id in self.layout.places.keys() {
                if !parent(id).is_empty() {
                    let rank = l.priority.entry(id.clone()).or_insert([1; 2]);
                    for axis in rank {
                        if *axis > 0 {
                            *axis = axis.saturating_add(max).saturating_add(1);
                        }
                    }
                }
            }
        }
        for (key, pos) in &self.inherited.places {
            if !l.places.contains_key(key) {
                l.places.insert(key.clone(), *pos);
                if let Some(rank) = self.inherited.priority.get(key) {
                    l.priority.insert(key.clone(), *rank);
                }
            }
        }
        for (port, f) in &self.inherited.anchors {
            l.anchors.entry(port.clone()).or_insert(*f);
        }
        for (key, g) in &self.inherited.routes {
            l.routes.entry(key.clone()).or_insert_with(|| g.clone());
        }
        l
    }
}

impl Project {
    // Removing a template constraint can strand an override in another
    // document, including a view that has never been opened in this session.
    pub(crate) fn check_layout(&self, next: &Layout) -> Result<()> {
        layouts::validate_values(next)?;
        let has_rule = |t: &str, id: &str| {
            let name = format!("@{t}");
            let layout = if name == self.name {
                next
            } else {
                self.document(&name)
            };
            layout.rules.contains_key(id)
        };
        next.validate_references(&self.model, has_rule)
            .map_err(anyhow::Error::msg)?;
        if self.name.starts_with('@')
            && self
                .layout
                .rules
                .keys()
                .any(|id| !next.rules.contains_key(id))
        {
            for (key, layout) in &self.others {
                if layout.overrides.is_empty() {
                    continue;
                }
                let model = self.models.get(key).unwrap_or(&self.models[""]);
                layout
                    .validate_references(model, has_rule)
                    .map_err(anyhow::Error::msg)
                    .with_context(|| format!("Layout {key}"))?;
            }
        }
        Ok(())
    }
}
