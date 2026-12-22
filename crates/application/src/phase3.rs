//! Phase 3 application services: analysis tasks, observations, verification, research board.
use crate::phase2::{next_id, ProjectPort};
use crate::{AppError, Clock, RightsPort};
use chrono::{DateTime, Utc};
use di_domain::{
    validate_region_tree, AnalysisCapability, AnalysisTask, AnalysisTaskStatus, BoundingBox,
    EntityKind, Observation, ObservationFact, ObservationStatus, Operation, PolicySnapshotId,
    ProjectId, Region, SubjectType, VerificationAction, VerificationEvent,
};
use di_intelligence::{
    compare_cases, CaseComparison, CaseSnapshot, ReferenceExport, ReferenceLock, ResearchResult,
    ResearchRun, ResearchStatus,
};
use di_vision::{
    execute_with_retry, CancelToken, Provider, ProviderError, ProviderRequest, RetryPolicy,
};
use std::sync::Arc;

pub struct EvidenceRights {
    pub id: String,
    pub policy_snapshot_id: Option<String>,
    pub policy_invalidated_at: Option<DateTime<Utc>>,
}

pub trait Phase3Store: Send + Sync {
    fn insert_analysis_task(&self, task: &AnalysisTask) -> Result<(), AppError>;
    fn get_analysis_task(&self, id: &str) -> Result<Option<AnalysisTask>, AppError>;
    fn get_analysis_task_by_key(&self, key: &str) -> Result<Option<AnalysisTask>, AppError>;
    fn list_analysis_tasks(&self, project_id: &str) -> Result<Vec<AnalysisTask>, AppError>;
    fn update_analysis_task(&self, task: &AnalysisTask) -> Result<(), AppError>;

    fn insert_observation(&self, observation: &Observation) -> Result<(), AppError>;
    fn insert_observation_with_regions(
        &self,
        observation: &Observation,
        regions: &[Region],
    ) -> Result<(), AppError>;
    fn get_observation(&self, id: &str) -> Result<Option<Observation>, AppError>;
    fn list_observations(&self, entity_id: Option<&str>) -> Result<Vec<Observation>, AppError>;
    fn update_observation_status(
        &self,
        id: &str,
        status: ObservationStatus,
        now: DateTime<Utc>,
    ) -> Result<(), AppError>;
    fn insert_region(&self, region: &Region) -> Result<(), AppError>;
    fn list_regions(&self, observation_id: &str) -> Result<Vec<Region>, AppError>;
    fn insert_verification_event(&self, event: &VerificationEvent) -> Result<(), AppError>;
    fn list_verification_events(
        &self,
        observation_id: &str,
    ) -> Result<Vec<VerificationEvent>, AppError>;
    fn insert_observation_fact(&self, fact: &ObservationFact) -> Result<(), AppError>;
    fn list_observation_facts(
        &self,
        observation_id: &str,
    ) -> Result<Vec<ObservationFact>, AppError>;

    fn insert_research_run(&self, run: &ResearchRun) -> Result<(), AppError>;
    fn get_research_run(&self, id: &str) -> Result<Option<ResearchRun>, AppError>;
    fn list_research_runs(&self, project_id: &str) -> Result<Vec<ResearchRun>, AppError>;
    fn update_research_run(&self, run: &ResearchRun) -> Result<(), AppError>;
    fn insert_research_result(&self, result: &ResearchResult) -> Result<(), AppError>;
    fn list_research_results(&self, run_id: &str) -> Result<Vec<ResearchResult>, AppError>;

    fn insert_reference_lock(&self, lock: &ReferenceLock) -> Result<(), AppError>;
    fn get_reference_lock(&self, id: &str) -> Result<Option<ReferenceLock>, AppError>;
    fn list_reference_locks(&self, project_id: &str) -> Result<Vec<ReferenceLock>, AppError>;
    fn get_evidence_rights(&self, evidence_id: &str) -> Result<Option<EvidenceRights>, AppError>;
}

