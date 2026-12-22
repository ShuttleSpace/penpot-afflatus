//! Provider port and private OCR/vision provider types. Nothing here is a domain or DTO type.
use di_domain::{AnalysisCapability, BoundingBox, DomainError};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderError {
    NotConfigured,
    Timeout,
    Cancelled,
    Transient(String),
    Permanent(String),
    InvalidOutput(String),
}

impl ProviderError {
    pub fn retryable(&self) -> bool {
        matches!(self, Self::Transient(_) | Self::Timeout)
    }
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotConfigured => "PROVIDER_NOT_CONFIGURED",
            Self::Timeout => "PROVIDER_TIMEOUT",
            Self::Cancelled => "PROVIDER_CANCELLED",
            Self::Transient(_) => "PROVIDER_TRANSIENT",
            Self::Permanent(_) => "PROVIDER_PERMANENT",
            Self::InvalidOutput(_) => "PROVIDER_INVALID_OUTPUT",
        }
    }
}

impl std::fmt::Display for ProviderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotConfigured => write!(f, "no provider configured for this capability"),
            Self::Timeout => write!(f, "provider call timed out"),
            Self::Cancelled => write!(f, "provider call was cancelled"),
            Self::Transient(s) => write!(f, "transient provider error: {s}"),
            Self::Permanent(s) => write!(f, "permanent provider error: {s}"),
            Self::InvalidOutput(s) => write!(f, "invalid provider output: {s}"),
        }
    }
}
impl std::error::Error for ProviderError {}

#[derive(Debug)]
struct CancelState {
    cancelled: AtomicBool,
    parent: Option<Arc<CancelState>>,
}

fn state_cancelled(state: &CancelState) -> bool {
    state.cancelled.load(Ordering::SeqCst) || state.parent.as_deref().is_some_and(state_cancelled)
}

#[derive(Debug, Clone)]
pub struct CancelToken(Arc<CancelState>);

