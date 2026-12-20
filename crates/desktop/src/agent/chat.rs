use super::*;
use acp::{Process, Update};

#[derive(Default)]
pub struct Chat {
    pub open: bool,
    pub focused: bool,
    inline: Option<XY>,
    draft: String,
    scroll: ScrollHandle,
    sessions: BTreeMap<u64, Session>,
    current: u64,
    last_id: u64,
    history: Vec<Turn>,
    warm: Option<(Viewport, Value)>,
}
#[derive(PartialEq)]
struct Viewport {
    revision: u64,
    origin: XY,
    scale: f32,
    size: XY,
    selection: BTreeSet<String>,
    flow: Option<String>,
}

struct Session {
    process: Process,
    key: Option<String>,
    turn: Option<usize>,
    stopping: bool,
}
struct Turn {
    agent: u64,
    question: String,
    answer: String,
    context: Value,
    status: String,
    edits: Vec<usize>,
}

impl Editor {
    pub fn open_chat(&mut self, inline: bool, w: &Window) {
        let anchor = if inline {
            let key = self.selected.as_ref().or_else(|| self.group.first());
            key.and_then(|k| self.scene.boxes.get(k))
                .map(|r| self.camera.screen(r.pos + pt(0., r.size.y)) + pt(0., 12.))
        } else {
            None
        };
        let chat = &mut self.agents.chat;
        chat.open = true;
        chat.focused = true;
        chat.inline = anchor;
        chat.scroll.scroll_to_bottom();
        if anchor.is_none() {
            self.inspect = false;
            self.library.open = false;
            self.layers = None;
        }
        self.warm_context(w);
    }

    // r[impl agent.context]
    pub fn warm_context(&mut self, w: &Window) {
        if self.gesture.is_some() || self.relaxation.is_some() {
            return;
        }
        let frame = Viewport {
            revision: self.agents.revision,
            origin: self.camera.origin,
            scale: self.camera.scale,
            size: self.canvas_size(w),
            selection: self.selected.iter().chain(&self.group).cloned().collect(),
            flow: self.reader.as_ref().map(|r| r.name().to_string()),
        };
        if self
            .agents
            .chat
            .warm
            .as_ref()
            .is_some_and(|(old, _)| *old == frame)
        {
            return;
        }
        // Bounded local summary. Full geometry is available on demand via inspect.
        let visible: Vec<_> = self
            .scene
            .order
            .iter()
            .take(4096)
            .filter(|k| {
                let r = self.scene.boxes[*k];
                let a = self.camera.screen(r.pos);
                let b = self.camera.screen(r.pos + r.size);
                b.x >= 0. && a.x < frame.size.x && b.y >= 64. && a.y < frame.size.y - 36.
            })
            .take(48)
            .collect();
        let data = json!({"view":self.project.name,"revision":frame.revision,"selection":frame.selection,
            "visibleSample":visible,"flow":frame.flow,"model":self.project.model_name()});
        self.agents.chat.warm = Some((frame, data));
    }

