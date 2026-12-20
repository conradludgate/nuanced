//! Shelf of inline presets and project-local or importable templates.
use super::*;
use nuanced_kdl::Library;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Shapes,
    Builtin,
    Project,
    Folder,
}

#[derive(Clone)]
pub struct Item {
    key: String,
    pub label: String,
    pub shape: String,
    ports: String,
}

pub struct Panel {
    pub open: bool,
    source: Source,
    entries: Vec<Item>,
    builtin: Option<Library>,
    folder: Option<Library>,
    scroll: ScrollHandle,
    pub searching: bool,
    query: String,
    error: String,
}

fn ports<T: AsRef<str>>(inputs: &[T], outputs: &[T]) -> String {
    let names = |list: &[T]| {
        list.iter()
            .map(|v| v.as_ref().to_owned())
            .collect::<Vec<_>>()
            .join(", ")
    };
    match (inputs.is_empty(), outputs.is_empty()) {
        (true, true) => "No ports".into(),
        (true, false) => format!("Out  {}", names(outputs)),
        (false, true) => format!("In  {}", names(inputs)),
        _ => format!("{}  →  {}", names(inputs), names(outputs)),
    }
}

impl Panel {
    fn shapes() -> Vec<Item> {
        nuanced_core::PRIMITIVES
            .iter()
            .map(|p| Item {
                key: p.key.into(),
                label: p.label.into(),
                shape: p.shape.into(),
                ports: ports(p.inputs, p.outputs),
            })
            .collect()
    }
    pub fn new(open: bool) -> Self {
        Self {
            open,
            source: Source::Shapes,
            entries: Self::shapes(),
            builtin: None,
            folder: None,
            scroll: ScrollHandle::new(),
            searching: false,
            query: String::new(),
            error: String::new(),
        }
    }
    fn templates(&mut self, project: &Project) -> anyhow::Result<Vec<nuanced_kdl::Template>> {
        match self.source {
            Source::Builtin => {
                if self.builtin.is_none() {
                    self.builtin = Some(Library::builtin()?);
                }
                self.builtin.as_ref().unwrap().catalogue()
            }
            Source::Project => project.catalogue(),
            Source::Folder => self.folder.as_ref().unwrap().catalogue(),
            Source::Shapes => unreachable!(),
        }
    }
    fn refresh(&mut self, project: &Project) {
        self.error.clear();
        if self.source == Source::Shapes {
            self.entries = Self::shapes();
            return;
        }
        self.entries = match self.templates(project) {
            Ok(list) => list
                .into_iter()
                .map(|t| Item {
                    label: t.label.unwrap_or_else(|| t.name.clone()),
                    key: t.name,
                    shape: t.shape.unwrap_or_default(),
                    ports: ports(&t.inputs, &t.outputs),
                })
                .collect(),
            Err(e) => {
                self.error = format!("{e:#}");
                vec![]
            }
        };
    }
    pub fn refresh_project(&mut self, project: &Project) {
        if self.open && self.source == Source::Project {
            self.refresh(project);
        }
    }
    pub fn filter_key(&mut self, key: &Keystroke) -> bool {
        let m = key.modifiers;
        if !self.open || !self.searching || m.platform || m.control || m.alt {
            return false;
        }
        match key.key.as_str() {
            "escape" | "enter" => self.searching = false,
            "backspace" => {
                self.query.pop();
            }
            "space" => self.query.push(' '),
            _ => {
                let text = key.key_char.as_deref().unwrap_or(&key.key);
                if text.chars().count() != 1 {
                    return false;
                }
                self.query.push_str(text);
            }
        }
        self.scroll.scroll_to_item(0);
        true
    }
}

impl Editor {
    pub fn toggle_library(&mut self, w: &Window) {
        self.library.open = !self.library.open;
        self.library.searching = false;
        if self.library.open {
            self.layers = None;
            self.inspect = false;
            self.sketching = false;
            if self.reader.take().is_some() {
                self.rebuild();
            }
            self.library.refresh_project(&self.project);
        }
        self.action(Action::Fit, w);
    }
    pub fn set_folder(&mut self, lib: Library, w: &Window) {
        self.library.folder = Some(lib);
        if !self.library.open {
            self.toggle_library(w);
        }
        self.choose_source(Source::Folder);
    }
    fn choose_source(&mut self, source: Source) {
        if source == Source::Folder && self.library.folder.is_none() {
            self.folder_prompt();
            return;
        }
        self.library.source = source;
        self.library.query.clear();
        self.library.searching = false;
        self.library.scroll = ScrollHandle::new();
        self.library.refresh(&self.project);
    }

