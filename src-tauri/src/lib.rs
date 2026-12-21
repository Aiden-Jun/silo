mod known_hosts;
mod secrets;
mod ssh;
mod state;

use tauri::image::Image;
use tauri::{Manager, State};

use crate::{
    ssh::{close_session, open_session, send_command, SessionCommand, SshOpenRequest},
    state::{AppState, PersistedState, StateResponse},
};

#[tauri::command]
fn get_state(state: State<'_, AppState>) -> StateResponse {
    state.get_state()
}

/// Async so that a keychain prompt does not freeze the window.
#[tauri::command(async)]
fn save_state(
    state: State<'_, AppState>,
    payload: PersistedState,
) -> Result<StateResponse, String> {
    state.save_state(payload)
}

/// Logs in with a saved profile, or with the given username and password.
#[tauri::command(async)]
fn ssh_open(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    host: String,
    port: u16,
    profile_id: Option<String>,
    username: Option<String>,
    password: Option<String>,
) -> Result<(), String> {
    let host = host.trim().to_string();
    if host.is_empty() || host.contains(|c: char| c.is_whitespace() || c.is_control() || c == ',') {
        return Err("invalid host name".to_string());
    }
    let (username, password) = match profile_id {
        Some(profile_id) => state.profile_credentials(&profile_id)?,
        None => (
            username.ok_or("username is required")?,
            password.ok_or("password is required")?,
        ),
    };
    open_session(
        app,
        state.ssh_sessions.clone(),
        SshOpenRequest {
            session_id,
            host,
            port,
            username,
            password,
            ssh_known_hosts: state.home_dir.join(".ssh/known_hosts"),
            own_known_hosts: state.data_dir.join("known_hosts"),
        },
    );
    Ok(())
}

#[tauri::command]
fn ssh_trust_host(state: State<'_, AppState>, session_id: String) -> Result<(), String> {
    send_command(&state.ssh_sessions, &session_id, SessionCommand::TrustHost)
}

#[tauri::command]
fn ssh_write(state: State<'_, AppState>, session_id: String, data: String) -> Result<(), String> {
    send_command(&state.ssh_sessions, &session_id, SessionCommand::Input(data))
}

#[tauri::command]
fn ssh_drawn(state: State<'_, AppState>, session_id: String, bytes: usize) -> Result<(), String> {
    send_command(&state.ssh_sessions, &session_id, SessionCommand::Drawn(bytes))
}

#[tauri::command]
fn ssh_resize(
    state: State<'_, AppState>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    send_command(
        &state.ssh_sessions,
        &session_id,
        SessionCommand::Resize { cols, rows },
    )
}

#[tauri::command]
fn ssh_close(state: State<'_, AppState>, session_id: String) {
    close_session(&state.ssh_sessions, &session_id);
}

#[tauri::command]
fn start_window_drag(window: tauri::Window) -> Result<(), String> {
    window
        .start_dragging()
        .map_err(|e| format!("failed to start window drag: {e}"))
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let state = AppState::new(&app.handle())?;
            app.manage(state);

            if let Some(window) = app.get_webview_window("main") {
                let icon = Image::from_bytes(include_bytes!("../icons/icon.png"))
                    .map_err(|e| format!("failed to load app icon: {e}"))?;
                window
                    .set_icon(icon)
                    .map_err(|e| format!("failed to set app icon: {e}"))?;
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            save_state,
            ssh_open,
            ssh_trust_host,
            ssh_write,
            ssh_drawn,
            ssh_resize,
            ssh_close,
            start_window_drag
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