fn require_policy<S: RightsPort>(
    store: &S,
    policy_snapshot_id: &str,
    operation: Operation,
    now: DateTime<Utc>,
) -> Result<(), AppError> {
    let id = PolicySnapshotId::parse(policy_snapshot_id)?;
    let policy = store
        .get_policy(&id)?
        .ok_or_else(|| AppError::PolicyBlocked("POLICY_MISSING".into()))?;
    policy
        .evaluate(operation, now)
        .map_err(|denial| AppError::PolicyBlocked(denial.code().to_string()))
}

// ----------------------------- Observations and human verification -----------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct ObservationDetail {
    pub observation: Observation,
    pub regions: Vec<Region>,
    pub events: Vec<VerificationEvent>,
    pub facts: Vec<ObservationFact>,
}

pub struct ObservationService<S: Phase3Store> {
    store: S,
    clock: Box<dyn Clock>,
}

impl<S: Phase3Store> ObservationService<S> {
    pub fn new(store: S, clock: Box<dyn Clock>) -> Self {
        Self { store, clock }
    }
    pub fn store(&self) -> &S {
        &self.store
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_observation(
        &self,
        entity_id: &str,
        entity_kind: EntityKind,
        provider: &str,
        model: &str,
        source_ref: &str,
        payload: serde_json::Value,
        confidence: f64,
    ) -> Result<Observation, AppError> {
        let now = self.clock.now();
        let observation = Observation::new(
            next_id("obs", now),
            entity_id,
            entity_kind,
            provider,
            model,
            source_ref,
            payload,
            confidence,
            now,
        )?;
        self.store.insert_observation(&observation)?;
        Ok(observation)
    }

    pub fn get_observation(&self, id: &str) -> Result<Observation, AppError> {
        self.store
            .get_observation(id)?
            .ok_or_else(|| AppError::NotFound(format!("observation {id}")))
    }

    pub fn list_observations(&self, entity_id: Option<&str>) -> Result<Vec<Observation>, AppError> {
        self.store.list_observations(entity_id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_region(
        &self,
        observation_id: &str,
        parent_id: Option<String>,
        bbox: BoundingBox,
        label: &str,
        confidence: f64,
    ) -> Result<Region, AppError> {
        let observation = self.get_observation(observation_id)?;
        if observation.status == ObservationStatus::Superseded {
            return Err(AppError::Conflict(
                "cannot add a region to a superseded observation".into(),
            ));
        }
        let now = self.clock.now();
        let region = Region::new(
            next_id("reg", now),
            observation_id,
            parent_id,
            bbox,
            label,
            confidence,
            now,
        )?;
        let mut regions = self.store.list_regions(observation_id)?;
        regions.push(region.clone());
        validate_region_tree(observation_id, &regions, 16)
            .map_err(|e| AppError::Validation(e.to_string()))?;
        self.store.insert_region(&region)?;
        Ok(region)
    }

    pub fn list_regions(&self, observation_id: &str) -> Result<Vec<Region>, AppError> {
        self.store.list_regions(observation_id)
    }

    fn record_verification(
        &self,
        observation_id: &str,
        action: VerificationAction,
        actor_type: SubjectType,
        actor_id: &str,
        note: Option<String>,
    ) -> Result<VerificationEvent, AppError> {
        let observation = self.get_observation(observation_id)?;
        if observation.status == ObservationStatus::Superseded {
            return Err(AppError::Conflict(
                "cannot verify a superseded observation".into(),
            ));
        }
        if actor_type != SubjectType::HumanUser {
            return Err(AppError::Forbidden(
                "only a human user can verify or reject an observation".into(),
            ));
        }
        let now = self.clock.now();
        let event = VerificationEvent::new(
            next_id("ver", now),
            observation_id,
            action,
            actor_type,
            actor_id,
            note,
            now,
        )?;
        let status = match action {
            VerificationAction::Verify => ObservationStatus::Verified,
            VerificationAction::Reject => ObservationStatus::Rejected,
        };
        self.store.insert_verification_event(&event)?;
        self.store
            .update_observation_status(observation_id, status, now)?;
        Ok(event)
    }

    pub fn verify(
        &self,
        observation_id: &str,
        actor_type: SubjectType,
        actor_id: &str,
        note: Option<String>,
    ) -> Result<VerificationEvent, AppError> {
        self.record_verification(
            observation_id,
            VerificationAction::Verify,
            actor_type,
            actor_id,
            note,
        )
    }

    pub fn reject(
        &self,
        observation_id: &str,
        actor_type: SubjectType,
        actor_id: &str,
        note: Option<String>,
    ) -> Result<VerificationEvent, AppError> {
        self.record_verification(
            observation_id,
            VerificationAction::Reject,
            actor_type,
            actor_id,
            note,
        )
    }

    pub fn list_verification_events(
        &self,
        observation_id: &str,
    ) -> Result<Vec<VerificationEvent>, AppError> {
        self.store.list_verification_events(observation_id)
    }

    pub fn record_verified_fact(
        &self,
        observation_id: &str,
        key: &str,
        value: serde_json::Value,
        confidence: f64,
    ) -> Result<ObservationFact, AppError> {
        let observation = self.get_observation(observation_id)?;
        if observation.status != ObservationStatus::Verified {
            return Err(AppError::PolicyBlocked(
                "FACT_REQUIRES_HUMAN_VERIFIED_OBSERVATION".into(),
            ));
        }
        let events = self.store.list_verification_events(observation_id)?;
        let verified_event_id = events
            .iter()
            .rev()
            .find(|event| event.action == VerificationAction::Verify)
            .map(|event| event.id.clone())
            .ok_or_else(|| AppError::PolicyBlocked("VERIFICATION_EVENT_MISSING".into()))?;
        let now = self.clock.now();
        let fact = ObservationFact::new_verified(
            next_id("fact", now),
            observation_id,
            key,
            value,
            confidence,
            verified_event_id,
            now,
        )?;
        self.store.insert_observation_fact(&fact)?;
        Ok(fact)
    }

    pub fn list_facts(&self, observation_id: &str) -> Result<Vec<ObservationFact>, AppError> {
        self.store.list_observation_facts(observation_id)
    }

    pub fn detail(&self, observation_id: &str) -> Result<ObservationDetail, AppError> {
        let observation = self.get_observation(observation_id)?;
        Ok(ObservationDetail {
            regions: self.store.list_regions(observation_id)?,
            events: self.store.list_verification_events(observation_id)?,
            facts: self.store.list_observation_facts(observation_id)?,
            observation,
        })
    }
}

// -------------------------------------- Analysis orchestration ---------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct AnalysisSubmission {
    pub project_id: String,
    pub entity_id: String,
    pub entity_kind: EntityKind,
    pub asset_id: Option<String>,
    pub capability: AnalysisCapability,
    pub idempotency_key: String,
    pub input_ref: String,
    pub source_ref: String,
    pub policy_snapshot_id: String,
    pub metadata: serde_json::Value,
    pub max_attempts: u32,
}

impl AnalysisSubmission {
    pub fn new(
        project_id: impl Into<String>,
        entity_id: impl Into<String>,
        entity_kind: EntityKind,
        capability: AnalysisCapability,
        idempotency_key: impl Into<String>,
        input_ref: impl Into<String>,
        source_ref: impl Into<String>,
        policy_snapshot_id: impl Into<String>,
    ) -> Self {
        Self {
            project_id: project_id.into(),
            entity_id: entity_id.into(),
            entity_kind,
            asset_id: None,
            capability,
            idempotency_key: idempotency_key.into(),
            input_ref: input_ref.into(),
            source_ref: source_ref.into(),
            policy_snapshot_id: policy_snapshot_id.into(),
            metadata: serde_json::Value::Null,
            max_attempts: 3,
        }
    }
}

pub struct AnalysisService<S: Phase3Store + RightsPort, P: Provider> {
    store: S,
    provider: Arc<P>,
    clock: Box<dyn Clock>,
    retry: RetryPolicy,
}

impl<S: Phase3Store + RightsPort, P: Provider + 'static> AnalysisService<S, P> {
    pub fn new(store: S, provider: P, clock: Box<dyn Clock>, retry: RetryPolicy) -> Self {
        Self {
            store,
            provider: Arc::new(provider),
            clock,
            retry,
        }
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    fn check_analysis_policy(
        &self,
        policy_snapshot_id: &str,
        capability: AnalysisCapability,
        now: DateTime<Utc>,
    ) -> Result<(), AppError> {
        require_policy(
            &self.store,
            policy_snapshot_id,
            Operation::AnalyzeTransiently,
            now,
        )?;
        if capability == AnalysisCapability::Embedding {
            require_policy(&self.store, policy_snapshot_id, Operation::Embed, now)?;
        }
        Ok(())
    }

    pub fn submit(&self, submission: AnalysisSubmission) -> Result<AnalysisTask, AppError> {
        let now = self.clock.now();
        self.check_analysis_policy(&submission.policy_snapshot_id, submission.capability, now)?;
        if let Some(existing) = self
            .store
            .get_analysis_task_by_key(&submission.idempotency_key)?
        {
            return Ok(existing);
        }
        let task = AnalysisTask::new(
            next_id("task", now),
            submission.project_id,
            submission.entity_id,
            submission.entity_kind,
            submission.asset_id,
            submission.capability,
            submission.max_attempts,
            submission.idempotency_key,
            submission.input_ref,
            submission.source_ref,
            submission.policy_snapshot_id,
            submission.metadata,
            now,
        )?;
        self.store.insert_analysis_task(&task)?;
        Ok(task)
    }

    pub fn get_task(&self, id: &str) -> Result<AnalysisTask, AppError> {
        self.store
            .get_analysis_task(id)?
            .ok_or_else(|| AppError::NotFound(format!("analysis task {id}")))
    }

    pub fn list_tasks(&self, project_id: &str) -> Result<Vec<AnalysisTask>, AppError> {
        self.store.list_analysis_tasks(project_id)
    }

    pub fn retry(&self, task_id: &str) -> Result<AnalysisTask, AppError> {
        let mut task = self.get_task(task_id)?;
        if !task.can_retry() {
            return Err(AppError::Conflict("analysis task cannot be retried".into()));
        }
        let now = self.clock.now();
        task.transition(AnalysisTaskStatus::Queued, now)?;
        task.error = None;
        self.store.update_analysis_task(&task)?;
        Ok(task)
    }

    pub fn run(&self, task_id: &str) -> Result<Observation, AppError> {
        self.run_with_cancel(task_id, &CancelToken::new())
    }

    pub fn run_with_cancel(
        &self,
        task_id: &str,
        cancel: &CancelToken,
    ) -> Result<Observation, AppError> {
        let mut task = self.get_task(task_id)?;
        if task.status != AnalysisTaskStatus::Queued {
            return Err(AppError::Conflict(format!(
                "analysis task is {} not queued",
                task.status.as_str()
            )));
        }
        let now = self.clock.now();
        self.check_analysis_policy(&task.policy_snapshot_id, task.capability, now)?;
        task.transition(AnalysisTaskStatus::Running, now)?;
        self.store.update_analysis_task(&task)?;

        let request = ProviderRequest {
            task_id: task.id.clone(),
            capability: task.capability,
            input_ref: task.input_ref.clone(),
            source_ref: task.source_ref.clone(),
            asset_id: task.asset_id.clone(),
            project_id: task.project_id.clone(),
            metadata: task.metadata.clone(),
        };
        let provider = Arc::clone(&self.provider);
        let outcome = execute_with_retry(&self.retry, cancel, move |_attempt, attempt_cancel| {
            provider.analyze(&request, attempt_cancel)
        });

        match outcome.and_then(|output| {
            output.validate()?;
            Ok(output)
        }) {
            Ok(output) => {
                let now = self.clock.now();
                let observation = Observation::new(
                    next_id("obs", now),
                    task.entity_id.clone(),
                    task.entity_kind,
                    self.provider.name(),
                    output.model,
                    task.source_ref.clone(),
                    output.payload,
                    output.confidence,
                    now,
                )
                .map_err(|e| AppError::Validation(e.to_string()))?;
                let mut regions = Vec::with_capacity(output.regions.len());
                for (index, private) in output.regions.iter().enumerate() {
                    let id = format!("{}-r{}", observation.id, index);
                    let parent_id = private
                        .parent_index
                        .map(|parent| format!("{}-r{}", observation.id, parent));
                    let region = Region::new(
                        id,
                        observation.id.clone(),
                        parent_id,
                        private.bbox,
                        private.label.clone(),
                        private.confidence,
                        now,
                    )
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                    regions.push(region);
                }
                validate_region_tree(&observation.id, &regions, 16)
                    .map_err(|e| AppError::Validation(e.to_string()))?;
                self.store
                    .insert_observation_with_regions(&observation, &regions)?;
                task.transition(AnalysisTaskStatus::Completed, now)?;
                task.error = None;
                self.store.update_analysis_task(&task)?;
                Ok(observation)
            }
            Err(error) => {
                let now = self.clock.now();
                let status = match error {
                    ProviderError::Timeout => AnalysisTaskStatus::TimedOut,
                    ProviderError::Cancelled => AnalysisTaskStatus::Cancelled,
                    _ => AnalysisTaskStatus::Failed,
                };
                task.transition(status, now)?;
                task.error = Some(error.code().to_string());
                self.store.update_analysis_task(&task)?;
                Err(AppError::Provider(format!("{}: {error}", error.code())))
            }
        }
    }
}

// ----------------------------------------- Research board -------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceLockRequest {
    pub project_id: String,
    pub entity_type: EntityKind,
    pub entity_id: String,
    pub purpose: String,
    pub policy_snapshot_id: String,
    pub evidence_ids: Vec<String>,
    pub locked_by: String,
}

pub struct ResearchBoardService<S: Phase3Store + RightsPort> {
    store: S,
    clock: Box<dyn Clock>,
}

impl<S: Phase3Store + RightsPort> ResearchBoardService<S> {
    pub fn new(store: S, clock: Box<dyn Clock>) -> Self {
        Self { store, clock }
    }
    pub fn store(&self) -> &S {
        &self.store
    }