    // r[impl creation.place]
    pub fn drop_item(&mut self, item: Item, start: XY, cursor: XY, w: &Window) {
        let size = self.canvas_size(w);
        let click = (start.x - cursor.x).abs() < 4. && (start.y - cursor.y).abs() < 4.;
        if !click
            && (cursor.x < 0. || cursor.x >= size.x || cursor.y < 64. || cursor.y > size.y - 36.)
        {
            return;
        }
        let mut at = self.camera.world(if click { size * 0.5 } else { cursor }) - pt(82., 32.);
        if self.project.name.starts_with('@') {
            at.x = at.x.max(12.);
            at.y = at.y.max(48.);
        }
        at = pt(at.x.round(), at.y.round());
        if click {
            while self.scene.boxes.values().any(|r| {
                at.x < r.end().x + 12.
                    && at.x + 176. > r.pos.x
                    && at.y < r.end().y + 12.
                    && at.y + 76. > r.pos.y
            }) {
                at.y += 88.;
            }
        }
        let mut key = item.key.clone();
        let mut n = 1;
        while self.project.model.nodes.contains_key(&key)
            || self
                .project
                .model
                .links
                .iter()
                .any(|l| l.scope.is_empty() && l.name == key)
        {
            n += 1;
            key = format!("{}-{n}", item.key);
        }
        let (edit, lib) = match self.library.source {
            Source::Shapes => (
                ModelEdit::Primitive {
                    key: key.clone(),
                    kind: item.key,
                },
                None,
            ),
            source => (
                ModelEdit::Add {
                    key: key.clone(),
                    template: Some(item.key),
                },
                match source {
                    Source::Builtin => self.library.builtin.as_ref(),
                    Source::Folder => self.library.folder.as_ref(),
                    _ => None,
                },
            ),
        };
        match self.project.insert_at(edit, at, lib) {
            Ok(()) => {
                self.rebuild();
                self.selected = Some(key.clone());
                if click {
                    self.action(Action::Fit, w);
                }
                self.status = format!(
                    "Added {key}   ·   Drag between ports to connect   ·   Save to write changes"
                );
            }
            Err(e) => self.status = format!("Cannot add {}   ·   {e:#}", item.label),
        }
    }

    pub fn library_panel(&self, cx: &mut Context<Self>) -> Div {
        let panel = &self.library;
        let mut tabs = div().flex().justify_between().text_size(px(12.));
        for (source, title) in [
            (Source::Shapes, "Shapes"),
            (Source::Builtin, "Built-in"),
            (Source::Project, "Project"),
            (Source::Folder, "Folder"),
        ] {
            let active = panel.source == source;
            tabs = tabs.child(
                div()
                    .test_target(|| format!("source-{title}"))
                    .rounded_md()
                    .px_2()
                    .py_1()
                    .cursor_pointer()
                    .when(active, |d| d.bg(rgb(0x086e69)).text_color(white()))
                    .when(!active, |d| d.bg(rgb(0xe8eef5)))
                    .child(title)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, _, _, cx| {
                            cx.stop_propagation();
                            v.choose_source(source);
                            cx.notify();
                        }),
                    ),
            );
        }
        let mut rows = div()
            .id("library-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&panel.scroll);
        let query = panel.query.to_lowercase();
        let mut count = 0;
        for item in &panel.entries {
            if ![&item.label, &item.key, &item.ports]
                .iter()
                .any(|s| s.to_lowercase().contains(&query))
            {
                continue;
            }
            count += 1;
            let shape = item.shape.clone();
            let item = item.clone();
            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_2()
                    .py_2()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|d| d.bg(rgb(0xedf6f6)))
                    .test_target(|| format!("library-{}", item.key))
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, w, _| {
                                symbol::get(&shape).paint(w, xy(bounds.origin), 1., false)
                            },
                        )
                        .size(px(24.))
                        .flex_none(),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(item.label.clone()))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.))
                                    .text_color(rgb(0x536c84))
                                    .child(item.ports.clone()),
                            ),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            if v.gesture.is_some() {
                                return;
                            }
                            v.finish_relax();
                            v.library.searching = false;
                            v.picking = None;
                            let start = xy(e.position);
                            v.gesture = Some(Gesture::Insert(item.clone(), start, start));
                            cx.notify();
                        }),
                    ),
            );
        }
        if count == 0 {
            rows = rows.child(if panel.error.is_empty() {
                "No matching components".into()
            } else {
                panel.error.clone()
            });
        }
        let hint = match panel.source {
            Source::Shapes => "Drag to add an editable component",
            Source::Project => "Drag to reference a project template",
            _ => "Drag to import a template into this project",
        };
        flows::side_panel()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(div().text_size(px(16.)).child("Component library"))
                    .child(flows::panel_button("library", "Close", Action::Library, cx)),
            )
            .child(tabs)
            .child(
                div()
                    .rounded_md()
                    .px_2()
                    .py_1()
                    .bg(rgb(0xf0f4f8))
                    .cursor_text()
                    .truncate()
                    .child(if panel.searching {
                        format!("{}│", panel.query)
                    } else if panel.query.is_empty() {
                        "Filter by name or port".into()
                    } else {
                        panel.query.clone()
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|v, _, _, cx| {
                            v.library.searching = true;
                            cx.notify();
                        }),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(0x536c84))
                    .child(hint),
            )
            .child(rows)
            .child(
                div()
                    .cursor_pointer()
                    .text_color(rgb(0x006c65))
                    .child("Add library folder…")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|v, _, _, cx| {
                            v.folder_prompt();
                            cx.notify();
                        }),
                    ),
            )
    }
}
