//! pi RPC client over an attached container's stdio (JSONL, LF framing; see pi docs `rpc.md`).
//!
//! A background task demultiplexes the Docker attach stream: stdout bytes are split into records on
//! LF only (a preceding CR is stripped; Unicode line separators are *not* record boundaries) and
//! parsed as JSON; stderr is split into lines. Records are queued unbounded so pi never stalls on a
//! full pipe, and are consumed by whichever `PiSession` call is active.

use std::collections::VecDeque;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use bollard::container::LogOutput;
use futures_util::{Stream, StreamExt};
use serde_json::{Value, json};
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

use crate::types::{StageEventBody, Usage};

/// Max tool output carried in a `ToolEnd` event.
const TOOL_OUTPUT_LIMIT: usize = 8 * 1024;
/// Stderr lines kept for error reports.
const STDERR_TAIL: usize = 20;
/// How long to wait for pi to settle after `abort`.
const ABORT_SETTLE_TIMEOUT: Duration = Duration::from_secs(30);

pub type AttachOutput = Pin<Box<dyn Stream<Item = Result<LogOutput, bollard::errors::Error>> + Send>>;
pub type AttachInput = Pin<Box<dyn AsyncWrite + Send>>;

/// One item produced by the reader task.
#[derive(Debug)]
enum Record {
    Json(Value),
    Stderr(String),
    /// stdout closed (container exited or the attach stream broke).
    Closed(String),
}

pub struct PiSession {
    stdin: Option<AttachInput>,
    records: mpsc::UnboundedReceiver<Record>,
    /// Records received while waiting for a command response; replayed by `prompt_and_wait`.
    backlog: VecDeque<Record>,
    next_id: u64,
    stderr_tail: Arc<Mutex<VecDeque<String>>>,
    /// Container exit code, when the owner wires up a wait task.
    exit: Option<oneshot::Receiver<i64>>,
    exit_code: Option<i64>,
    closed: Option<String>,
    reader: tokio::task::JoinHandle<()>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Settled {
    Completed,
    /// pi reported `agent_settled { aborted: true }`.
    Aborted,
    /// `cancel` fired; `abort` was sent and pi settled.
    Cancelled,
}

impl PiSession {
    /// Wrap an attached container's stdio. `exit` optionally resolves to the container exit code.
    pub fn new(input: AttachInput, output: AttachOutput, exit: Option<oneshot::Receiver<i64>>) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let stderr_tail = Arc::new(Mutex::new(VecDeque::with_capacity(STDERR_TAIL)));
        let reader = tokio::spawn(read_loop(output, tx, stderr_tail.clone()));
        Self {
            stdin: Some(input),
            records: rx,
            backlog: VecDeque::new(),
            next_id: 0,
            stderr_tail,
            exit,
            exit_code: None,
            closed: None,
            reader,
        }
    }

    /// Send `prompt` and consume events until `agent_settled`.
    /// `on_event` receives condensed events (`StageEventBody`), including live-only deltas and
    /// pi stderr lines as `Log`. On `cancel`, sends `abort` and returns `Settled::Cancelled`.
    /// Errors if the container exits or stdout closes before settling.
    pub async fn prompt_and_wait(
        &mut self,
        message: &str,
        cancel: &CancellationToken,
        on_event: &mut (dyn FnMut(StageEventBody) + Send),
    ) -> Result<Settled> {
        // Deliver anything that arrived between commands (startup stderr, stray events).
        while let Some(rec) = self.backlog.pop_front() {
            if let Record::Closed(reason) = rec {
                return Err(self.closed_error(&reason).await);
            }
            dispatch(&rec, on_event);
        }
        if cancel.is_cancelled() {
            return Ok(Settled::Cancelled);
        }

        let prompt_id = self.send(json!({ "type": "prompt", "message": message })).await?;
        let mut acked = false;
        let mut settled: Option<Settled> = None;

        loop {
            let rec = tokio::select! {
                biased;
                _ = cancel.cancelled() => {
                    self.abort_and_settle(on_event).await;
                    return Ok(Settled::Cancelled);
                }
                rec = self.records.recv() => rec,
            };
            let rec = rec.unwrap_or_else(|| Record::Closed("reader stopped".into()));
            match &rec {
                Record::Closed(reason) => {
                    let reason = reason.clone();
                    return Err(self.closed_error(&reason).await);
                }
                Record::Json(v) if is_response(v) => {
                    if v.get("id").and_then(Value::as_str) != Some(prompt_id.as_str()) {
                        continue;
                    }
                    if !v.get("success").and_then(Value::as_bool).unwrap_or(false) {
                        bail!("pi rejected the prompt: {}", response_error(v));
                    }
                    let disposition = v.pointer("/data/disposition").and_then(Value::as_str).unwrap_or("started");
                    if disposition == "handled" {
                        return Ok(Settled::Completed);
                    }
                    acked = true;
                }
                Record::Json(v) if v.get("type").and_then(Value::as_str) == Some("agent_settled") => {
                    let aborted = v.get("aborted").and_then(Value::as_bool).unwrap_or(false);
                    settled = Some(if aborted { Settled::Aborted } else { Settled::Completed });
                }
                _ => dispatch(&rec, on_event),
            }
            if acked && let Some(result) = settled {
                match self.session_stats().await {
                    Ok(usage) => on_event(StageEventBody::Usage { usage }),
                    Err(e) => tracing::warn!("pi get_session_stats failed: {e:#}"),
                }
                // Events that arrived while fetching stats.
                while let Some(rec) = self.backlog.pop_front() {
                    if let Record::Closed(reason) = rec {
                        self.backlog.push_front(Record::Closed(reason));
                        break;
                    }
                    dispatch(&rec, on_event);
                }
                return Ok(result);
            }
        }
    }