    pub fn start_run(
        &self,
        project_id: &str,
        query_plan: serde_json::Value,
    ) -> Result<ResearchRun, AppError> {
        let now = self.clock.now();
        let run = ResearchRun::new(next_id("run", now), project_id, query_plan, now)
            .map_err(AppError::Validation)?;
        self.store.insert_research_run(&run)?;
        Ok(run)
    }

    pub fn get_run(&self, id: &str) -> Result<ResearchRun, AppError> {
        self.store
            .get_research_run(id)?
            .ok_or_else(|| AppError::NotFound(format!("research run {id}")))
    }

    pub fn list_runs(&self, project_id: &str) -> Result<Vec<ResearchRun>, AppError> {
        self.store.list_research_runs(project_id)
    }

    pub fn append_result(
        &self,
        run_id: &str,
        entity_type: EntityKind,
        entity_id: &str,
        title: &str,
        evidence_ids: Vec<String>,
        confidence: f64,
        score_breakdown: serde_json::Value,
        payload: serde_json::Value,
    ) -> Result<ResearchResult, AppError> {
        let _run = self.get_run(run_id)?;
        let now = self.clock.now();
        if !payload.is_object() {
            return Err(AppError::Validation(
                "research result payload must be a JSON object".into(),
            ));
        }
        let existing = self.store.list_research_results(run_id)?;
        if existing.iter().any(|result| {
            result.entity_type == entity_type.as_str() && result.entity_id == entity_id.trim()
        }) {
            return Err(AppError::Conflict(
                "research result for this entity already exists in the run".into(),
            ));
        }
        let mut seen_evidence = std::collections::HashSet::new();
        for evidence_id in &evidence_ids {
            if evidence_id.trim().is_empty() || !seen_evidence.insert(evidence_id.as_str()) {
                return Err(AppError::Validation(
                    "research result evidence ids must be unique and non-empty".into(),
                ));
            }
            self.check_evidence_policy(evidence_id, Operation::Display, now)?;
            self.check_evidence_policy(evidence_id, Operation::AnalyzeTransiently, now)?;
        }
        let result = ResearchResult::new(
            next_id("res", now),
            run_id,
            entity_type.as_str(),
            entity_id,
            title,
            evidence_ids,
            confidence,
            score_breakdown,
            payload,
            now,
        )
        .map_err(AppError::Validation)?;
        self.store.insert_research_result(&result)?;
        Ok(result)
    }

