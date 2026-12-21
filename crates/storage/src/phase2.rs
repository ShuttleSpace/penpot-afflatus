//! SQLite implementations of Phase 2 application ports.
use super::{ts, SqliteStore};
use chrono::{DateTime, Utc};
use di_application::phase2::{
    ImportBatch, ImportDisposition, ImportPort, ImportStatus, KnowledgePort, ManifestFile,
    ProjectPort, ReferenceRelationship,
};
use di_application::{AppError, AuditEvent};
use di_domain::{
    ConfirmedFields, DesignBrief, EntityKind, OperationFlags, OriginKind, Project, ProjectId,
    ProjectStatus, ReferenceRecord, Sha256Digest, SubjectType, VerificationStatus,
};
use rusqlite::{params, OptionalExtension, Row};
use std::collections::BTreeMap;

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

fn fk_is_constraint(e: &rusqlite::Error) -> bool {
    matches!(e, rusqlite::Error::SqliteFailure(err, _) if err.code == rusqlite::ErrorCode::ConstraintViolation)
}

impl ProjectPort for SqliteStore {
    fn insert_project(&self, project: &Project) -> Result<(), AppError> {
        let conn = self.guard();
        conn.execute(
            "INSERT INTO projects(id, name, status, platforms_json, created_at, updated_at, archived_at, deleted_at, version)
             VALUES (?1, ?2, ?3, '[]', ?4, ?5, ?6, NULL, ?7)",
            params![
                project.id.as_str(),
                project.name,
                project.status.as_str(),
                ts(project.created_at),
                ts(project.updated_at),
                project.archived_at.map(ts),
                project.version,
            ],
        )
        .map_err(storage_err)?;
        Ok(())
    }

    fn get_project(&self, id: &ProjectId) -> Result<Option<Project>, AppError> {
        let conn = self.guard();
        conn.query_row(
            "SELECT id, name, status, version, created_at, updated_at, archived_at
             FROM projects WHERE id = ?1 AND deleted_at IS NULL",
            params![id.as_str()],
            row_to_project,
        )
        .optional()
        .map_err(storage_err)
    }

