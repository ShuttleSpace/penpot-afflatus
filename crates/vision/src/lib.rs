//! Provider port and private OCR/vision provider types. Nothing here is a domain or DTO type.
use di_domain::{AnalysisCapability, BoundingBox, DomainError};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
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

#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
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
pub fn execute_with_retry<T, F>(
    policy: &RetryPolicy,
    cancel: &CancelToken,
    call: F,
) -> Result<T, ProviderError>
where
    T: Send + 'static,
    F: Fn(u32) -> Result<T, ProviderError> + Send + 'static,
{
    let call = Arc::new(Mutex::new(call));
    let attempts = policy.max_attempts.max(1);
    let mut last_error = ProviderError::Transient("no attempt ran".into());
    for attempt in 1..=attempts {
        if cancel.is_cancelled() {
            return Err(ProviderError::Cancelled);
        }
        let (tx, rx) = mpsc::channel();
        let shared = Arc::clone(&call);
        // Detach on timeout/cancel: the provider must not block the caller.
        std::thread::spawn(move || {
            let result = match shared.lock() {
                Ok(guard) => guard(attempt),
                Err(_) => Err(ProviderError::Permanent("provider closure panicked".into())),
            };
            let _ = tx.send(result);
        });
        let deadline = (policy.timeout_ms > 0)
            .then(|| Instant::now() + Duration::from_millis(policy.timeout_ms));
        let outcome = loop {
            if cancel.is_cancelled() {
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

impl From<DomainError> for ProviderError {
    fn from(value: DomainError) -> Self {
        Self::InvalidOutput(value.to_string())
    }
}
