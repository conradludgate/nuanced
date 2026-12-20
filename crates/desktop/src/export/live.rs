//! The opt-in transport only accepts format names. There are no filenames,
//! project mutations, listeners or remote requests. One response at a time.
use super::*;
use std::io::{BufRead, Read, Write};

impl Editor {
    pub fn render_svg(&self) -> String {
        self.render_with(Options::default())
    }
    pub fn render_with(&self, options: Options) -> String {
        if let Some(r) = &self.review {
            let endpoint = r.overlay_opacity() < 0.5;
            let (model, frame) = if endpoint { r.endpoint() } else { r.frame() };
            return svg(
                model,
                &frame.scene,
                &frame.routes,
                Highlights {
                    options,
                    review: (!endpoint).then_some(r),
                    ..Default::default()
                },
            );
        }
        svg(
            &self.project.model,
            &self.scene,
            self.routes(),
            Highlights {
                options,
                reader: self.reader.as_ref(),
                editor: Some(self),
                review: None,
            },
        )
    }
    pub fn copy_png(&mut self, cx: &mut Context<Self>) {
        let doc = self.render_with(Options {
            transparent: true,
            ..Default::default()
        });
        let task = cx.background_executor().spawn(async move { png(&doc) });
        self.status = "Rendering PNG…".into();
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |v, cx| {
                v.status = match result {
                    Ok(bytes) => {
                        cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(
                            ImageFormat::Png,
                            bytes,
                        )));
                        "Copied diagram as transparent PNG".into()
                    }
                    Err(e) => format!("Copy failed · {e:#}"),
                };
                cx.notify();
            });
        })
        .detach();
    }
    pub fn export_image(
        &mut self,
        path: &str,
        options: Options,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let file = std::path::PathBuf::from(path);
        ensure!(
            matches!(
                file.extension().and_then(|s| s.to_str()),
                Some("png" | "svg")
            ),
            "Choose a new .png or .svg file"
        );
        ensure!(!file.exists(), "File already exists");
        let doc = self.render_with(options);
        self.status = format!("Exporting {path}");
        let job = cx.background_executor().spawn(async move {
            match write(&file, &doc) {
                Ok(()) => format!("Exported {}", file.display()),
                Err(e) => format!("Export failed · {e:#}"),
            }
        });
        cx.spawn(async move |view, cx| {
            let status = job.await;
            let _ = view.update(cx, |v, cx| {
                v.status = status;
                cx.notify();
            });
        })
        .detach();
        Ok(())
    }
}

fn respond(
    mut input: impl BufRead,
    mut output: impl Write,
    mut snapshot: impl FnMut() -> Result<String>,
) -> Result<()> {
    loop {
        let mut command = String::new();
        let n = (&mut input).take(64).read_line(&mut command)?;
        if n == 0 {
            return Ok(());
        }
        ensure!(
            command.ends_with('\n'),
            "Expected a short line ending in LF"
        );
        let format = command.trim();
        let result = match format {
            "svg" => snapshot().map(String::into_bytes),
            "png" => snapshot().and_then(|doc| png(&doc)),
            _ => Err(anyhow::anyhow!("Expected svg or png")),
        };
        let (kind, bytes) = match result {
            Ok(bytes) => (format, bytes),
            Err(e) => ("error", e.to_string().into_bytes()),
        };
        writeln!(output, "{kind} {}", bytes.len())?;
        output.write_all(&bytes)?;
        output.flush()?;
    }
}

type Request = async_channel::Sender<String>;

// r[impl agent.render]
pub fn serve(cx: &mut Context<Editor>) {
    let (tx, rx) = async_channel::bounded::<Request>(1);
    std::thread::spawn(move || {
        let result = respond(std::io::stdin().lock(), std::io::stdout(), || {
            let (reply, doc) = async_channel::bounded(1);
            tx.send_blocking(reply)
                .map_err(|_| anyhow::anyhow!("Editor closed"))?;
            Ok(doc.recv_blocking()?)
        });
        if let Err(e) = result {
            eprintln!("Render stream closed · {e}");
        }
    });
    listen(rx, cx);
}

fn listen(rx: async_channel::Receiver<Request>, cx: &mut Context<Editor>) {
    cx.spawn(async move |view, cx| {
        while let Ok(reply) = rx.recv().await {
            let Ok(doc) = view.update(cx, |v, _| v.render_svg()) else {
                break;
            };
            let _ = reply.try_send(doc);
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::keys;
    use core::prelude::v1::test;
    // r[verify agent.render]
    #[gpui::test]
    fn unsaved_view_and_model_reach_both_render_formats(cx: &mut TestAppContext) {
        let p = Project::open("../../example/neon/format").unwrap();
        let (v, cx) = cx.add_window_view(|w, cx| Editor::new(p, w, cx));
        cx.simulate_resize(size(px(1280.), px(780.)));
        let (tx, rx) = async_channel::bounded(1);
        v.update(cx, |v, cx| {
            listen(rx, cx);
            v.project
                .edit_model(ModelEdit::Label {
                    component: "proxy-a".into(),
                    label: "Local change".into(),
                })
                .unwrap();
            v.edit(|l| l.toggle("proxy-b"));
        });
        keys(
            cx,
            "ctrl-shift-p f o l l o w space f l o w space p o o l enter",
        );
        let mut bytes = vec![];
        respond(&b"invalid\nsvg\npng\n"[..], &mut bytes, || {
            let (reply, doc) = async_channel::bounded(1);
            tx.try_send(reply).unwrap();
            cx.run_until_parked();
            Ok(doc.try_recv().unwrap())
        })
        .unwrap();
        let mut input = &bytes[..];
        let mut read = |kind: &str| {
            let mut header = String::new();
            input.read_line(&mut header).unwrap();
            let (name, n) = header.trim().split_once(' ').unwrap();
            assert_eq!(name, kind);
            let mut frame = vec![0; n.parse().unwrap()];
            input.read_exact(&mut frame).unwrap();
            frame
        };
        assert_eq!(read("error"), b"Expected svg or png");
        let doc = String::from_utf8(read("svg")).unwrap();
        assert!(doc.contains("Local change"));
        assert!(doc.contains("proxy-b.connector"));
        assert!(doc.contains("#c94d11"));
        let png = read("png");
        assert_eq!(png, super::png(&doc).unwrap());
        assert!(input.is_empty());
        v.read_with(cx, |v, _| assert!(v.project.dirty()));
    }
}