    /// `get_session_stats` → tokens and cost.
    pub async fn session_stats(&mut self) -> Result<Usage> {
        let data = self.request(json!({ "type": "get_session_stats" })).await?;
        let tokens = data.get("tokens").cloned().unwrap_or(Value::Null);
        let n = |k: &str| tokens.get(k).and_then(Value::as_u64).unwrap_or(0);
        Ok(Usage {
            input: n("input"),
            output: n("output"),
            cache_read: n("cacheRead"),
            cache_write: n("cacheWrite"),
            cost: data.get("cost").and_then(Value::as_f64).unwrap_or(0.0),
        })
    }

    /// `get_last_assistant_text`.
    pub async fn last_assistant_text(&mut self) -> Result<Option<String>> {
        let data = self.request(json!({ "type": "get_last_assistant_text" })).await?;
        Ok(data.get("text").and_then(Value::as_str).map(str::to_owned))
    }

    /// Send any RPC command (an `id` is assigned) and return the response `data` (`null` if absent).
    /// Events received meanwhile are kept for the next `prompt_and_wait`.
    pub async fn request(&mut self, mut command: Value) -> Result<Value> {
        let kind = command.get("type").and_then(Value::as_str).unwrap_or("?").to_owned();
        if let Some(reason) = self.closed.clone() {
            return Err(self.closed_error(&reason).await);
        }
        command.as_object_mut().context("RPC command must be a JSON object")?.remove("id");
        let id = self.send(command).await?;
        loop {
            let rec = self.records.recv().await.unwrap_or_else(|| Record::Closed("reader stopped".into()));
            match rec {
                Record::Json(v) if is_response(&v) => {
                    if v.get("id").and_then(Value::as_str) != Some(id.as_str()) {
                        continue;
                    }
                    if !v.get("success").and_then(Value::as_bool).unwrap_or(false) {
                        bail!("pi `{kind}` failed: {}", response_error(&v));
                    }
                    return Ok(v.get("data").cloned().unwrap_or(Value::Null));
                }
                Record::Closed(reason) => {
                    self.backlog.push_back(Record::Closed(reason.clone()));
                    return Err(self.closed_error(&reason).await).with_context(|| format!("pi `{kind}`"));
                }
                other => self.backlog.push_back(other),
            }
        }
    }

    /// Close stdin and wait up to 10s for pi to exit.
    pub async fn shutdown(mut self) -> Result<()> {
        if let Some(mut stdin) = self.stdin.take() {
            let _ = stdin.shutdown().await;
            drop(stdin);
        }
        if self.closed.is_some() {
            return Ok(());
        }
        let wait = async {
            while let Some(rec) = self.records.recv().await {
                if matches!(rec, Record::Closed(_)) {
                    break;
                }
            }
        };
        if tokio::time::timeout(Duration::from_secs(10), wait).await.is_err() {
            tracing::warn!("pi did not exit within 10s after stdin closed");
            self.reader.abort();
        }
        Ok(())
    }

    /// Last stderr lines (most recent last).
    pub fn stderr_tail(&self) -> Vec<String> {
        self.stderr_tail.lock().map(|t| t.iter().cloned().collect()).unwrap_or_default()
    }

