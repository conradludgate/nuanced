use super::*;
pub struct Event(
    pub String,
    pub Value,
    pub async_channel::Sender<Result<Reply>>,
);
use std::{
    io::{self, BufReader, Read, Write},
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
        .context("Expected private ACP tool socket")?;
    let mut socket = UnixStream::connect(path)?;
    socket.write_all(std::env::var("NUANCED_SESSION_KEY")?.as_bytes())?;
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
    pub config: Value,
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

fn listen(
    listener: UnixListener,
    sessions: Sessions,
    tx: async_channel::Sender<Event>,
    secret: String,
) {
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
        let key = secret.clone();
        thread::spawn(move || {
            let mut token = [0; 64];
            let mut stream = &socket;
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            if stream.read_exact(&mut token).is_ok() && token == key.as_bytes() {
                let _ = stream.set_read_timeout(None);
                let _ = protocol::serve(
                    protocol::Target::Draft,
                    BufReader::new(&socket),
                    &socket,
                    |tool, args| {
                        let (tx, rx) = async_channel::bounded(1);
                        events
                            .send_blocking(Event(tool.into(), args.clone(), tx))
                            .map_err(|_| anyhow::anyhow!("Session closed"))?;
                        rx.recv_blocking()?
                    },
                );
            }
            if let Some(map) = peers.lock().unwrap().as_mut() {
                map.remove(&id);
            }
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
        let mut random = [0; 48];
        std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
        let secret = base64::Engine::encode(&base64::prelude::BASE64_STANDARD, random);
        let config = json!({"name":"nuanced","command":command,"args":["--acp-tools",path],"env":[{"name":"NUANCED_SESSION_KEY","value":secret}]});
        let (tx, rx) = async_channel::bounded(16);
        let sessions = Arc::new(Mutex::new(Some(BTreeMap::new())));
        let live = sessions.clone();
        thread::spawn(move || listen(listener, live, tx, secret));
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
