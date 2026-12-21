use std::{
    collections::{HashMap, VecDeque},
    io::{ErrorKind, Read, Write},
    net::{TcpStream, ToSocketAddrs},
    path::PathBuf,
    sync::{mpsc, Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use base64::{engine::general_purpose::STANDARD_NO_PAD, Engine};
use serde::Serialize;
use ssh2::{Channel, ErrorCode, ExtendedData, HashType, MethodType, Session};
use tauri::{AppHandle, Emitter};

use crate::known_hosts::{key_algorithm, KnownHosts, Verdict};

const SSH_POLL_INTERVAL: Duration = Duration::from_millis(10);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Per blocking step of the handshake and login.
const HANDSHAKE_TIMEOUT_MS: u32 = 30_000;
const KEEPALIVE_SECONDS: u32 = 30;
const READ_BATCH_BYTES: usize = 256 * 1024;
/// Stop reading while the terminal still has this much left to draw.
const MAX_UNDRAWN_BYTES: usize = 2 * 1024 * 1024;
const LIBSSH2_ERROR_EAGAIN: i32 = -37;

pub type SessionMap = Arc<Mutex<HashMap<String, mpsc::Sender<SessionCommand>>>>;

pub enum SessionCommand {
    Input(String),
    Resize { cols: u16, rows: u16 },
    /// The terminal has drawn this many bytes of output.
    Drawn(usize),
    TrustHost,
    Close,
}

pub struct SshOpenRequest {
    pub session_id: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub ssh_known_hosts: PathBuf,
    pub own_known_hosts: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
pub enum SessionEvent {
    Output {
        session_id: String,
        data: String,
        bytes: usize,
    },
    Status {
        session_id: String,
        status: &'static str,
        message: Option<String>,
    },
    HostKey {
        session_id: String,
        host: String,
        algorithm: String,
        fingerprint: String,
    },
}

impl SessionEvent {
    fn name(&self) -> &'static str {
        match self {
            Self::Output { .. } => "ssh-output",
            Self::Status { .. } => "ssh-status",
            Self::HostKey { .. } => "ssh-host-key",
        }
    }
}

pub fn open_session(app: AppHandle, sessions: SessionMap, request: SshOpenRequest) {
    let (tx, rx) = mpsc::channel::<SessionCommand>();
    let session_id = request.session_id.clone();
    if let Some(existing) = sessions.lock().unwrap().insert(session_id.clone(), tx) {
        let _ = existing.send(SessionCommand::Close);
    }

    thread::spawn(move || {
        let emit = |event: SessionEvent| {
            let _ = app.emit(event.name(), event);
        };
        let (status, message) = match run_session(&emit, &rx, &request) {
            Ok(()) => ("Disconnected", None),
            Err(error) => ("Error", Some(format!("\r\n\x1b[31m{error}\x1b[0m\r\n"))),
        };
        sessions.lock().unwrap().remove(&session_id);
        emit(SessionEvent::Status {
            session_id,
            status,
            message,
        });
    });
}

pub fn send_command(
    sessions: &SessionMap,
    session_id: &str,
    command: SessionCommand,
) -> Result<(), String> {
    sessions
        .lock()
        .unwrap()
        .get(session_id)
        .ok_or("SSH session not found")?
        .send(command)
        .map_err(|_| "SSH session is no longer available".to_string())
}

pub fn close_session(sessions: &SessionMap, session_id: &str) {
    if let Some(sender) = sessions.lock().unwrap().remove(session_id) {
        let _ = sender.send(SessionCommand::Close);
    }
}

fn run_session(
    emit: &dyn Fn(SessionEvent),
    rx: &mpsc::Receiver<SessionCommand>,
    request: &SshOpenRequest,
) -> Result<(), String> {
    let status = |status| {
        emit(SessionEvent::Status {
            session_id: request.session_id.clone(),
            status,
            message: None,
        })
    };
    status("Connecting");

    let known_hosts = KnownHosts::load(
        &request.ssh_known_hosts,
        &request.own_known_hosts,
        &request.host,
        request.port,
    )?;

    let tcp_stream = connect_tcp(&request.host, request.port)?;
    let mut session = Session::new().map_err(|e| format!("failed to create SSH session: {e}"))?;
    session.set_timeout(HANDSHAKE_TIMEOUT_MS);
    if let Some(algorithms) = known_hosts.preferred_algorithms() {
        session
            .method_pref(MethodType::HostKey, &algorithms)
            .map_err(|e| format!("failed to set host key preference: {e}"))?;
    }
    session.set_tcp_stream(tcp_stream);
    session
        .handshake()
        .map_err(|e| format!("SSH handshake failed: {e}"))?;

    // Nothing secret may be sent before this passes.
    if !verify_host(emit, rx, request, &session, &known_hosts)? {
        return Ok(());
    }

    session
        .userauth_password(&request.username, &request.password)
        .map_err(|e| format!("SSH authentication failed: {e}"))?;
    if !session.authenticated() {
        return Err("SSH authentication failed".to_string());
    }

    let mut channel = session
        .channel_session()
        .map_err(|e| format!("failed to open SSH channel: {e}"))?;
    let _ = channel.handle_extended_data(ExtendedData::Merge);
    let _ = channel.setenv("COLORTERM", "truecolor");
    let _ = channel.setenv("TERM_PROGRAM", "SILO");
    channel
        .request_pty("xterm-256color", None, Some((80, 24, 0, 0)))
        .map_err(|e| format!("failed to request PTY: {e}"))?;
    channel
        .shell()
        .map_err(|e| format!("failed to start remote shell: {e}"))?;

    session.set_keepalive(true, KEEPALIVE_SECONDS);
    session.set_blocking(false);
    status("Connected");

    let result = pump(emit, rx, &request.session_id, &session, &mut channel);
    let _ = channel.close();
    result
}

/// Returns false if the user closed the tab instead of answering.
fn verify_host(
    emit: &dyn Fn(SessionEvent),
    rx: &mpsc::Receiver<SessionCommand>,
    request: &SshOpenRequest,
    session: &Session,
    known_hosts: &KnownHosts,
) -> Result<bool, String> {
    let (key, _) = session.host_key().ok_or("server sent no host key")?;
    let hash = session
        .host_key_hash(HashType::Sha256)
        .ok_or("failed to fingerprint the host key")?;
    let fingerprint = format!("SHA256:{}", STANDARD_NO_PAD.encode(hash));

    match known_hosts.check(key) {
        Verdict::Trusted => return Ok(true),
        Verdict::Revoked => {
            return Err(format!("Blocked: this server's key is marked as revoked.\r\n{fingerprint}"))
        }
        Verdict::Changed => {
            return Err(format!(
                "Blocked: the identity of {host} has changed.\r\n\
                 Someone may be intercepting the connection, or the server was reinstalled.\r\n\
                 The new key is {fingerprint}\r\n\
                 If you expected this, remove the old entry for {host} from\r\n  {own}\r\n  {ssh}",
                host = request.host,
                own = request.own_known_hosts.display(),
                ssh = request.ssh_known_hosts.display(),
            ))
        }
        Verdict::Unknown => {}
    }

    emit(SessionEvent::HostKey {
        session_id: request.session_id.clone(),
        host: format!("{}:{}", request.host, request.port),
        algorithm: key_algorithm(key).unwrap_or("unknown").to_string(),
        fingerprint,
    });
    loop {
        match rx.recv() {
            Ok(SessionCommand::TrustHost) => {
                known_hosts.remember(key)?;
                return Ok(true);
            }
            Ok(SessionCommand::Close) | Err(_) => return Ok(false),
            Ok(_) => {}
        }
    }
}

enum Outgoing {
    Data { bytes: Vec<u8>, sent: usize },
    Resize { cols: u16, rows: u16 },
}

/// Moves data both ways until either side closes.
fn pump(
    emit: &dyn Fn(SessionEvent),
    rx: &mpsc::Receiver<SessionCommand>,
    session_id: &str,
    session: &Session,
    channel: &mut Channel,
) -> Result<(), String> {
    let mut outgoing: VecDeque<Outgoing> = VecDeque::new();
    let mut decoder = Utf8Decoder::default();
    let mut buffer = vec![0_u8; 32 * 1024];
    let mut undrawn = 0_usize;
    let mut next_keepalive = Instant::now() + Duration::from_secs(KEEPALIVE_SECONDS.into());
    let mut idle = false;

    loop {
        let wait = if idle { SSH_POLL_INTERVAL } else { Duration::ZERO };
        let mut next = rx.recv_timeout(wait);
        loop {
            match next {
                Ok(SessionCommand::Input(data)) => outgoing.push_back(Outgoing::Data {
                    bytes: data.into_bytes(),
                    sent: 0,
                }),
                Ok(SessionCommand::Resize { cols, rows }) => {
                    outgoing.push_back(Outgoing::Resize { cols, rows })
                }
                Ok(SessionCommand::Drawn(bytes)) => undrawn = undrawn.saturating_sub(bytes),
                Ok(SessionCommand::TrustHost) => {}
                Ok(SessionCommand::Close) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Ok(())
                }
                Err(mpsc::RecvTimeoutError::Timeout) => break,
            }
            next = rx.recv_timeout(Duration::ZERO);
        }

        let sent = send_outgoing(channel, &mut outgoing)?;

        // libssh2 cannot start another packet while one is half sent.
        if outgoing.is_empty() && Instant::now() >= next_keepalive {
            let _ = session.keepalive_send();
            next_keepalive = Instant::now() + Duration::from_secs(KEEPALIVE_SECONDS.into());
        }

        let mut text = String::new();
        let mut received = 0;
        let mut closed = false;
        if undrawn < MAX_UNDRAWN_BYTES {
            while received < READ_BATCH_BYTES {
                match channel.read(&mut buffer) {
                    Ok(0) => {
                        closed = channel.eof();
                        break;
                    }
                    Ok(n) => {
                        decoder.push(&buffer[..n], &mut text);
                        received += n;
                    }
                    Err(error) if error.kind() == ErrorKind::WouldBlock => {
                        closed = channel.eof();
                        break;
                    }
                    Err(error) => return Err(format!("SSH connection lost: {error}")),
                }
            }
        }
        if received > 0 {
            undrawn += received;
            emit(SessionEvent::Output {
                session_id: session_id.to_string(),
                data: text,
                bytes: received,
            });
        }
        if closed {
            return Ok(());
        }
        idle = !sent && received == 0;
    }
}

/// Sends as much as the connection accepts. An interrupted operation stays at
/// the front of the queue, because libssh2 needs it repeated unchanged.
fn send_outgoing(
    channel: &mut Channel,
    outgoing: &mut VecDeque<Outgoing>,
) -> Result<bool, String> {
    let mut progressed = false;
    while let Some(operation) = outgoing.front_mut() {
        match operation {
            Outgoing::Data { bytes, sent } => {
                while *sent < bytes.len() {
                    match channel.write(&bytes[*sent..]) {
                        Ok(0) => return Ok(progressed),
                        Ok(n) => {
                            *sent += n;
                            progressed = true;
                        }
                        Err(error) if error.kind() == ErrorKind::WouldBlock => {
                            return Ok(progressed)
                        }
                        Err(error) => return Err(format!("SSH write failed: {error}")),
                    }
                }
            }
            Outgoing::Resize { cols, rows } => {
                match channel.request_pty_size((*cols).into(), (*rows).into(), None, None) {
                    Ok(()) => progressed = true,
                    Err(error) if error.code() == ErrorCode::Session(LIBSSH2_ERROR_EAGAIN) => {
                        return Ok(progressed)
                    }
                    Err(error) => return Err(format!("failed to resize SSH PTY: {error}")),
                }
            }
        }
        outgoing.pop_front();
    }
    Ok(progressed)
}

fn connect_tcp(host: &str, port: u16) -> Result<TcpStream, String> {
    let addresses = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("failed to resolve {host}:{port}: {e}"))?;

    let mut failure = "no addresses found".to_string();
    for address in addresses {
        match TcpStream::connect_timeout(&address, CONNECT_TIMEOUT) {
            Ok(stream) => {
                let _ = stream.set_nodelay(true);
                return Ok(stream);
            }
            Err(error) => failure = error.to_string(),
        }
    }
    Err(format!("failed to connect to {host}:{port}: {failure}"))
}