    fn list_projects(&self) -> Result<Vec<Project>, AppError> {
        let conn = self.guard();
        let mut stmt = conn
            .prepare(
                "SELECT id, name, status, version, created_at, updated_at, archived_at
                 FROM projects WHERE deleted_at IS NULL ORDER BY created_at ASC, id ASC",
            )
            .map_err(storage_err)?;
        let rows = stmt.query_map([], row_to_project).map_err(storage_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(storage_err)
    }

    fn rename_project(
        &self,
        id: &ProjectId,
        new_name: &str,
        expected_version: u32,
        now: DateTime<Utc>,
    ) -> Result<Project, AppError> {
        let changed = {
            let conn = self.guard();
            conn.execute(
                "UPDATE projects SET name = ?1, version = version + 1, updated_at = ?2
                 WHERE id = ?3 AND version = ?4 AND status != 'archived' AND deleted_at IS NULL",
                params![new_name, ts(now), id.as_str(), expected_version],
            )
            .map_err(storage_err)?
        };
        if changed == 0 {
            return match self.get_project(id)? {
                None => Err(AppError::NotFound(format!("project {}", id.as_str()))),
                Some(project) if project.status == ProjectStatus::Archived => Err(
                    AppError::Conflict("archived project cannot be renamed".into()),
                ),
                Some(project) => Err(AppError::Conflict(format!(
                    "project version {expected_version} does not match current version {}",
                    project.version
                ))),
            };
        }
        self.get_project(id)?
            .ok_or_else(|| AppError::NotFound(format!("project {}", id.as_str())))
    }

    fn set_project_status(
        &self,
        id: &ProjectId,
        status: ProjectStatus,
        expected_version: u32,
        now: DateTime<Utc>,
    ) -> Result<Project, AppError> {
        let changed = {
            let conn = self.guard();
            let archived_at = if status == ProjectStatus::Archived {
                Some(ts(now))
            } else {
                None
            };
            conn.execute(
                "UPDATE projects SET status = ?1, archived_at = ?2, version = version + 1, updated_at = ?3
                 WHERE id = ?4 AND version = ?5 AND deleted_at IS NULL",
                params![status.as_str(), archived_at, ts(now), id.as_str(), expected_version],
            )
            .map_err(storage_err)?
        };
        if changed == 0 {
            return match self.get_project(id)? {
                None => Err(AppError::NotFound(format!("project {}", id.as_str()))),
                Some(project) => Err(AppError::Conflict(format!(
                    "project version {expected_version} does not match current version {}",
                    project.version
                ))),
            };
        }
        self.get_project(id)?
            .ok_or_else(|| AppError::NotFound(format!("project {}", id.as_str())))
    }

    fn get_brief(&self, project_id: &ProjectId) -> Result<Option<DesignBrief>, AppError> {
        let conn = self.guard();
        let row: Option<(String, u32, String, String)> = conn
            .query_row(
                "SELECT brief_json, version, updated_at, project_id FROM design_briefs WHERE project_id = ?1",
                params![project_id.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()
            .map_err(storage_err)?;
        let Some((json, version, updated_at, pid)) = row else {
            return Ok(None);
        };
        let value: serde_json::Value = serde_json::from_str(&json).map_err(storage_err)?;
        let get_list = |key: &str| -> Result<Vec<String>, AppError> {
            serde_json::from_value(
                value
                    .get(key)
                    .cloned()
                    .unwrap_or_else(|| serde_json::json!([])),
            )
            .map_err(storage_err)
        };
        Ok(Some(DesignBrief {
            project_id: ProjectId::parse(pid)?,
            facts: get_list("facts")?,
            assumptions: get_list("assumptions")?,
            unknowns: get_list("unknowns")?,
            version,
            updated_by: value
                .get("updated_by")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_string(),
            updated_at: parse_dt(&updated_at)?,
        }))
    }

    fn save_brief(
        &self,
        brief: &DesignBrief,
        expected_version: Option<u32>,
    ) -> Result<DesignBrief, AppError> {
        let json = serde_json::json!({
            "facts": brief.facts,
            "assumptions": brief.assumptions,
            "unknowns": brief.unknowns,
            "updated_by": brief.updated_by,
        })
        .to_string();
        let conn = self.guard();
        match expected_version {
            None => {
                let inserted = conn.execute(
                    "INSERT INTO design_briefs(id, project_id, brief_json, version, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        brief.project_id.as_str(),
                        brief.project_id.as_str(),
                        json,
                        brief.version,
                        ts(brief.updated_at),
                        ts(brief.updated_at),
                    ],
                );
                if let Err(e) = inserted {
                    if fk_is_constraint(&e) {
                        return Err(AppError::Conflict(
                            "brief already exists or project is missing".into(),
                        ));
                    }
                    return Err(storage_err(e));
                }
            }
            Some(expected) => {
                let changed = conn
                    .execute(
                        "UPDATE design_briefs SET brief_json = ?1, version = ?2, updated_at = ?3
                         WHERE project_id = ?4 AND version = ?5",
                        params![
                            json,
                            brief.version,
                            ts(brief.updated_at),
                            brief.project_id.as_str(),
                            expected
                        ],
                    )
                    .map_err(storage_err)?;
                if changed == 0 {
                    return Err(AppError::Conflict(format!(
                        "brief version {expected} does not match current version"
                    )));
                }
            }
        }
        Ok(brief.clone())
    }
}

fn row_to_project(row: &Row<'_>) -> rusqlite::Result<Project> {
    let id: String = row.get(0)?;
    let status: String = row.get(2)?;
    let created_at: String = row.get(4)?;
    let updated_at: String = row.get(5)?;
    let archived_at: Option<String> = row.get(6)?;
    let parse = |e: di_domain::DomainError| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    };
    Ok(Project {
        id: ProjectId::parse(id).map_err(parse)?,
        name: row.get(1)?,
        status: ProjectStatus::parse(&status).map_err(parse)?,
        version: row.get(3)?,
        created_at: DateTime::parse_from_rfc3339(&created_at)
            .map(|d| d.with_timezone(&Utc))
            .map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?,
        updated_at: DateTime::parse_from_rfc3339(&updated_at)
            .map(|d| d.with_timezone(&Utc))
            .map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?,
        archived_at: archived_at
            .map(|s| {
                DateTime::parse_from_rfc3339(&s)
                    .map(|d| d.with_timezone(&Utc))
                    .map_err(|e| {
                        rusqlite::Error::FromSqlConversionFailure(
                            0,
                            rusqlite::types::Type::Text,
                            Box::new(e),
                        )
                    })
            })
            .transpose()?,
    })
}

fn flags_to_json(f: &OperationFlags) -> serde_json::Value {
    serde_json::json!({
        "can_display": f.can_display,
        "can_analyze_transiently": f.can_analyze_transiently,
        "can_store_metadata": f.can_store_metadata,
        "can_persist_binary": f.can_persist_binary,
        "can_cache": f.can_cache,
        "can_index_text": f.can_index_text,
        "can_store_derived_summary": f.can_store_derived_summary,
        "can_embed": f.can_embed,
        "can_export": f.can_export,
        "requires_attribution": f.requires_attribution,
        "retention_ttl_seconds": f.retention_ttl_seconds,
    })
}

fn flags_from_json(v: &serde_json::Value) -> OperationFlags {
    let b = |k: &str| v.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
    OperationFlags {
        can_display: b("can_display"),
        can_analyze_transiently: b("can_analyze_transiently"),
        can_store_metadata: b("can_store_metadata"),
        can_persist_binary: b("can_persist_binary"),
        can_cache: b("can_cache"),
        can_index_text: b("can_index_text"),
        can_store_derived_summary: b("can_store_derived_summary"),
        can_embed: b("can_embed"),
        can_export: b("can_export"),
        requires_attribution: v
            .get("requires_attribution")
            .and_then(|x| x.as_bool())
            .unwrap_or(true),
        retention_ttl_seconds: v
            .get("retention_ttl_seconds")
            .and_then(|x| x.as_u64())
            .unwrap_or(0),
    }
}

fn batch_to_json(batch: &ImportBatch) -> Result<serde_json::Value, AppError> {
    let files: Vec<serde_json::Value> = batch
        .files
        .iter()
        .map(|f| {
            serde_json::json!({
                "path": f.path,
                "sha256": f.sha256.as_str(),
                "size_bytes": f.size_bytes,
                "rights": f.rights.as_str(),
                "permissions": flags_to_json(&f.permissions),
                "evidence": f.evidence,
                "disposition": f.disposition.as_str(),
            })
        })
        .collect();
    Ok(serde_json::json!({
        "id": batch.id,
        "import_mode": batch.import_mode,
        "files": files,
        "status": batch.status.as_str(),
        "processed_files": batch.processed_files,
        "total_files": batch.total_files,
        "error": batch.error,
        "attempt": batch.attempt,
        "stage_dir": batch.stage_dir,
        "created_at": ts(batch.created_at),
        "finished_at": batch.finished_at.map(ts),
    }))
}

fn batch_from_json(value: &serde_json::Value) -> Result<ImportBatch, AppError> {
    let status = value
        .get("status")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Storage("import manifest missing status".into()))?;
    let files = value
        .get("files")
        .and_then(|v| v.as_array())
        .ok_or_else(|| AppError::Storage("import manifest missing files".into()))?;
    let mut out_files = Vec::with_capacity(files.len());
    for f in files {
        let sha = f
            .get("sha256")
            .and_then(|v| v.as_str())
            .ok_or_else(|| AppError::Storage("import file missing sha256".into()))?;
        let rights = f
            .get("rights")
            .and_then(|v| v.as_str())
            .ok_or_else(|| AppError::Storage("import file missing rights".into()))?;
        let disposition = f
            .get("disposition")
            .and_then(|v| v.as_str())
            .ok_or_else(|| AppError::Storage("import file missing disposition".into()))?;
        let permissions = flags_from_json(f.get("permissions").unwrap_or(&serde_json::Value::Null));
        out_files.push(ManifestFile {
            path: f
                .get("path")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            sha256: Sha256Digest::parse(sha)?,
            size_bytes: f.get("size_bytes").and_then(|v| v.as_u64()).unwrap_or(0),
            rights: OriginKind::parse(rights)?,
            toggles: ManifestFile::permission_toggles(&permissions),
            permissions,
            evidence: f
                .get("evidence")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            disposition: match disposition {
                "pending" => ImportDisposition::Pending,
                "quarantined" => ImportDisposition::Quarantined,
                "duplicate" => ImportDisposition::Duplicate,
                other => return Err(AppError::Storage(format!("invalid disposition {other}"))),
            },
        });
    }
    let created = value
        .get("created_at")
        .and_then(|v| v.as_str())
        .ok_or_else(|| AppError::Storage("import missing created_at".into()))?;
    Ok(ImportBatch {
        id: value
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        import_mode: value
            .get("import_mode")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        total_files: value
            .get("total_files")
            .and_then(|v| v.as_u64())
            .unwrap_or(out_files.len() as u64) as usize,
        processed_files: value
            .get("processed_files")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize,
        files: out_files,
        status: ImportStatus::parse(status)?,
        error: value
            .get("error")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        attempt: value.get("attempt").and_then(|v| v.as_u64()).unwrap_or(0) as u32,
        stage_dir: value
            .get("stage_dir")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        created_at: parse_dt(created)?,
        finished_at: opt_dt(
            value
                .get("finished_at")
                .and_then(|v| v.as_str())
                .map(str::to_string),
        )?,
    })
}

