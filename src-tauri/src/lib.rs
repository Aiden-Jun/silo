mod ssh;
mod state;

use tauri::image::Image;
use tauri::{Manager, State};

use crate::{
    ssh::{close_session, open_session, resize_session, send_input, SshOpenRequest},
    state::{AppState, PersistedState},
};

#[tauri::command]
fn get_state(state: State<'_, AppState>) -> Result<PersistedState, String> {
    Ok(state.get_state())
}

#[tauri::command]
fn save_state(
    state: State<'_, AppState>,
    payload: PersistedState,
) -> Result<PersistedState, String> {
    state.save_state(payload)
}

#[tauri::command]
fn ssh_open(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    session_id: String,
    host: String,
    port: u16,
    username: String,
    password: String,
) -> Result<(), String> {
    open_session(
        app,
        state.ssh_sessions.clone(),
        SshOpenRequest {
            session_id,
            host,
            port,
            username,
            password,
        },
    )
}

#[tauri::command]
fn ssh_write(state: State<'_, AppState>, session_id: String, data: String) -> Result<(), String> {
    send_input(&state.ssh_sessions, &session_id, data)
}

#[tauri::command]
fn ssh_resize(
    state: State<'_, AppState>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    resize_session(&state.ssh_sessions, &session_id, cols, rows)
}

#[tauri::command]
fn ssh_close(state: State<'_, AppState>, session_id: String) -> Result<(), String> {
    close_session(&state.ssh_sessions, &session_id)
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
            ssh_write,
            ssh_resize,
            ssh_close,
            start_window_drag
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
