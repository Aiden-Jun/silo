# Silo

A small SSH client for macOS, built with [Tauri](https://tauri.app). Save your servers, open them in tabs, and get a terminal.

![Main menu](docs/main-menu.jpg)

![Terminal](docs/terminal.jpg)

## Features

- Saved machines, with reusable login profiles
- Several sessions at once, in tabs
- Server identity checks, using your existing `~/.ssh/known_hosts`
- Passwords stored in the macOS Keychain
- Light, dark and system themes
- Terminal settings for font, cursor, scrollback and the Option key

Silo signs in with a username and password. SSH keys, the SSH agent and file transfer are not supported yet.

## Build

You need macOS, [Rust](https://rustup.rs), the Xcode command line tools (`xcode-select --install`) and the Tauri CLI:

```bash
cargo install tauri-cli --version "^2" --locked
```

Run it in development:

```bash
cargo tauri dev
```

Build the app and disk image, which land in `src-tauri/target/release/bundle/`:

```bash
cargo tauri build
```

There is no Node.js step. The interface is plain HTML, CSS and JavaScript.

Builds are ad-hoc signed and not notarized by Apple, so macOS may block a downloaded copy the first time you open it. If you trust the copy, allow it under System Settings > Privacy & Security.

## Test

From `src-tauri`:

```bash
cargo test
```

Some tests are skipped by default. One writes a temporary entry to your real keychain:

```bash
cargo test -- --ignored keychain
```

The others need the local SSH server in `src-tauri/tests/ssh_server.py`, which uses [Paramiko](https://www.paramiko.org). With it running:

```bash
SILO_TEST_SSH=127.0.0.1:8932 cargo test -- --ignored live_server
```

## Where data is stored

| What | Where |
| --- | --- |
| Machines and profiles, without passwords | `~/.silo/silo-data.json` |
| Server keys you have trusted | `~/.silo/known_hosts` |
| Profile passwords | macOS Keychain, under `com.aidenjun.silo` |

Version 0.1.0 kept passwords in `silo-data.json`. Newer versions move them to the Keychain the first time they start.

The first time you connect to a server, Silo shows its fingerprint and asks before sending your password. If a known server's key changes, Silo refuses to connect. When you expected the change, remove the old entry from `~/.silo/known_hosts` or `~/.ssh/known_hosts`.

## Project layout

- `static/`: the interface
- `static/vendor/`: [xterm.js](https://xtermjs.org) and its fit addon, both MIT licensed
- `src-tauri/src/ssh.rs`: connections and terminal sessions
- `src-tauri/src/known_hosts.rs`: server identity checks
- `src-tauri/src/state.rs`, `secrets.rs`: saved data and passwords