impl ImportPort for SqliteStore {
    fn put_import_batch(&self, batch: &ImportBatch) -> Result<(), AppError> {
        let manifest = batch_to_json(batch)?.to_string();
        let conn = self.guard();
        conn.execute(
            "INSERT INTO import_batches(id, source_id, import_mode, status, manifest_json, rights_declaration,
                                       total_files, processed_files, error_json, created_at, finished_at)
             VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET
               import_mode = excluded.import_mode,
               status = excluded.status,
               manifest_json = excluded.manifest_json,
               rights_declaration = excluded.rights_declaration,
               total_files = excluded.total_files,
               processed_files = excluded.processed_files,
               error_json = excluded.error_json,
               finished_at = excluded.finished_at",
            params![
                batch.id,
                batch.import_mode,
                batch.status.as_str(),
                manifest,
                if batch.quarantined_files() > 0 { "mixed_rights" } else { "declared_rights" },
                batch.total_files as i64,
                batch.processed_files as i64,
                batch.error.as_ref().map(|e| serde_json::json!({"message": e}).to_string()),
                ts(batch.created_at),
                batch.finished_at.map(ts),
            ],
        )
        .map_err(storage_err)?;
        Ok(())
    }

    fn get_import_batch(&self, id: &str) -> Result<Option<ImportBatch>, AppError> {
        let conn = self.guard();
        let manifest: Option<String> = conn
            .query_row(
                "SELECT manifest_json FROM import_batches WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage_err)?;
        let Some(manifest) = manifest else {
            return Ok(None);
        };
        let mut value: serde_json::Value = serde_json::from_str(&manifest).map_err(storage_err)?;
        if value.get("id").is_none() {
            value["id"] = serde_json::Value::String(id.to_string());
        }
        Ok(Some(batch_from_json(&value)?))
    }

    fn list_import_batches(&self) -> Result<Vec<ImportBatch>, AppError> {
        let manifests: Vec<String> = {
            let conn = self.guard();
            let mut stmt = conn
                .prepare("SELECT manifest_json FROM import_batches ORDER BY created_at ASC, id ASC")
                .map_err(storage_err)?;
            let rows = stmt.query_map([], |r| r.get(0)).map_err(storage_err)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(storage_err)?
        };
        manifests
            .into_iter()
            .map(|m| {
                let value: serde_json::Value = serde_json::from_str(&m).map_err(storage_err)?;
                batch_from_json(&value)
            })
            .collect()
    }

    fn sha256_already_stored(&self, digest: &Sha256Digest) -> Result<bool, AppError> {
        let conn = self.guard();
        let exists: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM assets WHERE sha256 = ?1 AND policy_status NOT IN ('quarantined','revoked')",
                params![digest.as_str()],
                |r| r.get(0),
            )
            .map_err(storage_err)?;
        Ok(exists > 0)
    }
}

