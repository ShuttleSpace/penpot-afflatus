//! SQLite implementations of Phase 3 analysis, observation, research and reference-lock ports.
use super::{ts, SqliteStore};
use chrono::{DateTime, Utc};
use di_application::phase3::{EvidenceRights, Phase3Store};
use di_application::AppError;
use di_domain::{
    AnalysisCapability, AnalysisTask, AnalysisTaskStatus, BoundingBox, CoordinateSpace,
    DomainError, EntityKind, ImageSize, Observation, ObservationFact, ObservationStatus, Region,
    SubjectType, VerificationAction, VerificationEvent,
};
use di_intelligence::{ReferenceLock, ResearchResult, ResearchRun, ResearchStatus};
use rusqlite::{params, OptionalExtension, Row};

fn storage_err(e: impl std::fmt::Display) -> AppError {
    AppError::Storage(e.to_string())
}

fn parse_dt(value: &str) -> Result<DateTime<Utc>, AppError> {
    DateTime::parse_from_rfc3339(value)
        .map(|d| d.with_timezone(&Utc))
        .map_err(storage_err)
}

fn opt_dt(value: Option<String>) -> Result<Option<DateTime<Utc>>, AppError> {
    value.as_deref().map(parse_dt).transpose()
}

fn sql_domain(e: DomainError) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
}

fn sql_json(e: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
}

fn row_to_task(row: &Row<'_>) -> rusqlite::Result<AnalysisTask> {
    let entity_kind: String = row.get(3)?;
    let capability: String = row.get(5)?;
    let status: String = row.get(6)?;
    let metadata_json: String = row.get(13)?;
    Ok(AnalysisTask {
        id: row.get(0)?,
        project_id: row.get(1)?,
        entity_id: row.get(2)?,
        entity_kind: EntityKind::parse(&entity_kind).map_err(sql_domain)?,
        asset_id: row.get(4)?,
        capability: AnalysisCapability::parse(&capability).map_err(sql_domain)?,
        status: AnalysisTaskStatus::parse(&status).map_err(sql_domain)?,
        attempts: row.get::<_, i64>(7)? as u32,
        max_attempts: row.get::<_, i64>(8)? as u32,
        idempotency_key: row.get(9)?,
        input_ref: row.get(10)?,
        source_ref: row.get(11)?,
        policy_snapshot_id: row.get(12)?,
        metadata: serde_json::from_str(&metadata_json).map_err(sql_json)?,
        error: row.get(14)?,
        created_at: parse_dt(&row.get::<_, String>(15)?).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })?,
        updated_at: parse_dt(&row.get::<_, String>(16)?).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })?,
    })
}

const TASK_COLUMNS: &str = "id, project_id, entity_id, entity_kind, asset_id, capability, status, attempts, max_attempts, idempotency_key, input_ref, source_ref, policy_snapshot_id, metadata_json, error, created_at, updated_at";

impl Phase3Store for SqliteStore {
    fn insert_analysis_task(&self, task: &AnalysisTask) -> Result<(), AppError> {
        let conn = self.guard();
        conn.execute(
            "INSERT INTO analysis_tasks(id, project_id, entity_id, entity_kind, asset_id, capability, status,
                attempts, max_attempts, idempotency_key, input_ref, source_ref, policy_snapshot_id,
                metadata_json, error, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
            params![
                task.id,
                task.project_id,
                task.entity_id,
                task.entity_kind.as_str(),
                task.asset_id,
                task.capability.as_str(),
                task.status.as_str(),
                task.attempts as i64,
                task.max_attempts as i64,
                task.idempotency_key,
                task.input_ref,
                task.source_ref,
                task.policy_snapshot_id,
                task.metadata.to_string(),
                task.error,
                ts(task.created_at),
                ts(task.updated_at),
            ],
        )
        .map_err(storage_err)?;
        Ok(())
    }

