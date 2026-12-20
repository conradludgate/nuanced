use super::*;
use nuanced_kdl::Backlink;
use std::sync::Arc;

fn site(hit: &Backlink) -> String {
    format!("{}:{}", hit.location.path.display(), hit.location.line)
}

impl Editor {
    // r[impl backlinks.navigation]
    pub(super) fn find_references(&mut self, cx: &mut Context<Self>) {
        let Some(query) = self
            .project
            .backlink_query(self.selected.as_deref().unwrap_or_default())
        else {
            return;
        };
        let id = self
            .selected
            .as_deref()
            .unwrap_or(&self.project.name)
            .to_owned();
        let token = Arc::new(());
        self.palette = Some(Palette {
            title: format!("Code and docs   ·   {id}"),
            scan: Some(token.clone()),
            ..Palette::empty()
        });
        let scan = cx
            .background_executor()
            .spawn(async move { query.discover() });
        cx.spawn(async move |view, cx| {
            let result = scan.await;
            let _ = view.update(cx, |v, cx| {
                // Never replace a new palette or reopen a dismissed one.
                let Some(menu) = &mut v.palette else { return };
                if !menu.scan.as_ref().is_some_and(|t| Arc::ptr_eq(t, &token)) {
                    return;
                }
                menu.scan = None;
                match result {
                    Ok(hits) => {
                        for (i, hit) in hits.iter().enumerate() {
                            let summary = hit.summary.chars().take(75).collect::<String>();
                            menu.commands.push((
                                Choice::CopyReference(i),
                                format!("{summary}\n{}   ·   {}", site(hit), hit.target),
                            ));
                        }
                        menu.references = hits;
                    }
                    Err(e) => {
                        v.palette = None;
                        v.status = format!("Cannot scan references · {e:#}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
    pub(super) fn copy_reference(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(menu) = self.palette.take()
            && let Some(hit) = menu.references.get(index)
        {
            let path = site(hit);
            cx.write_to_clipboard(ClipboardItem::new_string(path.clone()));
            self.status = format!("Copied {path}");
        }
    }
}

pub(super) fn preview(hit: &Backlink) -> Div {
    let mut body = div()
        .mt_2()
        .p_2()
        .bg(rgb(0x15273b))
        .text_color(rgb(0xe7eef7))
        .rounded_md()
        .text_size(px(13.));
    for (i, line) in hit.lines.iter().enumerate() {
        let n = hit.first_line + i;
        body = body.child(
            div()
                .flex()
                .gap_2()
                .px_2()
                .when(n == hit.location.line, |d| d.bg(rgb(0x006357)))
                .child(
                    div()
                        .flex_none()
                        .w(px(42.))
                        .text_color(rgb(0xb7dedc))
                        .child(n.to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .child(line.clone()),
                ),
        );
    }
    body.child(
        div()
            .px_2()
            .mt_2()
            .text_size(px(12.))
            .child("↑ ↓ to preview   ·   Enter to copy file and line"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::keys;
    use core::prelude::v1::test;
    // r[verify backlinks.navigation]
    #[gpui::test]
    fn preview_and_copy_the_selected_reference(cx: &mut TestAppContext) {
        let project = Project::open("../../example/neon/format").unwrap();
        let (v, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
        cx.simulate_resize(size(px(1280.), px(780.)));
        v.update(cx, |v, _| v.selected = Some("proxy-b".into()));
        keys(cx, "ctrl-shift-p b a c k l i n k enter");
        cx.run_until_parked();
        v.read_with(cx, |v, _| {
            let menu = v.palette.as_ref().unwrap();
            assert_eq!(menu.references.len(), 1);
            assert_eq!(
                menu.references[0].summary,
                "Publishing examples with a template"
            );
        });
        keys(cx, "enter");
        v.read_with(cx, |v, _| {
            assert!(v.palette.is_none());
            assert!(v.status.starts_with("Copied README.md:"));
            assert!(!v.project.dirty());
        });
    }
}