fn reference_to_json(record: &ReferenceRecord) -> serde_json::Value {
    let confirmed = record.confirmed.as_ref().map(|c| {
        serde_json::json!({
            "title": c.title,
            "tags": c.tags,
            "fields": c.fields,
            "actor_type": c.actor_type.as_str(),
            "actor_id": c.actor_id,
            "confirmed_at": ts(c.confirmed_at),
        })
    });
    serde_json::json!({
        "entity_id": record.entity_id,
        "kind": record.kind.as_str(),
        "machine_observation": record.machine_observation,
        "confidence": record.confidence,
        "verification_status": record.verification_status.as_str(),
        "confirmed": confirmed,
        "version": record.version,
        "updated_by": record.updated_by,
        "created_at": ts(record.created_at),
        "updated_at": ts(record.updated_at),
        "deleted_at": record.deleted_at.map(ts),
    })
}

fn reference_from_json(v: &serde_json::Value) -> Result<ReferenceRecord, AppError> {
    let parse_list = |val: Option<&serde_json::Value>| -> Result<Vec<String>, AppError> {
        serde_json::from_value(val.cloned().unwrap_or_else(|| serde_json::json!([])))
            .map_err(storage_err)
    };
    let confirmed = match v.get("confirmed").filter(|c| !c.is_null()) {
        Some(c) => Some(ConfirmedFields {
            title: c
                .get("title")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            tags: parse_list(c.get("tags"))?,
            fields: parse_fields(c.get("fields")),
            actor_type: SubjectType::parse(
                c.get("actor_type")
                    .and_then(|x| x.as_str())
                    .unwrap_or("human_user"),
            )?,
            actor_id: c
                .get("actor_id")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string(),
            confirmed_at: parse_dt(
                c.get("confirmed_at")
                    .and_then(|x| x.as_str())
                    .unwrap_or_default(),
            )?,
        }),
        None => None,
    };
    Ok(ReferenceRecord {
        entity_id: v
            .get("entity_id")
            .and_then(|x| x.as_str())
            .unwrap_or_default()
            .to_string(),
        kind: EntityKind::parse(v.get("kind").and_then(|x| x.as_str()).unwrap_or_default())?,
        machine_observation: v
            .get("machine_observation")
            .cloned()
            .unwrap_or_else(|| serde_json::json!({})),
        confidence: v.get("confidence").and_then(|x| x.as_f64()).unwrap_or(0.5),
        verification_status: VerificationStatus::parse(
            v.get("verification_status")
                .and_then(|x| x.as_str())
                .unwrap_or("machine_extracted"),
        )?,
        confirmed,
        version: v.get("version").and_then(|x| x.as_u64()).unwrap_or(1) as u32,
        updated_by: v
            .get("updated_by")
            .and_then(|x| x.as_str())
            .unwrap_or("unknown")
            .to_string(),
        created_at: parse_dt(
            v.get("created_at")
                .and_then(|x| x.as_str())
                .unwrap_or_default(),
        )?,
        updated_at: parse_dt(
            v.get("updated_at")
                .and_then(|x| x.as_str())
                .unwrap_or_default(),
        )?,
        deleted_at: opt_dt(
            v.get("deleted_at")
                .and_then(|x| x.as_str())
                .map(str::to_string),
        )?,
    })
}

