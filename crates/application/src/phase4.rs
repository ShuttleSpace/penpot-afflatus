//! Phase 4 application services: direction proposals and the project token lifecycle.
use crate::phase2::next_id;
use crate::{AppError, Clock};
use di_domain::{diff_token_sets, DesignToken, TokenConsumer, TokenSet, TokenSetUpdate};
use di_intelligence::{DirectionProposal, DirectionStatus};
use std::sync::Mutex;

pub trait DirectionPort: Send + Sync {
    fn insert_direction(&self, proposal: &DirectionProposal) -> Result<(), AppError>;
    fn update_direction(&self, proposal: &DirectionProposal) -> Result<(), AppError>;
    fn get_direction(&self, id: &str) -> Result<Option<DirectionProposal>, AppError>;
    fn list_directions(&self, project_id: &str) -> Result<Vec<DirectionProposal>, AppError>;
}

impl<T: DirectionPort + ?Sized> DirectionPort for &T {
    fn insert_direction(&self, proposal: &DirectionProposal) -> Result<(), AppError> {
        (**self).insert_direction(proposal)
    }
    fn update_direction(&self, proposal: &DirectionProposal) -> Result<(), AppError> {
        (**self).update_direction(proposal)
    }
    fn get_direction(&self, id: &str) -> Result<Option<DirectionProposal>, AppError> {
        (**self).get_direction(id)
    }
    fn list_directions(&self, project_id: &str) -> Result<Vec<DirectionProposal>, AppError> {
        (**self).list_directions(project_id)
    }
}

impl<T: TokenPort + ?Sized> TokenPort for &T {
    fn insert_token_set(&self, set: &TokenSet) -> Result<(), AppError> {
        (**self).insert_token_set(set)
    }
    fn get_token_set(&self, project_id: &str, version: u32) -> Result<Option<TokenSet>, AppError> {
        (**self).get_token_set(project_id, version)
    }
    fn latest_token_set(&self, project_id: &str) -> Result<Option<TokenSet>, AppError> {
        (**self).latest_token_set(project_id)
    }
    fn list_token_sets(&self, project_id: &str) -> Result<Vec<TokenSet>, AppError> {
        (**self).list_token_sets(project_id)
    }
    fn set_token_set_approval(
        &self,
        project_id: &str,
        version: u32,
        approved: bool,
    ) -> Result<(), AppError> {
        (**self).set_token_set_approval(project_id, version, approved)
    }
}

pub struct DirectionService<D: DirectionPort> {
    store: D,
    clock: Box<dyn Clock>,
}

impl<D: DirectionPort> DirectionService<D> {
    pub fn new(store: D, clock: Box<dyn Clock>) -> Self {
        Self { store, clock }
    }

    /// An agent may only create a proposal; approval is a separate human action.
    pub fn propose(
        &self,
        project_id: &str,
        title: &str,
        visual_language: &str,
        facts: Vec<String>,
        assumptions: Vec<String>,
        inferences: Vec<di_intelligence::Inference>,
        decisions: Vec<di_intelligence::DirectionDecision>,
        reference_cases: Vec<di_intelligence::ReferenceCaseLanguage>,
        mix_reason: Option<String>,
        proposed_by: &str,
    ) -> Result<DirectionProposal, AppError> {
        if proposed_by.trim().is_empty() {
            return Err(AppError::Validation("proposed_by is required".into()));
        }
        let now = self.clock.now();
        let existing = self.store.list_directions(project_id)?;
        let version = existing
            .iter()
            .map(|p| p.version)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let proposal = DirectionProposal::new(
            next_id("dir", now),
            project_id,
            title,
            visual_language,
            facts,
            assumptions,
            inferences,
            decisions,
            reference_cases,
            mix_reason,
            proposed_by,
            version,
            now,
        )
        .map_err(AppError::Validation)?;
        self.store.insert_direction(&proposal)?;
        Ok(proposal)
    }

    /// Approval requires an explicit human actor; an agent identity is rejected.
    pub fn approve(&self, id: &str, approved_by: &str) -> Result<DirectionProposal, AppError> {
        require_human_approver(approved_by, "direction approval")?;
        let mut proposal = self
            .store
            .get_direction(id)?
            .ok_or_else(|| AppError::NotFound(format!("direction {id}")))?;
        proposal
            .mark_approved(approved_by, self.clock.now())
            .map_err(AppError::Validation)?;
        self.store.update_direction(&proposal)?;
        Ok(proposal)
    }