impl Default for CancelToken {
    fn default() -> Self {
        Self(Arc::new(CancelState {
            cancelled: AtomicBool::new(false),
            parent: None,
        }))
    }
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }
    /// A token for one attempt; cancelling the parent also cancels the child.
    pub fn child(&self) -> Self {
        Self(Arc::new(CancelState {
            cancelled: AtomicBool::new(false),
            parent: Some(Arc::clone(&self.0)),
        }))
    }
    pub fn cancel(&self) {
        self.0.cancelled.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        state_cancelled(&self.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetryPolicy {
    pub timeout_ms: u64,
    pub max_attempts: u32,
    pub backoff_ms: u64,
}

impl RetryPolicy {
    pub fn new(timeout_ms: u64, max_attempts: u32, backoff_ms: u64) -> Self {
        Self {
            timeout_ms,
            max_attempts: max_attempts.max(1),
            backoff_ms,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProviderRequest {
    pub task_id: String,
    pub capability: AnalysisCapability,
    pub input_ref: String,
    pub source_ref: String,
    pub asset_id: Option<String>,
    pub project_id: String,
    pub metadata: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProviderRegion {
    pub label: String,
    pub bbox: BoundingBox,
    pub confidence: f64,
    pub parent_index: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProviderOutput {
    pub model: String,
    pub payload: serde_json::Value,
    pub confidence: f64,
    pub regions: Vec<ProviderRegion>,
}

impl ProviderOutput {
    pub fn validate(&self) -> Result<(), ProviderError> {
        if self.model.trim().is_empty() {
            return Err(ProviderError::InvalidOutput(
                "model must be non-empty".into(),
            ));
        }
        if !self.confidence.is_finite() || !(0.0..=1.0).contains(&self.confidence) {
            return Err(ProviderError::InvalidOutput(
                "confidence must be in 0..=1".into(),
            ));
        }
        for (index, region) in self.regions.iter().enumerate() {
            if region.label.trim().is_empty() {
                return Err(ProviderError::InvalidOutput(
                    "region label must be non-empty".into(),
                ));
            }
            if !region.confidence.is_finite() || !(0.0..=1.0).contains(&region.confidence) {
                return Err(ProviderError::InvalidOutput(
                    "region confidence must be in 0..=1".into(),
                ));
            }
            if let Some(parent) = region.parent_index {
                if parent >= self.regions.len() || parent == index {
                    return Err(ProviderError::InvalidOutput(
                        "invalid region parent index".into(),
                    ));
                }
            }
        }
        Ok(())
    }
}

/// Unified port used by orchestration. Provider-private request/output stay inside this crate.
pub trait Provider: Send + Sync {
    fn name(&self) -> &str;
    fn capability(&self) -> AnalysisCapability;
    fn analyze(
        &self,
        request: &ProviderRequest,
        cancel: &CancelToken,
    ) -> Result<ProviderOutput, ProviderError>;
}

pub trait OcrProvider: Send + Sync {
    fn extract_text(
        &self,
        request: &ProviderRequest,
        cancel: &CancelToken,
    ) -> Result<ProviderOutput, ProviderError>;
}

pub trait VisionProvider: Send + Sync {
    fn analyze_image(
        &self,
        request: &ProviderRequest,
        cancel: &CancelToken,
    ) -> Result<ProviderOutput, ProviderError>;
}

pub struct OcrProviderAdapter<P: OcrProvider>(pub P);
impl<P: OcrProvider> Provider for OcrProviderAdapter<P> {
    fn name(&self) -> &str {
        "ocr-provider"
    }
    fn capability(&self) -> AnalysisCapability {
        AnalysisCapability::Ocr
    }
    fn analyze(
        &self,
        request: &ProviderRequest,
        cancel: &CancelToken,
    ) -> Result<ProviderOutput, ProviderError> {
        self.0.extract_text(request, cancel)
    }
}

pub struct VisionProviderAdapter<P: VisionProvider>(pub P);
impl<P: VisionProvider> Provider for VisionProviderAdapter<P> {
    fn name(&self) -> &str {
        "vision-provider"
    }
    fn capability(&self) -> AnalysisCapability {
        AnalysisCapability::Vision
    }
    fn analyze(
        &self,
        request: &ProviderRequest,
        cancel: &CancelToken,
    ) -> Result<ProviderOutput, ProviderError> {
        self.0.analyze_image(request, cancel)
    }
}

/// Deterministic retry/cancel/timeout runner shared by every provider adapter.
/// Each attempt gets its own cancel token and worker; a timed-out attempt is cancelled without
/// blocking or blocking the next attempt.
pub fn execute_with_retry<T, F>(
    policy: &RetryPolicy,
    cancel: &CancelToken,
    call: F,
) -> Result<T, ProviderError>
where
    T: Send + 'static,
    F: Fn(u32, &CancelToken) -> Result<T, ProviderError> + Send + Sync + 'static,
{
    let call = Arc::new(call);
    let attempts = policy.max_attempts.max(1);
    let mut last_error = ProviderError::Transient("no attempt ran".into());
    for attempt in 1..=attempts {
        if cancel.is_cancelled() {
            return Err(ProviderError::Cancelled);
        }
        let attempt_cancel = cancel.child();
        let worker_cancel = attempt_cancel.clone();
        let (tx, rx) = mpsc::channel();
        let shared = Arc::clone(&call);
        std::thread::spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                shared(attempt, &worker_cancel)
            }))
            .unwrap_or_else(|_| Err(ProviderError::Permanent("provider closure panicked".into())));
            let _ = tx.send(result);
        });
        let deadline = (policy.timeout_ms > 0)
            .then(|| Instant::now() + Duration::from_millis(policy.timeout_ms));
        let outcome = loop {
            if cancel.is_cancelled() {
                attempt_cancel.cancel();
                return Err(ProviderError::Cancelled);
            }
            match rx.recv_timeout(Duration::from_millis(2)) {
                Ok(result) => break result,
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    break Err(ProviderError::Permanent(
                        "provider worker disconnected".into(),
                    ))
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if deadline.is_some_and(|d| Instant::now() >= d) {
                        attempt_cancel.cancel();
                        break Err(ProviderError::Timeout);
                    }
                }
            }
        };
        match outcome {
            Ok(value) => return Ok(value),
            Err(error) => {
                let retry = error.retryable() && attempt < attempts;
                last_error = error;
                if !retry {
                    return Err(last_error);
                }
                if policy.backoff_ms > 0 {
                    let backoff = Duration::from_millis(policy.backoff_ms);
                    let started = Instant::now();
                    while started.elapsed() < backoff {
                        if cancel.is_cancelled() {
                            return Err(ProviderError::Cancelled);
                        }
                        std::thread::sleep(Duration::from_millis(2));
                    }
                }
            }
        }
    }
    Err(last_error)
}

pub const MAX_PROVIDER_STDOUT_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_PROVIDER_STDERR_BYTES: usize = 64 * 1024;

/// Explicit owner-configured external command adapter for OCR/vision/embedding tasks.
/// The command receives one JSON request on stdin and must print one JSON ProviderOutput on
/// stdout: {model, payload, confidence, regions:[{label, bbox:{x,y,width,height,
/// space:"image_pixels"|"normalized", image_width, image_height}, confidence, parent_index}]}.
pub struct CommandProvider {
    name: String,
    capability: AnalysisCapability,
    program: String,
    args: Vec<String>,
    timeout_ms: u64,
}

impl CommandProvider {
    pub fn new(
        name: impl Into<String>,
        capability: AnalysisCapability,
        program: impl Into<String>,
        args: Vec<String>,
        timeout_ms: u64,
    ) -> Self {
        Self {
            name: name.into(),
            capability,
            program: program.into(),
            args,
            timeout_ms,
        }
    }
}

fn request_json(request: &ProviderRequest) -> Vec<u8> {
    serde_json::json!({
        "task_id": request.task_id,
        "capability": request.capability.as_str(),
        "input_ref": request.input_ref,
        "source_ref": request.source_ref,
        "asset_id": request.asset_id,
        "project_id": request.project_id,
        "metadata": request.metadata,
    })
    .to_string()
    .into_bytes()
}

fn read_limited<R: std::io::Read>(mut reader: R, limit: usize) -> (Vec<u8>, bool) {
    let mut captured = Vec::new();
    let mut truncated = false;
    let mut buffer = [0u8; 8192];
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                let remaining = limit.saturating_sub(captured.len());
                if remaining > 0 {
                    captured.extend_from_slice(&buffer[..read.min(remaining)]);
                }
                if read > remaining {
                    truncated = true;
                }
            }
            Err(_) => break,
        }
    }
    (captured, truncated)
}

