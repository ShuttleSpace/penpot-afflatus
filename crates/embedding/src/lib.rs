//! Local deterministic embedding provider and an explicit no-key fallback.
use di_domain::AnalysisCapability;
use di_vision::{
    execute_with_retry, CancelToken, Provider, ProviderError, ProviderOutput, ProviderRequest,
    RetryPolicy,
};
use std::sync::Arc;

pub const EMBEDDING_DIM: usize = 16;

/// Local, dependency-free embedding used when external providers are intentionally not configured.
/// Not semantic: it exists for deterministic vector-path tests and offline demos.
pub fn deterministic_embedding(text: &str) -> Vec<f32> {
    let mut vector = vec![0.0_f32; EMBEDDING_DIM];
    for token in text.split_whitespace() {
        let mut hash: u64 = 0xcbf29ce484222325;
        for byte in token.as_bytes() {
            hash ^= *byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        let index = (hash as usize) % EMBEDDING_DIM;
        let sign = if (hash >> 8) & 1 == 0 { 1.0 } else { -1.0 };
        vector[index] += sign;
    }
    let norm = vector.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm > 0.0 {
        for value in &mut vector {
            *value /= norm;
        }
    }
    vector
}

pub struct NoEmbeddingProvider;

impl Provider for NoEmbeddingProvider {
    fn name(&self) -> &str {
        "none"
    }
    fn capability(&self) -> AnalysisCapability {
        AnalysisCapability::Embedding
    }
    fn analyze(
        &self,
        _request: &ProviderRequest,
        _cancel: &CancelToken,
    ) -> Result<ProviderOutput, ProviderError> {
        Err(ProviderError::NotConfigured)
    }
}

/// Convenience helper that runs the provider with the shared retry/cancel/timeout policy.
pub fn embed_or_skip(
    provider: Arc<dyn Provider>,
    request: ProviderRequest,
    policy: &RetryPolicy,
) -> Result<ProviderOutput, ProviderError> {
    execute_with_retry(policy, &CancelToken::new(), move |_, cancel| {
        provider.analyze(&request, cancel)
    })
}

pub struct HashEmbeddingProvider;

impl Provider for HashEmbeddingProvider {
    fn name(&self) -> &str {
        "hash"
    }
    fn capability(&self) -> AnalysisCapability {
        AnalysisCapability::Embedding
    }
    fn analyze(
        &self,
        request: &ProviderRequest,
        cancel: &CancelToken,
    ) -> Result<ProviderOutput, ProviderError> {
        if cancel.is_cancelled() {
            return Err(ProviderError::Cancelled);
        }
        let text = request
            .metadata
            .get("text")
            .and_then(|v| v.as_str())
            .or_else(|| {
                request
                    .metadata
                    .get("inputs")
                    .and_then(|v| v.as_array())
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_str())
            })
            .unwrap_or(&request.input_ref);
        let vector = deterministic_embedding(text)
            .into_iter()
            .map(|v| v as f64)
            .collect::<Vec<_>>();
        Ok(ProviderOutput {
            model: "deterministic-hash-v1".into(),
            payload: serde_json::json!({"vector": vector, "dim": EMBEDDING_DIM}),
            confidence: 1.0,
            regions: Vec::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use di_domain::AnalysisCapability;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    fn request() -> ProviderRequest {
        ProviderRequest {
            task_id: "task-1".into(),
            capability: AnalysisCapability::Embedding,
            input_ref: "input-1".into(),
            source_ref: "source-1".into(),
            asset_id: None,
            project_id: "project-1".into(),
            metadata: serde_json::json!({"text": "quiet grid"}),
        }
    }

    struct FlakyProvider {
        calls: Arc<AtomicUsize>,
    }

    impl Provider for FlakyProvider {
        fn name(&self) -> &str {
            "flaky"
        }
        fn capability(&self) -> AnalysisCapability {
            AnalysisCapability::Embedding
        }
        fn analyze(
            &self,
            _request: &ProviderRequest,
            _cancel: &CancelToken,
        ) -> Result<ProviderOutput, ProviderError> {
            if self.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                return Err(ProviderError::Transient("try again".into()));
            }
            Ok(ProviderOutput {
                model: "test-provider".into(),
                payload: serde_json::json!({"vector": [1.0, 0.0]}),
                confidence: 0.9,
                regions: Vec::new(),
            })
        }
    }

    struct SlowProvider;

    impl Provider for SlowProvider {
        fn name(&self) -> &str {
            "slow"
        }
        fn capability(&self) -> AnalysisCapability {
            AnalysisCapability::Embedding
        }
        fn analyze(
            &self,
            _request: &ProviderRequest,
            _cancel: &CancelToken,
        ) -> Result<ProviderOutput, ProviderError> {
            std::thread::sleep(Duration::from_millis(300));
            Ok(ProviderOutput {
                model: "slow-provider".into(),
                payload: serde_json::json!({}),
                confidence: 0.5,
                regions: Vec::new(),
            })
        }
    }

    #[test]
    fn embed_or_skip_retries_transient_errors() {
        let calls = Arc::new(AtomicUsize::new(0));
        let provider: Arc<dyn Provider> = Arc::new(FlakyProvider {
            calls: Arc::clone(&calls),
        });
        let output = embed_or_skip(provider, request(), &RetryPolicy::new(200, 2, 0)).unwrap();
        assert_eq!(output.model, "test-provider");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn embed_or_skip_enforces_timeout() {
        let started = Instant::now();
        let result = embed_or_skip(
            Arc::new(SlowProvider),
            request(),
            &RetryPolicy::new(20, 1, 0),
        );
        assert_eq!(result.unwrap_err(), ProviderError::Timeout);
        assert!(started.elapsed() < Duration::from_millis(200));
    }

    #[test]
    fn missing_provider_does_not_retry() {
        let started = Instant::now();
        let result = embed_or_skip(
            Arc::new(NoEmbeddingProvider),
            request(),
            &RetryPolicy::new(500, 3, 100),
        );
        assert_eq!(result.unwrap_err(), ProviderError::NotConfigured);
        assert!(started.elapsed() < Duration::from_millis(100));
    }
}
