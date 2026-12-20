use super::*;
use model::Command;
mod catalogue;
mod naming;
mod popup;
mod references;
mod structure;

pub const HINT: &str = if cfg!(target_os = "macos") {
    "Cmd+Shift+P for commands"
} else {
    "Ctrl+Shift+P for commands"
};

#[derive(Clone, Copy)]
enum Choice {
    #[cfg(unix)]
    AgentChat(bool),
    #[cfg(unix)]
    AgentSettings,
    AgentActivity,
    UndoAgent(usize),
    Port(usize),
    Editor(Action),
    Checkpoint,
    Components,
    InstanceId,
    CopyLink,
    FollowLink,
    Catalogue,
    Consumers,
    Export(export::Options),
    NewProject,
    Folder,
    CopySvg,
    CopyPng,
    Create(bool),
    Visit(usize),
    Procedure(usize),
    CheckFlows,
    Structure(structure::Operation),
    References,
    CopyReference(usize),
    Target(usize),
}

#[derive(Clone, Copy)]
enum Prompt {
    Visit(usize),
    Run(usize),
    View(bool),
    Endpoint(usize, bool),
    Edge,
    Export(export::Options),
    NewProject,
    Folder,
    Model(Command),
    Publish,
    Checkpoint,
}
impl Prompt {
    fn hint(self) -> &'static str {
        match self {
            Self::Endpoint(_, true) => "New output, e.g. proxy-b.session",
            Self::Endpoint(_, false) => "New input, e.g. db.direct",
            Self::Visit(_) => {
                "Run key, checkpoint key and optional outcome. Enter appends to disk."
            }
            Self::Run(_) => {
                "Enter a new run key and one component per role. Writes a new migration file."
            }
            Self::View(_) => "New view name. Save the new tab to create view-<name>.kdl.",
            Self::Edge => "Name this connection. Enter to add it or Escape to cancel.",
            Self::NewProject => {
                "Path to a new or empty directory. Enter creates the project in a new window."
            }
            Self::Folder => "Path to a directory of KDL templates",
            Self::Export(_) => {
                "New .svg or .png path, relative to the launch directory or absolute"
            }
            Self::Model(command) => command.hint(),
            Self::Checkpoint => {
                "Migration and checkpoint keys, e.g. rollout before. Enter writes to disk."
            }
            Self::Publish => "Enter a new name to create flow-<name>.kdl on disk",
        }
    }
}

pub struct Palette {
    cursor: Option<XY>,
    suggestion: Option<String>,
    popup: Option<XY>,
    pub(super) pending: Option<connect::Pending>,
    query: String,
    prompt: Option<Prompt>,
    endpoints: Option<(String, String)>,
    title: String,
    scroll: ScrollHandle,
    error: String,
    selected: usize,
    commands: Vec<(Choice, String)>,
    targets: Vec<catalogue::Target>,
    references: Vec<nuanced_kdl::Backlink>,
    scan: Option<std::sync::Arc<()>>,
}

