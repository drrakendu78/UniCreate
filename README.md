<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="src-tauri/icons/logo avec text sans bg.png" />
    <source media="(prefers-color-scheme: light)" srcset="src-tauri/icons/logo avec text noir sans bg.png" />
    <img src="src-tauri/icons/logo avec text sans bg.png" alt="UniCreate" width="280" />
  </picture>
</p>

<p align="center">
  <strong>The modern WinGet manifest creator</strong>
</p>

<p align="center">
  Create, update, and submit <a href="https://github.com/microsoft/winget-pkgs">WinGet package manifests</a> with a beautiful GUI.<br/>
  No YAML editing. No CLI. Just a few clicks.
</p>

<p align="center">
  <a href="https://github.com/drrakendu78/UniCreate/releases/latest"><img src="https://img.shields.io/github/v/release/drrakendu78/UniCreate?style=flat-square&color=blue&sort=semver" alt="Latest Release" /></a>
  <a href="https://github.com/drrakendu78/UniCreate/blob/master/LICENSE"><img src="https://img.shields.io/github/license/drrakendu78/UniCreate?style=flat-square" alt="License" /></a>
  <a href="https://github.com/drrakendu78/UniCreate/releases"><img src="https://img.shields.io/github/downloads/drrakendu78/UniCreate/total?style=flat-square&color=green" alt="Downloads" /></a>
</p>

---

## Features

- **Smart Installer Analysis** - Paste a download URL or drag and drop a local file. UniCreate computes the SHA256 hash, detects installer type (EXE, MSI, MSIX, Inno, NSIS, WiX...) and architecture automatically. A URL that always leads to the latest version is replaced by the one of the current version, so that the hash stays valid.
- **GitHub Metadata Fetch** - Detects GitHub URLs and auto-fills package description, license, homepage, tags, and release notes from the repository API.
- **Update Existing Packages** - Search any existing WinGet package by identifier, or by the URL of its repository, its manifest or its pull request. All metadata is loaded automatically, then just add the new installer URL.
- **Multi-Language Interface** - English, French, Japanese, Simplified and Traditional Chinese. Follows the Windows display language, or the one chosen in Settings.
- **Multi-Locale Support** - Add translations for package descriptions in multiple languages (en-US, fr-FR, de-DE, etc.) with dedicated locale manifests.
- **Live YAML Preview** - Review generated manifests (version, installer, and locale files) before submitting. Copy to clipboard or save to disk.
- **One-Click GitHub Submit** - Sign in with GitHub via OAuth Device Flow and submit your manifest PR to `microsoft/winget-pkgs` directly from the app.
- **Checklist Before Submitting** - The manifest has to pass `winget validate`, and UniCreate looks for other open pull requests for the same version. The PR contains the completed checklist of winget-pkgs.
- **Secure Token Storage** - Optionally store your session in the OS keychain (Windows Credential Manager) for seamless re-authentication.
- **Submission History** - Track your past submissions with direct links to pull requests.
- **MSIX Signature Extraction** - Automatically extracts `SignatureSha256` from MSIX packages for proper manifest generation.
- **Recover PRs from GitHub** - Restore UniCreate-created PR history even after reinstalling the app.
- **Live PR Status Badges** - See `Open`, `Merged`, `Closed`, and `Attention` states directly in Recent Submissions.
- **In-App Update Prompt (Windows)** - Check new releases from GitHub API and update directly from the app.
- **Silent Windows Update Flow** - The `Update` action downloads and installs silently, without a window, then relaunches UniCreate automatically.
- **Stronger Session Security** - Ephemeral session auto-lock, shared auth state across steps, and explicit disconnect controls.
- **Improved YAML Defaults** - Automatic `$schema` headers. Scope and silent, no-restart arguments are read from the installer, shown on its card and can be edited.
- **Draft Resume on Home** - Returning to Home no longer wipes a valid draft when starting a new package flow.

## What's New in v1.0.0

- Added full PR recovery workflow from GitHub search (`Recover PRs`) with deduped local merge.
- Added Home auth modal for Device Flow and synchronized auth session between Home and Submit.
- Added live PR polling and status badges in `Recent Submissions`.
- Added in-app update checker and Windows silent updater flow.
- Improved WinGet YAML generation consistency (`$schema` + schema version alignment).
- Improved light mode readability for YAML review.

## Installation

### Via WinGet (recommended)

```bash
winget install Drrakendu78.UniCreate
```

### Manual Download

Download the latest installer from the [Releases](https://github.com/drrakendu78/UniCreate/releases/latest) page.

## Quick Start

1. **Launch UniCreate** and choose "New Manifest" or "Update Existing"
2. **Add an installer** - Paste the download URL and click "Analyze and Add"
3. **Fill metadata** - Package name, publisher, description (auto-filled from GitHub if applicable)
4. **Review** the generated YAML files
5. **Submit** - Sign in with GitHub, complete the checklist and submit your PR

## Demo

<p align="center">
  <video src="https://github.com/drrakendu78/UniCreate/raw/master/docs/video.mp4" width="820" controls></video>
</p>

## Tech Stack

| Component | Technology |
|-----------|-----------|
| Framework | [Tauri 3](https://v2.tauri.app/) (alpha) |
| Web engine | Embedded Chromium ([CEF](https://github.com/chromiumembedded/cef)), WebView2 is not needed |
| Frontend | React 18 + TypeScript |
| Styling | Tailwind CSS |
| Backend | Rust |
| State | Zustand (persisted) |
| Auth | GitHub OAuth Device Flow |
| Storage | OS Keychain (keyring) |

## Building from Source

### Prerequisites

- [Node.js](https://nodejs.org/) (v18+)
- [Rust](https://www.rust-lang.org/tools/install) (stable)
- [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/)
- [CMake](https://cmake.org/) and [Ninja](https://ninja-build.org/) on the `PATH`, to build the CEF runtime

### Steps

```bash
# Clone the repository
git clone https://github.com/drrakendu78/UniCreate.git
cd UniCreate

# Install dependencies
npm install

# Run in development
npm run tauri dev

# Build for production: the updater first, it is bundled with the app
cargo build --release --manifest-path updater/Cargo.toml
npm run tauri build
```

## Contributing

Contributions are welcome. Feel free to open an issue or submit a pull request.

## License

This project is licensed under the [MIT License](LICENSE).

---

<p align="center">
  Made with Rust and React by <a href="https://github.com/drrakendu78">Drrakendu78</a>
</p>
