use super::*;
use protocol::Event;
use std::{
    io::{self, BufReader},
    net::Shutdown,
    os::unix::{
        fs::PermissionsExt,
        net::{UnixListener, UnixStream},
    },
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};

fn forward(input: &mut impl io::Read, output: &mut impl io::Write) -> io::Result<()> {
    let mut buffer = [0; 8192];
    loop {
        let len = input.read(&mut buffer)?;
        if len == 0 {
            return Ok(());
        }
        output.write_all(&buffer[..len])?;
        output.flush()?;
    }
}

pub fn bridge() -> Result<()> {
    let path = std::env::args_os()
        .nth(2)
        .context("Expected --mcp SOCKET")?;
    let mut socket = UnixStream::connect(path)?;
    let mut sink = socket.try_clone()?;
    thread::spawn(move || {
        let _ = forward(&mut io::stdin().lock(), &mut sink);
        let _ = sink.shutdown(Shutdown::Write);
    });
    forward(&mut socket, &mut io::stdout().lock())?;
    Ok(())
}

type Sessions = Arc<Mutex<Option<BTreeMap<u64, UnixStream>>>>;
pub struct Server {
    _dir: tempfile::TempDir,
    pub config: String,
    sessions: Sessions,
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(peers) = self.sessions.lock().unwrap().take() {
            for stream in peers.values() {
                let _ = stream.shutdown(Shutdown::Both);
            }
        }
    }
}

fn listen(listener: UnixListener, sessions: Sessions, tx: async_channel::Sender<Event>) {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    loop {
        if sessions.lock().unwrap().is_none() {
            break;
        }
        let (socket, _) = match listener.accept() {
            Ok(pair) => pair,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(50));
                continue;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        {
            let mut guard = sessions.lock().unwrap();
            let Some(peers) = guard.as_mut() else { break };
            if peers.len() >= 8 {
                continue;
            }
            let Ok(copy) = socket.try_clone() else {
                continue;
            };
            peers.insert(id, copy);
        }
        let peers = sessions.clone();
        let events = tx.clone();
        thread::spawn(move || {
            let _ = protocol::serve(BufReader::new(&socket), &socket, id, &events);
            if let Some(map) = peers.lock().unwrap().as_mut() {
                map.remove(&id);
            }
            let _ = events.send_blocking(Event::Leave(id));
        });
    }
}

impl Server {
    pub(super) fn open() -> Result<(Self, async_channel::Receiver<Event>)> {
        let dir = tempfile::Builder::new().prefix("nuanced-").tempdir()?;
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700))?;
        let path = dir.path().join("editor.sock");
        let listener = UnixListener::bind(&path)?;
        listener.set_nonblocking(true)?;
        let command = std::env::current_exe()?;
        let config = json!({
            "mcpServers":{"nuanced":{"command":command,"args":["--mcp",path]}}
        })
        .to_string();
        let sessions = Arc::new(Mutex::new(Some(BTreeMap::new())));
        let (tx, rx) = async_channel::bounded(16);
        let live = sessions.clone();
        thread::spawn(move || listen(listener, live, tx));
        Ok((
            Self {
                _dir: dir,
                config,
                sessions,
            },
            rx,
        ))
    }
}

impl Editor {
    pub fn start_agents(&mut self, cx: &mut Context<Self>) -> Result<String> {
        if let Some(server) = &self.agents.server {
            return Ok(server.config.clone());
        }
        let (server, rx) = Server::open()?;
        let config = server.config.clone();
        let sessions = server.sessions.clone();
        self.agents.server = Some(server);
        cx.spawn(async move |view, cx| {
            while let Ok(event) = rx.recv().await {
                if !matches!(
                    view.update(cx, |v, cx| {
                        if !v
                            .agents
                            .server
                            .as_ref()
                            .is_some_and(|server| Arc::ptr_eq(&server.sessions, &sessions))
                        {
                            return false;
                        }
                        match event {
                            Event::Join(id, name) => {
                                v.agents.peers.insert(
                                    id,
                                    Peer {
                                        name,
                                        view: String::new(),
                                        selection: BTreeSet::new(),
                                    },
                                );
                            }
                            Event::Leave(id) => {
                                v.agents.peers.remove(&id);
                            }
                            Event::Call(id, tool, args, response) => {
                                let _ = response.try_send(v.agent_call(id, &tool, &args));
                            }
                        }
                        cx.notify();
                        true
                    }),
                    Ok(true)
                ) {
                    break;
                }
            }
        })
        .detach();
        Ok(config)
    }
}