    fn get_analysis_task(&self, id: &str) -> Result<Option<AnalysisTask>, AppError> {
        let conn = self.guard();
        conn.query_row(
            &format!("SELECT {TASK_COLUMNS} FROM analysis_tasks WHERE id = ?1"),
            params![id],
            row_to_task,
        )
        .optional()
        .map_err(storage_err)
    }

    fn get_analysis_task_by_key(&self, key: &str) -> Result<Option<AnalysisTask>, AppError> {
        let conn = self.guard();
        conn.query_row(
            &format!("SELECT {TASK_COLUMNS} FROM analysis_tasks WHERE idempotency_key = ?1"),
            params![key],
            row_to_task,
        )
        .optional()
        .map_err(storage_err)
    }

    fn list_analysis_tasks(&self, project_id: &str) -> Result<Vec<AnalysisTask>, AppError> {
        let conn = self.guard();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {TASK_COLUMNS} FROM analysis_tasks WHERE project_id = ?1 ORDER BY created_at ASC, id ASC"
            ))
            .map_err(storage_err)?;
        let rows = stmt
            .query_map(params![project_id], row_to_task)
            .map_err(storage_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(storage_err)
    }

    fn update_analysis_task(&self, task: &AnalysisTask) -> Result<(), AppError> {
        let conn = self.guard();
        let changed = conn
            .execute(
                "UPDATE analysis_tasks SET status = ?2, attempts = ?3, error = ?4, updated_at = ?5
                 WHERE id = ?1",
                params![
                    task.id,
                    task.status.as_str(),
                    task.attempts as i64,
                    task.error,
                    ts(task.updated_at),
                ],
            )
            .map_err(storage_err)?;
        if changed == 0 {
            return Err(AppError::NotFound(format!("analysis task {}", task.id)));
        }
        Ok(())
    }

    fn insert_observation(&self, observation: &Observation) -> Result<(), AppError> {
        self.insert_observation_with_regions(observation, &[])
    }

    fn insert_observation_with_regions(
        &self,
        observation: &Observation,
        regions: &[Region],
    ) -> Result<(), AppError> {
        let mut conn = self.guard();
        let tx = conn.transaction().map_err(storage_err)?;
        tx.execute(
            "INSERT INTO observations(id, entity_id, entity_kind, provider, model, source_ref,
                payload_json, confidence, status, version, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                observation.id,
                observation.entity_id,
                observation.entity_kind.as_str(),
                observation.provider,
                observation.model,
                observation.source_ref,
                observation.payload.to_string(),
                observation.confidence,
                observation.status.as_str(),
                observation.version as i64,
                ts(observation.created_at),
                ts(observation.updated_at),
            ],
        )
        .map_err(storage_err)?;
        for region in regions {
            tx.execute(
                "INSERT INTO observation_regions(id, observation_id, parent_id, bbox_x, bbox_y,
                    bbox_width, bbox_height, coordinate_space, image_width, image_height, label,
                    confidence, created_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
                params![
                    region.id,
                    region.observation_id,
                    region.parent_id,
                    region.bbox.x,
                    region.bbox.y,
                    region.bbox.width,
                    region.bbox.height,
                    region.bbox.space.as_str(),
                    region.bbox.image_size.width as i64,
                    region.bbox.image_size.height as i64,
                    region.label,
                    region.confidence,
                    ts(region.created_at),
                ],
            )
            .map_err(storage_err)?;
        }
        tx.commit().map_err(storage_err)?;
        Ok(())
    }

    fn get_observation(&self, id: &str) -> Result<Option<Observation>, AppError> {
        let conn = self.guard();
        conn.query_row(
            "SELECT id, entity_id, entity_kind, provider, model, source_ref, payload_json,
                    confidence, status, version, created_at, updated_at
             FROM observations WHERE id = ?1",
            params![id],
            row_to_observation,
        )
        .optional()
        .map_err(storage_err)
    }

    fn list_observations(&self, entity_id: Option<&str>) -> Result<Vec<Observation>, AppError> {
        let conn = self.guard();
        let sql = if entity_id.is_some() {
            "SELECT id, entity_id, entity_kind, provider, model, source_ref, payload_json,
                    confidence, status, version, created_at, updated_at
             FROM observations WHERE entity_id = ?1 ORDER BY created_at ASC, id ASC"
        } else {
            "SELECT id, entity_id, entity_kind, provider, model, source_ref, payload_json,
                    confidence, status, version, created_at, updated_at
             FROM observations ORDER BY created_at ASC, id ASC"
        };
        let mut stmt = conn.prepare(sql).map_err(storage_err)?;
        let rows = match entity_id {
            Some(id) => stmt
                .query_map(params![id], row_to_observation)
                .map_err(storage_err)?,
            None => stmt
                .query_map([], row_to_observation)
                .map_err(storage_err)?,
        };
        rows.collect::<Result<Vec<_>, _>>().map_err(storage_err)
    }

    fn update_observation_status(
        &self,
        id: &str,
        status: ObservationStatus,
        now: DateTime<Utc>,
    ) -> Result<(), AppError> {
        let conn = self.guard();
        let changed = conn
            .execute(
                "UPDATE observations SET status = ?2, version = version + 1, updated_at = ?3 WHERE id = ?1",
                params![id, status.as_str(), ts(now)],
            )
            .map_err(storage_err)?;
        if changed == 0 {
            return Err(AppError::NotFound(format!("observation {id}")));
        }
        Ok(())
    }

    fn insert_region(&self, region: &Region) -> Result<(), AppError> {
        let conn = self.guard();
        conn.execute(
            "INSERT INTO observation_regions(id, observation_id, parent_id, bbox_x, bbox_y,
                bbox_width, bbox_height, coordinate_space, image_width, image_height, label,
                confidence, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            params![
                region.id,
                region.observation_id,
                region.parent_id,
                region.bbox.x,
                region.bbox.y,
                region.bbox.width,
                region.bbox.height,
                region.bbox.space.as_str(),
                region.bbox.image_size.width as i64,
                region.bbox.image_size.height as i64,
                region.label,
                region.confidence,
                ts(region.created_at),
            ],
        )
        .map_err(storage_err)?;
        Ok(())
    }

    fn list_regions(&self, observation_id: &str) -> Result<Vec<Region>, AppError> {
        let conn = self.guard();
        let mut stmt = conn
            .prepare(
                "SELECT id, observation_id, parent_id, bbox_x, bbox_y, bbox_width, bbox_height,
                        coordinate_space, image_width, image_height, label, confidence, created_at
                 FROM observation_regions WHERE observation_id = ?1
                 ORDER BY created_at ASC, id ASC",
            )
            .map_err(storage_err)?;
        let rows = stmt
            .query_map(params![observation_id], row_to_region)
            .map_err(storage_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(storage_err)
    }

    fn insert_verification_event(&self, event: &VerificationEvent) -> Result<(), AppError> {
        let conn = self.guard();
        conn.execute(
            "INSERT INTO verification_events(id, observation_id, action, actor_type, actor_id, note, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![
                event.id,
                event.observation_id,
                match event.action {
                    VerificationAction::Verify => "verify",
                    VerificationAction::Reject => "reject",
                },
                event.actor_type.as_str(),
                event.actor_id,
                event.note,
                ts(event.created_at),
            ],
        )
        .map_err(storage_err)?;
        Ok(())
    }

    fn list_verification_events(
        &self,
        observation_id: &str,
    ) -> Result<Vec<VerificationEvent>, AppError> {
        let conn = self.guard();
        let mut stmt = conn
            .prepare(
                "SELECT id, observation_id, action, actor_type, actor_id, note, created_at
                 FROM verification_events WHERE observation_id = ?1
                 ORDER BY created_at ASC, rowid ASC",
            )
            .map_err(storage_err)?;
        let rows = stmt
            .query_map(params![observation_id], row_to_event)
            .map_err(storage_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(storage_err)
    }

    fn insert_observation_fact(&self, fact: &ObservationFact) -> Result<(), AppError> {
        let conn = self.guard();
        conn.execute(
            "INSERT INTO observation_facts(id, observation_id, key, value_json, confidence,
                verified_event_id, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![
                fact.id,
                fact.observation_id,
                fact.key,
                fact.value.to_string(),
                fact.confidence,
                fact.verified_event_id,
                ts(fact.created_at),
            ],
        )
        .map_err(storage_err)?;
        Ok(())
    }

    fn list_observation_facts(
        &self,
        observation_id: &str,
    ) -> Result<Vec<ObservationFact>, AppError> {
        let conn = self.guard();
        let mut stmt = conn
            .prepare(
                "SELECT id, observation_id, key, value_json, confidence, verified_event_id, created_at
                 FROM observation_facts WHERE observation_id = ?1 ORDER BY created_at ASC, rowid ASC",
            )
            .map_err(storage_err)?;
        let rows = stmt
            .query_map(params![observation_id], row_to_fact)
            .map_err(storage_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(storage_err)
    }

    fn insert_research_run(&self, run: &ResearchRun) -> Result<(), AppError> {
        let conn = self.guard();
        conn.execute(
            "INSERT INTO research_runs(id, project_id, query_plan_json, status, report_markdown,
                started_at, finished_at, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?6)",
            params![
                run.id,
                run.project_id,
                run.query_plan.to_string(),
                run.status.as_str(),
                run.report_markdown,
                ts(run.started_at),
                run.finished_at.map(ts),
            ],
        )
        .map_err(storage_err)?;
        Ok(())
    }

    fn get_research_run(&self, id: &str) -> Result<Option<ResearchRun>, AppError> {
        let conn = self.guard();
        conn.query_row(
            "SELECT id, project_id, query_plan_json, status, report_markdown, started_at, finished_at, created_at
             FROM research_runs WHERE id = ?1",
            params![id],
            row_to_run,
        )
        .optional()
        .map_err(storage_err)
    }

    fn list_research_runs(&self, project_id: &str) -> Result<Vec<ResearchRun>, AppError> {
        let conn = self.guard();
        let mut stmt = conn
            .prepare(
                "SELECT id, project_id, query_plan_json, status, report_markdown, started_at, finished_at, created_at
                 FROM research_runs WHERE project_id = ?1 ORDER BY created_at ASC, id ASC",
            )
            .map_err(storage_err)?;
        let rows = stmt
            .query_map(params![project_id], row_to_run)
            .map_err(storage_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(storage_err)
    }

    fn update_research_run(&self, run: &ResearchRun) -> Result<(), AppError> {
        let conn = self.guard();
        let changed = conn
            .execute(
                "UPDATE research_runs SET status = ?2, report_markdown = ?3, finished_at = ?4 WHERE id = ?1",
                params![
                    run.id,
                    run.status.as_str(),
                    run.report_markdown,
                    run.finished_at.map(ts),
                ],
            )
            .map_err(storage_err)?;
        if changed == 0 {
            return Err(AppError::NotFound(format!("research run {}", run.id)));
        }
        Ok(())
    }

    fn insert_research_result(&self, result: &ResearchResult) -> Result<(), AppError> {
        let conn = self.guard();
        conn.execute(
            "INSERT INTO research_results(id, research_run_id, item_type, item_id, score,
                score_breakdown_json, created_at, title, evidence_ids_json, confidence, payload_json)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                result.id,
                result.run_id,
                result.entity_type,
                result.entity_id,
                result.confidence,
                result.score_breakdown.to_string(),
                ts(result.created_at),
                result.title,
                serde_json::to_string(&result.evidence_ids).map_err(storage_err)?,
                result.confidence,
                result.payload.to_string(),
            ],
        )
        .map_err(storage_err)?;
        Ok(())
    }

    fn list_research_results(&self, run_id: &str) -> Result<Vec<ResearchResult>, AppError> {
        let conn = self.guard();
        let mut stmt = conn
            .prepare(
                "SELECT id, research_run_id, item_type, item_id, title, evidence_ids_json,
                        confidence, score_breakdown_json, payload_json, created_at
                 FROM research_results WHERE research_run_id = ?1 ORDER BY created_at ASC, rowid ASC",
            )
            .map_err(storage_err)?;
        let rows = stmt
            .query_map(params![run_id], row_to_result)
            .map_err(storage_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(storage_err)
    }

    fn insert_reference_lock(&self, lock: &ReferenceLock) -> Result<(), AppError> {
        let conn = self.guard();
        conn.execute(
            "INSERT INTO reference_locks(id, project_id, entity_type, entity_id, purpose,
                evidence_ids_json, policy_snapshot_id, locked_by, locked_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                lock.id,
                lock.project_id,
                lock.entity_type,
                lock.entity_id,
                lock.purpose,
                serde_json::to_string(&lock.evidence_ids).map_err(storage_err)?,
                lock.policy_snapshot_id,
                lock.locked_by,
                ts(lock.locked_at),
            ],
        )
        .map_err(storage_err)?;
        Ok(())
    }

    fn get_reference_lock(&self, id: &str) -> Result<Option<ReferenceLock>, AppError> {
        let conn = self.guard();
        conn.query_row(
            "SELECT id, project_id, entity_type, entity_id, purpose, evidence_ids_json,
                    policy_snapshot_id, locked_by, locked_at
             FROM reference_locks WHERE id = ?1",
            params![id],
            row_to_lock,
        )
        .optional()
        .map_err(storage_err)
    }

    fn list_reference_locks(&self, project_id: &str) -> Result<Vec<ReferenceLock>, AppError> {
        let conn = self.guard();
        let mut stmt = conn
            .prepare(
                "SELECT id, project_id, entity_type, entity_id, purpose, evidence_ids_json,
                        policy_snapshot_id, locked_by, locked_at
                 FROM reference_locks WHERE project_id = ?1 ORDER BY locked_at ASC, id ASC",
            )
            .map_err(storage_err)?;
        let rows = stmt
            .query_map(params![project_id], row_to_lock)
            .map_err(storage_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(storage_err)
    }

    fn get_evidence_rights(&self, evidence_id: &str) -> Result<Option<EvidenceRights>, AppError> {
        let conn = self.guard();
        let row = conn
            .query_row(
                "SELECT id, policy_snapshot_id, policy_invalidated_at FROM evidence WHERE id = ?1",
                params![evidence_id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, Option<String>>(2)?,
                    ))
                },
            )
            .optional()
            .map_err(storage_err)?;
        match row {
            None => Ok(None),
            Some((id, policy, invalidated)) => Ok(Some(EvidenceRights {
                id,
                policy_snapshot_id: policy,
                policy_invalidated_at: opt_dt(invalidated)?,
            })),
        }
    }
}

