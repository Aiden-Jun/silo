//! Host key checking against `~/.ssh/known_hosts` (read only) and Silo's own
//! `~/.silo/known_hosts`, where newly accepted keys are recorded.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use base64::{engine::general_purpose::STANDARD, Engine};
use ssh2::{CheckResult, KnownHostFileKind, Session};

use crate::state::private_file_options;

const DEFAULT_ALGORITHMS: [&str; 7] = [
    "ssh-ed25519",
    "ecdsa-sha2-nistp256",
    "ecdsa-sha2-nistp384",
    "ecdsa-sha2-nistp521",
    "rsa-sha2-512",
    "rsa-sha2-256",
    "ssh-rsa",
];

#[derive(Debug, PartialEq)]
pub enum Verdict {
    Trusted,
    Unknown,
    Changed,
    Revoked,
}

struct Entry {
    algorithm: String,
    key: Vec<u8>,
    revoked: bool,
}

pub struct KnownHosts {
    host_name: String,
    entries: Vec<Entry>,
    own_file: PathBuf,
}

impl KnownHosts {
    pub fn load(ssh_file: &Path, own_file: &Path, host: &str, port: u16) -> Result<Self, String> {
        let host_name = host_name(host, port);
        let mut entries = Vec::new();
        for path in [ssh_file, own_file] {
            match fs::read(path) {
                Ok(raw) => {
                    for line in String::from_utf8_lossy(&raw).lines() {
                        entries.extend(parse_line(line, &host_name)?);
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                // Carrying on would downgrade a changed key to a first connection.
                Err(error) => return Err(format!("failed to read {}: {error}", path.display())),
            }
        }
        Ok(Self {
            host_name,
            entries,
            own_file: own_file.to_path_buf(),
        })
    }

    /// Algorithms to request, already known ones first. Without this a server
    /// known by its RSA key would offer its Ed25519 key and look changed.
    pub fn preferred_algorithms(&self) -> Option<String> {
        let mut preferred: Vec<&str> = Vec::new();
        for entry in self.entries.iter().filter(|e| !e.revoked) {
            if entry.algorithm == "ssh-rsa" {
                preferred.extend(["rsa-sha2-512", "rsa-sha2-256", "ssh-rsa"]);
            } else if DEFAULT_ALGORITHMS.contains(&entry.algorithm.as_str()) {
                preferred.push(&entry.algorithm);
            }
        }
        if preferred.is_empty() {
            return None;
        }
        preferred.extend(DEFAULT_ALGORITHMS);
        let mut unique: Vec<&str> = Vec::new();
        for algorithm in preferred {
            if !unique.contains(&algorithm) {
                unique.push(algorithm);
            }
        }
        Some(unique.join(","))
    }

    pub fn check(&self, key: &[u8]) -> Verdict {
        if self.entries.iter().any(|e| e.revoked && e.key == key) {
            return Verdict::Revoked;
        }
        let mut active = self.entries.iter().filter(|e| !e.revoked).peekable();
        if active.peek().is_none() {
            return Verdict::Unknown;
        }
        if active.any(|e| e.key == key) {
            Verdict::Trusted
        } else {
            Verdict::Changed
        }
    }

    pub fn remember(&self, key: &[u8]) -> Result<(), String> {
        let algorithm = key_algorithm(key).ok_or("server sent a malformed host key")?;
        let line = format!("{} {algorithm} {}\n", self.host_name, STANDARD.encode(key));
        private_file_options()
            .create(true)
            .append(true)
            .open(&self.own_file)
            .and_then(|mut file| file.write_all(line.as_bytes()))
            .map_err(|e| format!("failed to save host key: {e}"))
    }
}

fn host_name(host: &str, port: u16) -> String {
    let host = host.to_lowercase();
    if port == 22 {
        host
    } else {
        format!("[{host}]:{port}")
    }
}

/// The key blob starts with its own length-prefixed algorithm name.
pub fn key_algorithm(key: &[u8]) -> Option<&str> {
    let length = u32::from_be_bytes(key.get(..4)?.try_into().ok()?) as usize;
    let name = std::str::from_utf8(key.get(4..4usize.checked_add(length)?)?).ok()?;
    let valid = |c: char| c.is_ascii_alphanumeric() || "-@.".contains(c);
    (!name.is_empty() && name.chars().all(valid)).then_some(name)
}

/// Returns the entry if the line applies to `host_name`.
fn parse_line(line: &str, host_name: &str) -> Result<Option<Entry>, String> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return Ok(None);
    }
    let (revoked, line) = match line.strip_prefix("@revoked") {
        Some(rest) => (true, rest.trim_start()),
        // Certificate authorities are not supported by libssh2.
        None if line.starts_with('@') => return Ok(None),
        None => (false, line),
    };