fn parse_command_output(stdout: &[u8]) -> Result<ProviderOutput, ProviderError> {
    let value: serde_json::Value = serde_json::from_slice(stdout)
        .map_err(|e| ProviderError::InvalidOutput(format!("stdout is not JSON: {e}")))?;
    let object = value
        .as_object()
        .ok_or_else(|| ProviderError::InvalidOutput("provider output must be an object".into()))?;
    let model = object
        .get("model")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| ProviderError::InvalidOutput("model is required".into()))?
        .to_string();
    let payload = object
        .get("payload")
        .cloned()
        .ok_or_else(|| ProviderError::InvalidOutput("payload is required".into()))?;
    if !payload.is_object() {
        return Err(ProviderError::InvalidOutput(
            "payload must be a JSON object".into(),
        ));
    }
    let confidence = object
        .get("confidence")
        .and_then(serde_json::Value::as_f64)
        .ok_or_else(|| ProviderError::InvalidOutput("confidence is required".into()))?;
    let mut regions = Vec::new();
    if let Some(raw_regions) = object.get("regions") {
        let raw_regions = raw_regions
            .as_array()
            .ok_or_else(|| ProviderError::InvalidOutput("regions must be an array".into()))?;
        for (index, raw) in raw_regions.iter().enumerate() {
            let raw = raw.as_object().ok_or_else(|| {
                ProviderError::InvalidOutput(format!("region {index} must be an object"))
            })?;
            let label = raw
                .get("label")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| {
                    ProviderError::InvalidOutput(format!("region {index} label is required"))
                })?
                .to_string();
            let region_confidence = raw
                .get("confidence")
                .and_then(serde_json::Value::as_f64)
                .ok_or_else(|| {
                    ProviderError::InvalidOutput(format!("region {index} confidence is required"))
                })?;
            let bbox = raw
                .get("bbox")
                .and_then(serde_json::Value::as_object)
                .ok_or_else(|| {
                    ProviderError::InvalidOutput(format!("region {index} bbox is required"))
                })?;
            let number = |key: &str| -> Result<f64, ProviderError> {
                bbox.get(key)
                    .and_then(serde_json::Value::as_f64)
                    .ok_or_else(|| {
                        ProviderError::InvalidOutput(format!(
                            "region {index} bbox.{key} is required"
                        ))
                    })
            };
            let space = bbox
                .get("space")
                .and_then(serde_json::Value::as_str)
                .ok_or_else(|| {
                    ProviderError::InvalidOutput(format!("region {index} bbox.space is required"))
                })?;
            let space = di_domain::CoordinateSpace::parse(space)
                .map_err(|e| ProviderError::InvalidOutput(e.to_string()))?;
            let image_width = bbox
                .get("image_width")
                .and_then(serde_json::Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .ok_or_else(|| {
                    ProviderError::InvalidOutput(format!(
                        "region {index} bbox.image_width is required"
                    ))
                })?;
            let image_height = bbox
                .get("image_height")
                .and_then(serde_json::Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .ok_or_else(|| {
                    ProviderError::InvalidOutput(format!(
                        "region {index} bbox.image_height is required"
                    ))
                })?;
            let image_size = di_domain::ImageSize::new(image_width, image_height)
                .map_err(|e| ProviderError::InvalidOutput(e.to_string()))?;
            let bbox = di_domain::BoundingBox::new(
                number("x")?,
                number("y")?,
                number("width")?,
                number("height")?,
                space,
                image_size,
            )
            .map_err(|e| ProviderError::InvalidOutput(e.to_string()))?;
            let parent_index = match raw.get("parent_index") {
                None | Some(serde_json::Value::Null) => None,
                Some(value) => Some(
                    value
                        .as_u64()
                        .and_then(|v| usize::try_from(v).ok())
                        .ok_or_else(|| {
                            ProviderError::InvalidOutput(format!(
                                "region {index} parent_index must be a non-negative integer"
                            ))
                        })?,
                ),
            };
            regions.push(ProviderRegion {
                label,
                bbox,
                confidence: region_confidence,
                parent_index,
            });
        }
    }
    let output = ProviderOutput {
        model,
        payload,
        confidence,
        regions,
    };
    output.validate()?;
    Ok(output)
}