fn row_to_observation(row: &Row<'_>) -> rusqlite::Result<Observation> {
    let entity_kind: String = row.get(2)?;
    let payload: String = row.get(6)?;
    let status: String = row.get(8)?;
    Ok(Observation {
        id: row.get(0)?,
        entity_id: row.get(1)?,
        entity_kind: EntityKind::parse(&entity_kind).map_err(sql_domain)?,
        provider: row.get(3)?,
        model: row.get(4)?,
        source_ref: row.get(5)?,
        payload: serde_json::from_str(&payload).map_err(sql_json)?,
        confidence: row.get(7)?,
        status: ObservationStatus::parse(&status).map_err(sql_domain)?,
        version: row.get::<_, i64>(9)? as u32,
        created_at: parse_dt(&row.get::<_, String>(10)?).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })?,
        updated_at: parse_dt(&row.get::<_, String>(11)?).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })?,
    })
}

fn row_to_region(row: &Row<'_>) -> rusqlite::Result<Region> {
    let space: String = row.get(7)?;
    let space = CoordinateSpace::parse(&space).map_err(sql_domain)?;
    let image = ImageSize::new(row.get::<_, i64>(8)? as u32, row.get::<_, i64>(9)? as u32)
        .map_err(sql_domain)?;
    let bbox = BoundingBox::new(
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
        space,
        image,
    )
    .map_err(sql_domain)?;
    Ok(Region {
        id: row.get(0)?,
        observation_id: row.get(1)?,
        parent_id: row.get(2)?,
        bbox,
        label: row.get(10)?,
        confidence: row.get(11)?,
        created_at: parse_dt(&row.get::<_, String>(12)?).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })?,
    })
}

