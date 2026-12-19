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

pub fn startup() -> Result<(Project, bool)> {
    let mut args = std::env::args_os().skip(1).peekable();
    let path = if args.peek().is_some_and(|s| s != "--view" && s != "--link") {
        args.next().unwrap()
    } else {
        "example/neon/format".into()
    };
    let mut project = Project::open(path)?;
    let Some(option) = args.next() else {
        return Ok((project, false));
    };
    let target = args
        .next()
        .and_then(|arg| arg.into_string().ok())
        .context("Expected a layout name or link")?;
    ensure!(args.next().is_none(), "Unexpected arguments");
    let name = if option == "--link" {
        decode(&target)?
    } else {
        ensure!(option == "--view", "Use --view NAME or --link URL");
        target
    };
    project
        .switch(&name)
        .with_context(|| format!("Unknown layout {name}"))?;
    Ok((project, true))
}

// r[impl layout.sharing]
impl Editor {
    pub fn frame_focus(&mut self, w: &Window) {
        self.transition = None;
        let bounds = self
            .scene
            .focus_bounds(&self.project.layout)
            .unwrap_or_else(|| self.routes().bounds);
        self.camera = Camera::fit(
            bounds,
            viewport(w)
                - pt(
                    if self.inspect || self.reader.is_some() {
                        inspector::WIDTH
                    } else {
                        0.
                    },
                    0.,
                ),
        );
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