impl Editor {
    pub fn commands(&self) -> Palette {
        let mut commands = vec![(Action::Fit, "Fit diagram to window".into())];
        if let Some(id) = &self.selected
            && !self.project.model.nodes[id].children.is_empty()
        {
            let verb = if self.project.layout.expanded.contains(id) {
                "Collapse"
            } else {
                "Expand"
            };
            commands.push((Action::ToggleGroup, format!("{verb} {id}")));
        }
        let scope = match self.project.model_name() {
            "" => "system",
            other => other,
        };
        for (cmd, label) in [
            (Command::Add, "Add component"),
            (Command::Instance, "Add template instance"),
            (Command::Connect, "Connect ports"),
        ] {
            commands.push((Action::Model(cmd), format!("{label} in {scope}")));
        }
        if let Some(id) = &self.selected {
            let template = self.project.model.nodes[id].template.as_ref();
            if let Some(t) = template
                && let Some(i) = self
                    .project
                    .names()
                    .iter()
                    .position(|n| n == &format!("@{t}"))
            {
                commands.push((Action::OpenTemplate(i), format!("Edit template {t}")));
            }
            let mut owner = parent(id);
            while !owner.is_empty() {
                if let Some(t) = &self.project.model.nodes[owner].template {
                    if let Some(i) = self
                        .project
                        .names()
                        .iter()
                        .position(|n| n == &format!("@{t}"))
                    {
                        commands
                            .push((Action::OpenTemplate(i), format!("Open owning template {t}")));
                    }
                    break;
                }
                owner = parent(owner);
            }
            if parent(id).is_empty() {
                commands.push((
                    Action::Model(Command::Label),
                    format!("Change display label of {id}"),
                ));
                commands.push((
                    Action::Model(Command::Attribute),
                    format!("Set attribute on {id}"),
                ));
                if !self.project.model.nodes[id].attributes.is_empty() {
                    commands.push((
                        Action::Model(Command::RemoveAttribute),
                        format!("Remove attribute from {id}"),
                    ));
                }
                if template.is_some() {
                    commands.push((
                        Action::Model(Command::Fork),
                        format!("Fork template for {id}"),
                    ));
                } else {
                    commands.push((
                        Action::Model(Command::Extract),
                        format!("Extract template from {id}"),
                    ));
                    commands.push((
                        Action::Model(Command::Input),
                        format!("Add input port to {id}"),
                    ));
                    commands.push((
                        Action::Model(Command::Output),
                        format!("Add output port to {id}"),
                    ));
                }
            }
        }
        if self.project.name.starts_with('@') {
            for (cmd, label) in [
                (Command::TemplateIn, "Add template input"),
                (Command::TemplateOut, "Add template output"),
                (Command::Wire, "Wire template port"),
            ] {
                commands.push((Action::Model(cmd), format!("{label} in {scope}")));
            }
        }
        let next = if self.engine.name() == "Layered" {
            "Graphlay"
        } else {
            "Layered"
        };
        commands.push((
            Action::SwitchEngine,
            format!("Switch layout engine to {next}"),
        ));
        commands.push((
            Action::Inspect,
            if self.inspect {
                "Close constraint inspector"
            } else {
                "Open constraint inspector"
            }
            .into(),
        ));
        commands.push((Action::Physics, "Relax layout · Physics (hold R)".into()));
        for (i, name) in self.project.names().into_iter().enumerate() {
            if name != self.project.name {
                commands.push((
                    Action::Open(i),
                    if let Some(t) = name.strip_prefix('@') {
                        format!("Open template {t}")
                    } else {
                        format!("Open layout {name}")
                    },
                ))
            }
        }
        if !self.back.is_empty() {
            commands.push((Action::Back, "Go back".into()));
        }
        if !self.forward.is_empty() {
            commands.push((Action::Forward, "Go forward".into()));
        }
        if self.tabs.len() > 1 {
            commands.push((Action::CloseTab, "Close current tab".into()));
        }
        if self.project.history_len(HistoryDirection::Undo) > 0 {
            commands.push((Action::Undo, "Undo last edit".into()))
        }
        if self.project.history_len(HistoryDirection::Redo) > 0 {
            commands.push((Action::Redo, "Redo last edit".into()));
        }
        self.flow_commands(&mut commands);
        self.sketch_commands(&mut commands);
        if self.project.canonical().is_some() {
            commands.push((
                Action::Review(review::Command::Canonical),
                "Open canonical architecture".into(),
            ));
        }
        for (i, name) in self.project.migration_names().into_iter().enumerate() {
            commands.push((
                Action::Review(review::Command::Open(i)),
                format!("Review migration {name}"),
            ));
        }
        self.visibility_commands(&mut commands);
        if let Some(id) = &self.selected {
            let label = if self.project.layout.focus.contains(id) {
                format!("Remove {id} from layout focus")
            } else {
                format!("Add {id} to layout focus")
            };
            commands.push((Action::ToggleFocus, label));
        }
        if !self.project.layout.focus.is_empty() {
            commands.push((Action::FrameFocus, "Frame layout focus".into()));
            commands.push((Action::ClearFocus, "Clear layout focus".into()));
        }
        commands.push((Action::Save, "Save current view".into()));
        commands.push((Action::SaveAll, "Save all documents".into()));
        commands.push((Action::ResetLayout, "Reset layout".into()));
        let mut palette = Palette {
            commands: commands
                .into_iter()
                .map(|(a, s)| (Choice::Editor(a), s))
                .chain([
                    (
                        Choice::Export(Default::default()),
                        "Export diagram as SVG or PNG".into(),
                    ),
                    (Choice::NewProject, "New project in a new window".into()),
                    (
                        Choice::Editor(Action::Library),
                        if self.library.open {
                            "Close component library"
                        } else {
                            "Open component library"
                        }
                        .into(),
                    ),
                    (Choice::Folder, "Add library folder".into()),
                    (Choice::CopySvg, "Copy diagram as SVG".into()),
                    (Choice::CopyPng, "Copy diagram as transparent PNG".into()),
                    (Choice::CopyLink, "Copy layout link".into()),
                    (Choice::FollowLink, "Open layout link from clipboard".into()),
                ])
                .collect(),
            ..Palette::empty()
        };
        palette
            .commands
            .push((Choice::Catalogue, "Browse template catalogue".into()));
        if let Some(id) = self.selected.as_deref().or_else(|| {
            self.project
                .name
                .starts_with('@')
                .then_some(self.project.name.as_str())
        }) {
            palette.commands.push((
                Choice::References,
                format!("Code and docs for {id}   ·   Backlinks"),
            ));
        }
        if let Some(t) = self.selected_template() {
            palette
                .commands
                .push((Choice::Consumers, format!("Find direct consumers of {t}")));
        }
        palette.commands.push((
            Choice::Components,
            "Find components by name, attribute or ID".into(),
        ));
        if !self.project.name.starts_with('@') {
            if let Some(id) = &self.selected
                && parent(id).is_empty()
            {
                let action = if self.project.model.nodes[id].persistent_id.is_some() {
                    "Copy instance ID"
                } else {
                    "Generate and copy instance ID"
                };
                palette
                    .commands
                    .push((Choice::InstanceId, format!("{action} for {id}")));
            }
            palette
                .commands
                .push((Choice::Checkpoint, "Record migration checkpoint".into()));
        }
        if !self.project.name.starts_with('@') {
            palette
                .commands
                .push((Choice::Create(false), "New view of current model".into()));
            palette
                .commands
                .push((Choice::Create(true), "Duplicate current view".into()));
        }
        palette.commands.push((
            Choice::Editor(Action::Layers),
            if self.layers.is_some() {
                "Close layers panel"
            } else {
                "Open layers panel"
            }
            .into(),
        ));
        if !self.project.name.starts_with('@') {
            for (i, name) in self.project.procedure_names().into_iter().enumerate() {
                palette
                    .commands
                    .push((Choice::Procedure(i), format!("Start run of {name}")));
            }
        }
        for (i, name) in self.project.migration_names().into_iter().enumerate() {
            palette
                .commands
                .push((Choice::Visit(i), format!("Record visit in {name}")));
        }
        self.structure_choices(&mut palette);
        #[cfg(unix)]
        {
            palette
                .commands
                .push((Choice::AgentChat(false), "Open agent chat".into()));
            palette.commands.push((
                Choice::AgentSettings,
                "Agent settings · Configure ACP".into(),
            ));
            if self.selected.is_some() || !self.group.is_empty() {
                palette
                    .commands
                    .push((Choice::AgentChat(true), "Ask agent about selection".into()));
            }
        }
        if !self.agents.changes.is_empty() {
            palette
                .commands
                .push((Choice::AgentActivity, "Agent activity and undo".into()));
        }
        palette
    }
    pub fn folder_prompt(&mut self) {
        self.palette = Some(Palette {
            prompt: Some(Prompt::Folder),
            title: "Add library folder".into(),
            ..Palette::empty()
        });
    }
    pub fn show_model_prompt(&mut self, command: Command, w: &Window) {
        if let Some(menu) = self.palette.take() {
            let title = menu.command_title(command);
            self.open_prompt(Palette::prompt(command, title), xy(w.mouse_position()));
        }
    }
    fn run_command(&mut self, choice: Choice, w: &Window, cx: &mut Context<Self>) {
        if !matches!(
            choice,
            Choice::Port(_)
                | Choice::Editor(Action::Model(_))
                | Choice::Target(_)
                | Choice::CopyReference(_)
        ) {
            self.palette = None;
        }
        match choice {
            Choice::Port(i) => self.choose_port(i, xy(w.mouse_position())),
            Choice::Editor(a) => self.action(a, w),
            Choice::Checkpoint => {
                self.palette = Some(Palette {
                    prompt: Some(Prompt::Checkpoint),
                    title: "Capture the current model including unsaved edits".into(),
                    ..Palette::empty()
                })
            }
            #[cfg(unix)]
            Choice::AgentChat(inline) => self.open_chat(inline, w),
            #[cfg(unix)]
            Choice::AgentSettings => self.agent_settings(),
            Choice::AgentActivity => {
                self.palette = Some(Palette {
                    title: "Agent activity · select a request to undo".into(),
                    commands: self
                        .agents
                        .changes
                        .iter()
                        .enumerate()
                        .rev()
                        .filter_map(|(i, c)| {
                            let single = [i];
                            #[cfg(unix)]
                            let (indices, question) =
                                self.agents.chat.group(i).unwrap_or((&single, &c.reason));
                            #[cfg(not(unix))]
                            let (indices, question) = (&single, c.reason.as_str());
                            if indices.first() != Some(&i) {
                                return None;
                            }
                            let active = indices.iter().any(|&j| {
                                self.project
                                    .request_index(&self.agents.changes[j].receipt)
                                    .is_some()
                            });
                            let action = if active { "Undo" } else { "Undone" };
                            let diff = indices
                                .iter()
                                .map(|&j| self.agents.changes[j].diff.as_str())
                                .collect::<Vec<_>>()
                                .join("\n");
                            Some((
                                Choice::UndoAgent(i),
                                format!(
                                    "{action} #{}   {}   ·   {}   ·   {}\n{diff}",
                                    i + 1,
                                    c.author,
                                    c.view,
                                    question
                                ),
                            ))
                        })
                        .collect(),
                    ..Palette::empty()
                })
            }
            Choice::UndoAgent(i) => self.undo_agent(i),
            Choice::Components => self.find_components(),
            Choice::InstanceId => {
                if let Some(key) = &self.selected {
                    match self.project.instance_id(key) {
                        Ok(id) => {
                            cx.write_to_clipboard(ClipboardItem::new_string(id.clone()));
                            self.rebuild();
                            self.status = if self.project.is_dirty(&self.project.name) {
                                format!("Copied {id}   ·   Save to persist changes")
                            } else {
                                format!("Copied {id}")
                            };
                        }
                        Err(e) => self.status = e.to_string(),
                    }
                }
            }
            Choice::CopyPng => self.copy_png(cx),
            Choice::CopySvg => {
                cx.write_to_clipboard(ClipboardItem::new_string(self.render_svg()));
                self.status = "Copied diagram as SVG".into();
            }
            Choice::NewProject => self.open_prompt(
                Palette {
                    prompt: Some(Prompt::NewProject),
                    title: "New project".into(),
                    ..Palette::empty()
                },
                xy(w.mouse_position()),
            ),
            Choice::Folder => self.folder_prompt(),
            Choice::Export(options) => self.open_prompt(
                Palette {
                    prompt: Some(Prompt::Export(options)),
                    title: "Export current diagram".into(),
                    ..Palette::empty()
                },
                xy(w.mouse_position()),
            ),
            Choice::CopyLink => self.copy_link(cx),
            Choice::FollowLink => self.follow_link(w, cx),
            Choice::Catalogue | Choice::Consumers => {
                self.catalogue(matches!(choice, Choice::Consumers))
            }
            Choice::Structure(operation) => self.structure(operation),
            Choice::Create(duplicate) => {
                let title = if duplicate {
                    format!("Duplicate {}", self.project.name)
                } else {
                    "New view of current model".into()
                };
                self.open_prompt(
                    Palette {
                        title,
                        prompt: Some(Prompt::View(duplicate)),
                        ..Palette::empty()
                    },
                    xy(w.mouse_position()),
                )
            }
            Choice::Visit(i) => {
                let name = &self.project.migration_names()[i];
                self.palette = Some(Palette {
                    title: format!("Append visit   ·   {name}"),
                    prompt: Some(Prompt::Visit(i)),
                    ..Palette::empty()
                })
            }
            Choice::Procedure(i) => {
                let name = &self.project.procedure_names()[i];
                match self.project.roles(name) {
                    Ok(roles) => {
                        self.palette = Some(Palette {
                            title: format!("{name}   ·   run key, {}", roles.join(", ")),
                            prompt: Some(Prompt::Run(i)),
                            ..Palette::empty()
                        })
                    }
                    Err(e) => self.status = format!("{e:#}"),
                }
            }
            Choice::CheckFlows => self.check_flows(),
            Choice::References => self.find_references(cx),
            Choice::CopyReference(i) => self.copy_reference(i, cx),
            Choice::Target(i) => {
                if let Some(target) = self
                    .palette
                    .take()
                    .and_then(|p| p.targets.into_iter().nth(i))
                {
                    self.visit(target, w);
                }
            }
        }
    }

