//! Links identify documents within a checkout. Resolving one never opens
//! a filesystem path, switches Git revisions or contacts a remote.
use super::*;
use anyhow::{Context as _, Result, ensure};
use percent_encoding::{NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};

const PREFIX: &str = "nuanced://view/";
const NAME: &percent_encoding::AsciiSet = &NON_ALPHANUMERIC.remove(b'-').remove(b'_').remove(b'@');

fn link(name: &str) -> String {
    format!("{PREFIX}{}", utf8_percent_encode(name, NAME))
}

fn decode(input: &str) -> Result<String> {
    let raw = input
        .trim()
        .strip_prefix(PREFIX)
        .context("Expected a Nuanced layout link")?;
    let name = percent_decode_str(raw).decode_utf8()?.into_owned();
    ensure!(
        !name.is_empty() && link(&name) == input.trim(),
        "Invalid Nuanced layout link"
    );
    Ok(name)
}

pub struct Startup {
    pub project: Project,
    pub allocations: Option<std::path::PathBuf>,
    pub frame_focus: bool,
    pub render_stdio: bool,
    pub export: Option<std::path::PathBuf>,
    pub flow: Option<String>,
    pub migration: Option<(String, Option<String>)>,
}

// r[impl desktop.files]
pub fn startup() -> Result<Startup> {
    parse(std::env::args_os().skip(1))
}
fn parse(args: impl Iterator<Item = std::ffi::OsString>) -> Result<Startup> {
    let mut args = args.peekable();
    let path = if args
        .peek()
        .is_some_and(|s| !s.to_string_lossy().starts_with("--"))
    {
        args.next().unwrap()
    } else {
        "example/neon/format".into()
    };
    let mut allocations = None;
    let mut migration = None;
    let mut view = None;
    let mut export = None;
    let mut flow = None;
    let mut render_stdio = false;
    while let Some(option) = args.next() {
        if option == "--render-stdio" && !render_stdio {
            render_stdio = true;
            continue;
        }
        let value = args.next().context("Expected a value after option")?;
        let string = || value.to_str().context("Expected UTF-8 option value");
        match option.to_str() {
            Some("--view") if view.is_none() => view = Some(string()?.to_owned()),
            Some("--link") if view.is_none() => view = Some(decode(string()?)?),
            Some("--allocations") if allocations.is_none() => {
                allocations = Some(std::path::PathBuf::from(value))
            }
            Some("--export") if export.is_none() => export = Some(std::path::PathBuf::from(value)),
            Some("--migration") if migration.is_none() => migration = Some(string()?.to_owned()),
            Some("--flow") if flow.is_none() => flow = Some(string()?.to_owned()),
            _ => anyhow::bail!("Unknown or repeated argument {}", option.to_string_lossy()),
        }
    }
    ensure!(
        migration.is_none() || (flow.is_none() && export.is_none()),
        "--migration cannot be combined with --flow or --export"
    );
    ensure!(
        (!render_stdio && allocations.is_none()) || export.is_none(),
        "Live options need a desktop window"
    );
    let mut project = Project::open(path)?;
    if let Some(name) = &view {
        project
            .switch(name)
            .with_context(|| format!("Unknown layout {name}"))?;
    }
    let migration = migration
        .map(|target| -> Result<_> {
            let (name, key) = target
                .split_once('/')
                .map_or((target.as_str(), None), |(a, b)| (a, Some(b.to_string())));
            let review = project.migration(name)?;
            if let Some(k) = &key {
                ensure!(
                    review.checkpoints.iter().any(|c| c.key == *k),
                    "Unknown checkpoint {k}"
                );
            }
            Ok((name.to_owned(), key))
        })
        .transpose()?;
    Ok(Startup {
        migration,
        allocations,
        project,
        frame_focus: view.is_some(),
        render_stdio,
        export,
        flow,
    })
}

// r[impl layout.sharing]
impl Editor {
    pub fn frame_focus(&mut self, w: &Window) {
        self.transition = None;
        let bounds = self
            .scene
            .focus_bounds(&self.project.layout)
            .unwrap_or_else(|| self.routes().bounds);
        self.camera = Camera::fit(bounds, self.canvas_size(w));
    }

    pub fn copy_link(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(link(&self.project.name)));
        self.status = if self.project.dirty() {
            "Link copied   ·   Share your saved changes separately"
        } else {
            "Link copied   ·   Open in the same project revision"
        }
        .into();
    }

    pub fn follow_link(&mut self, w: &Window, cx: &mut Context<Self>) {
        let task = cx.read_from_clipboard_async();
        cx.spawn_in(w, async move |view, cx| {
            let link = task.await.ok().flatten().and_then(|item| item.text());
            let _ = cx.update(|w, cx| {
                view.update(cx, |v, cx| {
                    if v.gesture.is_some() || v.palette.is_some() {
                        return;
                    }
                    let target = link
                        .as_deref()
                        .context("No layout link on the clipboard")
                        .and_then(decode);
                    match target {
                        Ok(name) if v.project.names().contains(&name) => {
                            v.open(&name, w);
                            v.picking = None;
                            v.frame_focus(w);
                            v.status = if v.project.dirty() {
                                "Showing local drafts   ·   Link opened".into()
                            } else {
                                String::new()
                            };
                        }
                        Ok(_) => v.status = "Layout not found in this checkout".into(),
                        Err(e) => v.status = e.to_string(),
                    }
                    cx.notify();
                })
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{decode, link};
    #[test]
    fn links_encode_only_one_document_name() {
        for name in ["connections", "@proxy-a", "負荷 / blue & green", "100%"] {
            assert_eq!(decode(&link(name)).unwrap(), name);
        }
        for invalid in [
            "file:///tmp/demo",
            "nuanced://view/",
            "nuanced://view/a/b",
            "nuanced://view/a?file=x",
            "nuanced://view/%ff",
            "nuanced://view/a#b",
        ] {
            assert!(decode(invalid).is_err());
        }
    }
}

#[cfg(test)]
mod launch_tests {
    use super::parse;
    fn args(s: &str) -> impl Iterator<Item = std::ffi::OsString> + '_ {
        s.split_whitespace().map(Into::into)
    }
    #[test]
    fn explicit_checkpoint_and_incompatible_options() {
        let root = "../../example/rollout";
        let a = parse(args(&format!(
            "{root} --migration cutover/split --allocations example.flags"
        )))
        .unwrap();
        assert_eq!(a.migration, Some(("cutover".into(), Some("split".into()))));
        for tail in [
            "--migration cutover/missing",
            "--migration cutover --flow foo",
            "--export out.svg --migration cutover",
            "--view traffic --view traffic",
        ] {
            assert!(parse(args(&format!("{root} {tail}"))).is_err());
        }
    }
}
