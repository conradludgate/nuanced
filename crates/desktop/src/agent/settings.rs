//! Per-user ACP configuration. Never read executable settings from a project.
use super::*;
use std::{
    fs,
    io::ErrorKind,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

fn location() -> Result<PathBuf> {
    let dir = dirs::config_dir()
        .filter(|p| p.is_absolute())
        .context("Cannot find your user configuration directory")?;
    Ok(dir.join("nuanced/agent.json"))
}

#[derive(Default)]
struct Config {
    executable: String,
    arguments: String,
}

impl Config {
    fn read(path: &Path) -> Result<Option<Self>> {
        let data = match fs::read(path) {
            Ok(data) => data,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let v: Value = serde_json::from_slice(&data)?;
        if v.is_null() {
            return Ok(None);
        }
        let args: Vec<String> = serde_json::from_value(v["arguments"].clone())?;
        Ok(Some(Self {
            executable: v["executable"]
                .as_str()
                .context("Missing executable")?
                .into(),
            arguments: shlex::try_join(args.iter().map(String::as_str))?,
        }))
    }

    fn args(&self) -> Result<Vec<String>> {
        ensure!(!self.arguments.contains('\0'), "Invalid argument");
        shlex::split(&self.arguments).context("Check the quotes and escapes in Arguments")
    }

    fn command(&self) -> Result<Command> {
        let name = self.executable.trim();
        ensure!(!name.is_empty(), "Choose an ACP executable");
        let mut path = PathBuf::from(name);
        if !path.is_absolute() {
            ensure!(
                !name.contains('/'),
                "Use an absolute path or an executable name from PATH"
            );
            path = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                .filter(|dir| dir.is_absolute())
                .map(|dir| dir.join(name))
                .find(|p| executable(p))
                .with_context(|| format!("No executable named {name} on PATH"))?;
        }
        ensure!(
            executable(&path),
            "Check the file path and executable permissions"
        );
        let mut command = Command::new(path);
        command.args(self.args()?);
        Ok(command)
    }
    fn persist(&self, path: &Path) -> Result<()> {
        let data = if self.executable.trim().is_empty() {
            ensure!(
                self.arguments.trim().is_empty(),
                "Clear both fields to use the environment"
            );
            Value::Null
        } else {
            self.command()?;
            json!({"executable":self.executable.trim(),"arguments":self.args()?})
        };
        let dir = path.parent().context("No user settings directory")?;
        fs::create_dir_all(dir)?;
        let mut temp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(temp.as_file_mut(), &data)?;
        temp.persist(path)?;
        Ok(())
    }
}
fn executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

pub(super) fn configured() -> Result<Command> {
    if let Ok(path) = location()
        && let Some(config) = Config::read(&path).context("Cannot load Agent settings")?
    {
        return config.command();
    }
    environment()
}

fn environment() -> Result<Command> {
    let executable =
        std::env::var_os("NUANCED_ACP").context("Choose an executable in Agent settings")?;
    let args: Vec<String> =
        serde_json::from_str(&std::env::var("NUANCED_ACP_ARGS").unwrap_or_else(|_| "[]".into()))
            .context("NUANCED_ACP_ARGS must be a JSON array of strings")?;
    let mut command = Command::new(executable);
    command.args(args);
    Ok(command)
}

#[derive(Default)]
pub struct Page {
    config: Config,
    field: usize,
    cursor: usize,
    selected: bool,
    feedback: Option<Result<String, String>>,
    test: Option<Task<()>>,
    picker: Option<Task<()>>,
}
impl Page {
    fn text(&self) -> &str {
        if self.field == 0 {
            &self.config.executable
        } else {
            &self.config.arguments
        }
    }
    fn focus(&mut self, index: usize) {
        self.field = index;
        self.cursor = self.text().len();
        self.selected = false;
    }
    fn change(&mut self, insert: &str, erase: Option<bool>) {
        self.test = None;
        self.feedback = None;
        let s = if self.field == 0 {
            &mut self.config.executable
        } else {
            &mut self.config.arguments
        };
        let mut start = self.cursor;
        let mut end = start;
        if self.selected {
            start = 0;
            end = s.len();
        } else if let Some(back) = erase {
            if back {
                start = previous(s, start);
            } else {
                end = next(s, end);
            }
        }
        s.replace_range(start..end, insert);
        self.cursor = start + insert.len();
        self.selected = false;
    }
    fn draft_command(&self) -> Result<Command> {
        if self.config.executable.is_empty() && self.config.arguments.is_empty() {
            environment()
        } else {
            self.config.command()
        }
    }
}
fn previous(s: &str, i: usize) -> usize {
    s[..i].char_indices().next_back().map_or(0, |(n, _)| n)
}
fn next(s: &str, i: usize) -> usize {
    i + s[i..].chars().next().map_or(0, char::len_utf8)
}

impl Editor {
    // r[impl agent.settings]
    pub fn agent_settings(&mut self) {
        let mut page = Page::default();
        match location().and_then(|path| Config::read(&path)) {
            Ok(Some(config)) => page.config = config,
            Ok(None) => {}
            Err(e) => page.feedback = Some(Err(format!("Cannot read settings · {e}"))),
        }
        page.focus(0);
        self.agents.settings = Some(page);
    }
    fn save_settings(&mut self) {
        let page = self.agents.settings.as_mut().unwrap();
        match location().and_then(|p| page.config.persist(&p)) {
            Ok(()) => {
                self.agents.settings = None;
                self.status = "Agent settings saved · Applies to new sessions".into();
            }
            Err(e) => page.feedback = Some(Err(format!("{e:#}"))),
        }
    }

    fn pick_agent(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose ACP executable".into()),
        });
        self.agents.settings.as_mut().unwrap().picker = Some(cx.spawn(async move |view, cx| {
            let result = receiver.await;
            let _ = view.update(cx, |v, cx| {
                let Some(page) = v.agents.settings.as_mut() else {
                    return;
                };
                match result {
                    Ok(Ok(Some(paths))) if !paths.is_empty() => {
                        page.focus(0);
                        page.selected = true;
                        page.change(&paths[0].to_string_lossy(), None);
                    }
                    Ok(Ok(_)) => {}
                    _ => {
                        page.feedback = Some(Err(
                            "File picker unavailable. Paste the path instead.".into(),
                        ))
                    }
                }
                cx.notify();
            });
        }));
    }

    fn test_agent(&mut self, cx: &mut Context<Self>) {
        let page = self.agents.settings.as_mut().unwrap();
        if page.test.take().is_some() {
            return;
        }
        let mut command = match page.draft_command() {
            Ok(c) => c,
            Err(e) => {
                page.feedback = Some(Err(e.to_string()));
                return;
            }
        };
        page.feedback = None;
        let executor = cx.background_executor().clone();
        page.test = Some(cx.spawn(async move |view, cx| {
            let result = async {
                let temp = tempfile::tempdir()?;
                let (_child, updates, _calls) = acp::Process::start(&mut command, temp.path())?;
                for _ in 0..300 {
                    match updates.try_recv() {
                        Ok(acp::Update::Ready(_)) => {
                            return Ok("Connected · ACP session opened successfully".to_string());
                        }
                        Ok(acp::Update::Failed(error)) => bail!("{error}"),
                        Err(async_channel::TryRecvError::Closed) => bail!("Agent disconnected"),
                        _ => executor.timer(Duration::from_millis(50)).await,
                    }
                }
                bail!("Agent did not open an ACP session within 15 seconds")
            }
            .await;
            let _ = view.update(cx, |v, cx| {
                if let Some(page) = &mut v.agents.settings {
                    page.feedback = Some(result.map_err(|e: anyhow::Error| format!("{e:#}")));
                    page.test = None;
                    cx.notify();
                }
            });
        }));
    }
    pub fn settings_key(&mut self, key: &Keystroke, cx: &mut Context<Self>) {
        let page = self.agents.settings.as_mut().unwrap();
        let primary = key.modifiers.control || key.modifiers.platform;
        match key.key.as_str() {
            "escape" => self.agents.settings = None,
            "tab" => page.focus(1 - page.field),
            "enter" if page.field == 0 => page.focus(1),
            "enter" => self.save_settings(),
            "a" if primary => page.selected = true,
            "v" if primary => {
                if let Some(text) = cx.read_from_clipboard().and_then(|v| v.text()) {
                    page.change(text.lines().next().unwrap_or_default(), None);
                }
            }
            "c" | "x" if primary && page.selected => {
                cx.write_to_clipboard(ClipboardItem::new_string(page.text().to_owned()));
                if key.key == "x" {
                    page.change("", None);
                }
            }
            "left" | "right" | "home" | "end" => {
                page.cursor = match key.key.as_str() {
                    "home" => 0,
                    "end" => page.text().len(),
                    "left" => previous(page.text(), page.cursor),
                    _ => next(page.text(), page.cursor),
                };
                page.selected = false;
            }
            "backspace" | "delete" => page.change("", Some(key.key == "backspace")),
            "space" => page.change(" ", None),
            _ if !primary && !key.modifiers.alt => {
                let t = key.key_char.as_deref().unwrap_or(&key.key);
                if t.chars().count() == 1 {
                    page.change(t, None);
                }
            }
            _ => {}
        }
    }
}