    pub fn list_results(&self, run_id: &str) -> Result<Vec<ResearchResult>, AppError> {
        self.store.list_research_results(run_id)
    }

    pub fn resume_run(&self, run_id: &str) -> Result<ResearchRun, AppError> {
        let mut run = self.get_run(run_id)?;
        let now = self.clock.now();
        run.transition(ResearchStatus::Running, now)
            .map_err(AppError::Conflict)?;
        self.store.update_research_run(&run)?;
        Ok(run)
    }

    pub fn pause_run(&self, run_id: &str) -> Result<ResearchRun, AppError> {
        let mut run = self.get_run(run_id)?;
        let now = self.clock.now();
        run.transition(ResearchStatus::Paused, now)
            .map_err(AppError::Conflict)?;
        self.store.update_research_run(&run)?;
        Ok(run)
    }

    pub fn complete_run(
        &self,
        run_id: &str,
        report_markdown: &str,
    ) -> Result<ResearchRun, AppError> {
        let mut run = self.get_run(run_id)?;
        let now = self.clock.now();
        run.transition(ResearchStatus::Completed, now)
            .map_err(AppError::Conflict)?;
        run.report_markdown = Some(report_markdown.to_string());
        self.store.update_research_run(&run)?;
        Ok(run)
    }

    pub fn cancel_run(&self, run_id: &str) -> Result<ResearchRun, AppError> {
        let mut run = self.get_run(run_id)?;
        let now = self.clock.now();
        run.transition(ResearchStatus::Cancelled, now)
            .map_err(AppError::Conflict)?;
        self.store.update_research_run(&run)?;
        Ok(run)
    }