fn row_to_event(row: &Row<'_>) -> rusqlite::Result<VerificationEvent> {
    let action: String = row.get(2)?;
    let actor_type: String = row.get(3)?;
    Ok(VerificationEvent {
        id: row.get(0)?,
        observation_id: row.get(1)?,
        action: match action.as_str() {
            "verify" => VerificationAction::Verify,
            "reject" => VerificationAction::Reject,
            _ => return Err(sql_domain(DomainError::InvalidValue(action))),
        },
        actor_type: SubjectType::parse(&actor_type).map_err(sql_domain)?,
        actor_id: row.get(4)?,
        note: row.get(5)?,
        created_at: parse_dt(&row.get::<_, String>(6)?).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })?,
    })
}

fn row_to_fact(row: &Row<'_>) -> rusqlite::Result<ObservationFact> {
    let value: String = row.get(3)?;
    Ok(ObservationFact {
        id: row.get(0)?,
        observation_id: row.get(1)?,
        key: row.get(2)?,
        value: serde_json::from_str(&value).map_err(sql_json)?,
        confidence: row.get(4)?,
        verified_event_id: row.get(5)?,
        created_at: parse_dt(&row.get::<_, String>(6)?).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })?,
    })
}

fn row_to_run(row: &Row<'_>) -> rusqlite::Result<ResearchRun> {
    let query: String = row.get(2)?;
    let status: String = row.get(3)?;
    let created_at: String = row.get(7)?;
    let started = row.get::<_, Option<String>>(5)?;
    Ok(ResearchRun {
        id: row.get(0)?,
        project_id: row.get(1)?,
        query_plan: serde_json::from_str(&query).map_err(sql_json)?,
        status: ResearchStatus::parse(&status)
            .map_err(|e| sql_domain(DomainError::InvalidValue(e)))?,
        report_markdown: row.get(4)?,
        started_at: parse_dt(started.as_deref().unwrap_or(&created_at)).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })?,
        finished_at: row
            .get::<_, Option<String>>(6)?
            .as_deref()
            .map(parse_dt)
            .transpose()
            .map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?,
    })
}

