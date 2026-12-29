<div align="center">

# Silo

**A macOS SSH client that saves your servers and opens them in tabs.**

![Platform: macOS](https://img.shields.io/badge/platform-macOS-lightgrey)
![Rust 1.88+](https://img.shields.io/badge/rust-1.88%2B-orange)
![Tauri 2](https://img.shields.io/badge/tauri-2-blue)

[Install](#install) · [Usage](#usage) · [Configuration](#configuration) · [Security](#security) · [Development](#development)

</div>

![Silo's main menu with four saved machines](docs/main-menu.jpg)

Silo stores each server as a machine and each username and password as a profile that any machine can use. When you open a machine, Silo checks the server's identity, signs in, and starts a shell in a new tab.

- Save machines by name, host, and port.
- Reuse one profile across several machines.
- Open multiple sessions in tabs.
- Store profile passwords in the macOS Keychain.
- Verify server keys against your existing `~/.ssh/known_hosts`.

## Install

```bash
git clone https://github.com/Aiden-Jun/silo.git && cd silo && cargo install tauri-cli --version "^2" --locked && cargo tauri build --bundles app
```

This builds Silo from source. It requires [Rust](https://rustup.rs) 1.88 or later and the Xcode command line tools (`xcode-select --install`).

Then copy the app to your Applications folder:

```bash
cp -R src-tauri/target/release/bundle/macos/Silo.app /Applications/
```

## Usage

Create a machine, then click it to connect. Silo asks for a username and password unless the machine has a default profile.

| Control | Description |
| --- | --- |
| **Create Machine** | Save a server's name, IP address or hostname, and port (default `22`). |
| **Create Profile** | Save a username and password for reuse. |
| **...** on a machine | Choose its default profile or delete the machine. |
| **+** | Open another main menu tab. |
| **Settings** | Change the theme, terminal, and session settings. |

Silo supports password sign-in only. It does not support SSH keys or `ssh-agent`.

Closing a connected tab or quitting Silo ends the session and can stop anything running in it. Use `tmux` or `screen` on the server for long jobs.

## Configuration

Change these in **Settings**. Terminal changes apply to open sessions when you return to their tab.

| Setting | Default | Description |
| --- | --- | --- |
| Theme | Light | Use Light, Dark, or System. |
| Font | Default | Use the default monospace font, SF Mono, Menlo, Monaco, or Courier New. |
| Font size | 14 | Set the terminal text size, from 10 to 24. |
| Cursor | Block | Use a Block, Bar, or Underline cursor. |
| Blinking cursor | On | Blink the terminal cursor. |
| Scrollback | 5,000 lines | Keep 1,000, 5,000, 10,000, or 50,000 lines of output. |
| Use Option as Meta key | Off | Send Option shortcuts to the shell instead of typing special characters. |
| Ask before closing a connected tab | Off | Confirm before a tab closes. This does not cover quitting Silo. |

## Security

> [!WARNING]
> On a first connection, compare the fingerprint with one from the server's owner before you select **Trust and Connect**. If you trust the wrong server, Silo sends it your password.

- If Silo reports that a server's identity has changed, confirm the new key with the server's owner before removing the old entry. The connection may be intercepted.
- To erase a saved password, delete its `com.aidenjun.silo` item in Keychain Access. Silo cannot delete profiles, and deleting a machine leaves its profile in place.
- Keep `~/.silo` private. It holds hostnames, usernames, and trusted server keys in plain text.

## Development

Silo is built with [Tauri](https://tauri.app), Rust, plain JavaScript, and [xterm.js](https://xtermjs.org). Run these from the repository root:

| Command | Description |
| --- | --- |
| `cargo tauri dev` | Run the app in development mode. |
| `cargo tauri build` | Build the app and a DMG installer. |
| `cargo test --manifest-path src-tauri/Cargo.toml` | Run the Rust tests. |
