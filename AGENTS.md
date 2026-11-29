# AGENTS.md

Guidance for AI agents working in this repo. Read this before making changes.

## What this is

**SleepyDev** — a "dark factory" desktop app for macOS, Windows and Linux. Give it a repo and a prompt;
pi agents in Docker containers plan → implement → review → fix → open a PR. The user approves
the plan, reviews the diff, and approves the PR.

**Stack:** Tauri 2 (Rust backend) + SvelteKit / Svelte 5 (static SPA) + Docker (via `bollard`) + pi in RPC mode.

## Architecture

The pipeline is the core:

```
Prepare → Planner → [user: approve / edit / feedback]
        → Implementer → validation → Reviewer pass 1..N (fresh container each)
        → [user: approve / reject → implementer or planner]
        → PR writer → [user: edit title/body, draft?] → push + open PR/MR
```

### Backend (`src-tauri/src/`)

| Path | Purpose |
|---|---|
| `types/` | Domain + IPC types, one file per domain. **Mirrored in `src/lib/types.ts`** |
| `commands/` | Tauri IPC commands (the UI contract) + `impl AppState` logic behind them, one file per domain |
| `state/` | Managed app state, lazy Docker connection, data-dir paths |
| `pipeline/` | Run state machine, stage runners, review loop |
| `runtime/` | Docker, agent images, per-run egress proxy |
| `pi/` | pi RPC client, pi auth reuse |
| `git/` | Worktrees/clones/commits/diffs/push; GitHub & GitLab REST (incl. self-hosted) |
| `db/` | SQLite persistence: `models/` (structs), `services/` (per-entity queries), `migrations/` (SQL) |
| `config/` | Repo-committed `.sleepy-dev/` config, local secrets file |
| `prompts/` | Built-in system prompts, task messages, prompt resolution |

Each `mod.rs` re-exports its submodules with `pub use`. Modules carry doc comments (`//!`) explaining
intent and invariants — **read them before touching a module.**

### Frontend (`src/`)

- `lib/api.ts` — wraps **every** Tauri command. New commands must be added here.
- `lib/types.ts` — mirrors `src-tauri/src/types/`. Keep them in sync.
- `lib/*.svelte.ts` — Svelte 5 runes stores (`stores`, `toast`, `clock`).
- `lib/components/` — shared components; `lib/components/run/` — run-detail components.
- `routes/` — SvelteKit pages (static SPA).

App data lives at `~/Library/Application Support/sleepy-dev/` (macOS), `%APPDATA%\sleepy-dev\` (Windows) or
`~/.local/share/sleepy-dev/` (Linux) (`db.sqlite`, `runs/<id>/…`).

## Layered separation — model / repository / service

Every part of the app must keep **one clear role per layer**. Do not mix data shapes, data access,
and business logic in the same place. This mirrors the existing `db/models` + `db/services` split —
follow it everywhere.

### Backend (Rust)

| Layer | Role | Where it lives |
|---|---|---|
| **Model** | Pure data shapes / DTOs. No I/O, no logic. | `types/` (domain + IPC), `db/models/` (row ↔ struct mapping) |
| **Repository** | Data access only — SQL queries, reads/writes. No business rules. | `db/services/` (one `impl Database` block per entity) |
| **Service** | Business logic / orchestration. Calls repositories, never writes raw SQL. | `commands/` (`impl AppState`), `pipeline/`, `runtime/`, `git/`, `pi/` |

- A Tauri command is a thin entry point: validate input → call a service → return `CmdResult<T>`.
- Persistence belongs in `db/services/` — **never** run ad-hoc SQL from `commands/` or `pipeline/`.
- Models carry no behavior beyond (de)serialization and row mapping.

### Frontend (Svelte)

| Layer | Role | Where it lives |
|---|---|---|
| **Model** | Types mirroring the backend. | `lib/types.ts` |
| **Repository** | Data access — the only place that invokes Tauri commands. | `lib/api.ts` |
| **Service** | App logic / state (runes stores, helpers). | `lib/*.svelte.ts`, `lib/format.ts`, `lib/markdown.ts`, `lib/confirm.ts` |
| **View** | Presentation only. Calls services/repository, holds no business logic. | `routes/`, `lib/components/` |

- Components **never** call `invoke` directly — always go through `lib/api.ts`.
- Keep logic out of `.svelte` files; put it in a store or helper and consume it.

A new domain therefore gets: a model (type file + db model), a repository (db service + api wrapper),
a service (command/logic), and views — each in its layer, consistent with the existing ones.

## Workflow for every change

### 1. Branch naming

Create a branch before implementing. Format: `<type>/<short_snake_case_description>`

- `feature/` — new functionality
- `bug/` — bug fix
- `tc/` — tech core (refactor, tooling, infra, chores)

Examples: `feature/build_this_feature`, `bug/fix_diff_parsing`, `tc/restructure_rust_modules`

```sh
git checkout -b feature/short_description
```

### 2. Look before you build — reuse first

Before writing new code, **search the codebase for existing utilities**:

1. **Reuse as-is** if something already does the job.
2. **Extend** an existing utility/module if it almost does the job.
3. **Build new** only if nothing fits — and build the minimum.

**No duplicate methods that do almost the same thing.** Check these first:
- `git/actions.rs`, `git/connection.rs` for any git/remote work
- `db/services/` for persistence — don't write ad-hoc SQL elsewhere
- `types/` + `lib/types.ts` for shared shapes
- `lib/api.ts`, `lib/format.ts`, `lib/confirm.ts`, `lib/toast.svelte.ts`, `lib/markdown.ts` on the frontend
- `state/paths.rs` for data-dir paths
- `commands/mod.rs` `CmdResult<T>` for command return types

### 3. Keep it minimal and clean

- Smallest change that solves the problem cleanly. No speculative abstraction or over-engineering.
- Don't break existing functionality. Respect the invariants documented in module doc comments
  (e.g. git never mutates the user's checkout except the run's worktree; tokens never touch URLs/config).
- Follow existing style and patterns in the file you're editing.
- Match the one-file-per-domain layout and the model/repository/service layering above — keep each
  concern in its own layer, consistent with existing domains. Never collapse layers for convenience.

## Build & check

```sh
pnpm install          # first time
pnpm tauri dev        # run the app
pnpm check            # svelte-check (frontend types)
cargo build           # from src-tauri/ — compile backend
cargo clippy          # from src-tauri/ — lint backend
```

Run `pnpm check` and `cargo build`/`cargo clippy` before considering a change done.

## Requirements

Docker (Desktop, or rootless Engine on Linux), a pi login in `~/.pi/agent/auth.json`, Rust, Node ≥ 22, pnpm.
