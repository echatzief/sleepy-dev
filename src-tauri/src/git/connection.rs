//! The `git` command builder: argument assembly, environment, hook disabling and token injection.

use std::path::Path;
use std::process::Stdio;

use anyhow::{Context, Result, anyhow};
use base64::prelude::{BASE64_STANDARD, Engine as _};
use tokio::process::Command;

use super::{RemoteScheme, parse_remote_url};

/// Commit identity used for stage commits.
pub const AUTHOR_NAME: &str = "jobless-developer";
pub const AUTHOR_EMAIL: &str = "jobless-developer@localhost";

/// HTTPS credentials for a remote. Never written to disk or git config; passed per command.
#[derive(Debug, Clone)]
pub struct GitAuth {
    pub username: String,
    pub token: String,
}

pub(super) struct Git {
    cmd: Command,
    display: Vec<String>,
    stdin: Option<Vec<u8>>,
    config: Vec<(String, String)>,
}

pub(super) struct Output {
    pub(super) code: Option<i32>,
    pub(super) stdout: String,
    stderr: String,
    display: String,
    /// Token auth was configured for this command.
    authed: bool,
}

impl Output {
    pub(super) fn success(&self) -> bool {
        self.code == Some(0)
    }

    pub(super) fn error(&self) -> anyhow::Error {
        let msg = self.stderr.trim();
        let msg = if msg.is_empty() {
            self.stdout.trim()
        } else {
            msg
        };
        let auth_failed = [
            "Authentication failed",
            "could not read Username",
            "askpass",
            "returned error: 401",
            "returned error: 403",
        ]
        .iter()
        .any(|p| msg.contains(p));
        let hint = match (auth_failed, self.authed) {
            (true, true) => " (the host rejected the access token)",
            (true, false) => {
                " (authentication required: add a host account with a token for this host)"
            }
            _ => "",
        };
        match self.code {
            Some(code) => anyhow!("`{}` exited with {code}: {msg}{hint}", self.display),
            None => anyhow!("`{}` was terminated by a signal: {msg}", self.display),
        }
    }
}

impl Git {
    pub(super) fn new(dir: &Path) -> Self {
        let mut cmd = Command::new("git");
        cmd.current_dir(dir)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("LC_ALL", "C")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_CONFIG_COUNT")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        Self {
            cmd,
            display: vec!["git".into()],
            stdin: None,
            config: Vec::new(),
        }
    }

    pub(super) fn arg(mut self, arg: impl AsRef<std::ffi::OsStr>) -> Self {
        self.display
            .push(arg.as_ref().to_string_lossy().into_owned());
        self.cmd.arg(arg);
        self
    }

    pub(super) fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<std::ffi::OsStr>,
    {
        for a in args {
            self = self.arg(a);
        }
        self
    }

    pub(super) fn env(mut self, key: &str, value: impl AsRef<std::ffi::OsStr>) -> Self {
        self.cmd.env(key, value);
        self
    }

    pub(super) fn stdin(mut self, input: &str) -> Self {
        self.stdin = Some(input.as_bytes().to_vec());
        self.cmd.stdin(Stdio::piped());
        self
    }

    pub(super) fn identity(mut self) -> Self {
        for (k, v) in [
            ("GIT_AUTHOR_NAME", AUTHOR_NAME),
            ("GIT_AUTHOR_EMAIL", AUTHOR_EMAIL),
            ("GIT_COMMITTER_NAME", AUTHOR_NAME),
            ("GIT_COMMITTER_EMAIL", AUTHOR_EMAIL),
        ] {
            self.cmd.env(k, v);
        }
        self.args([
            "-c",
            &format!("user.name={AUTHOR_NAME}"),
            "-c",
            &format!("user.email={AUTHOR_EMAIL}"),
        ])
    }

    pub(super) fn no_hooks(self) -> Self {
        self.args(["-c", "core.hooksPath=/dev/null"])
    }

    /// Token auth for HTTPS requests to `url`'s origin; also disables credential helpers so a
    /// rejected token fails instead of falling back to stored credentials.
    pub(super) fn auth(mut self, url: &str, auth: Option<&GitAuth>) -> Self {
        let Some(auth) = auth else { return self };
        let Some(parsed) = parse_remote_url(url)
            .filter(|u| matches!(u.scheme, RemoteScheme::Http | RemoteScheme::Https))
        else {
            return self;
        };
        let scheme = if parsed.scheme == RemoteScheme::Http {
            "http"
        } else {
            "https"
        };
        let host = if parsed.host.contains(':') {
            format!("[{}]", parsed.host)
        } else {
            parsed.host
        };
        let port = parsed.port.map(|p| format!(":{p}")).unwrap_or_default();
        let basic = BASE64_STANDARD.encode(format!("{}:{}", auth.username, auth.token));
        self.config
            .push(("credential.helper".into(), String::new()));
        self.config.push((
            format!("http.{scheme}://{host}{port}/.extraHeader"),
            format!("Authorization: Basic {basic}"),
        ));
        self
    }

    pub(super) async fn run_status(mut self) -> Result<Output> {
        if !self.config.is_empty() {
            self.cmd
                .env("GIT_CONFIG_COUNT", self.config.len().to_string());
            for (i, (k, v)) in self.config.iter().enumerate() {
                self.cmd.env(format!("GIT_CONFIG_KEY_{i}"), k);
                self.cmd.env(format!("GIT_CONFIG_VALUE_{i}"), v);
            }
        }
        let cmdline = self.display.join(" ");
        let authed = !self.config.is_empty();
        tracing::debug!(cmd = %cmdline, "running git");
        let mut child = self
            .cmd
            .spawn()
            .with_context(|| format!("spawning `{cmdline}` (is git installed?)"))?;
        if let Some(input) = self.stdin.take() {
            use tokio::io::AsyncWriteExt;
            let mut stdin = child.stdin.take().expect("stdin piped");
            stdin
                .write_all(&input)
                .await
                .with_context(|| format!("writing stdin of `{cmdline}`"))?;
            drop(stdin);
        }
        let out = child
            .wait_with_output()
            .await
            .with_context(|| format!("running `{cmdline}`"))?;
        Ok(Output {
            code: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            display: cmdline,
            authed,
        })
    }

    /// Run; non-zero exit is an error carrying stderr. Returns stdout.
    pub(super) async fn run(self) -> Result<String> {
        let out = self.run_status().await?;
        if out.success() {
            Ok(out.stdout)
        } else {
            Err(out.error())
        }
    }
}