    async fn send(&mut self, mut command: Value) -> Result<String> {
        self.next_id += 1;
        let id = format!("jd-{}", self.next_id);
        command["id"] = Value::String(id.clone());
        let mut line = serde_json::to_vec(&command)?;
        line.push(b'\n');
        let stdin = self.stdin.as_mut().context("pi stdin already closed")?;
        stdin.write_all(&line).await.context("writing to pi stdin")?;
        stdin.flush().await.context("flushing pi stdin")?;
        Ok(id)
    }

    /// Send `abort` and keep dispatching events until pi settles (or `ABORT_SETTLE_TIMEOUT`).
    async fn abort_and_settle(&mut self, on_event: &mut (dyn FnMut(StageEventBody) + Send)) {
        let abort_id = match self.send(json!({ "type": "abort" })).await {
            Ok(id) => id,
            Err(e) => {
                tracing::warn!("sending pi abort failed: {e:#}");
                return;
            }
        };
        let wait = async {
            let mut acked = false;
            let mut settled = false;
            while let Some(rec) = self.records.recv().await {
                match &rec {
                    Record::Closed(reason) => {
                        self.closed = Some(reason.clone());
                        return;
                    }
                    Record::Json(v) if is_response(v) => {
                        if v.get("id").and_then(Value::as_str) == Some(abort_id.as_str()) {
                            acked = true;
                        }
                    }
                    Record::Json(v) if v.get("type").and_then(Value::as_str) == Some("agent_settled") => settled = true,
                    _ => dispatch(&rec, on_event),
                }
                // `abort` responds once the session is idle; `agent_settled` may arrive either side.
                if acked && settled {
                    return;
                }
                if acked && !settled {
                    // Idle already; give a trailing agent_settled a brief chance, then stop.
                    match tokio::time::timeout(Duration::from_millis(500), self.records.recv()).await {
                        Ok(Some(Record::Json(v)))
                            if v.get("type").and_then(Value::as_str) == Some("agent_settled") => {}
                        Ok(Some(rec)) => self.backlog.push_back(rec),
                        _ => {}
                    }
                    return;
                }
            }
        };
        if tokio::time::timeout(ABORT_SETTLE_TIMEOUT, wait).await.is_err() {
            tracing::warn!("pi did not settle within {}s after abort", ABORT_SETTLE_TIMEOUT.as_secs());
        }
    }

    async fn closed_error(&mut self, reason: &str) -> anyhow::Error {
        self.closed = Some(reason.to_owned());
        if self.exit_code.is_none()
            && let Some(rx) = self.exit.take()
            && let Ok(Ok(code)) = tokio::time::timeout(Duration::from_secs(3), rx).await
        {
            self.exit_code = Some(code);
        }
        let tail = self.stderr_tail();
        let mut msg = match self.exit_code {
            Some(code) => format!("pi exited (container exit code {code}) before settling"),
            None => format!("pi output closed before settling ({reason})"),
        };
        if !tail.is_empty() {
            msg.push_str("; last stderr:\n");
            msg.push_str(&tail.join("\n"));
        }
        anyhow!(msg)
    }
}

