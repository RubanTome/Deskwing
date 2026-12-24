# Deskwing

**Turn an iPad into a second touch screen for your Windows PC, with nothing but its USB cable.**

[![Latest release](https://img.shields.io/github/v/release/RubanTome/Deskwing?color=1d4ed8)](https://github.com/RubanTome/Deskwing/releases/latest) [![Rust](https://github.com/RubanTome/Deskwing/actions/workflows/rust.yml/badge.svg?branch=main)](https://github.com/RubanTome/Deskwing/actions/workflows/rust.yml) [![License: MIT](https://img.shields.io/badge/license-MIT-fb923c)](LICENSE)

![The Deskwing window on Windows, with an iPad connected](docs/images/windows-app.png)

**[Download](https://github.com/RubanTome/Deskwing/releases/latest)** · **[Installation guide](docs/installation.md)** · **[Protocol](docs/protocol.md)**

## Features

- **A real monitor.** Windows sees the iPad as a second screen: extend, duplicate, or use it alone with <kbd>Win</kbd> + <kbd>P</kbd>, and arrange it in the display settings.
- **Touch.** Up to ten fingers, sent to Windows as real touch input.
- **Fast.** Hardware H.264 encoding, up to 60 frames per second. When the iPad falls behind, frames are skipped rather than queued.
- **Cable only.** The picture goes through USB. No Wi-Fi, no account, no server.
- **Updates in one place.** Both apps find new versions on GitHub and offer to install them.
- **Liquid glass look**, in light and dark.

Deskwing is young and moves fast. Its interface is in French for now.

## How it works

```text
         Windows PC (Rust)                               iPad (Swift)
 screen capture → H.264 encoding  ──── USB cable ───►  decoding → display
      Windows touch input         ◄─── USB cable ────  fingers
```

iPadOS cannot show the screen of a Windows PC by itself, so there is an app on each side. They talk through the USB service Apple provides for Windows. While the iPad is connected, [Parsec's virtual display driver](https://github.com/nomi-san/parsec-vdd) adds the monitor that Deskwing streams.

## Requirements

- Windows 10 (21H2 or later) or Windows 11, 64-bit, with a GPU that encodes H.264
- An iPad with iPadOS 16 or later, and its USB cable
- iTunes, for Apple's USB service
- [Sideloadly](https://sideloadly.io) and an Apple ID, to install the iPad app, which is not on the App Store

The [installation guide](docs/installation.md) goes through every step.

## Repository layout

| Folder | Content |
| --- | --- |
| `crates/deskwing-protocol` | Messages exchanged between the PC and the iPad |
| `crates/deskwing-host` | Windows program: the `deskwing` app and its command-line version, `deskwing-cli` |
| `ios` | iPad app, built by GitHub Actions |
| `installer` | Windows installer: the app and the virtual display driver |

## Development

You need [Rust](https://rustup.rs) and the Visual Studio Build Tools.

```powershell
cargo test
```

The encoder tests need a GPU: `cargo test -- --include-ignored`. The `fake_ipad` example stands in for the iPad: start it, then run the app with `DESKWING_CONNECT=127.0.0.1:7891`. A development build can run next to the installed app.

`installer/build.ps1` builds `Deskwing-Setup.exe` with [Inno Setup 6](https://jrsoftware.org/isdl.php).

### Publishing a version

Update `docs/release-notes.md` and the version in `Cargo.toml` and `ios/project.yml`, then push a tag on `main`: `git tag v0.3.0`, `git push origin v0.3.0`. GitHub Actions builds and publishes both apps, and the installed ones offer the update.

### Conventions

- Everything on GitHub is in English.
- One branch per feature, merged into `main` with a pull request.
- Branches: `feat/…`, `fix/…`, `docs/…`, `ci/…`, `refactor/…`
- Commits: [Conventional Commits](https://www.conventionalcommits.org/), such as `feat(host): add touch injection`.

## License

[MIT](LICENSE)