    fn check_evidence_policy(
        &self,
        evidence_id: &str,
        operation: Operation,
        now: DateTime<Utc>,
    ) -> Result<(), AppError> {
        let rights = self
            .store
            .get_evidence_rights(evidence_id)?
            .ok_or_else(|| AppError::PolicyBlocked("EVIDENCE_MISSING".into()))?;
        if rights.policy_invalidated_at.is_some() {
            return Err(AppError::PolicyBlocked(
                "EVIDENCE_POLICY_INVALIDATED".into(),
            ));
        }
        let policy_id = rights
            .policy_snapshot_id
            .ok_or_else(|| AppError::PolicyBlocked("EVIDENCE_POLICY_MISSING".into()))?;
        require_policy(&self.store, &policy_id, operation, now)
    }

    pub fn lock_reference(&self, request: ReferenceLockRequest) -> Result<ReferenceLock, AppError> {
        if request.evidence_ids.is_empty() {
            return Err(AppError::Validation(
                "reference lock requires at least one evidence id".into(),
            ));
        }
        let now = self.clock.now();
        require_policy(
            &self.store,
            &request.policy_snapshot_id,
            Operation::Display,
            now,
        )?;
        for evidence_id in &request.evidence_ids {
            self.check_evidence_policy(evidence_id, Operation::Display, now)?;
        }
        let mut lock = ReferenceLock::new(
            next_id("lock", now),
            request.project_id,
            request.entity_type.as_str(),
            request.entity_id,
            request.purpose,
            request.policy_snapshot_id,
            request.locked_by,
            now,
        )
        .map_err(AppError::Validation)?;
        lock.evidence_ids = request.evidence_ids;
        self.store.insert_reference_lock(&lock)?;
        Ok(lock)
    }

