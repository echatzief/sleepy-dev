# SleepyDev

A desktop "dark factory" for macOS, Windows and Linux (version 1.0.0): give it a repo and a prompt, and pi agents running in containers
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
| `src-tauri/src/config/` | Repo-committed `.sleepy-dev/` config, local secrets file |
| `src-tauri/src/prompts/` | Built-in system prompts, task messages, prompt resolution |
| `src/` | Svelte UI |

## Repo configuration (optional, committed in the target repo)

- `.sleepy-dev/config.toml` — `[validation] commands = [...]`, `[network] allow = [...]`
- `.sleepy-dev/prompts/<planner|implementer|reviewer|pr_writer>.md` — system prompt override

## Requirements

- **Docker**: Docker Desktop on macOS and Windows (Linux containers, WSL 2 backend). On Linux, use Docker Desktop or rootless Docker Engine. Rootful Docker Engine is not recommended: the agents run as root in the container and create root-owned files in the workspace.
- **Git** on `PATH`. On Windows, use Git for Windows.
- **pi login**: `~/.pi/agent/auth.json` (Windows: `%USERPROFILE%\.pi\agent\auth.json`). Set `PI_CODING_AGENT_DIR` to use another folder.
- **Rust** stable 1.88 or later.
- **Node** 22 or later (`.nvmrc` is 24) and **pnpm** 10.

### Platform build prerequisites

- **macOS**: Xcode Command Line Tools (`xcode-select --install`).
- **Windows**: Visual Studio C++ Build Tools (the "Desktop development with C++" workload) and WebView2. WebView2 is preinstalled on Windows 10 and 11.
- **Linux** (Debian/Ubuntu):
  ```sh
  sudo apt-get update
  sudo apt-get install -y libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev patchelf
  ```
  For other distributions, see the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

## Develop

```sh
pnpm install
pnpm tauri dev
```

## Build and exports

```sh
pnpm tauri build
```

The bundles are written to `src-tauri/target/release/bundle/`:

| OS | Folders | Formats |
|---|---|---|
| macOS | `macos`, `dmg` | `.app`, `.dmg` |
| Windows | `msi`, `nsis` | `.msi`, `.exe` installer |
| Linux | `deb`, `rpm`, `appimage` | `.deb`, `.rpm`, `.AppImage` |

Build on the target OS. Cross-compilation is not supported.

- Build one format: `pnpm tauri build --bundles deb`.
- macOS universal build:
  ```sh
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  pnpm tauri build --target universal-apple-darwin
  ```
- CI: `.github/workflows/build.yml` builds the bundles on macOS, Windows and Ubuntu. It runs on pushes to `main`, on pull requests and on manual dispatch. Download the bundles from the run's **Artifacts** section (`sleepy-dev-<OS>`).
- The builds are not signed or notarized. On macOS, Gatekeeper blocks the app at first start: right-click the app and choose **Open**. On Windows, SmartScreen shows a warning: choose **More info**, then **Run anyway**.
- Versioning: keep the same version in `package.json`, `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`. The bundle file names use the `tauri.conf.json` version.

## Docker connection

On macOS and Linux, the app uses the first socket that exists in this order:

1. `~/.docker/run/docker.sock` (Docker Desktop on macOS)
2. `~/.docker/desktop/docker.sock` (Docker Desktop on Linux)
3. `DOCKER_HOST`, or `/var/run/docker.sock`

On Windows, the app uses `DOCKER_HOST`, or the named pipe `//./pipe/docker_engine`.

Rootless Docker Engine listens on `$XDG_RUNTIME_DIR/docker.sock`, which the app does not probe. Set
`DOCKER_HOST=unix://$XDG_RUNTIME_DIR/docker.sock` in the environment that starts the app (for a
desktop launcher, for example in `~/.config/environment.d/docker.conf`).

## App data

| OS | Folder |
|---|---|
| macOS | `~/Library/Application Support/sleepy-dev/` |
| Windows | `%APPDATA%\sleepy-dev\` |
| Linux | `~/.local/share/sleepy-dev/` (or `$XDG_DATA_HOME/sleepy-dev/`) |

The folder contains `db.sqlite`, `secrets.json` and `runs/<id>/{workspace,artifacts,pi}`. `secrets.json` is plain text. It has mode 0600 on Unix.

## Checks

```sh
pnpm check
cd src-tauri
cargo build
cargo clippy --all-targets
cargo test
```

## Troubleshooting on Windows

- Path too long: run `git config --global core.longpaths true`.
- Line-ending problems: run `git config --global core.autocrlf input`.
