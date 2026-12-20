//! Discover annotations without executing project code, following symlinks,
//! or storing source locations in project files.
use super::*;
use std::io::Read;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Backlink {
    pub location: Location,
    pub target: String,
    pub summary: String,
    pub first_line: usize,
    pub lines: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct BacklinkQuery {
    root: PathBuf,
    targets: BTreeSet<String>,
}

impl Project {
    /// Targets point to the underlying model, never the layout name.
    pub fn backlink_query(&self, id: &str) -> Option<BacklinkQuery> {
        let node = self.model.nodes.get(id)?;
        let mut targets = BTreeSet::new();
        let scope = self.model_name();
        if !id.is_empty() {
            let scoped = if scope.is_empty() {
                id.to_owned()
            } else {
                format!("{scope}/{id}")
            };
            targets.insert(scoped);
            if let Some(persistent) = &node.persistent_id {
                targets.insert(format!("id:{persistent}"));
            }
        }
        if let Some(name) = &node.template {
            targets.insert(format!("@{name}"));
        }
        // A reference to a child of a shared template follows every copy,
        // including a child itself instantiated from another template.
        let mut at = parent(id);
        while !at.is_empty() {
            if let Some(t) = &self.model.nodes[at].template {
                targets.insert(format!("@{t}/{}", &id[at.len() + 1..]));
            }
            at = parent(at);
        }
        (!targets.is_empty()).then(|| BacklinkQuery {
            root: self.root.clone(),
            targets,
        })
    }
}

const LIMIT: u64 = 2 * 1024 * 1024;

fn annotation(line: &str, markdown: bool) -> Option<&str> {
    let text = line.trim();
    if markdown {
        return Some(
            text.strip_prefix("<!--")?
                .trim()
                .strip_prefix("documents:")?
                .strip_suffix("-->")?
                .trim(),
        );
    }
    let code = text.strip_prefix("//").unwrap_or(text).trim_start();
    for (start, end) in [
        ("@implements(\"", "\")"),
        ("#[implements(\"", "\")]"),
        ("#[nuanced::implements(\"", "\")]"),
    ] {
        if let Some(target) = code.strip_prefix(start).and_then(|s| s.strip_suffix(end)) {
            return Some(target);
        }
    }
    None
}

fn excerpt(line: &str) -> String {
    let mut chars = line.chars();
    let mut text = chars.by_ref().take(240).collect::<String>();
    if chars.next().is_some() {
        text.push('…');
    }
    text
}

impl BacklinkQuery {
    // r[impl backlinks.discovery]
    // r[impl backlinks.relocation]
    pub fn discover(&self) -> Result<Vec<Backlink>> {
        let mut hits = vec![];
        let mut stack = vec![self.root.clone()];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(&dir).with_context(|| dir.display().to_string())? {
                let entry = entry?;
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with('.') {
                    continue;
                }
                let ty = entry.file_type()?;
                if ty.is_dir()
                    && !matches!(
                        name.as_ref(),
                        "target" | "node_modules" | "vendor" | "dist" | "build"
                    )
                {
                    stack.push(entry.path());
                }
                if !ty.is_file() {
                    continue;
                }
                let path = entry.path();
                let markdown = match path.extension().and_then(|s| s.to_str()) {
                    Some("md" | "mdx" | "markdown") => true,
                    Some(
                        "rs" | "py" | "ts" | "tsx" | "js" | "jsx" | "go" | "java" | "kt" | "cs"
                        | "cpp" | "c" | "h" | "swift" | "rb",
                    ) => false,
                    _ => continue,
                };
                let mut bytes = Vec::new();
                if entry.metadata()?.len() > LIMIT {
                    continue;
                }
                fs::File::open(&path)
                    .with_context(|| path.display().to_string())?
                    .take(LIMIT + 1)
                    .read_to_end(&mut bytes)?;
                if bytes.len() as u64 > LIMIT || bytes.contains(&0) {
                    continue;
                }
                let Ok(text) = std::str::from_utf8(&bytes) else {
                    continue;
                };
                if !text.contains(if markdown {
                    "documents:"
                } else {
                    "implements("
                }) {
                    continue;
                }
                let lines = text.lines().collect::<Vec<_>>();
                let mut heading = None;
                let mut fence = None;
                for (i, line) in lines.iter().enumerate() {
                    let trimmed = line.trim();
                    if markdown {
                        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                            let mark = &trimmed[..3];
                            if fence == Some(mark) {
                                fence = None
                            } else if fence.is_none() {
                                fence = Some(mark)
                            }
                            continue;
                        }
                        if fence.is_some() {
                            continue;
                        }
                        if let Some(title) = trimmed.strip_prefix('#') {
                            heading = Some(title.trim_start_matches('#').trim())
                        }
                    }
                    let Some(target) =
                        annotation(line, markdown).filter(|key| self.targets.contains(*key))
                    else {
                        continue;
                    };
                    let first = i.saturating_sub(3);
                    let last = (i + 6).min(lines.len());
                    let summary = heading
                        .or_else(|| {
                            lines[i + 1..last]
                                .iter()
                                .map(|s| s.trim())
                                .find(|s| !s.is_empty())
                        })
                        .unwrap_or(trimmed);
                    hits.push(Backlink {
                        location: Location {
                            path: path.strip_prefix(&self.root)?.into(),
                            line: i + 1,
                            draft: false,
                        },
                        target: target.into(),
                        summary: excerpt(summary),
                        first_line: first + 1,
                        lines: lines[first..last].iter().map(|s| excerpt(s)).collect(),
                    });
                }
            }
        }
        hits.sort_by(|a, b| {
            a.location
                .path
                .cmp(&b.location.path)
                .then(a.location.line.cmp(&b.location.line))
        });
        Ok(hits)
    }
}