    pub fn supersede(&self, id: &str) -> Result<DirectionProposal, AppError> {
        let mut proposal = self
            .store
            .get_direction(id)?
            .ok_or_else(|| AppError::NotFound(format!("direction {id}")))?;
        proposal.mark_superseded().map_err(AppError::Validation)?;
        self.store.update_direction(&proposal)?;
        Ok(proposal)
    }

    pub fn get(&self, id: &str) -> Result<DirectionProposal, AppError> {
        self.store
            .get_direction(id)?
            .ok_or_else(|| AppError::NotFound(format!("direction {id}")))
    }

    pub fn list(&self, project_id: &str) -> Result<Vec<DirectionProposal>, AppError> {
        self.store.list_directions(project_id)
    }

    pub fn approved(&self, project_id: &str) -> Result<Option<DirectionProposal>, AppError> {
        Ok(self
            .store
            .list_directions(project_id)?
            .into_iter()
            .find(|p| p.status == DirectionStatus::Approved))
    }
}

fn require_human_approver(actor: &str, action: &str) -> Result<(), AppError> {
    let actor = actor.trim();
    if actor.is_empty() || actor.to_ascii_lowercase().starts_with("agent:") {
        return Err(AppError::Forbidden(format!(
            "{action} requires a human approver"
        )));
    }
    Ok(())
}

pub trait TokenPort: Send + Sync {
    fn insert_token_set(&self, set: &TokenSet) -> Result<(), AppError>;
    fn get_token_set(&self, project_id: &str, version: u32) -> Result<Option<TokenSet>, AppError>;
    fn latest_token_set(&self, project_id: &str) -> Result<Option<TokenSet>, AppError>;
    fn list_token_sets(&self, project_id: &str) -> Result<Vec<TokenSet>, AppError>;
    /// Records approval on a stored version without rewriting its content.
    fn set_token_set_approval(
        &self,
        project_id: &str,
        version: u32,
        approved: bool,
    ) -> Result<(), AppError>;
}

pub struct TokenService<T: TokenPort> {
    store: T,
}

impl<T: TokenPort> TokenService<T> {
    pub fn new(store: T) -> Self {
        Self { store }
    }

    /// A token set becomes a new immutable version; approved versions are never rewritten.
    pub fn save_draft(&self, set: TokenSet) -> Result<TokenSet, AppError> {
        if set.approved {
            return Err(AppError::Validation(
                "a draft token set cannot be approved on save".into(),
            ));
        }
        set.validate()?;
        let latest = self.store.latest_token_set(&set.project_id)?;
        let next_version = latest.as_ref().map(|s| s.version).unwrap_or(0) + 1;
        if set.version != next_version {
            return Err(AppError::Conflict(format!(
                "expected token version {next_version}, got {}",
                set.version
            )));
        }
        self.store.insert_token_set(&set)?;
        Ok(set)
    }

    /// Approval is a human action; agent identities are rejected.
    pub fn approve(
        &self,
        project_id: &str,
        version: u32,
        approved_by: &str,
    ) -> Result<TokenSet, AppError> {
        require_human_approver(approved_by, "token set approval")?;
        let set = self
            .store
            .get_token_set(project_id, version)?
            .ok_or_else(|| AppError::NotFound(format!("token set {project_id}@{version}")))?;
        self.store
            .set_token_set_approval(project_id, version, true)?;
        self.version(project_id, version)
    }

    /// Returns the diff and impacted consumers for a proposed replacement of the latest version.
    pub fn preview_update(
        &self,
        project_id: &str,
        tokens: Vec<DesignToken>,
        consumers: Vec<TokenConsumer>,
    ) -> Result<TokenSetUpdate, AppError> {
        let current = self.store.latest_token_set(project_id)?;
        let current =
            current.ok_or_else(|| AppError::NotFound(format!("token set {project_id}")))?;
        let next = TokenSet {
            project_id: project_id.to_string(),
            version: current.version + 1,
            tokens,
            consumers,
            approved: false,
        };
        next.validate()?;
        Ok(TokenSetUpdate {
            diff: diff_token_sets(&current, &next),
        })
    }

    pub fn latest(&self, project_id: &str) -> Result<TokenSet, AppError> {
        self.store
            .latest_token_set(project_id)?
            .ok_or_else(|| AppError::NotFound(format!("token set {project_id}")))
    }

    pub fn version(&self, project_id: &str, version: u32) -> Result<TokenSet, AppError> {
        self.store
            .get_token_set(project_id, version)?
            .ok_or_else(|| AppError::NotFound(format!("token set {project_id}@{version}")))
    }
}