fn row_to_result(row: &Row<'_>) -> rusqlite::Result<ResearchResult> {
    let evidence: String = row.get(5)?;
    let breakdown: String = row.get(7)?;
    let payload: String = row.get(8)?;
    Ok(ResearchResult {
        id: row.get(0)?,
        run_id: row.get(1)?,
        entity_type: row.get(2)?,
        entity_id: row.get(3)?,
        title: row.get(4)?,
        evidence_ids: serde_json::from_str(&evidence).map_err(sql_json)?,
        confidence: row.get(6)?,
        score_breakdown: serde_json::from_str(&breakdown).map_err(sql_json)?,
        payload: serde_json::from_str(&payload).map_err(sql_json)?,
        created_at: parse_dt(&row.get::<_, String>(9)?).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })?,
    })
}

fn row_to_lock(row: &Row<'_>) -> rusqlite::Result<ReferenceLock> {
    let evidence: String = row.get(5)?;
    Ok(ReferenceLock {
        id: row.get(0)?,
        project_id: row.get(1)?,
        entity_type: row.get(2)?,
        entity_id: row.get(3)?,
        purpose: row.get(4)?,
        evidence_ids: serde_json::from_str(&evidence).map_err(sql_json)?,
        policy_snapshot_id: row.get(6)?,
        locked_by: row.get(7)?,
        locked_at: parse_dt(&row.get::<_, String>(8)?).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })?,
    })
}