    pub fn export_reference(&self, lock_id: &str) -> Result<ReferenceExport, AppError> {
        let lock = self
            .store
            .get_reference_lock(lock_id)?
            .ok_or_else(|| AppError::NotFound(format!("reference lock {lock_id}")))?;
        let now = self.clock.now();
        require_policy(
            &self.store,
            &lock.policy_snapshot_id,
            Operation::Export,
            now,
        )?;
        for evidence_id in &lock.evidence_ids {
            self.check_evidence_policy(evidence_id, Operation::Export, now)?;
        }
        Ok(ReferenceExport {
            lock,
            exported_at: now,
        })
    }

    pub fn list_reference_locks(&self, project_id: &str) -> Result<Vec<ReferenceLock>, AppError> {
        self.store.list_reference_locks(project_id)
    }

    /// Compares selected research results (by result id or entity id) and reports common fields,
    /// differences, counterexamples and explicit evidence gaps.
    pub fn compare_cases(
        &self,
        run_id: &str,
        case_ids: &[String],
    ) -> Result<CaseComparison, AppError> {
        let results = self.store.list_research_results(run_id)?;
        let selected: Vec<ResearchResult> = if case_ids.is_empty() {
            results
        } else {
            let mut seen = std::collections::HashSet::new();
            if case_ids.iter().any(|id| !seen.insert(id.as_str())) {
                return Err(AppError::Validation(
                    "case comparison ids must be unique".into(),
                ));
            }
            let mut selected = Vec::with_capacity(case_ids.len());
            for requested in case_ids {
                let matches: Vec<&ResearchResult> = results
                    .iter()
                    .filter(|r| r.id == *requested || r.entity_id == *requested)
                    .collect();
                match matches.as_slice() {
                    [result] => selected.push((*result).clone()),
                    [] => return Err(AppError::Validation(format!("unknown case {requested}"))),
                    _ => return Err(AppError::Conflict(format!("ambiguous case {requested}"))),
                }
            }
            selected
        };
        if selected.len() < 2 {
            return Err(AppError::Validation(
                "case comparison requires at least two cases".into(),
            ));
        }
        if selected
            .iter()
            .any(|r| r.entity_type != selected[0].entity_type)
        {
            return Err(AppError::Validation(
                "case comparison requires a single entity type".into(),
            ));
        }
        let snapshots = selected
            .into_iter()
            .map(|r| {
                let fields = r
                    .payload
                    .as_object()
                    .map(|obj| {
                        obj.iter()
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect::<std::collections::BTreeMap<_, _>>()
                    })
                    .unwrap_or_default();
                CaseSnapshot {
                    case_id: r.id,
                    entity_type: r.entity_type,
                    entity_id: r.entity_id,
                    fields,
                    evidence_ids: r.evidence_ids,
                    policy_snapshot_id: None,
                }
            })
            .collect::<Vec<_>>();
        compare_cases(&snapshots).map_err(AppError::Validation)
    }
}

/// Small helper for adapters that only need to validate a project-scoped lookup.
pub fn ensure_project_exists<S: ProjectPort>(
    store: &S,
    project_id: &str,
) -> Result<ProjectId, AppError> {
    let id = ProjectId::parse(project_id)?;
    if store.get_project(&id)?.is_none() {
        return Err(AppError::NotFound(format!("project {project_id}")));
    }
    Ok(id)
}
