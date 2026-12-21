//! Profile passwords live in the OS credential store, never in Silo's data file.

const SERVICE: &str = "com.aidenjun.silo";

pub trait SecretStore: Send + Sync {
    fn set(&self, profile_id: &str, password: &str) -> Result<(), String>;
    fn get(&self, profile_id: &str) -> Result<String, String>;
}

pub struct OsSecretStore;

impl OsSecretStore {
    fn entry(profile_id: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(SERVICE, profile_id)
            .map_err(|e| format!("failed to open the system keychain: {e}"))
    }
}

impl SecretStore for OsSecretStore {
    fn set(&self, profile_id: &str, password: &str) -> Result<(), String> {
        Self::entry(profile_id)?
            .set_password(password)
            .map_err(|e| format!("failed to save password to the system keychain: {e}"))
    }

    fn get(&self, profile_id: &str) -> Result<String, String> {
        Self::entry(profile_id)?
            .get_password()
            .map_err(|e| format!("failed to read password from the system keychain: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Touches the real keychain: cargo test -- --ignored keychain
    #[test]
    #[ignore]
    fn keychain_round_trip() {
        let id = format!("silo-selftest-{}", std::process::id());
        OsSecretStore.set(&id, "pässword").unwrap();
        let read_back = OsSecretStore.get(&id);
        OsSecretStore::entry(&id)
            .unwrap()
            .delete_credential()
            .unwrap();
        assert_eq!(read_back.unwrap(), "pässword");
        assert!(OsSecretStore.get(&id).is_err());
    }
}
