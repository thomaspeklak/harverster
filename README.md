# Harvester

<p align="center">
  <img src="assets/harvester.webp" alt="Harvester logo" width="360" />
</p>

A fast, keyboard-first desktop + CLI companion for [Harvest](https://www.getharvest.com/) time tracking.

Harvester keeps a local cache of your project assignments and recent entries, so you can start/stop timers quickly with fuzzy search and minimal context switching.

## Table of Contents

- [Features](#features)
- [Installation](#installation)
- [Quick Start](#quick-start)
- [User Documentation](#user-documentation)
  - [1) Authentication and credentials](#1-authentication-and-credentials)
  - [2) First sync](#2-first-sync)
  - [3) Launching the desktop app](#3-launching-the-desktop-app)
  - [4) Keyboard controls (GUI)](#4-keyboard-controls-gui)
  - [5) CLI command reference](#5-cli-command-reference)
  - [6) Resume-last behavior](#6-resume-last-behavior)
  - [7) Theme customization](#7-theme-customization)
  - [8) Where data is stored](#8-where-data-is-stored)
  - [9) Environment variables](#9-environment-variables)
  - [10) Troubleshooting](#10-troubleshooting)
- [Development](#development)
- [Project Layout](#project-layout)
- [Contributing](#contributing)
- [License](#license)

## Features

- ⚡ **Keyboard-first flow**: fuzzy search and start/stop timers without mouse-heavy navigation.
- 🧠 **Smart ranking**: results are ranked by fuzzy score + usage frequency.
- 🖥️ **Desktop app (egui/eframe)**:
  - transparent, always-on-top command palette style window
  - running timer row with live elapsed time
  - "today" timeline with total hours
- 🧰 **CLI utility** for status checks, syncing, starting/stopping timers, and resume-last.
- 💾 **Local SQLite cache** for project/task assignments and recent entries.
- 🔐 **Credentials support**:
  - environment variables
  - Linux secret service (`secret-tool`)
  - macOS Keychain (`security`)
- 🎨 **Theme overrides** via user config (`foreground`, `background`, `accent`, `opacity`).

## Installation

### Prerequisites

- Rust toolchain (stable, edition 2024 compatible)
- A Harvest Personal Access Token (PAT)
- Your Harvest Account ID

Optional but recommended for credential storage:

- **Linux**: `secret-tool` (from `libsecret` / `libsecret-tools` package)
- **macOS**: built-in `security` CLI

### Build from source

```bash
git clone <your-fork-or-repo-url>
cd harvester
cargo build --release
```

### Install binaries locally

```bash
cargo install --path .
```

This installs:

- `harvester` (GUI app)
- `harvester-cli` (CLI)

## Quick Start

1. **Configure credentials**:
   ```bash
   harvester-cli setup
   ```
2. **Pull project assignments + recent entries**:
   ```bash
   harvester-cli sync
   ```
3. **Launch GUI**:
   ```bash
   harvester
   ```
4. Type a query, press `Enter` to start a timer.

---

## User Documentation

### 1) Authentication and credentials

Harvester needs two values:

- `HARVEST_PAT`
- `HARVEST_ACCOUNT_ID`

You can provide them in either of these ways:

#### Option A: Interactive setup (recommended)

```bash
harvester-cli setup
```

What it does:

1. Prompts for PAT + Account ID
2. Verifies credentials with `GET /users/me`
3. Stores them in OS secret storage

#### Option B: Environment variables

```bash
export HARVEST_PAT="..."
export HARVEST_ACCOUNT_ID="..."
```

Environment variables are checked first and override stored secrets.

---

### 2) First sync

Before searching tasks, sync local data:

```bash
harvester-cli sync
```

This pulls:

- your active project assignments/tasks
- recent time entries (last ~30 days)

Harvester uses this local cache to make search and startup fast.

---

### 3) Launching the desktop app

Run:

```bash
harvester
```

On launch, Harvester:

- opens the local SQLite DB
- loads cached assignments + today’s entries immediately
- performs background sync with Harvest
- periodically refreshes today’s entries

If there is an active timer, you’ll see it at the top with a live elapsed clock.

---

### 4) Keyboard controls (GUI)

| Key | Action |
| --- | --- |
| `↑` / `↓` | Move selection in search results |
| `Enter` | Start selected timer |
| `Shift+Enter` | Start selected timer and close window |
| `Tab` | Stop currently running timer |
| `Esc` | Close window |

Search is fuzzy and token-based, matching against:

- project code
- project name
- client name
- task name

Examples:

- `acme design`
- `ops meeting`
- `mobile bugfix`

---

### 5) CLI command reference

```bash
harvester-cli <command>
```

#### `status`
Show current running timer.

```bash
harvester-cli status
```

#### `today`
Show today’s entries + total.

```bash
harvester-cli today
```

#### `start <query>`
Start timer from fuzzy query.

```bash
harvester-cli start "acme feature"
```

#### `stop`
Stop the running timer.

```bash
harvester-cli stop
```

#### `resume-last`
Resume your most recent prior task.

```bash
harvester-cli resume-last
```

#### `sync`
Refresh assignments and entries from Harvest.

```bash
harvester-cli sync
```

#### `setup`
Interactive credential setup + verification.

```bash
harvester-cli setup
```

#### `config init`
Create default theme config file.

```bash
harvester-cli config init
```

#### `config path`
Print config file path.

```bash
harvester-cli config path
```

---

### 6) Resume-last behavior

`resume-last` chooses:

- most recent entry if nothing is running
- the most recent *different* entry if one is currently running

After resuming, Harvester prints the task and may show a local notification:

- Linux: `notify-send`
- macOS: `osascript`

---

### 7) Theme customization

Initialize config file:

```bash
harvester-cli config init
```

Edit the file shown by:

```bash
harvester-cli config path
```

Example:

```toml
[theme]
foreground = "#E4E4E8"
background = "#1A1A1E"
accent = "#7C3AED"   # optional
opacity = 0.95        # 0.0..1.0
```

Notes:

- `accent` is optional (auto-derived if omitted)
- colors must be `#RRGGBB`
- invalid values are rejected and defaults are used/fallback applies

Restart the app after changing theme settings.

---

### 8) Where data is stored

Harvester uses OS-standard directories via the `dirs` crate.

Typical paths:

- **Database** (`harvester.db`):
  - Linux: `~/.local/share/harvester/harvester.db`
  - macOS: `~/Library/Application Support/harvester/harvester.db`
- **Config** (`config.toml`):
  - Linux: `~/.config/harvester/config.toml`
  - macOS: `~/Library/Application Support/harvester/config.toml`

Credentials are stored in your OS keychain/secret service when using `setup`.

---

### 9) Environment variables

If set, these are used directly:

- `HARVEST_PAT`
- `HARVEST_ACCOUNT_ID`

This is useful for:

- CI or ephemeral environments
- shells where you don’t want keychain integration
- troubleshooting credential lookup issues

---

### 10) Troubleshooting

#### "credentials not found"

- Run `harvester-cli setup`, or
- export `HARVEST_PAT` and `HARVEST_ACCOUNT_ID`

#### Linux secret storage not working

Install `secret-tool` and retry setup.

#### No search results

- Run `harvester-cli sync`
- Confirm your Harvest account has project/task assignments

#### Timer stop/start mismatch

Run:

```bash
harvester-cli sync
```

to reconcile local cache with server state.

#### API 401/403 errors

- verify PAT validity
- verify Account ID
- confirm PAT has appropriate Harvest permissions

---

## Development

### Build

```bash
cargo build
```

### Run GUI

```bash
cargo run --bin harvester
```

### Run CLI

```bash
cargo run --bin harvester-cli -- help
```

### Test

```bash
cargo test
```

## Project Layout

```text
src/
  api.rs            Harvest API client
  credentials.rs    env/keychain credential loading + storage
  db.rs             SQLite schema, migrations, queries
  fuzzy.rs          fuzzy scoring + ranking
  models.rs         core data models
  palette.rs        theme and color derivation
  user_config.rs    user config parsing/validation
  bin/
    harvester.rs    GUI app entrypoint (egui)
    harvester_cli.rs CLI entrypoint
assets/
  Inter-Regular.ttf
  LICENSE-Inter.txt
```

## Contributing

Contributions are welcome.

If you open a PR, please include:

- a clear summary of behavior changes
- screenshots/video for UI changes (if relevant)
- test coverage or rationale when tests are not practical

## License

This project is licensed under the MIT License. See [LICENSE](./LICENSE).

Third-party asset note:

- `assets/Inter-Regular.ttf` is covered by its own license in `assets/LICENSE-Inter.txt`.