impl Phase3Store for &SqliteStore {
    fn insert_analysis_task(&self, task: &AnalysisTask) -> Result<(), AppError> {
        (*self).insert_analysis_task(task)
    }
    fn get_analysis_task(&self, id: &str) -> Result<Option<AnalysisTask>, AppError> {
        (*self).get_analysis_task(id)
    }
    fn get_analysis_task_by_key(&self, key: &str) -> Result<Option<AnalysisTask>, AppError> {
        (*self).get_analysis_task_by_key(key)
    }
    fn list_analysis_tasks(&self, project_id: &str) -> Result<Vec<AnalysisTask>, AppError> {
        (*self).list_analysis_tasks(project_id)
    }
    fn update_analysis_task(&self, task: &AnalysisTask) -> Result<(), AppError> {
        (*self).update_analysis_task(task)
    }
    fn insert_observation(&self, observation: &Observation) -> Result<(), AppError> {
        (*self).insert_observation(observation)
    }
    fn insert_observation_with_regions(
        &self,
        observation: &Observation,
        regions: &[Region],
    ) -> Result<(), AppError> {
        (*self).insert_observation_with_regions(observation, regions)
    }
    fn get_observation(&self, id: &str) -> Result<Option<Observation>, AppError> {
        (*self).get_observation(id)
    }
    fn list_observations(&self, entity_id: Option<&str>) -> Result<Vec<Observation>, AppError> {
        (*self).list_observations(entity_id)
    }
    fn update_observation_status(
        &self,
        id: &str,
        status: ObservationStatus,
        now: DateTime<Utc>,
    ) -> Result<(), AppError> {
        (*self).update_observation_status(id, status, now)
    }
    fn insert_region(&self, region: &Region) -> Result<(), AppError> {
        (*self).insert_region(region)
    }
    fn list_regions(&self, observation_id: &str) -> Result<Vec<Region>, AppError> {
        (*self).list_regions(observation_id)
    }
    fn insert_verification_event(&self, event: &VerificationEvent) -> Result<(), AppError> {
        (*self).insert_verification_event(event)
    }
    fn list_verification_events(
        &self,
        observation_id: &str,
    ) -> Result<Vec<VerificationEvent>, AppError> {
        (*self).list_verification_events(observation_id)
    }
    fn insert_observation_fact(&self, fact: &ObservationFact) -> Result<(), AppError> {
        (*self).insert_observation_fact(fact)
    }
    fn list_observation_facts(
        &self,
        observation_id: &str,
    ) -> Result<Vec<ObservationFact>, AppError> {
        (*self).list_observation_facts(observation_id)
    }
    fn insert_research_run(&self, run: &ResearchRun) -> Result<(), AppError> {
        (*self).insert_research_run(run)
    }
    fn get_research_run(&self, id: &str) -> Result<Option<ResearchRun>, AppError> {
        (*self).get_research_run(id)
    }
    fn list_research_runs(&self, project_id: &str) -> Result<Vec<ResearchRun>, AppError> {
        (*self).list_research_runs(project_id)
    }
    fn update_research_run(&self, run: &ResearchRun) -> Result<(), AppError> {
        (*self).update_research_run(run)
    }
    fn insert_research_result(&self, result: &ResearchResult) -> Result<(), AppError> {
        (*self).insert_research_result(result)
    }
    fn list_research_results(&self, run_id: &str) -> Result<Vec<ResearchResult>, AppError> {
        (*self).list_research_results(run_id)
    }
    fn insert_reference_lock(&self, lock: &ReferenceLock) -> Result<(), AppError> {
        (*self).insert_reference_lock(lock)
    }
    fn get_reference_lock(&self, id: &str) -> Result<Option<ReferenceLock>, AppError> {
        (*self).get_reference_lock(id)
    }
    fn list_reference_locks(&self, project_id: &str) -> Result<Vec<ReferenceLock>, AppError> {
        (*self).list_reference_locks(project_id)
    }
    fn get_evidence_rights(&self, evidence_id: &str) -> Result<Option<EvidenceRights>, AppError> {
        (*self).get_evidence_rights(evidence_id)
    }
}
