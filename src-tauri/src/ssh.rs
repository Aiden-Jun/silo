use std::{
    collections::HashMap,
    io::{ErrorKind, Read, Write},
    net::{TcpStream, ToSocketAddrs},
    sync::{mpsc, Arc, Mutex},
    thread,
    time::Duration,
};

use serde::Serialize;
use ssh2::{Channel, ExtendedData, Session};
use tauri::{AppHandle, Emitter};

const SSH_POLL_INTERVAL: Duration = Duration::from_millis(10);

#[derive(Debug)]
pub enum SessionCommand {
    Input(String),
    Resize { cols: u16, rows: u16 },
    Close,
}

#[derive(Clone)]
pub struct SshOpenRequest {
    pub session_id: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SshOutputEvent {
    session_id: String,
    data: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SshStatusEvent {
    session_id: String,
    status: String,
    message: Option<String>,
}

pub fn open_session(
    app: AppHandle,
    sessions: Arc<Mutex<HashMap<String, mpsc::Sender<SessionCommand>>>>,
    request: SshOpenRequest,
) -> Result<(), String> {
    let (tx, rx) = mpsc::channel::<SessionCommand>();

    {
        let mut session_map = sessions.lock().unwrap();
        if let Some(existing) = session_map.remove(&request.session_id) {
            let _ = existing.send(SessionCommand::Close);
        }
        session_map.insert(request.session_id.clone(), tx);
    }

    let session_id = request.session_id.clone();
    let cleanup_sessions = Arc::clone(&sessions);
    let app_for_thread = app.clone();

    thread::spawn(move || {
        if let Err(error) = session_thread(app_for_thread, rx, request) {
            emit_status(
                &app,
                &session_id,
                "Error",
                Some(format!("\r\n\x1b[31m{error}\x1b[0m\r\n")),
            );
        }

        cleanup_sessions.lock().unwrap().remove(&session_id);
    });

    Ok(())
}

pub fn send_input(
    sessions: &Arc<Mutex<HashMap<String, mpsc::Sender<SessionCommand>>>>,
    session_id: &str,
    data: String,
) -> Result<(), String> {
    let sender = lookup_sender(sessions, session_id)?;
    sender
        .send(SessionCommand::Input(data))
        .map_err(|_| "SSH session is no longer available".to_string())
}

pub fn resize_session(
    sessions: &Arc<Mutex<HashMap<String, mpsc::Sender<SessionCommand>>>>,
    session_id: &str,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let sender = lookup_sender(sessions, session_id)?;
    sender
        .send(SessionCommand::Resize { cols, rows })
        .map_err(|_| "SSH session is no longer available".to_string())
}

pub fn close_session(
    sessions: &Arc<Mutex<HashMap<String, mpsc::Sender<SessionCommand>>>>,
    session_id: &str,
) -> Result<(), String> {
    let sender = sessions.lock().unwrap().remove(session_id);
    if let Some(sender) = sender {
        sender
            .send(SessionCommand::Close)
            .map_err(|_| "SSH session is no longer available".to_string())
    } else {
        Ok(())
    }
}

fn lookup_sender(
    sessions: &Arc<Mutex<HashMap<String, mpsc::Sender<SessionCommand>>>>,
    session_id: &str,
) -> Result<mpsc::Sender<SessionCommand>, String> {
    sessions
        .lock()
        .unwrap()
        .get(session_id)
        .cloned()
        .ok_or_else(|| "SSH session not found".to_string())
}

fn session_thread(
    app: AppHandle,
    rx: mpsc::Receiver<SessionCommand>,
    request: SshOpenRequest,
) -> Result<(), String> {
    emit_status(&app, &request.session_id, "Connecting", None);

    let tcp_stream = connect_tcp(&request.host, request.port)?;
    let mut session = Session::new().map_err(|e| format!("failed to create SSH session: {e}"))?;
    session.set_tcp_stream(tcp_stream);
    session
        .handshake()
        .map_err(|e| format!("SSH handshake failed: {e}"))?;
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

    let _ = channel.setenv("TERM", "xterm-256color");
    let _ = channel.setenv("COLORTERM", "truecolor");
    let _ = channel.setenv("TERM_PROGRAM", "SILO");

    channel
        .request_pty("xterm-256color", None, Some((80, 24, 0, 0)))
        .map_err(|e| format!("failed to request PTY: {e}"))?;
    channel
        .shell()
        .map_err(|e| format!("failed to start remote shell: {e}"))?;

    session.set_blocking(false);
    emit_status(&app, &request.session_id, "Connected", None);

    let mut buffer = [0_u8; 8192];

    loop {
        while let Ok(command) = rx.try_recv() {
            match command {
                SessionCommand::Input(data) => {
                    write_channel(&mut channel, data.as_bytes())?;
                }
                SessionCommand::Resize { cols, rows } => {
                    resize_channel(&mut channel, cols, rows)?;
                }
                SessionCommand::Close => {
                    close_channel(&mut channel);
                    emit_status(&app, &request.session_id, "Disconnected", None);
                    return Ok(());
                }
            }
        }

        match channel.read(&mut buffer) {
            Ok(0) => {
                if channel.eof() {
                    break;
                }
            }
            Ok(n) => {
                emit_output(
                    &app,
                    &request.session_id,
                    String::from_utf8_lossy(&buffer[..n]).to_string(),
                );
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => {}
            Err(error) => return Err(format!("SSH read failed: {error}")),
        }

        if channel.eof() {
            break;
        }

        thread::sleep(SSH_POLL_INTERVAL);
    }

    close_channel(&mut channel);
    emit_status(&app, &request.session_id, "Disconnected", None);
    Ok(())
}

fn connect_tcp(host: &str, port: u16) -> Result<TcpStream, String> {
    let address = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("failed to resolve {host}:{port}: {e}"))?
        .next()
        .ok_or_else(|| format!("failed to resolve {host}:{port}"))?;

    TcpStream::connect(address)
        .map_err(|e| format!("failed to connect to {host}:{port}: {e}"))
}

fn write_channel(channel: &mut Channel, data: &[u8]) -> Result<(), String> {
    let mut written = 0;

    while written < data.len() {
        match channel.write(&data[written..]) {
            Ok(0) => return Err("SSH channel closed while writing".to_string()),
            Ok(n) => written += n,
            Err(error) if error.kind() == ErrorKind::WouldBlock => thread::sleep(SSH_POLL_INTERVAL),
            Err(error) => return Err(format!("SSH write failed: {error}")),
        }
    }

    Ok(())
}

fn resize_channel(channel: &mut Channel, cols: u16, rows: u16) -> Result<(), String> {
    channel
        .request_pty_size(cols.into(), rows.into(), None, None)
        .map_err(|e| format!("failed to resize SSH PTY: {e}"))
}

fn close_channel(channel: &mut Channel) {
    let _ = channel.close();
    let _ = channel.wait_close();
}

fn emit_output(app: &AppHandle, session_id: &str, data: String) {
    let _ = app.emit(
        "ssh-output",
        SshOutputEvent {
            session_id: session_id.to_string(),
            data,
        },
    );
}

fn emit_status(app: &AppHandle, session_id: &str, status: &str, message: Option<String>) {
    let _ = app.emit(
        "ssh-status",
        SshStatusEvent {
            session_id: session_id.to_string(),
            status: status.to_string(),
            message,
        },
    );
}