/// Decodes a byte stream, holding back characters split between reads.
#[derive(Default)]
struct Utf8Decoder {
    pending: Vec<u8>,
}

impl Utf8Decoder {
    fn push(&mut self, bytes: &[u8], output: &mut String) {
        self.pending.extend_from_slice(bytes);
        let mut start = 0;
        loop {
            match std::str::from_utf8(&self.pending[start..]) {
                Ok(text) => {
                    output.push_str(text);
                    start = self.pending.len();
                    break;
                }
                Err(error) => {
                    let valid_end = start + error.valid_up_to();
                    output.push_str(&String::from_utf8_lossy(&self.pending[start..valid_end]));
                    start = valid_end;
                    match error.error_len() {
                        Some(length) => {
                            output.push('\u{fffd}');
                            start += length;
                        }
                        None => break,
                    }
                }
            }
        }
        self.pending.drain(..start);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_characters_split_at_every_position() {
        let text = "héllo → 🚀 ok";
        for split in 0..=text.len() {
            let mut decoder = Utf8Decoder::default();
            let mut output = String::new();
            decoder.push(&text.as_bytes()[..split], &mut output);
            decoder.push(&text.as_bytes()[split..], &mut output);
            assert_eq!(output, text, "split at {split}");
        }
    }

    #[test]
    fn replaces_invalid_bytes_without_stalling() {
        let mut decoder = Utf8Decoder::default();
        let mut output = String::new();
        decoder.push(b"a\xffb\xc3", &mut output);
        decoder.push(b"(", &mut output);
        assert_eq!(output, "a\u{fffd}b\u{fffd}(");
    }

    #[test]
    fn events_match_what_the_page_reads() {
        let event = SessionEvent::HostKey {
            session_id: "s".into(),
            host: "h:22".into(),
            algorithm: "ssh-ed25519".into(),
            fingerprint: "SHA256:x".into(),
        };
        assert_eq!(event.name(), "ssh-host-key");
        assert_eq!(
            serde_json::to_value(event).unwrap(),
            serde_json::json!({
                "sessionId": "s", "host": "h:22",
                "algorithm": "ssh-ed25519", "fingerprint": "SHA256:x"
            })
        );
    }

    /// Runs a script against tests/ssh_server.py. Needs SILO_TEST_SSH=host:port:
    /// cargo test -- --ignored live_server
    struct Live {
        directory: PathBuf,
        host: String,
        port: u16,
    }

    impl Live {
        fn new(name: &str) -> Self {
            let address = std::env::var("SILO_TEST_SSH").expect("SILO_TEST_SSH is not set");
            let (host, port) = address.rsplit_once(':').unwrap();
            let directory =
                std::env::temp_dir().join(format!("silo-live-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&directory).unwrap();
            Self {
                directory,
                host: host.into(),
                port: port.parse().unwrap(),
            }
        }

        fn run(
            &self,
            password: &str,
            on_event: impl Fn(&SessionEvent, &mpsc::Sender<SessionCommand>),
        ) -> Result<(), String> {
            let (tx, rx) = mpsc::channel();
            let request = SshOpenRequest {
                session_id: "live".into(),
                host: self.host.clone(),
                port: self.port,
                username: "silo".into(),
                password: password.into(),
                ssh_known_hosts: self.directory.join("ssh"),
                own_known_hosts: self.directory.join("own"),
            };
            run_session(&|event| on_event(&event, &tx), &rx, &request)
        }
    }

    fn trust(event: &SessionEvent, tx: &mpsc::Sender<SessionCommand>) {
        if matches!(event, SessionEvent::HostKey { .. }) {
            tx.send(SessionCommand::TrustHost).unwrap();
        }
    }

    fn is_connected(event: &SessionEvent) -> bool {
        matches!(event, SessionEvent::Status { status: "Connected", .. })
    }

    #[test]
    #[ignore]
    fn live_server_host_key_flow() {
        let live = Live::new("keys");
        let prompts = std::cell::Cell::new(0);

        // Declining sends no password and remembers nothing.
        live.run("silo-test", |event, tx| {
            assert!(!is_connected(event));
            if matches!(event, SessionEvent::HostKey { .. }) {
                tx.send(SessionCommand::Close).unwrap();
            }
        })
        .unwrap();
        assert!(!live.directory.join("own").exists());

        for _ in 0..2 {
            live.run("silo-test", |event, tx| {
                if matches!(event, SessionEvent::HostKey { .. }) {
                    prompts.set(prompts.get() + 1);
                }
                trust(event, tx);
                if is_connected(event) {
                    tx.send(SessionCommand::Close).unwrap();
                }
            })
            .unwrap();
        }
        assert_eq!(prompts.get(), 1, "should ask only the first time");

        let error = live.run("wrong", |_, _| {}).unwrap_err();
        assert!(error.contains("authentication failed"), "{error}");

        // A different key for the same name must be blocked before login.
        let mut other = 11_u32.to_be_bytes().to_vec();
        other.extend(b"ssh-ed25519");
        other.extend([0, 0, 0, 32]);
        other.extend([7; 32]);
        std::fs::remove_file(live.directory.join("own")).unwrap();
        KnownHosts::load(
            &live.directory.join("ssh"),
            &live.directory.join("own"),
            &live.host,
            live.port,
        )
        .unwrap()
        .remember(&other)
        .unwrap();
        let error = live
            .run("silo-test", |event, _| assert!(!is_connected(event)))
            .unwrap_err();
        assert!(error.contains("has changed"), "{error}");
    }

    /// The test server's "flood" command prints 20,000,000 bytes of "é", then END.
    #[test]
    #[ignore]
    fn live_server_large_output_with_resizes() {
        let live = Live::new("flood");
        let output = std::cell::RefCell::new(String::new());
        let started = Instant::now();
        live.run("silo-test", |event, tx| {
            trust(event, tx);
            if is_connected(event) {
                tx.send(SessionCommand::Input("flood\r".into())).unwrap();
            }
            if let SessionEvent::Output { data, bytes, .. } = event {
                output.borrow_mut().push_str(data);
                tx.send(SessionCommand::Drawn(*bytes)).unwrap();
                tx.send(SessionCommand::Resize { cols: 100, rows: 30 }).unwrap();
                if data.contains("END") {
                    tx.send(SessionCommand::Input("exit\r".into())).unwrap();
                }
            }
        })
        .unwrap();
        let output = output.into_inner();
        assert_eq!(output.matches('é').count(), 10_000_000);
        assert!(!output.contains('\u{fffd}'));
        println!("20 MB in {:?}", started.elapsed());
    }

    /// The test server's "count N" command reads N bytes and prints COUNTED.
    #[test]
    #[ignore]
    fn live_server_large_paste_with_resizes() {
        let live = Live::new("paste");
        let output = std::cell::RefCell::new(String::new());
        live.run("silo-test", |event, tx| {
            trust(event, tx);
            if is_connected(event) {
                tx.send(SessionCommand::Input("count 4000000\r".into())).unwrap();
                for i in 0..40 {
                    tx.send(SessionCommand::Input("x".repeat(100_000))).unwrap();
                    tx.send(SessionCommand::Resize { cols: 80 + i, rows: 30 }).unwrap();
                }
            }
            if let SessionEvent::Output { data, .. } = event {
                output.borrow_mut().push_str(data);
                if data.contains("COUNTED") {
                    tx.send(SessionCommand::Input("exit\r".into())).unwrap();
                }
            }
        })
        .unwrap();
        assert!(output.into_inner().contains("COUNTED 4000000 size 119x30"));
    }
}