fn button(
    label: &'static str,
    primary: bool,
    cx: &mut Context<Editor>,
    action: impl Fn(&mut Editor, &mut Context<Editor>) + 'static,
) -> Div {
    div()
        .rounded_md()
        .px_3()
        .py_2()
        .text_size(px(13.))
        .cursor_pointer()
        .text_color(if primary {
            rgb(0xffffff)
        } else {
            rgb(0x234052)
        })
        .bg(rgb(if primary { 0x007d72 } else { 0xeaf1f6 }))
        .hover(move |d| d.bg(rgb(if primary { 0x006059 } else { 0xd8e8f2 })))
        .child(label)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |v, _, _, cx| {
                cx.stop_propagation();
                action(v, cx);
                cx.notify();
            }),
        )
}
fn row() -> Div {
    div().flex().items_center().gap_2()
}
fn hint(s: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(13.))
        .text_color(rgb(0x526981))
        .child(s.into())
}
impl Page {
    fn input(&self, i: usize, placeholder: &'static str, cx: &mut Context<Editor>) -> Div {
        let active = self.field == i;
        let value = if i == 0 {
            &self.config.executable
        } else {
            &self.config.arguments
        };
        let mut field = div()
            .flex_1()
            .min_w_0()
            .rounded_md()
            .border_1()
            .px_3()
            .py_2()
            .cursor_text()
            .border_color(rgb(if active { 0x007d72 } else { 0xcad7e1 }))
            .bg(rgb(if active && self.selected {
                0xd5f6ee
            } else {
                0xffffff
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, _, _, cx| {
                    cx.stop_propagation();
                    v.agents.settings.as_mut().unwrap().focus(i);
                    cx.notify();
                }),
            );
        if value.is_empty() {
            field = field.child(hint(placeholder));
        } else if active && !self.selected {
            let mut text = value.clone();
            text.insert(self.cursor, '│');
            field = field.child(text);
        } else {
            field = field.child(value.clone());
        }
        field
    }
    pub fn render(&self, size: XY, cx: &mut Context<Editor>) -> impl IntoElement + use<> {
        let fallback = std::env::var_os("NUANCED_ACP").is_some();
        let mut body=div().id("acp-settings").max_h(px((size.y-48.).max(1.))).w(px(558_f32.min(size.x-32.)))
            .overflow_y_scroll().bg(white()).rounded_lg().shadow_lg().p_5().text_color(rgb(0x15273b)).text_size(px(14.))
            .child(row().justify_between().child(div().text_size(px(21.)).child("Agent settings"))
                .child(div().rounded_md().px_2().py_1().bg(rgb(0xdaf3ef)).text_size(px(12.)).text_color(rgb(0x00685f)).child("ACP v1")))
            .child(hint("Use a trusted, authenticated agent that supports MCP tools.").mt_2())
            .child(div().mt_5().mb_1().child("Executable"))
            .child(row().child(self.input(0,"Executable name or absolute path",cx)).child(button("Browse…",false,cx,Editor::pick_agent)))
            .child(div().mt_4().mb_1().child("Arguments   ·   optional"))
            .child(row().child(self.input(1,"--flag \"value with spaces\"",cx)))
            .child(hint("Quote values containing spaces. Keep credentials out of these fields.").mt_2())
            .child(hint("Saved for your user across all projects. Existing sessions keep their settings.").mt_4());
        if fallback {
            body = body.child(
                hint("Leave both fields empty to use NUANCED_ACP from the environment.").mt_2(),
            );
        }
        let mut status = hint("Testing opens a temporary session without sending a prompt.");
        if self.test.is_some() {
            status = hint("Opening an ACP session…");
        } else if let Some(result) = &self.feedback {
            status = match result {
                Ok(s) => hint(s.clone()).text_color(rgb(0x007d72)),
                Err(s) => hint(s.clone()).text_color(rgb(0xad3521)),
            };
        }
        body = body
            .child(status.mt_4().p_2().rounded_md().bg(rgb(0xf1f6fa)))
            .child(
                row()
                    .mt_4()
                    .child(button(
                        if self.test.is_some() {
                            "Stop test"
                        } else {
                            "Test connection"
                        },
                        false,
                        cx,
                        Editor::test_agent,
                    ))
                    .child(div().flex_1())
                    .child(button("Cancel", false, cx, |v, _| v.agents.settings = None))
                    .child(button("Save settings", true, cx, |v, _| v.save_settings())),
            );
        div()
            .absolute()
            .inset_0()
            .bg(rgba(0x12243966))
            .flex()
            .justify_center()
            .items_center()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    // r[verify agent.settings]
    #[test]
    fn user_configuration_roundtrips_without_shell_expansion() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("nuanced/agent.json");
        assert!(Config::read(&path)?.is_none());
        let mut config = Config {
            executable: std::env::current_exe()?.to_string_lossy().into_owned(),
            arguments: r#"--profile "Design Team" '$HOME' ''"#.into(),
        };
        config.persist(&path)?;
        assert_eq!(fs::metadata(&path)?.permissions().mode() & 0o077, 0);
        let saved = Config::read(&path)?.unwrap();
        assert_eq!(saved.args()?, ["--profile", "Design Team", "$HOME", ""]);
        assert_eq!(saved.executable, config.executable);
        config.arguments = "'bad".into();
        assert!(config.persist(&path).is_err());
        config.executable = "./untrusted".into();
        config.arguments.clear();
        assert!(config.persist(&path).is_err());
        assert_eq!(Config::read(&path)?.unwrap().args()?, saved.args()?);
        Config::default().persist(&path)?;
        assert!(Config::read(&path)?.is_none());
        Ok(())
    }

    // r[verify agent.settings]
    #[gpui::test]
    fn settings_isolate_keyboard_and_cancel(cx: &mut TestAppContext) {
        use crate::tests::keys;
        let project = Project::open("../../example/neon/format").unwrap();
        let (view, cx) = cx.add_window_view(|w, cx| Editor::new(project, w, cx));
        cx.simulate_resize(size(px(1280.), px(780.)));
        keys(
            cx,
            "ctrl-shift-p a g e n t space s e t t i n g s enter ctrl-a t e s t tab ctrl-a a b left c",
        );
        view.update(cx, |v, _| {
            let page = v.agents.settings.as_ref().unwrap();
            assert_eq!(page.config.executable, "test");
            assert_eq!(page.config.arguments, "acb");
        });
        keys(cx, "escape");
        view.update(cx, |v, _| {
            assert!(v.agents.settings.is_none());
            assert!(!v.project.dirty());
        });
    }
}
