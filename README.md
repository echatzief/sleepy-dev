# SleepyDev

A macOS desktop "dark factory": give it a repo and a prompt, and pi agents running in containers
plan, implement, review and fix the change. You approve the plan, review the diff, and approve the PR.

Stack: Tauri 2 (Rust backend) + SvelteKit/Svelte 5 (static SPA) + Docker (via `bollard`) + pi in RPC mode.

## Pipeline

```
Prepare → Planner → [you: approve / edit / feedback]
        → Implementer → validation → Reviewer pass 1..N (fresh container each, fixes what makes sense)
        → [you: approve / reject → implementer (default) or planner]
        → PR writer → [you: edit title/body, draft?] → push + open PR/MR
```

Plan, Review and Pull request can be turned off per run. Without a pull request, approving the changes pushes the branch only.

## Layout

| Path | Purpose |
|---|---|
| `src-tauri/src/types/` | Domain + IPC types, one file per domain (mirrored in `src/lib/types.ts`) |
| `src-tauri/src/commands/` | Tauri commands (UI contract) and the `AppState` logic behind them, one file per domain |
| `src-tauri/src/state/` | Managed app state, lazy Docker connection, data-dir paths |
| `src-tauri/src/pipeline/` | Run state machine, stage runners, review loop |
| `src-tauri/src/runtime/` | Docker, agent images, per-run egress proxy |
| `src-tauri/src/pi/` | pi RPC client, pi auth reuse |
| `src-tauri/src/git/` | Worktrees/clones/commits/diffs/push; GitHub & GitLab REST (incl. self-hosted) |
| `src-tauri/src/db/` | SQLite persistence (models, per-entity query services, SQL migrations) |
| `src-tauri/src/config/` | Repo-committed `.sleepy-dev/` config, Keychain secrets |
| `src-tauri/src/prompts/` | Built-in system prompts, task messages, prompt resolution |
| `src/` | Svelte UI |

App data: `~/Library/Application Support/sleepy-dev/` (`db.sqlite`, `runs/<id>/{workspace,artifacts,pi}`).

## Repo configuration (optional, committed in the target repo)

- `.sleepy-dev/config.toml` — `[validation] commands = [...]`, `[network] allow = [...]`
- `.sleepy-dev/prompts/<planner|implementer|reviewer|pr_writer>.md` — system prompt override

## Requirements

Docker Desktop, a pi login in `~/.pi/agent/auth.json`, Rust, Node ≥ 22, pnpm.

```sh
pnpm install
pnpm tauri dev
```