fn parse_fields(value: Option<&serde_json::Value>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(obj) = value.and_then(|v| v.as_object()) {
        for (k, v) in obj {
            out.insert(k.clone(), v.as_str().unwrap_or_default().to_string());
        }
    }
    out
}

fn row_to_reference(row: &Row<'_>) -> rusqlite::Result<ReferenceRecord> {
    let parse = |e: AppError| {
        rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                e.to_string(),
            )),
        )
    };
    let entity_id: String = row.get(0)?;
    let kind: String = row.get(1)?;
    let obs: String = row.get(2)?;
    let confidence: f64 = row.get(3)?;
    let status: String = row.get(4)?;
    let title: Option<String> = row.get(5)?;
    let tags_json: String = row.get(6)?;
    let fields_json: String = row.get(7)?;
    let confirmed_by: Option<String> = row.get(8)?;
    let confirmed_at: Option<String> = row.get(9)?;
    let version: u32 = row.get(10)?;
    let updated_by: String = row.get(11)?;
    let created_at: String = row.get(12)?;
    let updated_at: String = row.get(13)?;
    let deleted_at: Option<String> = row.get(14)?;
    let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
    let fields: BTreeMap<String, String> = serde_json::from_str(&fields_json).unwrap_or_default();
    let confirmed = match title {
        Some(title) => Some(ConfirmedFields {
            title,
            tags,
            fields,
            actor_type: SubjectType::HumanUser,
            actor_id: confirmed_by.unwrap_or_default(),
            confirmed_at: parse_dt(&confirmed_at.unwrap_or_default()).map_err(parse)?,
        }),
        None => None,
    };
    let record = ReferenceRecord {
        entity_id,
        kind: EntityKind::parse(&kind).map_err(|e| parse(AppError::from(e)))?,
        machine_observation: serde_json::from_str(&obs).map_err(storage_mapper)?,
        confidence,
        verification_status: VerificationStatus::parse(&status)
            .map_err(|e| parse(AppError::from(e)))?,
        confirmed,
        version,
        updated_by,
        created_at: parse_dt(&created_at).map_err(parse)?,
        updated_at: parse_dt(&updated_at).map_err(parse)?,
        deleted_at: opt_dt(deleted_at).map_err(parse)?,
    };
    Ok(record)
}

