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
  - [10) Spy daemon (Linux/Hyprland MVP)](#10-spy-daemon-linuxhyprland-mvp)
  - [11) Troubleshooting](#11-troubleshooting)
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
- 🧰 **CLI utility** for status checks, syncing, starting/stopping timers, resume-last, and spy controls.
- 🕵️ **Spy daemon (Linux/Hyprland MVP)**:
  - observes active context (Hyprland + tmux enrichment)
  - infers current ticket with sticky continuity across app switches
  - checks Harvest timer note alignment after stable context window
  - stores learning logs and suggests top-5 candidate project/task matches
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

Optional for spy ticket enrichment:

- `qwk` CLI with Linear auth configured (`qwk linear auth`)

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

#### `spy ...`
Spy daemon and diagnostics commands.

```bash
harvester-cli spy daemon
harvester-cli spy status
harvester-cli spy pause 30m
harvester-cli spy resume
harvester-cli spy matches
harvester-cli spy explain
harvester-cli spy logs --tail 100
harvester-cli spy fix-note
harvester-cli spy apply 1
harvester-cli spy prompt
harvester-cli spy notify-test
harvester-cli spy reset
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

[spy]
enabled = true
poll_seconds = 2
stable_seconds = 120
sticky_minutes = 10
notify_cooldown_seconds = 300
linear_cache_ttl_hours = 24
sync_seconds = 60
notification_mode = "prompt" # prompt | passive | both | off
popup_position = "bottom-right" # bottom-right | bottom-left | top-right | top-left
popup_margin_px = 24
popup_slide_ms = 220
# ignored_apps = ["slack", "discord"]

# optional explicit Linear->Harvest mapping when names differ
# [spy.linear_project_map]
# "Platform Productivity" = "INT-PROD"
# "Linear Infra" = "Internal Tooling"
```

Notes:

- `accent` is optional (auto-derived if omitted)
- colors must be `#RRGGBB`
- invalid values are rejected and defaults are used/fallback applies
- `notification_mode` controls mismatch UX:
  - `prompt` (default): open custom actionable popup
  - `passive`: desktop notification only
  - `both`: notification + popup
  - `off`: no user-facing nudge
- `popup_position` controls where popup appears (default bottom-right)
- `popup_slide_ms` controls slide-in duration from screen edge
- Wayland-native popup backend (`harvester-spy-notify-wayland`) is built with
  `--features wayland-layer-shell` and preferred automatically on Wayland sessions.
  If unavailable, launcher falls back to the egui popup binary.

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

### 10) Spy daemon (Linux/Hyprland MVP)

The spy daemon is intended for Linux/Hyprland workflows where you want a light background checker for timer correctness.

#### What it does

- polls the active Hyprland window
- enriches context with tmux metadata when in terminal apps
- extracts ticket keys like `ABC-123`
- enriches ticket context via `qwk linear fetch <TICKET>` (when available)
- keeps ticket continuity (sticky) when switching apps (e.g. Linear ↔ kitty/tmux)
- after stable context duration, checks whether Harvest timer/note is aligned
- stores event logs and latest inference snapshot in SQLite
- by default (`notification_mode = "prompt"`), mismatch nudges open a custom popup GUI
- popup shows up to 5 entries, supports arrow-key selection + Enter apply, and closes on successful timer start/apply
- typing search replaces the list with full-combo fuzzy results (same ranking behavior as the main GUI)
- selected project/task choices are learned for the active context
- can open the same popup manually via `spy prompt`

#### Key commands

```bash
harvester-cli spy daemon
harvester-cli spy status
harvester-cli spy matches
harvester-cli spy explain
harvester-cli spy prompt  # open custom popup GUI now
harvester-cli spy apply 1 # apply first suggested candidate
harvester-cli spy reset   # clears spy events/state/learning cache
```

#### Pause/resume (for Hyprland bindings)

```bash
harvester-cli spy pause 30m
harvester-cli spy resume
```

Example Hyprland bindings:

```ini
bind = SUPER, P, exec, harvester-cli spy pause 30m
bind = SUPER SHIFT, P, exec, harvester-cli spy resume
bind = SUPER, M, exec, harvester-cli spy matches
bind = SUPER, N, exec, harvester-cli spy fix-note
```

Agent hardening guide: [`docs/spy-agent-playbook.md`](docs/spy-agent-playbook.md)

---

### 11) Troubleshooting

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

Build Wayland layer-shell popup backend (optional):

```bash
cargo build --features wayland-layer-shell --bin harvester-spy-notify-wayland
```

Requires system packages for GTK4 + gtk4-layer-shell (via pkg-config).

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
  spy/
    actions.rs      shared spy action/apply helpers
    daemon.rs       spy main loop
    hyprland.rs     Hyprland active window collector
    tmux.rs         tmux metadata collector
    inference.rs    ticket extraction + continuity
    matcher.rs      top-5 candidate scoring
    launcher.rs     launcher for custom popup binary
    linear.rs       qwk Linear enrichment/cache
    notifier.rs     passive desktop notifications
    pause.rs        pause/resume helpers
    prompt_core.rs  shared prompt state/search/action core
    types.rs        shared spy structs/state keys
  bin/
    harvester.rs                    GUI app entrypoint (egui)
    harvester_cli.rs                CLI entrypoint
    harvester_spy_notify.rs         egui popup frontend (fallback)
    harvester_spy_notify_wayland.rs Wayland layer-shell popup frontend (feature-gated)
assets/
  Inter-Regular.ttf
  LICENSE-Inter.txt
docs/
  spy-agent-playbook.md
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
