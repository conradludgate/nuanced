use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    Left,
    Top,
    RightOf,
    Below,
    Pin,
}
impl Relation {
    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "align-left",
            Self::Top => "align-top",
            Self::RightOf => "right-of",
            Self::Below => "below",
            Self::Pin => "pin",
        }
    }
    pub fn horizontal(self) -> bool {
        matches!(self, Self::Left | Self::RightOf)
    }
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    #[default]
    Required,
    Strong,
    Preferred,
}
impl Weight {
    pub fn name(self) -> &'static str {
        match self {
            Self::Required => "required",
            Self::Strong => "strong",
            Self::Preferred => "preferred",
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    pub a: String,
    pub b: String,
    pub kind: Relation,
    pub pin: Point,
    pub gap: i32,
    pub weight: Weight,
    pub disabled: bool,
}
impl Rule {
    pub fn touches(&self, id: &str) -> bool {
        self.a == id || self.b == id
    }
    pub fn offset(&self, size: Point) -> f32 {
        self.gap as f32
            + match self.kind {
                Relation::RightOf => size.x,
                Relation::Below => size.y,
                _ => 0.,
            }
    }
}
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Patch {
    pub gap: Option<i32>,
    pub weight: Option<Weight>,
    pub disabled: Option<bool>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Above,
    Below,
    Left,
    Right,
}
impl Side {
    pub fn name(self) -> &'static str {
        match self {
            Self::Above => "above",
            Self::Below => "below",
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Guide {
    pub obstacle: String,
    pub side: Side,
    pub gap: i32,
}

impl Layout {
    // r[impl layout.instance]
    pub fn effective(&self) -> BTreeMap<String, Rule> {
        let mut rules = self.defaults.clone();
        for (id, patch) in &self.overrides {
            if let Some(r) = rules.get_mut(id) {
                if let Some(g) = patch.gap {
                    r.gap = g
                }
                if let Some(w) = patch.weight {
                    r.weight = w
                }
                if let Some(d) = patch.disabled {
                    r.disabled = d
                }
            }
        }
        rules.extend(self.rules.clone());
        rules
    }
    pub fn change(&mut self, key: &str, patch: Patch) {
        if let Some(r) = self.rules.get_mut(key) {
            r.gap = patch.gap.unwrap_or(r.gap);
            r.weight = patch.weight.unwrap_or(r.weight);
            r.disabled = patch.disabled.unwrap_or(r.disabled);
        } else if self.defaults.contains_key(key) {
            let p = self.overrides.entry(key.into()).or_default();
            p.gap = patch.gap.or(p.gap);
            p.weight = patch.weight.or(p.weight);
            p.disabled = patch.disabled.or(p.disabled);
        }
    }
    pub fn set_position(&mut self, id: String, start: Point, pos: Point) {
        if ((start.x - pos.x).abs() >= 0.5 || (start.y - pos.y).abs() >= 0.5)
            && self
                .effective()
                .values()
                .any(|r| !r.disabled && r.touches(&id))
        {
            let next = self
                .priority
                .values()
                .flatten()
                .max()
                .copied()
                .unwrap_or(0)
                .saturating_add(1);
            let rank = self.priority.entry(id.clone()).or_default();
            if (start.x - pos.x).abs() >= 0.5 {
                rank[0] = next;
            }
            if (start.y - pos.y).abs() >= 0.5 {
                rank[1] = next;
            }
        }
        self.places.insert(id, pos);
    }
}

impl Layout {
    /// Split off only authored geometry inside a component. Placements
    /// already use parent-relative units, even several levels down.
    // r[impl model.extract.layout]
    pub fn take_internal(&mut self, component: &str) -> Self {
        let prefix = format!("{component}.");
        let inside = |id: &str| id.starts_with(&prefix);
        let local = |id: &str| id[prefix.len()..].to_owned();
        let mut result = Self::default();
        for (id, place) in self.places.extract_if(.., |id, _| inside(id)) {
            if let Some(rank) = self.priority.remove(&id) {
                result.priority.insert(local(&id), rank);
            }
            result.places.insert(local(&id), place);
        }
        // Rule names belong to the document. Only their endpoints are paths.
        for (name, mut rule) in self
            .rules
            .extract_if(.., |_, r| inside(&r.a) && inside(&r.b))
        {
            rule.a = local(&rule.a);
            rule.b = local(&rule.b);
            result.rules.insert(name, rule);
        }
        for (id, patch) in self.overrides.extract_if(.., |id, _| inside(id)) {
            result.overrides.insert(local(&id), patch);
        }
        for (mut port, fraction) in self.anchors.extract_if(.., |p, _| inside(&p.node)) {
            port.node = local(&port.node);
            result.anchors.insert(port, fraction);
        }
        for (id, mut guide) in self
            .routes
            .extract_if(.., |key, g| inside(key) && inside(&g.obstacle))
        {
            guide.obstacle = local(&guide.obstacle);
            result.routes.insert(local(&id), guide);
        }
        result
    }
}