impl Provider for CommandProvider {
    fn name(&self) -> &str {
        &self.name
    }
    fn capability(&self) -> AnalysisCapability {
        self.capability
    }
    fn analyze(
        &self,
        request: &ProviderRequest,
        cancel: &CancelToken,
    ) -> Result<ProviderOutput, ProviderError> {
        if cancel.is_cancelled() {
            return Err(ProviderError::Cancelled);
        }
        if self.program.trim().is_empty() {
            return Err(ProviderError::NotConfigured);
        }
        if request.capability != self.capability {
            return Err(ProviderError::InvalidOutput(format!(
                "provider {} handles {}, request asked for {}",
                self.name,
                self.capability.as_str(),
                request.capability.as_str()
            )));
        }
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut child = Command::new(&self.program)
            .args(&self.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| ProviderError::Permanent(format!("spawn {}: {e}", self.program)))?;
        let input = request_json(request);
        let mut stdin = child.stdin.take().expect("piped stdin");
        let writer = std::thread::spawn(move || {
            let _ = stdin.write_all(&input);
            let _ = stdin.flush();
        });
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let stdout_reader =
            std::thread::spawn(move || read_limited(stdout, MAX_PROVIDER_STDOUT_BYTES));
        let stderr_reader =
            std::thread::spawn(move || read_limited(stderr, MAX_PROVIDER_STDERR_BYTES));
        let deadline =
            (self.timeout_ms > 0).then(|| Instant::now() + Duration::from_millis(self.timeout_ms));
        // shortcut: kill targets the direct child; configured adapters must exec or supervise grandchildren.
        let status = loop {
            if cancel.is_cancelled() {
                let _ = child.kill();
                let _ = child.wait();
                let _ = writer.join();
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err(ProviderError::Cancelled);
            }
            if deadline.is_some_and(|d| Instant::now() >= d) {
                let _ = child.kill();
                let _ = child.wait();
                let _ = writer.join();
                let _ = stdout_reader.join();
                let _ = stderr_reader.join();
                return Err(ProviderError::Timeout);
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => std::thread::sleep(Duration::from_millis(5)),
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(ProviderError::Permanent(format!("wait provider: {e}")));
                }
            }
        };
        let _ = writer.join();
        let (stdout, stdout_truncated) = stdout_reader
            .join()
            .map_err(|_| ProviderError::Permanent("stdout reader panicked".into()))?;
        let (stderr, _) = stderr_reader
            .join()
            .map_err(|_| ProviderError::Permanent("stderr reader panicked".into()))?;
        if !status.success() {
            return Err(ProviderError::Permanent(format!(
                "provider exited with {status}: {}",
                String::from_utf8_lossy(&stderr).trim()
            )));
        }
        if stdout_truncated {
            return Err(ProviderError::InvalidOutput(format!(
                "stdout exceeds {MAX_PROVIDER_STDOUT_BYTES} bytes"
            )));
        }
        parse_command_output(&stdout)
    }
}