    pub fn palette_key(&mut self, key: &Keystroke, w: &Window, cx: &mut Context<Self>) {
        let Some(p) = self.palette.as_mut() else {
            return;
        };
        match key.key.as_str() {
            "escape" => self.palette = None,
            "v" if (key.modifiers.control || key.modifiers.platform)
                && (p.cursor.is_some() || matches!(p.prompt, Some(Prompt::Folder))) =>
            {
                if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    p.suggestion = None;
                    p.query.extend(
                        text.chars()
                            .take_while(|c| !c.is_control())
                            .take(4096usize.saturating_sub(p.query.len())),
                    );
                    p.error.clear();
                }
            }
            "enter" if p.prompt.is_some() => {
                let command = p.prompt.unwrap();
                let text = p.suggestion.as_ref().unwrap_or(&p.query).clone();
                let result = match command {
                    Prompt::Visit(i) => {
                        let mut parts = text.split_whitespace();
                        let run = parts.next().unwrap_or_default();
                        let checkpoint = parts.next().unwrap_or_default();
                        let outcome = parts.collect::<Vec<_>>().join(" ");
                        let migration = &self.project.migration_names()[i];
                        self.project
                            .record_visit(migration, run, checkpoint, &outcome)
                            .map(|()| {
                                self.review_action(review::Command::Open(i), w);
                                if let Some(review) = &mut self.review {
                                    review.last_visit(run);
                                }
                            })
                    }
                    Prompt::Run(i) => {
                        let mut words = text.split_whitespace();
                        let name = words.next().unwrap_or_default();
                        let procedure = &self.project.procedure_names()[i];
                        self.project
                            .start_run(procedure, name, &words.collect::<Vec<_>>())
                            .map(|_| {
                                let index = self
                                    .project
                                    .migration_names()
                                    .iter()
                                    .position(|n| n == name)
                                    .unwrap();
                                self.review_action(review::Command::Open(index), w);
                            })
                    }
                    Prompt::View(duplicate) => {
                        let name = text.trim();
                        self.project.create_view(name, duplicate).map(|()| {
                            let camera = self.camera;
                            self.open(name, w);
                            if duplicate {
                                self.camera = camera;
                            }
                            self.status = format!("New view   ·   Save to create view-{name}.kdl");
                        })
                    }
                    Prompt::Endpoint(i, out) => self.retarget(i, out, text.trim()),
                    Prompt::Edge => {
                        let (from, to) = p.endpoints.as_ref().unwrap().clone();
                        let key = text.trim().to_string();
                        self.project
                            .edit_model(ModelEdit::Connect { key, from, to })
                            .map(|()| {
                                self.rebuild();
                                self.status = "Connection added   ·   Save to write changes".into();
                            })
                    }
                    Prompt::Export(options) => self.export_image(text.trim(), options, cx),
                    Prompt::NewProject => Project::create(text.trim())
                        .map(|project| open_editor(cx, move |w, cx| Editor::new(project, w, cx))),
                    Prompt::Folder => {
                        nuanced_kdl::Library::open(text.trim()).map(|lib| self.set_folder(lib, w))
                    }
                    Prompt::Model(command) => self.submit_model(command, &text, w),
                    Prompt::Checkpoint => {
                        let words = text.split_whitespace().collect::<Vec<_>>();
                        match words.as_slice() {
                            [migration, checkpoint] => self
                                .project
                                .record_checkpoint(migration, checkpoint)
                                .map(|path| {
                                    self.status = format!(
                                        "Recorded {migration} / {checkpoint} in {}",
                                        path.display()
                                    );
                                }),
                            _ => Err(anyhow::anyhow!(
                                "Enter a migration key followed by a checkpoint key"
                            )),
                        }
                    }
                    Prompt::Publish => self.publish_sketch(text.trim(), w),
                };
                match result {
                    Ok(()) => self.palette = None,
                    Err(e) => self.palette.as_mut().unwrap().error = format!("{e:#}"),
                }
            }
            "enter" => {
                let choice = p.results().nth(p.selected).map(|entry| entry.0);
                if let Some(action) = choice {
                    self.run_command(action, w, cx);
                }
            }
            "up" | "down" => {
                let n = p.results().count().max(1);
                p.selected = (p.selected + if key.key == "up" { n - 1 } else { 1 }) % n;
                p.scroll.scroll_to_item(p.selected);
            }
            _ if !key.modifiers.control && !key.modifiers.platform && !key.modifiers.alt => {
                match key.key.as_str() {
                    "backspace" => {
                        p.query.pop();
                    }
                    "space" => p.query.push(' '),
                    _ => {
                        let text = key.key_char.as_deref().unwrap_or(&key.key);
                        if text.chars().count() != 1
                            || p.query.len()
                                >= if matches!(
                                    p.prompt,
                                    Some(Prompt::NewProject | Prompt::Folder | Prompt::Export(_))
                                ) {
                                    4096
                                } else {
                                    180
                                }
                        {
                            return;
                        }
                        p.query.push_str(text);
                    }
                }
                p.suggestion = None;
                p.error.clear();
                p.selected = 0;
                p.scroll.scroll_to_item(0);
            }
            _ => {}
        }
    }
}
impl Palette {
    fn command_title(&self, command: Command) -> String {
        self.commands
            .iter()
            .find(|(a, _)| matches!(a, Choice::Editor(Action::Model(c)) if *c==command))
            .unwrap()
            .1
            .clone()
    }

