use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{mpsc, Arc, Mutex},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::ssh::SessionCommand;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PersistedState {
    pub machines: Vec<serde_json::Value>,
    pub profiles: Vec<serde_json::Value>,
}

pub struct AppState {
    pub data_path: PathBuf,
    pub persisted: Arc<Mutex<PersistedState>>,
    pub ssh_sessions: Arc<Mutex<HashMap<String, mpsc::Sender<SessionCommand>>>>,
}

impl AppState {
    pub fn new(app: &AppHandle) -> Result<Self, String> {
        let home_dir = app
            .path()
            .home_dir()
            .map_err(|e| format!("failed to resolve home directory: {e}"))?;

        let data_dir = home_dir.join(".silo");
        fs::create_dir_all(&data_dir)
            .map_err(|e| format!("failed to create Silo data directory: {e}"))?;

        let data_path = data_dir.join("silo-data.json");
        let persisted = load_persisted_state(&data_path);

        Ok(Self {
            data_path,
            persisted: Arc::new(Mutex::new(persisted)),
            ssh_sessions: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    pub fn get_state(&self) -> PersistedState {
        self.persisted.lock().unwrap().clone()
    }

    pub fn save_state(&self, payload: PersistedState) -> Result<PersistedState, String> {
        write_state(&self.data_path, &payload)?;
        let mut persisted = self.persisted.lock().unwrap();
        *persisted = payload.clone();
        Ok(payload)
    }
}

fn load_persisted_state(path: &PathBuf) -> PersistedState {
    match fs::read_to_string(path) {
        Ok(raw) => serde_json::from_str::<PersistedState>(&raw).unwrap_or_default(),
        Err(_) => PersistedState::default(),
    }
}

fn write_state(path: &PathBuf, payload: &PersistedState) -> Result<(), String> {
    let tmp_path = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(payload)
        .map_err(|e| format!("failed to encode state: {e}"))?;
    fs::write(&tmp_path, json).map_err(|e| format!("failed to write temp state file: {e}"))?;
    fs::rename(&tmp_path, path).map_err(|e| format!("failed to replace state file: {e}"))?;
    Ok(())
}
