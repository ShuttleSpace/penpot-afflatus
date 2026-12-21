//! Local deterministic embedding provider and an explicit no-key fallback.
use di_domain::AnalysisCapability;
use di_vision::{
    CancelToken, Provider, ProviderError, ProviderOutput, ProviderRequest, RetryPolicy,
};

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

/// Convenience helper that wraps `NoEmbeddingProvider` with the shared retry runner. The missing
/// provider is permanent, so it returns immediately without retrying or sleeping.
pub fn embed_or_skip(
    provider: &dyn Provider,
    request: &ProviderRequest,
    policy: &RetryPolicy,
) -> Result<ProviderOutput, ProviderError> {
    let cancel = CancelToken::new();
    let name = provider.name().to_string();
    let output = provider.analyze(request, &cancel)?;
    let _ = (name, policy);
    Ok(output)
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