    pub fn edge(from: String, to: String) -> Self {
        Self {
            title: format!("{from} → {to}"),
            prompt: Some(Prompt::Edge),
            endpoints: Some((from, to)),
            ..Self::empty()
        }
    }
    pub fn publish() -> Self {
        Self {
            prompt: Some(Prompt::Publish),
            title: "Publish flow to a new file".into(),
            ..Self::empty()
        }
    }
    pub fn prompt(command: Command, title: String) -> Self {
        Self {
            prompt: Some(Prompt::Model(command)),
            title,
            ..Self::empty()
        }
    }
    fn empty() -> Self {
        Self {
            cursor: None,
            suggestion: None,
            popup: None,
            pending: None,
            query: String::new(),
            selected: 0,
            prompt: None,
            endpoints: None,
            title: String::new(),
            targets: vec![],
            references: vec![],
            scan: None,
            scroll: ScrollHandle::new(),
            error: String::new(),
            commands: vec![],
        }
    }

    fn results(&self) -> impl Iterator<Item = &(Choice, String)> {
        let query = self.query.to_lowercase();
        self.commands.iter().filter(move |(_, label)| {
            let label = label.to_lowercase();
            query.split_whitespace().all(|word| label.contains(word))
        })
    }

    pub fn render(&self, size: XY, cx: &mut Context<Editor>) -> impl IntoElement + use<> {
        if let Some(at) = self.popup {
            return self.popup_view(at, size, cx);
        }
        let mut panel = div()
            .when(self.cursor.is_none(), |d| d.w_full())
            .when(self.cursor.is_some(), |d| {
                d.w(px((size.x - 16.).clamp(1., 360.)))
                    .border_1()
                    .border_color(rgb(0x007d72))
            })
            .max_w(px(if self.references.is_empty() {
                500.
            } else {
                680.
            }))
            .bg(white())
            .rounded_xl()
            .shadow_lg()
            .p_2()
            .text_size(px(14.))
            .text_color(rgb(0x15273b))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(self.cursor.is_none() && !self.title.is_empty(), |d| {
                d.child(
                    div()
                        .px_3()
                        .py_2()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.title.clone()),
                )
            })
            .child(
                div()
                    .px_3()
                    .py_2()
                    .flex()
                    .justify_between()
                    .border_b_1()
                    .border_color(rgb(0xdce3eb))
                    .mb_1()
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .when(self.cursor.is_none(), |d| d.whitespace_nowrap())
                            .when(self.cursor.is_some(), |d| {
                                d.test_target(|| "naming-input".into())
                            })
                            .when(self.query.is_empty(), |d| {
                                d.text_color(rgb(if self.suggestion.is_some() {
                                    0x788798
                                } else {
                                    0x586b83
                                }))
                            })
                            .child(if let Some(s) = &self.suggestion {
                                s.clone()
                            } else if self.cursor.is_some() {
                                format!("{}│", self.query)
                            } else if self.query.is_empty() {
                                if self.prompt.is_some() {
                                    "Type here…".to_string()
                                } else {
                                    if self.title.is_empty() {
                                        "Search commands…".to_string()
                                    } else {
                                        "Filter names, ports or files…".to_string()
                                    }
                                }
                            } else {
                                self.query.clone()
                            }),
                    )
                    .child(div().text_color(rgb(0x586b83)).text_size(px(12.)).child(
                        if self.cursor.is_some() {
                            "Enter"
                        } else {
                            "Esc"
                        },
                    )),
            );
        if let Some(Prompt::Export(options)) = self.prompt {
            let mut row = div().flex().gap_2().px_3().py_2().text_size(px(12.));
            for (label, active, next) in [
                (
                    "1920 × 1080",
                    options.size.is_some(),
                    export::Options {
                        size: options.size.is_none().then_some((1920, 1080)),
                        ..options
                    },
                ),
                (
                    "Transparent",
                    options.transparent,
                    export::Options {
                        transparent: !options.transparent,
                        ..options
                    },
                ),
                (
                    "Dark",
                    options.dark,
                    export::Options {
                        dark: !options.dark,
                        ..options
                    },
                ),
            ] {
                row = row.child(
                    div()
                        .cursor_pointer()
                        .rounded_md()
                        .px_2()
                        .py_1()
                        .bg(rgb(0xe8eef5))
                        .when(active, |d| d.bg(rgb(0x086e69)).text_color(white()))
                        .child(label)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |v, _, _, cx| {
                                cx.stop_propagation();
                                if let Some(p) = v.palette.as_mut() {
                                    p.prompt = Some(Prompt::Export(next));
                                }
                                cx.notify();
                            }),
                        ),
                );
            }
            panel = panel.child(row);
        }
        if let Some(at) = self.cursor {
            let hint = match self.prompt {
                Some(Prompt::NewProject) => "Enter creates the project in a new or empty directory",
                Some(Prompt::Publish) => "Enter writes a new flow file",
                Some(Prompt::Export(_)) => "Enter writes a new .svg or .png file",
                _ => self.title.as_str(),
            };
            panel = panel
                .child(
                    div()
                        .px_3()
                        .py_1()
                        .text_size(px(12.))
                        .text_color(rgb(0x586b83))
                        .child(hint.to_owned()),
                )
                .when(!self.error.is_empty(), |d| {
                    d.child(
                        div()
                            .px_3()
                            .py_1()
                            .text_color(rgb(0xb83d27))
                            .child(self.error.clone()),
                    )
                });
            return div()
                .absolute()
                .inset_0()
                .occlude()
                .child(
                    anchored()
                        .position(paint::pixel(at + pt(6., 6.)))
                        .snap_to_window_with_margin(px(4.))
                        .child(panel),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|v, _, _, cx| {
                        cx.stop_propagation();
                        v.palette = None;
                        cx.notify();
                    }),
                );
        }
        if let Some(command) = self.prompt {
            panel = panel
                .child(div().px_3().py_2().child(command.hint()))
                .child(
                    div()
                        .px_3()
                        .pb_2()
                        .text_size(px(12.))
                        .text_color(rgb(0x586b83))
                        .child("Enter to apply   ·   Esc to cancel"),
                );
            if !self.error.is_empty() {
                panel = panel.child(
                    div()
                        .p_3()
                        .text_color(rgb(0xb83d27))
                        .child(self.error.clone()),
                );
            }
        } else if self.results().next().is_none() {
            panel = panel.child(div().p_3().text_color(rgb(0x586b83)).child(
                if self.scan.is_some() {
                    "Scanning project…"
                } else if self.title.is_empty() {
                    "No matching commands"
                } else if self.commands.is_empty() {
                    "No declarations found"
                } else {
                    "No matching declarations"
                },
            ));
        }
        let mut list = div()
            .id("command-results")
            .max_h(px(if self.references.is_empty() {
                390.
            } else {
                230.
            }))
            .overflow_y_scroll()
            .track_scroll(&self.scroll);
        for (i, (action, label)) in self.results().enumerate() {
            let action = *action;
            let (primary, details) = label
                .split_once('\n')
                .map_or((label.as_str(), None), |(a, b)| (a, Some(b)));
            list = list.child(
                div()
                    .id(i)
                    .flex()
                    .justify_between()
                    .items_center()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .cursor_pointer()
                    .hover(|d| d.bg(rgb(0xe7eef7)))
                    .when(i == self.selected, |d| {
                        d.bg(rgb(0xd5f6ee)).text_color(rgb(0x006357))
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .child(primary.to_string())
                            .when_some(details, |d, text| {
                                d.child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(rgb(0x586b83))
                                        .child(text.to_string()),
                                )
                            })
                            .when(matches!(action, Choice::Editor(Action::ResetLayout)), |d| {
                                d.child(div().text_size(px(12.)).text_color(rgb(0x586b83)).child(
                                "Clear manual positions and collapse all groups. Undo to restore.",
                            ))
                            }),
                    )
                    .when(i == self.selected, |d| {
                        d.child(div().text_size(px(12.)).child("Enter"))
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, w, cx| {
                            cx.stop_propagation();
                            this.run_command(action, w, cx);
                            cx.notify();
                        }),
                    ),
            );
        }
        panel = panel.child(list);
        if let Some((Choice::CopyReference(i), _)) = self.results().nth(self.selected) {
            panel = panel.child(references::preview(&self.references[*i]));
        }
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x14263b55))
            .flex()
            .justify_center()
            .items_start()
            .pt(px(85.))
            .px_3()
            .child(panel)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.palette = None;
                    cx.notify();
                }),
            )
    }
}
