//! Transport to the live Penpot plugin bridge.
//!
//! The workspace has no HTTP client crate, and Penpot's only supported automation surface here is
//! the official MCP plugin bridge driven from a browser session. So the gateway shells out to a
//! Python helper ([`ScriptBridge`]) that owns the browser session and the MCP connection, and
//! exchanges one JSON request/response per call. Tests use [`RecordedBridge`] instead.
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::process::{Command, Stdio};

#[derive(Debug)]
pub enum BridgeError {
    /// The helper could not be started or exited non-zero.
    Transport(String),
    /// The plugin answered with an error (a rejected call, a missing API, a timeout).
    Remote(String),
    /// The answer was not the shape this gateway expects.
    Malformed(String),
}

impl std::fmt::Display for BridgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Transport(d) => write!(f, "bridge transport: {d}"),
            Self::Remote(d) => write!(f, "bridge remote: {d}"),
            Self::Malformed(d) => write!(f, "bridge answer malformed: {d}"),
        }
    }
}

impl std::error::Error for BridgeError {}

/// What one plugin call returns: the JS payload plus whatever the plugin logged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BridgeReply {
    pub result: serde_json::Value,
    #[serde(default)]
    pub log: String,
}

/// A transport that can run one snippet of plugin-context JavaScript.
///
/// Implementations never see credentials: the helper holds the session cookie and the MCP token.
pub trait PenpotBridge {
    fn execute(&self, js: &str) -> Result<BridgeReply, BridgeError>;

    /// The Penpot version the target reports, e.g. `2.18.7`.
    fn version(&self) -> Result<String, BridgeError>;
}

#[derive(Serialize)]
struct Request<'a> {
    op: &'a str,
    file_ref: &'a str,
    js: &'a str,
    arg: &'a str,
}

#[derive(Deserialize)]
struct Response {
    ok: bool,
    #[serde(default)]
    result: serde_json::Value,
    #[serde(default)]
    log: String,
    #[serde(default)]
    error: String,
}

/// Runs each call as `argv…` with a JSON request on stdin, reading one JSON answer from stdout.
pub struct ScriptBridge {
    pub argv: Vec<String>,
    pub file_ref: String,
}

impl ScriptBridge {
    pub fn new(argv: Vec<String>, file_ref: impl Into<String>) -> Self {
        Self {
            argv,
            file_ref: file_ref.into(),
        }
    }

    fn call(&self, op: &str, js: &str) -> Result<Response, BridgeError> {
        self.call_with_arg(op, js, "")
    }

    fn call_with_arg(&self, op: &str, js: &str, arg: &str) -> Result<Response, BridgeError> {
        let (program, args) = self
            .argv
            .split_first()
            .ok_or_else(|| BridgeError::Transport("empty helper argv".into()))?;
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| BridgeError::Transport(format!("{}: {e}", self.argv[0])))?;
        let body = serde_json::to_vec(&Request {
            op,
            file_ref: &self.file_ref,
            js,
            arg,
        })
        .map_err(|e| BridgeError::Malformed(e.to_string()))?;
        child
            .stdin
            .as_mut()
            .ok_or_else(|| BridgeError::Transport("helper stdin closed".into()))?
            .write_all(&body)
            .map_err(|e| BridgeError::Transport(e.to_string()))?;
        let out = child
            .wait_with_output()
            .map_err(|e| BridgeError::Transport(e.to_string()))?;
        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(BridgeError::Transport(format!(
                "helper exited {}: {}",
                out.status,
                crate::session::redact(stderr.trim())
            )));
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let text = text.trim();
        if text.is_empty() {
            return Err(BridgeError::Malformed("helper printed nothing".into()));
        }
        serde_json::from_str(text)
            .map_err(|e| BridgeError::Malformed(format!("{e}: {}", &text[..text.len().min(200)])))
    }
}

impl ScriptBridge {
    /// Exports one shape as PNG and returns its sha256 + byte length (computed by the helper).
    pub fn export_shape(&self, shape_id: &str) -> Result<serde_json::Value, BridgeError> {
        let answer = self.call_with_arg("export", "", shape_id)?;
        if !answer.ok {
            return Err(BridgeError::Remote(crate::session::redact(&answer.error)));
        }
        Ok(answer.result)
    }
}

impl PenpotBridge for ScriptBridge {
    fn execute(&self, js: &str) -> Result<BridgeReply, BridgeError> {
        let answer = self.call("execute", js)?;
        if !answer.ok {
            return Err(BridgeError::Remote(crate::session::redact(&answer.error)));
        }
        Ok(BridgeReply {
            result: answer.result,
            log: crate::session::redact(&answer.log),
        })
    }

    fn version(&self) -> Result<String, BridgeError> {
        let answer = self.call("version", "")?;
        if !answer.ok {
            return Err(BridgeError::Remote(crate::session::redact(&answer.error)));
        }
        answer
            .result
            .get("penpot")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .ok_or_else(|| BridgeError::Malformed("answer has no penpot version".into()))
    }
}

/// Replays canned answers in order; used by tests and by the offline fixtures.
#[derive(Default)]
pub struct RecordedBridge {
    answers: std::sync::Mutex<std::collections::VecDeque<Result<BridgeReply, String>>>,
    pub seen_js: std::sync::Mutex<Vec<String>>,
    pub version_line: std::sync::Mutex<String>,
}

impl RecordedBridge {
    pub fn new(version: &str, answers: Vec<Result<BridgeReply, String>>) -> Self {
        Self {
            answers: std::sync::Mutex::new(answers.into()),
            seen_js: std::sync::Mutex::new(Vec::new()),
            version_line: std::sync::Mutex::new(version.to_string()),
        }
    }

    pub fn reply(result: serde_json::Value) -> Result<BridgeReply, String> {
        Ok(BridgeReply {
            result,
            log: String::new(),
        })
    }

    pub fn calls(&self) -> usize {
        self.seen_js.lock().unwrap().len()
    }
}

impl PenpotBridge for RecordedBridge {
    fn execute(&self, js: &str) -> Result<BridgeReply, BridgeError> {
        self.seen_js.lock().unwrap().push(js.to_string());
        match self.answers.lock().unwrap().pop_front() {
            Some(Ok(reply)) => Ok(reply),
            Some(Err(e)) => Err(BridgeError::Remote(e)),
            None => Err(BridgeError::Transport("no recorded answer left".into())),
        }
    }

    fn version(&self) -> Result<String, BridgeError> {
        Ok(self.version_line.lock().unwrap().clone())
    }
}
