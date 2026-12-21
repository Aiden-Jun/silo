use std::{
    collections::HashMap,
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::{mpsc, Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::{
    secrets::{OsSecretStore, SecretStore},
    ssh::SessionCommand,
};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PersistedState {
    pub machines: Vec<Value>,
    pub profiles: Vec<Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StateResponse {
    pub machines: Vec<Value>,
    pub profiles: Vec<Value>,
    pub warning: Option<String>,
}

pub struct AppState {
    store: StateStore,
    pub data_dir: PathBuf,
    pub home_dir: PathBuf,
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
        restrict_permissions(&data_dir, 0o700);

        Ok(Self {
            store: StateStore::load(data_dir.join("silo-data.json"), Box::new(OsSecretStore)),
            data_dir,
            home_dir,
            ssh_sessions: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    pub fn get_state(&self) -> StateResponse {
        self.store.get()
    }

    pub fn save_state(&self, payload: PersistedState) -> Result<StateResponse, String> {
        self.store.save(payload)
    }

    pub fn profile_credentials(&self, profile_id: &str) -> Result<(String, String), String> {
        self.store.profile_credentials(profile_id)
    }
}

struct StateStore {
    path: PathBuf,
    secrets: Box<dyn SecretStore>,
    persisted: Mutex<PersistedState>,
    warning: Option<String>,
    /// False when the existing file could not be read or backed up: saving
    /// would then destroy data the user may still be able to recover.
    can_save: bool,
}

impl StateStore {
    fn load(path: PathBuf, secrets: Box<dyn SecretStore>) -> Self {
        let mut warning = None;
        let mut can_save = true;

        let persisted = match fs::read(&path) {
            Ok(raw) => match serde_json::from_slice::<PersistedState>(&raw) {
                Ok(state) => state,
                Err(error) => {
                    match back_up_damaged_file(&path) {
                        Ok(backup) => {
                            warning = Some(format!(
                                "Your saved machines could not be read ({error}). The damaged file was kept at {}.",
                                backup.display()
                            ));
                        }
                        Err(backup_error) => {
                            can_save = false;
                            warning = Some(format!(
                                "Your saved machines could not be read ({error}) or backed up ({backup_error}). Changes will not be saved."
                            ));
                        }
                    }
                    PersistedState::default()
                }
            },
            Err(error) if error.kind() == ErrorKind::NotFound => PersistedState::default(),
            Err(error) => {
                can_save = false;
                warning = Some(format!(
                    "Your saved machines could not be opened ({error}). Changes will not be saved."
                ));
                PersistedState::default()
            }
        };

        let mut store = Self {
            path,
            secrets,
            persisted: Mutex::new(persisted),
            warning,
            can_save,
        };

        if let Err(error) = store.migrate_passwords() {
            store.warning = Some(format!(
                "Saved passwords could not be moved to the system keychain and are still stored in {}: {error}",
                store.path.display()
            ));
        }
        store
    }

    /// Versions before 0.1.1 kept passwords in the data file. The file is only
    /// rewritten once every password is safely in the credential store.
    fn migrate_passwords(&self) -> Result<(), String> {
        restrict_permissions(&self.path, 0o600);

        let mut persisted = self.persisted.lock().unwrap();
        if !persisted.profiles.iter().any(|p| p.get("password").is_some()) {
            return Ok(());
        }

        let mut migrated = persisted.clone();
        self.extract_passwords(&mut migrated)?;
        write_state(&self.path, &migrated)?;
        *persisted = migrated;
        Ok(())
    }

    fn get(&self) -> StateResponse {
        self.response(&self.persisted.lock().unwrap())
    }

    fn save(&self, mut payload: PersistedState) -> Result<StateResponse, String> {
        if !self.can_save {
            return Err("the existing data file could not be read, so it was left untouched".into());
        }

        let mut persisted = self.persisted.lock().unwrap();

        // If migration failed, the page never saw these passwords; carry them
        // over so that saving retries the move instead of dropping them.
        for profile in &mut payload.profiles {
            if profile.get("password").is_some() {
                continue;
            }
            let unmigrated = persisted
                .profiles
                .iter()
                .find(|old| old.get("id") == profile.get("id"))
                .and_then(|old| old.get("password"))
                .cloned();
            if let (Some(password), Some(fields)) = (unmigrated, profile.as_object_mut()) {
                fields.insert("password".into(), password);
            }
        }

        self.extract_passwords(&mut payload)?;
        write_state(&self.path, &payload)?;
        *persisted = payload;
        Ok(self.response(&persisted))
    }

    fn extract_passwords(&self, state: &mut PersistedState) -> Result<(), String> {
        for profile in &mut state.profiles {
            let Some(password) = profile.get("password") else {
                continue;
            };
            let password = password.as_str().ok_or("profile password is not text")?;
            let id = profile
                .get("id")
                .and_then(Value::as_str)
                .ok_or("profile has no id")?;
            self.secrets.set(id, password)?;
            if let Some(fields) = profile.as_object_mut() {
                fields.remove("password");
            }
        }
        Ok(())
    }

    fn profile_credentials(&self, profile_id: &str) -> Result<(String, String), String> {
        let profile = self
            .persisted
            .lock()
            .unwrap()
            .profiles
            .iter()
            .find(|p| p.get("id").and_then(Value::as_str) == Some(profile_id))
            .cloned()
            .ok_or("profile not found")?;
        let username = profile
            .get("username")
            .and_then(Value::as_str)
            .ok_or("profile has no username")?
            .to_string();
        // Only present when moving it to the credential store failed.
        let password = match profile.get("password").and_then(Value::as_str) {
            Some(password) => password.to_string(),
            None => self.secrets.get(profile_id)?,
        };
        Ok((username, password))
    }

    /// What the page is allowed to see: everything except passwords.
    fn response(&self, state: &PersistedState) -> StateResponse {
        let mut profiles = state.profiles.clone();
        for fields in profiles.iter_mut().filter_map(Value::as_object_mut) {
            fields.remove("password");
        }
        StateResponse {
            machines: state.machines.clone(),
            profiles,
            warning: self.warning.clone(),
        }
    }
}

fn back_up_damaged_file(path: &Path) -> Result<PathBuf, String> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_millis();
    let backup = path.with_file_name(format!("silo-data.damaged-{timestamp}.json"));
    fs::rename(path, &backup).map_err(|e| e.to_string())?;
    restrict_permissions(&backup, 0o600);
    Ok(backup)
}

fn write_state(path: &Path, payload: &PersistedState) -> Result<(), String> {
    let tmp_path = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(payload)
        .map_err(|e| format!("failed to encode state: {e}"))?;

    // A leftover temp file would keep its old permissions.
    let _ = fs::remove_file(&tmp_path);
    let mut file = private_file_options()
        .write(true)
        .create_new(true)
        .open(&tmp_path)
        .map_err(|e| format!("failed to create temp state file: {e}"))?;
    file.write_all(json.as_bytes())
        .and_then(|_| file.sync_all())
        .map_err(|e| format!("failed to write temp state file: {e}"))?;
    drop(file);

    fs::rename(&tmp_path, path).map_err(|e| format!("failed to replace state file: {e}"))
}

/// Open options for files that only the current user may read.
pub fn private_file_options() -> fs::OpenOptions {
    #[allow(unused_mut)]
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
}

#[cfg(unix)]
fn restrict_permissions(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode));
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path, _mode: u32) {}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

    #[derive(Clone, Default)]
    struct FakeSecrets {
        values: Arc<Mutex<HashMap<String, String>>>,
        broken: Arc<AtomicBool>,
    }

    impl SecretStore for FakeSecrets {
        fn set(&self, id: &str, password: &str) -> Result<(), String> {
            if self.broken.load(Ordering::SeqCst) {
                return Err("locked".into());
            }
            self.values.lock().unwrap().insert(id.into(), password.into());
            Ok(())
        }
        fn get(&self, id: &str) -> Result<String, String> {
            self.values.lock().unwrap().get(id).cloned().ok_or("missing".into())
        }
    }

    fn temp_file() -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "silo-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir.join("silo-data.json")
    }

    fn legacy_file() -> PathBuf {
        let path = temp_file();
        let data = json!({
            "machines": [{"id": "m1", "name": "box"}],
            "profiles": [{"id": "p1", "name": "me", "username": "root", "password": "hunter2"}],
        });
        fs::write(&path, data.to_string()).unwrap();
        path
    }

    #[test]
    fn migrates_plaintext_passwords() {
        let path = legacy_file();
        let store = StateStore::load(path.clone(), Box::new(FakeSecrets::default()));

        assert!(!fs::read_to_string(&path).unwrap().contains("hunter2"));
        assert!(store.get().warning.is_none());
        assert_eq!(store.get().machines.len(), 1);
        assert_eq!(
            store.profile_credentials("p1").unwrap(),
            ("root".to_string(), "hunter2".to_string())
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn failed_migration_keeps_passwords_usable_and_retries_on_save() {
        let path = legacy_file();
        let secrets = FakeSecrets::default();
        secrets.broken.store(true, Ordering::SeqCst);
        let store = StateStore::load(path.clone(), Box::new(secrets.clone()));

        let seen = store.get();
        assert!(seen.warning.is_some());
        assert!(seen.profiles[0].get("password").is_none());
        assert!(fs::read_to_string(&path).unwrap().contains("hunter2"));
        assert_eq!(store.profile_credentials("p1").unwrap().1, "hunter2");

        let payload = PersistedState { machines: seen.machines, profiles: seen.profiles };
        assert!(store.save(payload.clone()).is_err());
        assert!(fs::read_to_string(&path).unwrap().contains("hunter2"));

        secrets.broken.store(false, Ordering::SeqCst);
        store.save(payload).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("hunter2"));
        assert_eq!(store.profile_credentials("p1").unwrap().1, "hunter2");
    }

    #[test]
    fn new_profile_password_goes_only_to_the_secret_store() {
        let path = temp_file();
        let store = StateStore::load(path.clone(), Box::new(FakeSecrets::default()));
        let saved = store
            .save(PersistedState {
                machines: vec![],
                profiles: vec![json!({"id": "p2", "username": "u", "password": "s3cret"})],
            })
            .unwrap();

        assert!(saved.profiles[0].get("password").is_none());
        assert!(!fs::read_to_string(&path).unwrap().contains("s3cret"));
        assert_eq!(store.profile_credentials("p2").unwrap().1, "s3cret");
    }

    #[test]
    fn damaged_file_is_backed_up_before_saving() {
        let path = temp_file();
        fs::write(&path, "{\"machines\": [tru").unwrap();
        let store = StateStore::load(path.clone(), Box::new(FakeSecrets::default()));
        assert!(store.get().warning.unwrap().contains("damaged"));
        store.save(PersistedState::default()).unwrap();

        let backup = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.to_string_lossy().contains("damaged"))
            .unwrap();
        assert_eq!(fs::read_to_string(backup).unwrap(), "{\"machines\": [tru");
    }

    #[test]
    fn unreadable_file_is_never_overwritten() {
        let path = temp_file();
        fs::create_dir(&path).unwrap(); // reading a directory fails, but not with NotFound
        let store = StateStore::load(path.clone(), Box::new(FakeSecrets::default()));
        assert!(store.get().warning.is_some());
        assert!(store.save(PersistedState::default()).is_err());
        assert!(path.is_dir());
    }
}