impl From<DomainError> for ProviderError {
    fn from(value: DomainError) -> Self {
        Self::InvalidOutput(value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn cancelled_parent_propagates_to_child() {
        let parent = CancelToken::new();
        let child = parent.child();
        assert!(!child.is_cancelled());
        parent.cancel();
        assert!(child.is_cancelled());
    }

    #[test]
    fn timeout_does_not_block_next_attempt() {
        let calls = Arc::new(AtomicUsize::new(0));
        let shared = Arc::clone(&calls);
        let started = Instant::now();
        let result = execute_with_retry(
            &RetryPolicy::new(30, 2, 0),
            &CancelToken::new(),
            move |attempt, cancel| {
                shared.fetch_add(1, Ordering::SeqCst);
                if attempt == 1 {
                    std::thread::sleep(Duration::from_millis(300));
                }
                if cancel.is_cancelled() {
                    return Err(ProviderError::Cancelled);
                }
                Ok(attempt)
            },
        );
        assert_eq!(result.unwrap(), 2);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert!(
            started.elapsed() < Duration::from_millis(200),
            "second attempt waited on timed-out attempt: {:?}",
            started.elapsed()
        );
    }
}

#[cfg(all(test, unix))]
mod command_provider_tests {
    use super::*;

    fn request() -> ProviderRequest {
        ProviderRequest {
            task_id: "task-1".into(),
            capability: AnalysisCapability::Ocr,
            input_ref: "asset://a/image.png".into(),
            source_ref: "file://source".into(),
            asset_id: Some("a".into()),
            project_id: "prj-1".into(),
            metadata: serde_json::json!({"page": 1}),
        }
    }

    #[test]
    fn command_provider_parses_structured_output() {
        let json = r#"{"model":"ocr-v1","payload":{"text":"Login"},"confidence":0.9,"regions":[{"label":"button","confidence":0.8,"bbox":{"x":1,"y":2,"width":10,"height":20,"space":"image_pixels","image_width":100,"image_height":200}}]}"#;
        let script = format!("cat >/dev/null; printf '%s' '{json}'");
        let provider = CommandProvider::new(
            "test-ocr",
            AnalysisCapability::Ocr,
            "sh",
            vec!["-c".into(), script],
            1000,
        );
        let output = provider.analyze(&request(), &CancelToken::new()).unwrap();
        assert_eq!(output.model, "ocr-v1");
        assert_eq!(output.payload["text"], "Login");
        assert_eq!(output.regions.len(), 1);
        assert_eq!(output.regions[0].label, "button");
        assert_eq!(output.regions[0].bbox.width, 10.0);
    }

    #[test]
    fn command_provider_invalid_output_and_nonzero_exit_fail() {
        let invalid = CommandProvider::new(
            "bad",
            AnalysisCapability::Ocr,
            "sh",
            vec!["-c".into(), "cat >/dev/null; printf 'not-json'".into()],
            1000,
        );
        assert!(matches!(
            invalid.analyze(&request(), &CancelToken::new()),
            Err(ProviderError::InvalidOutput(_))
        ));
        let failing = CommandProvider::new(
            "fail",
            AnalysisCapability::Ocr,
            "sh",
            vec!["-c".into(), "cat >/dev/null; echo boom >&2; exit 3".into()],
            1000,
        );
        let err = failing
            .analyze(&request(), &CancelToken::new())
            .unwrap_err();
        assert!(matches!(err, ProviderError::Permanent(_)));
        assert!(err.to_string().contains("boom"));
    }

    #[test]
    fn command_provider_kills_timed_out_and_cancelled_children() {
        let provider = CommandProvider::new(
            "slow",
            AnalysisCapability::Ocr,
            "sh",
            vec!["-c".into(), "sleep 10".into()],
            60,
        );
        let started = Instant::now();
        assert!(matches!(
            provider.analyze(&request(), &CancelToken::new()),
            Err(ProviderError::Timeout)
        ));
        assert!(started.elapsed() < Duration::from_secs(2));
        let cancel = CancelToken::new();
        cancel.cancel();
        let provider = CommandProvider::new(
            "slow",
            AnalysisCapability::Ocr,
            "sh",
            vec!["-c".into(), "sleep 10".into()],
            10_000,
        );
        assert!(matches!(
            provider.analyze(&request(), &cancel),
            Err(ProviderError::Cancelled)
        ));
        let provider = CommandProvider::new(
            "slow",
            AnalysisCapability::Ocr,
            "sh",
            vec!["-c".into(), "sleep 10".into()],
            10_000,
        );
        let cancel = CancelToken::new();
        let child_cancel = cancel.clone();
        let started = Instant::now();
        let handle = std::thread::spawn(move || provider.analyze(&request(), &child_cancel));
        std::thread::sleep(Duration::from_millis(40));
        cancel.cancel();
        assert!(matches!(
            handle.join().unwrap(),
            Err(ProviderError::Cancelled)
        ));
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}
