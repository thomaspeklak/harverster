# Changelog

## [v0.1.0] — 2026-04-21

### Features
- feat(harvester): add history tab and staged timer actions (a927e8e)
- Single-instance toggle + recency-weighted combo ranking (771f726)
- Center window on active monitor; swap wgpu for glow backend (bc56a54)
- Add optional note field to timer prompt (Ctrl+N) (harvester-kte) (8aa3aa1)
- Add spy agent popup workflow with Wayland frontend and shared prompt core (e0cd53b)
- Add comprehensive README, MIT license, and logo assets (cadec40)
- Add resume-last CLI command for previous task (d316797)
- Add TOML user theme config and CLI setup command (29c771c)
- Include all active assignments in autocomplete, not just used ones (633f0e4)
- Initial commit: Harvest time tracking launcher (4823495)

### Bug Fixes
- patch window height (123126c)
- Fix all clippy warnings (0951818)
- Run timer HTTP calls in background threads (harvester-guy) (f27a854)
- Migrate datetime handling to chrono types (harvester-4d5) (770ec8c)
- Fix UTF-8 slicing panics and harden AppleScript escaping (harvester-3ng, harvester-txq) (8055621)
- Robust Linear path detection via qwk --format json (harvester-ybe) (9785267)
- Add transaction-safety recovery in service layer (harvester-itd) (5c2f660)
- Fix egui 0.34 breaking changes (971b272)
- Defer API sync to background thread and fix tasks schema (80c0584)
- Filter autocomplete to current project assignments only (55539b8)
- Fix data sync, elapsed timer, and secret-tool credential storage (fec978a)

### Chores / Other
- style: format codebase and verify clippy clean (9ef3422)
- chore(release): add tag-driven binary release workflow (ea1d3c9)
- Sync beads: close refactoring issues (3ng, ybe, txq, itd, 4d5, guy) (fc22768)
- Ignore Claude agent worktrees (9a31db0)
- Consolidate spy-notify binaries and refactor spy/db modules (734bd51)
- Add .beads/.br_recovery/ to .gitignore (9fa40cc)
- Upgrade reqwest to 0.13.2, apply transitive patch bumps (c2398a4)
- Upgrade reqwest 0.12 → 0.13 (7152f4c)
- Upgrade rusqlite 0.35 → 0.39 (no code changes needed) (e233982)
- Upgrade toml 0.8 → 1.1 (no code changes needed) (99fb512)
- cargo update: bump transitive windows-sys deps to latest patch versions (78f2e27)
- Extract GTK widget builders and add typed SpyActionError (598535e)
- Split harvester GUI binary into submodules, move timer logging to service (67e5f80)
- Split user_config.rs into types and parsing sub-modules (harvester-1o1) (d5f66e3)
- Split db.rs into focused sub-modules (harvester-3m3) (2ffab08)
- Add 9 refactoring/hygiene beads from second codebase audit (999be5e)
- Simplify: fix all 17 refactoring tickets from audit (4a13414)
- Refactor: extract service layer, format utils, and API improvements (c866942)