/// Simple in-memory ports used by the workspace composition and the Phase 4 tests.
#[derive(Default)]
pub struct InMemoryPhase4Store {
    directions: Mutex<Vec<DirectionProposal>>,
    token_sets: Mutex<Vec<TokenSet>>,
}

impl InMemoryPhase4Store {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn token_set_count(&self) -> usize {
        self.token_sets.lock().map(|v| v.len()).unwrap_or(0)
    }
}

impl DirectionPort for InMemoryPhase4Store {
    fn insert_direction(&self, proposal: &DirectionProposal) -> Result<(), AppError> {
        let mut directions = self
            .directions
            .lock()
            .map_err(|_| AppError::Storage("direction store poisoned".into()))?;
        if directions.iter().any(|p| p.id == proposal.id) {
            return Err(AppError::Conflict(format!(
                "direction {} already exists",
                proposal.id
            )));
        }
        directions.push(proposal.clone());
        Ok(())
    }

    fn update_direction(&self, proposal: &DirectionProposal) -> Result<(), AppError> {
        let mut directions = self
            .directions
            .lock()
            .map_err(|_| AppError::Storage("direction store poisoned".into()))?;
        let slot = directions
            .iter_mut()
            .find(|p| p.id == proposal.id)
            .ok_or_else(|| AppError::NotFound(format!("direction {}", proposal.id)))?;
        *slot = proposal.clone();
        Ok(())
    }

    fn get_direction(&self, id: &str) -> Result<Option<DirectionProposal>, AppError> {
        let directions = self
            .directions
            .lock()
            .map_err(|_| AppError::Storage("direction store poisoned".into()))?;
        Ok(directions.iter().find(|p| p.id == id).cloned())
    }

    fn list_directions(&self, project_id: &str) -> Result<Vec<DirectionProposal>, AppError> {
        let directions = self
            .directions
            .lock()
            .map_err(|_| AppError::Storage("direction store poisoned".into()))?;
        let mut list: Vec<_> = directions
            .iter()
            .filter(|p| p.project_id == project_id)
            .cloned()
            .collect();
        list.sort_by_key(|p| p.version);
        Ok(list)
    }
}

impl TokenPort for InMemoryPhase4Store {
    fn insert_token_set(&self, set: &TokenSet) -> Result<(), AppError> {
        let mut sets = self
            .token_sets
            .lock()
            .map_err(|_| AppError::Storage("token store poisoned".into()))?;
        if sets
            .iter()
            .any(|s| s.project_id == set.project_id && s.version == set.version)
        {
            return Err(AppError::Conflict(format!(
                "token set {}@{} already exists",
                set.project_id, set.version
            )));
        }
        sets.push(set.clone());
        Ok(())
    }

    fn set_token_set_approval(
        &self,
        project_id: &str,
        version: u32,
        approved: bool,
    ) -> Result<(), AppError> {
        let mut sets = self
            .token_sets
            .lock()
            .map_err(|_| AppError::Storage("token store poisoned".into()))?;
        let set = sets
            .iter_mut()
            .find(|s| s.project_id == project_id && s.version == version)
            .ok_or_else(|| AppError::NotFound(format!("token set {project_id}@{version}")))?;
        set.approved = approved;
        Ok(())
    }

    fn get_token_set(&self, project_id: &str, version: u32) -> Result<Option<TokenSet>, AppError> {
        let sets = self
            .token_sets
            .lock()
            .map_err(|_| AppError::Storage("token store poisoned".into()))?;
        Ok(sets
            .iter()
            .find(|s| s.project_id == project_id && s.version == version)
            .cloned())
    }

    fn latest_token_set(&self, project_id: &str) -> Result<Option<TokenSet>, AppError> {
        let sets = self
            .token_sets
            .lock()
            .map_err(|_| AppError::Storage("token store poisoned".into()))?;
        Ok(sets
            .iter()
            .filter(|s| s.project_id == project_id)
            .max_by_key(|s| s.version)
            .cloned())
    }

    fn list_token_sets(&self, project_id: &str) -> Result<Vec<TokenSet>, AppError> {
        let sets = self
            .token_sets
            .lock()
            .map_err(|_| AppError::Storage("token store poisoned".into()))?;
        let mut list: Vec<_> = sets
            .iter()
            .filter(|s| s.project_id == project_id)
            .cloned()
            .collect();
        list.sort_by_key(|s| s.version);
        Ok(list)
    }
}
