use super::*;

pub struct Tab {
    camera: Camera,
    selected: Option<String>,
    history: Vec<History>,
    redo: Vec<History>,
}

// r[impl workspace.documents]
// r[impl workspace.navigation]
impl Editor {
    pub fn saved_history(&mut self, all: bool) {
        let layout = |entry: &History| matches!(entry, History::Layout(_));
        self.history.retain(layout);
        if all {
            for tab in self.inactive.values_mut() {
                tab.history.retain(layout);
            }
        }
    }

    pub fn prune_tabs(&mut self) {
        let names = self.project.names();
        self.tabs.retain(|key| names.contains(key));
        self.back.retain(|key| names.contains(key));
        self.forward.retain(|key| names.contains(key));
        self.inactive.retain(|name, _| names.contains(name));
    }

    pub fn open(&mut self, name: &str, w: &Window) {
        if self.gesture.is_some() || name == self.project.name {
            return;
        }
        self.back.push(self.project.name.clone());
        self.forward.clear();
        self.activate(name, w);
    }

    pub fn navigate(&mut self, back: bool, w: &Window) {
        let (from, to) = if back {
            (&mut self.back, &mut self.forward)
        } else {
            (&mut self.forward, &mut self.back)
        };
        if let Some(name) = from.pop() {
            to.push(self.project.name.clone());
            self.activate(&name, w);
        }
    }

    fn activate(&mut self, name: &str, w: &Window) {
        let old = self.project.name.clone();
        if let Err(e) = self.project.switch(name) {
            self.status = e.to_string();
            return;
        }
        self.status.clear();
        self.picking = None;
        self.inactive.insert(
            old,
            Tab {
                camera: self.camera,
                selected: self.selected.take(),
                history: std::mem::take(&mut self.history),
                redo: std::mem::take(&mut self.redo),
            },
        );
        if !self.tabs.iter().any(|tab| tab == name) {
            self.tabs.push(name.to_string());
        }
        self.tab_scroll
            .scroll_to_item(self.tabs.iter().position(|tab| tab == name).unwrap());
        if let Some(tab) = self.inactive.remove(name) {
            self.camera = tab.camera;
            self.selected = tab.selected;
            self.history = tab.history;
            self.redo = tab.redo;
            self.rebuild();
        } else {
            self.rebuild();
            self.action(Action::Fit, w);
        }
    }

    pub fn template_at(&self, p: XY) -> Option<String> {
        let id = self.scene.hit(p)?;
        self.project.model.nodes[id]
            .template
            .as_ref()
            .map(|t| format!("@{t}"))
    }

    pub fn tab_bar(&self, w: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let mut row = div()
            .id("documents")
            .absolute()
            .left(px(172.))
            .top(px(13.))
            .w(px((button_x(viewport(w).x, 0) - 182.).max(0.)))
            .h(px(40.))
            .flex()
            .items_center()
            .gap_1()
            .overflow_x_scroll()
            .track_scroll(&self.tab_scroll)
            .on_scroll(|_, _, cx| cx.stop_propagation());
        for name in &self.tabs {
            let active = *name == self.project.name;
            let dirty = self.project.is_dirty(name);
            let target = name.clone();
            let tab = div()
                .debug_selector(|| name.clone())
                .id(SharedString::from(format!("tab-{name}")))
                .flex_none()
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .h(px(36.))
                .rounded_md()
                .cursor_pointer()
                .text_size(px(14.))
                .bg(rgb(if active { 0x34516a } else { 0x1d3248 }))
                .text_color(rgb(if active { 0xffffff } else { 0xc4d4e4 }))
                .hover(|d| d.bg(rgb(0x39566f)))
                .when(name.starts_with('@'), |d| {
                    d.child(div().text_color(rgb(0x65e2c6)).child("◇"))
                })
                .child(name.trim_start_matches('@').to_string())
                .when(dirty, |d| {
                    d.child(div().size(px(8.)).rounded_full().bg(rgb(0xffba55)))
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |v, _, w, cx| {
                        cx.stop_propagation();
                        v.open(&target, w);
                        cx.notify();
                    }),
                );
            row = row.child(tab);
        }
        row
    }
}