fn storage_mapper(e: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
}

impl KnowledgePort for SqliteStore {
    fn save_reference(
        &self,
        record: &ReferenceRecord,
        actor_type: &str,
        actor_id: &str,
    ) -> Result<(), AppError> {
        let mut conn = self.guard();
        let tx = conn.transaction().map_err(storage_err)?;
        let title = record.confirmed.as_ref().map(|c| c.title.clone());
        let tags = record
            .confirmed
            .as_ref()
            .map(|c| serde_json::to_string(&c.tags).unwrap_or_else(|_| "[]".into()))
            .unwrap_or_else(|| "[]".into());
        let fields = record
            .confirmed
            .as_ref()
            .map(|c| serde_json::to_string(&c.fields).unwrap_or_else(|_| "{}".into()))
            .unwrap_or_else(|| "{}".into());
        let confirmed_by = record.confirmed.as_ref().map(|c| c.actor_id.clone());
        let confirmed_at = record.confirmed.as_ref().map(|c| ts(c.confirmed_at));
        tx.execute(
            "INSERT INTO reference_records(entity_id, kind, machine_observation_json, confidence,
                verification_status, confirmed_title, confirmed_tags_json, confirmed_fields_json,
                confirmed_by, confirmed_at, version, updated_by, created_at, updated_at, deleted_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)
             ON CONFLICT(entity_id) DO UPDATE SET
                kind = excluded.kind,
                machine_observation_json = excluded.machine_observation_json,
                confidence = excluded.confidence,
                verification_status = excluded.verification_status,
                confirmed_title = excluded.confirmed_title,
                confirmed_tags_json = excluded.confirmed_tags_json,
                confirmed_fields_json = excluded.confirmed_fields_json,
                confirmed_by = excluded.confirmed_by,
                confirmed_at = excluded.confirmed_at,
                version = excluded.version,
                updated_by = excluded.updated_by,
                updated_at = excluded.updated_at,
                deleted_at = excluded.deleted_at",
            params![
                record.entity_id,
                record.kind.as_str(),
                record.machine_observation.to_string(),
                record.confidence,
                record.verification_status.as_str(),
                title,
                tags,
                fields,
                confirmed_by,
                confirmed_at,
                record.version,
                record.updated_by,
                ts(record.created_at),
                ts(record.updated_at),
                record.deleted_at.map(ts),
            ],
        )
        .map_err(storage_err)?;
        tx.execute(
            "INSERT OR REPLACE INTO reference_record_versions(entity_id, version, snapshot_json, actor_type, actor_id, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                record.entity_id,
                record.version,
                reference_to_json(record).to_string(),
                actor_type,
                actor_id,
                ts(record.updated_at),
            ],
        )
        .map_err(storage_err)?;
        tx.commit().map_err(storage_err)?;
        Ok(())
    }

    fn get_reference(&self, entity_id: &str) -> Result<Option<ReferenceRecord>, AppError> {
        let conn = self.guard();
        conn.query_row(
            "SELECT entity_id, kind, machine_observation_json, confidence, verification_status,
                    confirmed_title, confirmed_tags_json, confirmed_fields_json, confirmed_by,
                    confirmed_at, version, updated_by, created_at, updated_at, deleted_at
             FROM reference_records WHERE entity_id = ?1",
            params![entity_id],
            row_to_reference,
        )
        .optional()
        .map_err(storage_err)
    }

    fn list_references(&self) -> Result<Vec<ReferenceRecord>, AppError> {
        let conn = self.guard();
        let mut stmt = conn
            .prepare(
                "SELECT entity_id, kind, machine_observation_json, confidence, verification_status,
                        confirmed_title, confirmed_tags_json, confirmed_fields_json, confirmed_by,
                        confirmed_at, version, updated_by, created_at, updated_at, deleted_at
                 FROM reference_records ORDER BY entity_id ASC",
            )
            .map_err(storage_err)?;
        let rows = stmt.query_map([], row_to_reference).map_err(storage_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(storage_err)
    }

    fn load_reference_version(
        &self,
        entity_id: &str,
        version: u32,
    ) -> Result<Option<ReferenceRecord>, AppError> {
        let conn = self.guard();
        let snapshot: Option<String> = conn
            .query_row(
                "SELECT snapshot_json FROM reference_record_versions WHERE entity_id = ?1 AND version = ?2",
                params![entity_id, version],
                |r| r.get(0),
            )
            .optional()
            .map_err(storage_err)?;
        let Some(snapshot) = snapshot else {
            return Ok(None);
        };
        let value: serde_json::Value = serde_json::from_str(&snapshot).map_err(storage_err)?;
        Ok(Some(reference_from_json(&value)?))
    }

    fn put_relationship(&self, relationship: &ReferenceRelationship) -> Result<(), AppError> {
        let conn = self.guard();
        conn.execute(
            "INSERT INTO reference_relationships(id, source_entity_id, target_entity_id, relation_type,
                created_by, version, created_at, deleted_at, deleted_by)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![
                relationship.id,
                relationship.source_entity_id,
                relationship.target_entity_id,
                relationship.relation_type,
                relationship.created_by,
                relationship.version,
                ts(relationship.created_at),
                relationship.deleted_at.map(ts),
                relationship.deleted_by,
            ],
        )
        .map_err(|e| {
            if fk_is_constraint(&e) {
                AppError::Validation("relationship endpoints must exist as reference records".into())
            } else {
                storage_err(e)
            }
        })?;
        Ok(())
    }

    fn get_relationship(&self, id: &str) -> Result<Option<ReferenceRelationship>, AppError> {
        let conn = self.guard();
        conn.query_row(
            "SELECT id, source_entity_id, target_entity_id, relation_type, created_by, version,
                    created_at, deleted_at, deleted_by
             FROM reference_relationships WHERE id = ?1",
            params![id],
            row_to_relationship,
        )
        .optional()
        .map_err(storage_err)
    }

    fn mark_relationship_deleted(
        &self,
        id: &str,
        deleted_by: &str,
        now: DateTime<Utc>,
    ) -> Result<ReferenceRelationship, AppError> {
        let changed = {
            let conn = self.guard();
            conn.execute(
                "UPDATE reference_relationships SET deleted_at = ?1, deleted_by = ?2, version = version + 1
                 WHERE id = ?3 AND deleted_at IS NULL",
                params![ts(now), deleted_by, id],
            )
            .map_err(storage_err)?
        };
        if changed == 0 {
            return match self.get_relationship(id)? {
                None => Err(AppError::NotFound(format!("relationship {id}"))),
                Some(_) => Err(AppError::Conflict("relationship is already deleted".into())),
            };
        }
        self.get_relationship(id)?
            .ok_or_else(|| AppError::NotFound(format!("relationship {id}")))
    }

    fn append_audit(&self, event: &AuditEvent) -> Result<(), AppError> {
        let conn = self.guard();
        conn.execute(
            "INSERT INTO audit_events(id, actor_type, actor_id, action, resource_type, resource_id,
                outcome, reason_code, request_id, payload_redacted_json, created_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![
                event.id,
                event.actor_type.as_str(),
                event.actor_id,
                event.action,
                event.resource_type,
                event.resource_id,
                event.outcome,
                event.reason_code,
                event.request_id,
                event.payload_redacted.to_string(),
                ts(event.created_at),
            ],
        )
        .map_err(storage_err)?;
        Ok(())
    }

    fn link_evidence(
        &self,
        entity_id: &str,
        evidence_id: &str,
        actor_id: &str,
        now: DateTime<Utc>,
    ) -> Result<(), AppError> {
        let conn = self.guard();
        conn.execute(
            "INSERT INTO reference_evidence_links(entity_id, evidence_id, created_by, created_at)
             VALUES (?1,?2,?3,?4)",
            params![entity_id, evidence_id, actor_id, ts(now)],
        )
        .map_err(|e| {
            if fk_is_constraint(&e) {
                AppError::Validation("entity and evidence must both exist".into())
            } else {
                storage_err(e)
            }
        })?;
        Ok(())
    }
}

fn row_to_relationship(row: &Row<'_>) -> rusqlite::Result<ReferenceRelationship> {
    let created: String = row.get(6)?;
    let deleted: Option<String> = row.get(7)?;
    let parse_dt_row = |s: &str| {
        DateTime::parse_from_rfc3339(s)
            .map(|d| d.with_timezone(&Utc))
            .map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })
    };
    Ok(ReferenceRelationship {
        id: row.get(0)?,
        source_entity_id: row.get(1)?,
        target_entity_id: row.get(2)?,
        relation_type: row.get(3)?,
        created_by: row.get(4)?,
        version: row.get(5)?,
        created_at: parse_dt_row(&created)?,
        deleted_at: deleted.as_deref().map(parse_dt_row).transpose()?,
        deleted_by: row.get(8)?,
    })
}
