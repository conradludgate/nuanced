use super::*;
use tempfile::NamedTempFile;

impl Project {
    // r[impl authoring.diff]
    // r[impl layout.git]
    fn edited(&self) -> Result<String> {
        let mut text = self
            .text
            .clone()
            .unwrap_or_else(|| "nuanced \"draft-1\"\nlayout connections {\n}\n".into());
        let doc = parse(&text)?;
        let layout = doc.get("layout").context("missing layout")?;
        let mut edits = vec![];
        for n in body(layout) {
            let id = arg(n, 0)?;
            match n.name().value() {
                "place" if self.layout.places.contains_key(id) => {
                    let p = self.layout.places[id];
                    let old = self.original.places[id];
                    for (i, value, before) in [(1, p.x, old.x), (2, p.y, old.y)] {
                        if value != before {
                            let span = n.entry(i).context("missing coordinate")?.span();
                            edits.push((
                                span.offset()..span.offset() + span.len(),
                                value.to_string(),
                            ));
                        }
                    }
                }
                "expand" if !self.layout.expanded.contains(id) => remove(&text, n, &mut edits),
                "place" => remove(&text, n, &mut edits),
                _ => {}
            }
        }
        let mut added = vec![];
        for id in self.layout.expanded.difference(&self.original.expanded) {
            added.push(format!("expand {id}"));
        }
        for (id, p) in &self.layout.places {
            if !self.original.places.contains_key(id) {
                added.push(format!("place {id} {} {}", p.x, p.y))
            }
        }
        if !added.is_empty() {
            let end = layout.span().offset() + layout.span().len();
            let brace = text[..end]
                .rfind('}')
                .context("layout needs a child block")?;
            let line = text[..brace].rfind('\n').map_or(0, |i| i + 1);
            let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
            let indent = body(layout)
                .first()
                .map(|n| text[..n.span().offset()].rsplit('\n').next().unwrap())
                .filter(|s| s.trim().is_empty())
                .unwrap_or("    ");
            let (at, mut extra) = if text[line..brace].trim().is_empty() {
                (line, String::new())
            } else {
                (brace, eol.into())
            };
            for entry in added {
                extra.push_str(&format!("{indent}{entry}{eol}"))
            }
            edits.push((at..at, extra));
        }
        edits.sort_by_key(|(range, _)| range.start);
        for (range, value) in edits.into_iter().rev() {
            text.replace_range(range, &value)
        }
        Ok(text)
    }

    // r[impl authoring.roundtrip]
    // r[impl repository.ownership]
    pub fn save(&mut self) -> Result<()> {
        if !self.dirty() {
            return Ok(());
        }
        let text = self.edited()?;
        let doc = parse(&text)?;
        ensure!(
            read_layout(doc.get("layout").context("missing layout")?, &self.model)? == self.layout,
            "layout did not round trip"
        );
        let mut tmp = NamedTempFile::new_in(self.path.parent().unwrap())?;
        tmp.write_all(text.as_bytes())?;
        if let Some(old) = &self.text {
            tmp.as_file()
                .set_permissions(fs::metadata(&self.path)?.permissions())?;
            ensure!(
                &fs::read_to_string(&self.path)? == old,
                "{} changed on disk. Reopen before saving.",
                self.path.display()
            );
            tmp.persist(&self.path)?;
        } else {
            tmp.persist_noclobber(&self.path)?;
        }
        self.text = Some(text);
        self.original = self.layout.clone();
        Ok(())
    }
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