    let mut fields = line.split_whitespace();
    let (Some(hosts), Some(algorithm), Some(encoded)) =
        (fields.next(), fields.next(), fields.next())
    else {
        return Ok(None);
    };
    let Ok(key) = STANDARD.decode(encoded) else {
        return Ok(None);
    };
    if !line_matches(hosts, algorithm, encoded, &key, host_name)? {
        return Ok(None);
    }
    Ok(Some(Entry {
        algorithm: algorithm.to_string(),
        key,
        revoked,
    }))
}

/// libssh2 does the name matching, since names can be hashed. Checking the
/// line against its own key matches exactly when the line is for this host.
fn line_matches(
    hosts: &str,
    algorithm: &str,
    encoded: &str,
    key: &[u8],
    host_name: &str,
) -> Result<bool, String> {
    let session = Session::new().map_err(|e| format!("failed to create SSH session: {e}"))?;
    let mut line_hosts = session
        .known_hosts()
        .map_err(|e| format!("failed to read known hosts: {e}"))?;
    let line = format!("{hosts} {algorithm} {encoded}");
    if line_hosts.read_str(&line, KnownHostFileKind::OpenSSH).is_err() {
        return Ok(false);
    }
    Ok(matches!(line_hosts.check(host_name, key), CheckResult::Match))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn key(algorithm: &str, fill: u8) -> Vec<u8> {
        let mut key = (algorithm.len() as u32).to_be_bytes().to_vec();
        key.extend(algorithm.as_bytes());
        key.extend([0, 0, 0, 32]);
        key.extend([fill; 32]);
        key
    }

    fn files(ssh: &str) -> (PathBuf, PathBuf) {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "silo-hosts-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("ssh"), ssh).unwrap();
        (dir.join("ssh"), dir.join("own"))
    }

    fn line(hosts: &str, algorithm: &str, fill: u8) -> String {
        format!("{hosts} {algorithm} {}\n", STANDARD.encode(key(algorithm, fill)))
    }

    #[test]
    fn remembers_accepted_keys_per_port() {
        let (ssh, own) = files("");
        let hosts = KnownHosts::load(&ssh, &own, "Example.com", 2222).unwrap();
        let first = key("ssh-ed25519", 1);
        assert_eq!(hosts.check(&first), Verdict::Unknown);
        hosts.remember(&first).unwrap();

        let hosts = KnownHosts::load(&ssh, &own, "example.com", 2222).unwrap();
        assert_eq!(hosts.check(&first), Verdict::Trusted);
        assert_eq!(hosts.check(&key("ssh-ed25519", 2)), Verdict::Changed);

        let other_port = KnownHosts::load(&ssh, &own, "example.com", 22).unwrap();
        assert_eq!(other_port.check(&first), Verdict::Unknown);
    }

    #[test]
    fn reads_openssh_file_and_skips_unusable_lines() {
        let text = format!(
            "# comment\ngarbage\n@cert-authority * ssh-rsa AAAA\n{}{}",
            line("other", "ssh-ed25519", 9),
            line("alpha,10.0.0.5", "ssh-rsa", 3),
        );
        let (ssh, own) = files(&text);
        let hosts = KnownHosts::load(&ssh, &own, "10.0.0.5", 22).unwrap();
        assert_eq!(hosts.check(&key("ssh-rsa", 3)), Verdict::Trusted);
        assert_eq!(hosts.check(&key("ssh-rsa", 4)), Verdict::Changed);
        assert!(hosts.preferred_algorithms().unwrap().starts_with("rsa-sha2-512,"));
    }

    #[test]
    fn revoked_keys_are_refused() {
        let (ssh, own) = files(&format!("@revoked {}", line("alpha", "ssh-ed25519", 1)));
        let hosts = KnownHosts::load(&ssh, &own, "alpha", 22).unwrap();
        assert_eq!(hosts.check(&key("ssh-ed25519", 1)), Verdict::Revoked);
        assert_eq!(hosts.check(&key("ssh-ed25519", 2)), Verdict::Unknown);
    }

    /// Entry made with `ssh-keygen -H` for the name "hashed.example".
    #[test]
    fn matches_hashed_names() {
        let dir = files(&line("hashed.example", "ssh-ed25519", 5)).0;
        let status = std::process::Command::new("ssh-keygen")
            .args(["-H", "-f"])
            .arg(&dir)
            .output();
        let Ok(output) = status else { return };
        assert!(output.status.success());
        assert!(fs::read_to_string(&dir).unwrap().starts_with("|1|"));
        let own = dir.with_file_name("own");
        let hosts = KnownHosts::load(&dir, &own, "hashed.example", 22).unwrap();
        assert_eq!(hosts.check(&key("ssh-ed25519", 5)), Verdict::Trusted);
        let hosts = KnownHosts::load(&dir, &own, "else.example", 22).unwrap();
        assert_eq!(hosts.check(&key("ssh-ed25519", 5)), Verdict::Unknown);
    }
}
