# Spy Agent Playbook (MVP)

This document explains how to safely improve the `harvester-cli spy` matcher and inference logic without regressing trust.

## Scope

Current MVP targets:

- Linux + Hyprland focus tracking
- tmux enrichment for terminal workflows
- ticket inference (`ABC-123`) with sticky continuity
- mismatch detection against Harvest running timer + note content
- top-5 candidate suggestions
- custom popup GUI for mismatch actions (Wayland layer-shell when available, egui fallback)
- learning/event logs in local SQLite

No webhook/event ingestion endpoint is in MVP.

## Data contracts

### Runtime snapshot (`spy.runtime` state key)

`RuntimeSnapshot` serialized JSON includes:

- `observed_at`
- `paused_until`
- `stable_since`
- `stable_for_seconds`
- `sample`
  - `focus` (Hyprland active window)
  - optional `tmux`
  - `context_key` (normalized signature)
- `inference`
  - `ticket_key`
  - `source` (`direct:*`, `learned-pattern`, `sticky`, `none`)
  - `confidence`
  - optional Linear enrichment
- optional `mismatch`

### Spy events (`spy_events` table)

Event kinds currently emitted:

- `sample`
- `context_changed`
- `mismatch`

Payloads are JSON strings.

## Invariants

Agents should preserve these invariants:

1. **No mismatch before stability threshold**
   - never notify/flag until `stable_for_seconds >= stable_seconds`.
2. **No mismatch without ticket context**
   - if no ticket inference, do not nudge.
3. **Pause always wins**
   - if paused, mismatch checks are skipped.
4. **Cool-down respected**
   - notifications must honor `notify_cooldown_seconds`.
5. **Suggestions capped**
   - never return more than 5 candidates.
6. **Prompt keyboard contract**
   - ArrowUp/ArrowDown changes selection, Enter applies selected candidate, Escape dismisses.
7. **Apply closes prompt**
   - successful apply/start must close the popup.
8. **Explainability required**
   - each candidate should include reasons/factors.

## Replay workflow for safe improvements

Use recorded events and runtime snapshots to evaluate rule changes before rollout.

1. Export recent logs:

```bash
harvester-cli spy logs --tail 500 > /tmp/spy-events.log
```

2. Capture current runtime explanation:

```bash
harvester-cli spy explain > /tmp/spy-runtime.json
```

3. Implement matcher/inference change.
4. Re-run daemon in controlled session and compare:
   - false-positive rate (notifications where user disagrees)
   - ticket continuity across app switches (e.g. Linear -> kitty/tmux)
   - suggestion quality (correct project/task appears in top-5)

## Precision-first change policy

Prefer improving precision over recall in nudges:

- It is acceptable to miss some mismatches.
- It is not acceptable to spam incorrect nudges.

Before tightening rules, verify:

- no burst notifications
- no regression for terminal-heavy flow
- stable behavior when `qwk linear` is unavailable

## Troubleshooting commands

```bash
harvester-cli spy status
harvester-cli spy explain
harvester-cli spy matches
harvester-cli spy prompt   # opens custom popup GUI (Wayland layer-shell if available)
harvester-cli spy apply 1
harvester-cli spy logs --tail 100
harvester-cli spy pause 30m
harvester-cli spy resume
harvester-cli spy reset
```

## Safe rollback

If behavior regresses:

1. Pause immediately:

```bash
harvester-cli spy pause 2h
```

2. Revert rule change.
3. Resume when fixed:

```bash
harvester-cli spy resume
```
