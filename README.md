# jobless-developer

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

## Layout

| Path | Purpose |
|---|---|
| `src-tauri/src/types.rs` | Domain + IPC types (mirrored in `src/lib/types.ts`) |
| `src-tauri/src/commands.rs` | Tauri commands (UI contract) |
| `src-tauri/src/pipeline/` | Run state machine, stage runners, review loop |
| `src-tauri/src/runtime/` | Docker, agent images, per-run egress proxy, pi RPC client, pi auth reuse |
| `src-tauri/src/git.rs`, `githost.rs` | Worktrees/clones/commits/diffs/push; GitHub & GitLab REST (incl. self-hosted) |
| `src-tauri/src/db.rs` | SQLite persistence |
| `src-tauri/src/prompts/` | Built-in system prompts, task messages, prompt resolution |
| `src/` | Svelte UI |

App data: `~/Library/Application Support/jobless-developer/` (`db.sqlite`, `runs/<id>/{workspace,artifacts,pi}`).

## Repo configuration (optional, committed in the target repo)

- `.jobless-developer/config.toml` — `[validation] commands = [...]`, `[network] allow = [...]`
- `.jobless-developer/prompts/<planner|implementer|reviewer|pr_writer>.md` — system prompt override

## Requirements

Docker Desktop, a pi login in `~/.pi/agent/auth.json`, Rust, Node ≥ 22, pnpm.

```sh
pnpm install
pnpm tauri dev
```
