//! Transport composition root. Desktop, CLI, REST and MCP adapters all delegate policy and
//! state changes to the same `di_application::Application` facade.
use di_application::{AppError, Application, RightsPort};
use di_domain::{AssetId, AuthorizationRequest, Operation, SourceId, SubjectType};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adapter {
    Desktop,
    Cli,
    Rest,
    Mcp,
}

pub struct Workbench<S: RightsPort> {
    facade: Application<S>,
}

impl<S: RightsPort> Workbench<S> {
    pub fn new(facade: Application<S>) -> Self {
        Self { facade }
    }

    pub fn facade(&self) -> &Application<S> {
        &self.facade
    }

    /// All transports enter authorization here; the adapter label is never trusted as authority.
    pub fn authorize(
        &self,
        _adapter: Adapter,
        subject_type: SubjectType,
        subject_id: &str,
        request: AuthorizationRequest<'_>,
    ) -> Result<(), AppError> {
        self.facade.authorize(subject_type, subject_id, request)
    }

    pub fn check_asset_access(
        &self,
        _adapter: Adapter,
        subject_type: SubjectType,
        subject_id: &str,
        asset_id: &AssetId,
        operation: Operation,
        request_id: Option<String>,
    ) -> Result<(), AppError> {
        self.facade
            .check_asset_access(subject_type, subject_id, asset_id, operation, request_id)
    }

    pub fn revoke_source(
        &self,
        _adapter: Adapter,
        subject_type: SubjectType,
        subject_id: &str,
        source_id: &SourceId,
        request_id: Option<String>,
    ) -> Result<di_application::RevocationOutcome, AppError> {
        self.facade
            .revoke_source(subject_type, subject_id, source_id, request_id)
    }
}

pub mod competitor;
pub mod extraction_provider;
#[cfg(feature = "mcp")]
pub mod mcp_executor;
pub mod phase2;
#[cfg(feature = "mcp")]
pub mod penpot_settings;
pub mod phase7;