    fn connect_agent(&mut self, cx: &mut Context<Self>) -> Result<()> {
        let (process, messages, tools) = Process::launch(self.project.root())?;
        let chat = &mut self.agents.chat;
        chat.last_id += 1;
        let id = chat.last_id;
        chat.current = id;
        chat.sessions.insert(
            id,
            Session {
                process,
                key: None,
                turn: None,
                stopping: false,
            },
        );
        self.agents.peers.insert(
            id,
            Peer {
                name: format!("Agent {id} · ACP"),
                view: String::new(),
                selection: BTreeSet::new(),
            },
        );
        cx.spawn(async move |view, cx| {
            while let Ok(update) = messages.recv().await {
                if view
                    .update(cx, |v, cx| {
                        v.receive(id, update);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |view, cx| {
            while let Ok(socket::Event(name, args, reply)) = tools.recv().await {
                if view
                    .update(cx, |v, cx| {
                        let _ = reply.try_send(v.session_call(id, &name, &args));
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        Ok(())
    }

    fn session_call(&mut self, id: u64, name: &str, args: &Value) -> Result<Reply> {
        let session = self
            .agents
            .chat
            .sessions
            .get(&id)
            .context("Session ended")?;
        ensure!(
            session.key.is_some() && !session.stopping,
            "Session inactive"
        );
        let i = session.turn.context("No active prompt")?;
        ensure!(
            self.agents.chat.history[i].context["view"] == self.project.name,
            "Return to the original view"
        );
        let n = self.agents.changes.len();
        let result = self.agent_call(id, name, args)?;
        if n < self.agents.changes.len() {
            self.agents.chat.history[i].edits.push(n);
            self.agents.chat.scroll.scroll_to_bottom();
        }
        Ok(result)
    }

    fn receive(&mut self, id: u64, update: Update) {
        let chat = &mut self.agents.chat;
        let Some(s) = chat.sessions.get_mut(&id) else {
            return;
        };
        if let Update::Failed(message) = update {
            if let Some(i) = s.turn {
                chat.history[i].status = message.clone();
            }
            self.status = message;
            chat.sessions.remove(&id);
            self.agents.peers.remove(&id);
            return;
        }
        let Some(i) = s.turn else { return };
        let turn = &mut chat.history[i];
        match update {
            Update::Ready(key) => {
                if let Err(e) = s.process.prompt(i, &key, &turn.question, &turn.context) {
                    self.receive(id, Update::Failed(e.to_string()));
                    return;
                }
                turn.status = "Working…".into();
                s.key = Some(key);
            }
            Update::Progress(label) => turn.status = label,
            Update::Text(chunk) => turn.answer.push_str(&chunk),
            Update::Done(request, reason) => {
                if request != i as u64 + 3 {
                    return;
                }
                turn.status = match reason.as_str() {
                    "end_turn" => "Complete".into(),
                    "cancelled" => "Cancelled".into(),
                    _ => reason,
                };
                s.turn = None;
                s.stopping = false;
            }
            Update::Failed(_) => unreachable!(),
        }
        chat.scroll.scroll_to_bottom();
    }

    // r[impl agent.prompt]
    fn submit(&mut self, w: &Window, cx: &mut Context<Self>) -> Result<()> {
        ensure!(
            self.gesture.is_none() && self.relaxation.is_none(),
            "Finish moving components first"
        );
        ensure!(
            !self.agents.chat.draft.trim().is_empty(),
            "Enter a question"
        );
        self.warm_context(w);
        if !self
            .agents
            .chat
            .sessions
            .contains_key(&self.agents.chat.current)
        {
            self.connect_agent(cx)?;
        }
        let chat = &mut self.agents.chat;
        let id = chat.current;
        let s = chat.sessions.get_mut(&id).unwrap();
        ensure!(s.turn.is_none(), "Wait for this agent or cancel the turn");
        let i = chat.history.len();
        let context = chat.warm.as_ref().unwrap().1.clone();
        if let Some(key) = &s.key {
            s.process.prompt(i, key, &chat.draft, &context)?;
        }
        s.turn = Some(i);
        chat.history.push(Turn {
            agent: id,
            question: std::mem::take(&mut chat.draft),
            answer: String::new(),
            edits: vec![],
            context,
            status: if s.key.is_none() {
                "Connecting…"
            } else {
                "Working…"
            }
            .into(),
        });
        chat.scroll.scroll_to_bottom();
        Ok(())
    }

    fn cancel_turn(&mut self) {
        let chat = &mut self.agents.chat;
        let id = chat.current;
        let Some(s) = chat.sessions.get_mut(&id) else {
            return;
        };
        if let Some(key) = &s.key
            && !s.stopping
            && s.process.cancel(key).is_ok()
        {
            s.stopping = true;
            if let Some(i) = s.turn {
                chat.history[i].status = "Cancelling…".into();
            }
        } else {
            self.receive(id, Update::Failed("Session stopped".into()));
        }
    }

    pub fn chat_key(&mut self, key: &Keystroke, w: &Window, cx: &mut Context<Self>) -> bool {
        let chat = &mut self.agents.chat;
        if !chat.open || !chat.focused {
            return false;
        }
        let primary = key.modifiers.control || key.modifiers.platform;
        match key.key.as_str() {
            "escape" => {
                chat.open = false;
                chat.focused = false;
            }
            "v" if primary => {
                if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    chat.draft.extend(text.chars().take(16384));
                }
            }
            "enter" if key.modifiers.shift => chat.draft.push('\n'),
            "enter" => self.send_chat(w, cx),
            "backspace" => {
                chat.draft.pop();
            }
            "space" => chat.draft.push(' '),
            _ if primary => return false,
            _ => {
                let t = key.key_char.as_deref().unwrap_or(&key.key);
                if t.chars().count() == 1 {
                    chat.draft.push_str(t);
                }
            }
        }
        true
    }
    fn send_chat(&mut self, w: &Window, cx: &mut Context<Self>) {
        if let Err(e) = self.submit(w, cx) {
            if !self
                .agents
                .chat
                .sessions
                .contains_key(&self.agents.chat.current)
                && settings::configured().is_err()
            {
                self.agent_settings();
            }
            self.status = format!("{e:#}");
        } else {
            self.status.clear();
        }
    }
    pub fn chat_width(&self) -> f32 {
        if self.agents.chat.open && self.agents.chat.inline.is_none() {
            380.
        } else {
            0.
        }
    }
}

fn button(
    label: impl Into<SharedString>,
    cx: &mut Context<Editor>,
    action: impl Fn(&mut Editor, &Window, &mut Context<Editor>) + 'static,
) -> Div {
    div()
        .rounded_md()
        .px_2()
        .py_1()
        .text_size(px(12.))
        .bg(rgb(0xdaf3ef))
        .text_color(rgb(0x00685f))
        .cursor_pointer()
        .hover(|d| d.bg(rgb(0xbcece4)))
        .child(label.into())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |v, _, w, cx| {
                cx.stop_propagation();
                action(v, w, cx);
                cx.notify();
            }),
        )
}
fn row() -> Div {
    div().flex().items_center().gap_1()
}
fn note(text: String) -> Div {
    div()
        .text_size(px(12.))
        .text_color(rgb(0x526981))
        .child(text)
}

impl Chat {
    pub fn group(&self, index: usize) -> Option<(&[usize], &str)> {
        self.history
            .iter()
            .find(|t| t.edits.contains(&index))
            .map(|t| (t.edits.as_slice(), t.question.as_str()))
    }

    pub fn request(&self, index: usize) -> Result<Vec<usize>> {
        for (i, t) in self.history.iter().enumerate() {
            if t.edits.contains(&index) {
                ensure!(
                    !self.sessions.values().any(|s| s.turn == Some(i)),
                    "Wait for this turn to finish"
                );
                return Ok(t.edits.clone());
            }
        }
        Ok(vec![index])
    }
}
impl Editor {
    // r[impl agent.history]
    pub fn chat_panel(&self, w: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let chat = &self.agents.chat;
        let size = viewport(w);
        let width = if chat.inline.is_some() { 420_f32 } else { 380. }.min(size.x);
        let mut card = div()
            .id("agent-panel")
            .absolute()
            .w(px(width))
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .bg(white())
            .border_1()
            .border_color(rgb(0xcddce8))
            .text_size(px(14.))
            .text_color(rgb(0x15273b))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation());
        let mut header = row().child(div().flex_1().child(if chat.inline.is_some() {
            "Ask agent"
        } else {
            "Agent chat"
        }));
        if let Some(at) = chat.inline {
            let height: f32 = if chat.history.is_empty() { 175. } else { 400. };
            let height = height.min((size.y - 104.).max(1.));
            let y = if at.y + height > size.y - 36. {
                at.y - height - 95.
            } else {
                at.y
            };
            card = card
                .left(px(at.x.max(0.).min(size.x - width)))
                .top(px(y.max(64.).min((size.y - height - 36.).max(64.))))
                .h(px(height))
                .rounded_lg()
                .shadow_lg();
            header = header.child(button("Open chat", cx, |v, w, _| v.open_chat(false, w)));
        } else {
            card = card.top(px(64.)).bottom(px(36.)).right_0();
            header = header.child(button("New agent", cx, |v, _, _| {
                v.agents.chat.current = 0;
                v.agents.chat.focused = true;
            }));
        }
        header = header.child(button("Settings", cx, |v, _, _| v.agent_settings()));
        header = header.child(button("Close", cx, |v, _, _| {
            v.agents.chat.open = false;
            v.agents.chat.focused = false;
        }));
        card = card.child(header);
        if !chat.sessions.is_empty() {
            let mut tabs = row().flex_wrap();
            for id in chat.sessions.keys().copied() {
                tabs = tabs.child(button(
                    format!("{}Agent {id}", if id == chat.current { "● " } else { "" }),
                    cx,
                    move |v, _, _| {
                        v.agents.chat.current = id;
                        v.agents.chat.focused = true;
                    },
                ));
            }
            card = card.child(tabs);
        }
        let mut log = div()
            .id("agent-log")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&chat.scroll);
        if chat.history.is_empty() && chat.inline.is_none() {
            log=log.child(note("Choose your ACP agent in Settings, then ask about this view or select components to change. Edits appear live.".into()));
        }
        for t in &chat.history {
            let mut item = div()
                .flex()
                .flex_col()
                .gap_1()
                .pb_3()
                .child(note(format!(
                    "You  ·  {}  →  Agent {}",
                    t.context["view"].as_str().unwrap_or_default(),
                    t.agent
                )))
                .child(
                    div()
                        .bg(rgb(0xeaf1f8))
                        .p_2()
                        .rounded_md()
                        .child(t.question.clone()),
                )
                .child(note(format!("Agent {}  ·  {}", t.agent, t.status)));

            for &i in &t.edits {
                let c = &self.agents.changes[i];
                item = item.child(
                    div()
                        .rounded_md()
                        .bg(rgb(0xf0f7f5))
                        .p_2()
                        .child(c.reason.clone())
                        .child(note(c.diff.clone())),
                );
            }
            if let Some(&i) = t.edits.iter().find(|&&i| {
                self.project
                    .request_index(&self.agents.changes[i].receipt)
                    .is_some()
            }) {
                item = item.child(button("Undo request", cx, move |v, _, _| v.undo_agent(i)));
            } else if !t.edits.is_empty() {
                item = item.child(note("Undone".into()));
            }
            if !t.answer.is_empty() {
                item = item.child(t.answer.clone());
            }
            log = log.child(item);
        }
        let targets = self
            .selected
            .iter()
            .chain(&self.group)
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        let mut input = div()
            .id("agent-input")
            .max_h(px(92.))
            .overflow_y_scroll()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(rgb(if chat.focused { 0x008678 } else { 0xbacbdb }))
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    cx.stop_propagation();
                    v.agents.chat.focused = true;
                    cx.notify();
                }),
            );
        input = if chat.draft.is_empty() {
            input.child(note("Ask about this diagram…".into()))
        } else {
            input.child(format!(
                "{}{}",
                chat.draft,
                if chat.focused { "│" } else { "" }
            ))
        };
        let active = chat.sessions.get(&chat.current);
        let action = if let Some(s) = active
            && s.turn.is_some()
        {
            button(
                if s.stopping { "Disconnect" } else { "Cancel" },
                cx,
                |v, _, _| v.cancel_turn(),
            )
        } else {
            button("Send", cx, |v, w, cx| v.send_chat(w, cx))
        };
        let mut footer = row().child(
            note(if targets.is_empty() {
                self.project.name.clone()
            } else {
                targets
            })
            .flex_1()
            .truncate(),
        );
        if active.is_some_and(|s| s.turn.is_none()) {
            footer = footer.child(button("Disconnect", cx, |v, _, _| {
                let id = v.agents.chat.current;
                v.receive(id, Update::Failed("Agent disconnected".into()));
            }));
        }
        card.child(log).child(input).child(footer.child(action))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::keys;
    use core::prelude::v1::test;

    // r[verify agent.prompt]
    // r[verify agent.context]
    // r[verify agent.history]
    // r[verify agent.undo]
    // r[verify agent.undo.conflict]
    #[gpui::test]
    fn selection_chat_and_atomic_turn_undo(cx: &mut TestAppContext) {
        let project = Project::open("../../example/neon/format").unwrap();
        let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
        cx.simulate_resize(size(px(1280.), px(780.)));
        view.update(cx, |v, cx| {
            v.selected = Some("proxy-a".into());
            v.group.insert("proxy-b".into());
            cx.notify();
        });
        keys(cx, "ctrl-shift-p a s k space a g e n t enter m o v e");
        view.update(cx, |v, cx| {
            let chat = &v.agents.chat;
            assert!(chat.open && chat.inline.is_some());
            assert_eq!(
                chat.warm.as_ref().unwrap().1["selection"],
                json!(["proxy-a", "proxy-b"])
            );
            assert_eq!(chat.draft, "move");
            v.group.clear();
            cx.notify();
        });
        keys(
            cx,
            "ctrl-shift-p o p e n space a g e n t space c h a t enter",
        );
        view.update(cx,|v,cx|{
            let chat=&mut v.agents.chat;
            assert!(chat.open&&chat.inline.is_none());
            let context=chat.warm.as_ref().unwrap().1.clone();
            assert_eq!(context["selection"],json!(["proxy-a"]));
            assert_eq!(chat.draft,"move");
            chat.history.push(Turn{agent:1,question:"Rename gateways".into(),answer:"Done".into(),status:"Complete".into(),context,edits:vec![]});
            v.agents.peers.insert(1,Peer{name:"Agent 1".into(),view:String::new(),selection:BTreeSet::new()});
            for id in ["proxy-a","proxy-b"]{
                let args=json!({"id":id,"view":v.project.name,"revision":v.agents.revision,"reason":"Clarify","label":"Gateway"});
                v.agent_call(1,"nuanced_rename",&args).unwrap();
                v.agents.chat.history[0].edits.push(v.agents.changes.len()-1);
            }
            v.agents.peers.clear();
            v.project.edit_model(ModelEdit::Label{component:"proxy-a".into(),label:"Changed later".into()}).unwrap();
            v.undo_agent(0);
            assert!(v.status.starts_with("Cannot undo"));
            assert_eq!(v.project.model.nodes["proxy-b"].label,"Gateway");
            v.project.step_history(HistoryDirection::Undo).unwrap();
            v.edit(|l|l.toggle("db"));
            cx.notify();
        });
        keys(
            cx,
            "ctrl-shift-p a g e n t space a c t i v i t y enter g a t e w a y s enter",
        );
        view.update(cx, |v, _| {
            assert!(v.status.starts_with("Undid"), "{}", v.status);
            assert_ne!(v.project.model.nodes["proxy-a"].label, "Gateway");
            assert_ne!(v.project.model.nodes["proxy-b"].label, "Gateway");
            assert!(!v.project.layout.expanded.contains("db"));
            assert_eq!(v.agents.chat.history[0].answer, "Done");
        });
    }
}
