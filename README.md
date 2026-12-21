# Silo

A fast, light SSH client for macOS. Save your servers, open them in tabs, and get straight to a terminal.

![Main menu](docs/main-menu.jpg)

![Terminal](docs/terminal.jpg)

## Features

- Saved machines and reusable login profiles
- Multiple sessions in tabs
- Passwords kept in the macOS Keychain
- Server identity checks before you sign in
- Light and dark themes
- Customizable terminal font, cursor and scrollback

## Built with

[Tauri](https://tauri.app), Rust, plain JavaScript and [xterm.js](https://xtermjs.org).

## Run it yourself

With [Rust](https://rustup.rs) and the Xcode command line tools installed:

```bash
cargo install tauri-cli --version "^2" --locked
cargo tauri dev
```

Use `cargo tauri build` to make the app.