impl Drop for PiSession {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

fn is_response(v: &Value) -> bool {
    v.get("type").and_then(Value::as_str) == Some("response")
}

fn response_error(v: &Value) -> String {
    v.get("error")
        .and_then(|e| e.as_str().map(str::to_owned).or_else(|| Some(e.to_string())))
        .unwrap_or_else(|| "unknown error".into())
}

async fn read_loop(mut output: AttachOutput, tx: mpsc::UnboundedSender<Record>, tail: Arc<Mutex<VecDeque<String>>>) {
    let mut out_buf: Vec<u8> = Vec::new();
    let mut err_buf: Vec<u8> = Vec::new();
    let reason = loop {
        match output.next().await {
            Some(Ok(LogOutput::StdOut { message } | LogOutput::Console { message })) => {
                out_buf.extend_from_slice(&message);
                for line in drain_lines(&mut out_buf) {
                    push_stdout(&line, &tx, &tail);
                }
            }
            Some(Ok(LogOutput::StdErr { message })) => {
                err_buf.extend_from_slice(&message);
                for line in drain_lines(&mut err_buf) {
                    push_stderr(&line, &tx, &tail);
                }
            }
            Some(Ok(LogOutput::StdIn { .. })) => {}
            Some(Err(e)) => break format!("attach stream error: {e}"),
            None => break "stdout closed".to_owned(),
        }
    };
    if !out_buf.is_empty() {
        push_stdout(&std::mem::take(&mut out_buf), &tx, &tail);
    }
    if !err_buf.is_empty() {
        push_stderr(&std::mem::take(&mut err_buf), &tx, &tail);
    }
    let _ = tx.send(Record::Closed(reason));
}

/// Split complete LF-terminated records off `buf`, stripping one trailing CR from each.
fn drain_lines(buf: &mut Vec<u8>) -> Vec<Vec<u8>> {
    let mut lines = Vec::new();
    let mut start = 0;
    while let Some(pos) = buf[start..].iter().position(|b| *b == b'\n') {
        let end = start + pos;
        let mut line = &buf[start..end];
        if line.last() == Some(&b'\r') {
            line = &line[..line.len() - 1];
        }
        lines.push(line.to_vec());
        start = end + 1;
    }
    buf.drain(..start);
    lines
}

fn push_stdout(line: &[u8], tx: &mpsc::UnboundedSender<Record>, tail: &Mutex<VecDeque<String>>) {
    if line.iter().all(u8::is_ascii_whitespace) {
        return;
    }
    match serde_json::from_slice::<Value>(line) {
        Ok(v) if v.is_object() => {
            let _ = tx.send(Record::Json(v));
        }
        _ => {
            // Non-JSON on stdout (should not happen); surface it like stderr.
            push_stderr(line, tx, tail);
        }
    }
}

fn push_stderr(line: &[u8], tx: &mpsc::UnboundedSender<Record>, tail: &Mutex<VecDeque<String>>) {
    let text = String::from_utf8_lossy(line).trim_end().to_owned();
    if text.is_empty() {
        return;
    }
    if let Ok(mut t) = tail.lock() {
        if t.len() == STDERR_TAIL {
            t.pop_front();
        }
        t.push_back(text.clone());
    }
    let _ = tx.send(Record::Stderr(text));
}

fn dispatch(rec: &Record, on_event: &mut (dyn FnMut(StageEventBody) + Send)) {
    match rec {
        Record::Json(v) => {
            if let Some(ev) = map_event(v) {
                on_event(ev);
            }
        }
        Record::Stderr(line) => on_event(StageEventBody::Log { level: "info".into(), message: line.clone() }),
        Record::Closed(_) => {}
    }
}

fn log(level: &str, message: String) -> Option<StageEventBody> {
    Some(StageEventBody::Log { level: level.into(), message })
}

/// Condense one pi session event; `None` for events the live log does not show.
fn map_event(v: &Value) -> Option<StageEventBody> {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    match v.get("type")?.as_str()? {
        "message_update" => {
            let ev = v.get("assistantMessageEvent")?;
            let delta = ev.get("delta").and_then(Value::as_str).unwrap_or_default().to_owned();
            match ev.get("type")?.as_str()? {
                "text_delta" => Some(StageEventBody::TextDelta { delta }),
                "thinking_delta" => Some(StageEventBody::ThinkingDelta { delta }),
                _ => None,
            }
        }
        "message_end" => {
            let msg = v.get("message")?;
            if msg.get("role")?.as_str()? != "assistant" {
                return None;
            }
            if msg.get("stopReason").and_then(Value::as_str) == Some("error") {
                let err = msg.get("errorMessage").and_then(Value::as_str).unwrap_or("unknown error");
                // pi error messages can embed a stack trace; keep the description.
                let err = err.split("; stack=").next().unwrap_or(err).lines().next().unwrap_or(err);
                return log("error", format!("model error: {err}"));
            }
            let text = content_text(msg.get("content")?, "\n\n");
            (!text.trim().is_empty()).then_some(StageEventBody::AssistantText { text })
        }
        "tool_execution_start" => Some(StageEventBody::ToolStart {
            tool_call_id: s("toolCallId"),
            tool_name: s("toolName"),
            args: v.get("args").cloned().unwrap_or(Value::Null),
        }),
        "tool_execution_end" => {
            let output = v.pointer("/result/content").map(|c| content_text(c, "\n")).unwrap_or_default();
            Some(StageEventBody::ToolEnd {
                tool_call_id: s("toolCallId"),
                tool_name: s("toolName"),
                is_error: v.get("isError").and_then(Value::as_bool).unwrap_or(false),
                duration_ms: v.get("durationMs").and_then(Value::as_f64).map(|d| d.max(0.0) as u64),
                output: truncate(output, TOOL_OUTPUT_LIMIT),
            })
        }
        "auto_retry_start" => log(
            "warn",
            format!(
                "retrying (attempt {}/{}): {}",
                v.get("attempt").and_then(Value::as_u64).unwrap_or(0),
                v.get("maxAttempts").and_then(Value::as_u64).unwrap_or(0),
                s("errorMessage")
            ),
        ),
        "auto_retry_end" if v.get("success").and_then(Value::as_bool) == Some(false) => {
            log("error", format!("retries exhausted: {}", s("finalError")))
        }
        "compaction_start" => log("info", format!("compacting context ({})", s("reason"))),
        "compaction_end" => match v.get("errorMessage").and_then(Value::as_str) {
            Some(err) => log("warn", format!("compaction failed: {err}")),
            None => None,
        },
        "extension_error" => log("error", format!("pi extension error: {}", s("error"))),
        _ => None,
    }
}

/// Join the `text` blocks of a content value (string or block array).
fn content_text(content: &Value, sep: &str) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
            .filter_map(|b| b.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join(sep),
        _ => String::new(),
    }
}

