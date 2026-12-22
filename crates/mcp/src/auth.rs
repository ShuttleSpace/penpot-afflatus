//! Caller identity and transport authentication. No tool bypasses this gate.
use crate::catalog::ToolSpec;
use di_application::RightsPort;
use di_application::{AppError, Application};
use di_domain::{AuthorizationRequest, SubjectType};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Caller {
    pub subject_type: SubjectType,
    pub subject_id: String,
}

#[derive(Debug, Clone)]
pub struct TransportAuth {
    /// SHA-256 of the accepted bearer token. Stored as a digest so a token never
    /// appears in a log, error message or configuration dump.
    token_hash: [u8; 32],
    pub loopback_only: bool,
}

impl TransportAuth {
    pub fn new(token: &str, loopback_only: bool) -> Self {
        let digest = Sha256::digest(token.as_bytes());
        let mut token_hash = [0u8; 32];
        token_hash.copy_from_slice(&digest);
        Self {
            token_hash,
            loopback_only,
        }
    }

    pub fn authenticate(&self, token: &str, peer_is_loopback: bool) -> Result<(), AppError> {
        if self.loopback_only && !peer_is_loopback {
            return Err(AppError::Forbidden("TRANSPORT_NOT_LOOPBACK".into()));
        }
        let digest = Sha256::digest(token.as_bytes());
        if digest.as_slice() == self.token_hash {
            Ok(())
        } else {
            Err(AppError::Forbidden("UNAUTHENTICATED".into()))
        }
    }
}

/// Authorize a catalog tool through the same Application facade the UI uses.
pub fn authorize_tool<S: RightsPort>(
    app: &Application<S>,
    caller: &Caller,
    spec: &ToolSpec,
    resource_id: &str,
) -> Result<(), AppError> {
    if crate::catalog::HUMAN_ONLY_TOOLS.contains(&spec.name)
        && !matches!(caller.subject_type, SubjectType::HumanUser)
    {
        return Err(AppError::Forbidden("HUMAN_ONLY_TOOL".into()));
    }
    app.authorize(
        caller.subject_type,
        &caller.subject_id,
        AuthorizationRequest {
            capability: spec.capability,
            action: spec.use_case,
            resource_id,
        },
    )
}

/// Authorize a resource read. Resource URIs use the same grants, never a special path.
pub fn authorize_resource<S: RightsPort>(
    app: &Application<S>,
    caller: &Caller,
    capability: &str,
    resource_id: &str,
) -> Result<(), AppError> {
    app.authorize(
        caller.subject_type,
        &caller.subject_id,
        AuthorizationRequest {
            capability,
            action: "resource.read",
            resource_id,
        },
    )
}