fn truncate(mut s: String, limit: usize) -> String {
    if s.len() <= limit {
        return s;
    }
    let mut cut = limit;
    while !s.is_char_boundary(cut) {
        cut -= 1;
    }
    s.truncate(cut);
    s.push_str("\n… [truncated]");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_on_lf_only() {
        let mut buf = b"{\"a\":\"x\xe2\x80\xa8y\"}\r\n{\"b\":1}\n{\"c\"".to_vec();
        let lines = drain_lines(&mut buf);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "{\"a\":\"x\u{2028}y\"}".as_bytes());
        assert_eq!(buf, b"{\"c\"");
    }

    #[test]
    fn maps_tool_end() {
        let v = json!({"type":"tool_execution_end","toolCallId":"c1","toolName":"bash",
            "result":{"content":[{"type":"text","text":"a"},{"type":"text","text":"b"}]},"isError":false,"durationMs":12});
        match map_event(&v) {
            Some(StageEventBody::ToolEnd { output, duration_ms, .. }) => {
                assert_eq!(output, "a\nb");
                assert_eq!(duration_ms, Some(12));
            }
            other => panic!("{other:?}"),
        }
    }

    /// How the fake pi behaves after accepting a prompt.
    #[derive(Clone, Copy)]
    enum Mode {
        Complete,
        /// Never settles until `abort`.
        Hang,
        /// Writes to stderr and exits (stdout EOF, exit code 137).
        Crash,
        Reject,
    }

    type OutTx = mpsc::UnboundedSender<Result<LogOutput, bollard::errors::Error>>;

    fn out(tx: &OutTx, v: Value) {
        // Split each record across two frames to exercise reassembly.
        let mut line = serde_json::to_vec(&v).unwrap();
        line.push(b'\n');
        let (a, b) = line.split_at(line.len() / 2);
        tx.send(Ok(LogOutput::StdOut { message: bytes::Bytes::copy_from_slice(a) })).unwrap();
        tx.send(Ok(LogOutput::StdOut { message: bytes::Bytes::copy_from_slice(b) })).unwrap();
    }

    /// Spawn a fake pi; returns the session and a receiver of command types pi saw.
    fn fake_pi(mode: Mode) -> (PiSession, mpsc::UnboundedReceiver<String>) {
        use tokio::io::AsyncBufReadExt;
        let (client, server) = tokio::io::duplex(64 * 1024);
        let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Result<LogOutput, bollard::errors::Error>>();
        let (seen_tx, seen_rx) = mpsc::unbounded_channel();
        let (exit_tx, exit_rx) = oneshot::channel();
        tokio::spawn(async move {
            let mut lines = tokio::io::BufReader::new(server).lines();
            let mut exit_tx = Some(exit_tx);
            while let Ok(Some(line)) = lines.next_line().await {
                let cmd: Value = serde_json::from_str(&line).unwrap();
                let (id, kind) = (cmd["id"].clone(), cmd["type"].as_str().unwrap().to_owned());
                let _ = seen_tx.send(kind.clone());
                match kind.as_str() {
                    "prompt" => {
                        if let Mode::Reject = mode {
                            out(&out_tx, json!({"id":id,"type":"response","command":"prompt","success":false,"error":"busy"}));
                            continue;
                        }
                        out(&out_tx, json!({"type":"agent_start"}));
                        out(&out_tx, json!({"id":id,"type":"response","command":"prompt","success":true,"data":{"disposition":"started"}}));
                        out(&out_tx, json!({"type":"message_update","assistantMessageEvent":{"type":"text_delta","contentIndex":0,"delta":"Hel\u{2028}lo"}}));
                        out(&out_tx, json!({"type":"tool_execution_start","toolCallId":"t1","toolName":"bash","args":{"command":"ls"}}));
                        out(&out_tx, json!({"type":"tool_execution_end","toolCallId":"t1","toolName":"bash","isError":false,"durationMs":5,"result":{"content":[{"type":"text","text":"a.txt"}]}}));
                        out(&out_tx, json!({"type":"message_end","message":{"role":"assistant","content":[{"type":"thinking","thinking":"x"},{"type":"text","text":"Hello"}],"stopReason":"stop"}}));
                        out_tx.send(Ok(LogOutput::StdErr { message: "warn: thing\r\n".into() })).unwrap();
                        match mode {
                            Mode::Complete => out(&out_tx, json!({"type":"agent_settled","aborted":false})),
                            Mode::Crash => {
                                out_tx.send(Ok(LogOutput::StdErr { message: "fatal: boom\n".into() })).unwrap();
                                let _ = exit_tx.take().unwrap().send(137);
                                return;
                            }
                            _ => {}
                        }
                    }
                    "abort" => {
                        out(&out_tx, json!({"type":"agent_settled","aborted":true}));
                        out(&out_tx, json!({"id":id,"type":"response","command":"abort","success":true}));
                    }
                    "get_session_stats" => out(&out_tx, json!({"id":id,"type":"response","command":"get_session_stats","success":true,
                        "data":{"tokens":{"input":10,"output":5,"cacheRead":2,"cacheWrite":1,"total":18},"cost":0.25}})),
                    _ => out(&out_tx, json!({"id":id,"type":"response","command":kind,"success":true,"data":{"text":null}})),
                }
            }
        });
        let output: AttachOutput = Box::pin(futures_util::stream::poll_fn(move |cx| out_rx.poll_recv(cx)));
        (PiSession::new(Box::pin(client), output, Some(exit_rx)), seen_rx)
    }

    #[tokio::test]
    async fn prompt_completes_with_events_and_usage() {
        let (mut pi, _) = fake_pi(Mode::Complete);
        let mut events = Vec::new();
        let settled = pi.prompt_and_wait("hi", &CancellationToken::new(), &mut |e| events.push(e)).await.unwrap();
        assert_eq!(settled, Settled::Completed);
        let kinds: Vec<String> =
            events.iter().map(|e| serde_json::to_value(e).unwrap()["kind"].as_str().unwrap().to_owned()).collect();
        assert_eq!(kinds, ["text_delta", "tool_start", "tool_end", "assistant_text", "log", "usage"]);
        assert!(matches!(&events[0], StageEventBody::TextDelta { delta } if delta == "Hel\u{2028}lo"));
        assert!(matches!(&events[3], StageEventBody::AssistantText { text } if text == "Hello"));
        assert!(matches!(&events[4], StageEventBody::Log { message, .. } if message == "warn: thing"));
        assert!(matches!(&events[5], StageEventBody::Usage { usage } if usage.input == 10 && usage.cost == 0.25));
        assert_eq!(pi.last_assistant_text().await.unwrap(), None);
    }

    #[tokio::test]
    async fn cancel_sends_abort() {
        let (mut pi, mut seen) = fake_pi(Mode::Hang);
        let cancel = CancellationToken::new();
        let c = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            c.cancel();
        });
        let settled = pi.prompt_and_wait("hi", &cancel, &mut |_| {}).await.unwrap();
        assert_eq!(settled, Settled::Cancelled);
        assert_eq!(seen.recv().await.as_deref(), Some("prompt"));
        assert_eq!(seen.recv().await.as_deref(), Some("abort"));
        // Session stays usable.
        assert_eq!(pi.session_stats().await.unwrap().output, 5);
    }

    #[tokio::test]
    async fn exit_before_settle_is_an_error_with_stderr() {
        let (mut pi, _) = fake_pi(Mode::Crash);
        let err = pi.prompt_and_wait("hi", &CancellationToken::new(), &mut |_| {}).await.unwrap_err().to_string();
        assert!(err.contains("exit code 137"), "{err}");
        assert!(err.contains("fatal: boom"), "{err}");
    }

    #[tokio::test]
    async fn rejected_prompt_is_an_error() {
        let (mut pi, _) = fake_pi(Mode::Reject);
        let err = pi.prompt_and_wait("hi", &CancellationToken::new(), &mut |_| {}).await.unwrap_err().to_string();
        assert!(err.contains("busy"), "{err}");
    }
}
