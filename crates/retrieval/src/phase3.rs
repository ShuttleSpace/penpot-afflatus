//! Phase 3 unified retrieval: lexical/metadata search, optional embedding fusion,
//! rights-aware projection rebuild and explainable paginated results.
use chrono::{DateTime, Utc};
use di_application::RightsPort;
use di_domain::{Observation, Operation, PolicyDenial, PolicySnapshotId, SourcePolicy};
use di_intelligence::ResearchResult;
use di_storage::SqliteStore;
use rusqlite::{params, OptionalExtension};
use sha2::{Digest, Sha256};

use crate::storage;
use crate::AppError;

fn ts(dt: DateTime<Utc>) -> String {
    dt.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)
}

fn parse_dt(value: &str) -> Result<DateTime<Utc>, AppError> {
    DateTime::parse_from_rfc3339(value)
        .map(|d| d.with_timezone(&Utc))
        .map_err(storage)
}

fn rights_indexable(state: &str) -> bool {
    !matches!(
        state,
        "unknown" | "pending_review" | "quarantined" | "revoked" | "expired" | "denied"
    )
}

fn state_from_policy(policy: &SourcePolicy, now: DateTime<Utc>) -> String {
    match policy.evaluate(Operation::Display, now) {
        Ok(()) => "allowed".into(),
        Err(PolicyDenial::Revoked) => "revoked".into(),
        Err(PolicyDenial::PendingReview) => "pending_review".into(),
        Err(PolicyDenial::Expired) => "expired".into(),
        Err(PolicyDenial::UnknownOrigin | PolicyDenial::UnknownStatus | PolicyDenial::Missing) => {
            "unknown".into()
        }
        Err(PolicyDenial::PermissionNotGranted) => "denied".into(),
    }
}

fn load_policy(store: &SqliteStore, policy_id: &str) -> Result<Option<SourcePolicy>, AppError> {
    let id = PolicySnapshotId::parse(policy_id)?;
    store.get_policy(&id)
}

pub fn index_observation(
    store: &SqliteStore,
    project_id: &str,
    observation: &Observation,
    policy_snapshot_id: &str,
) -> Result<(), AppError> {
    let now = Utc::now();
    let policy = load_policy(store, policy_snapshot_id)?;
    let (rights_state, can_index_text, can_embed) = match &policy {
        Some(policy) => {
            let display_ok = policy.evaluate(Operation::Display, now).is_ok();
            let index_ok = display_ok && policy.evaluate(Operation::IndexText, now).is_ok();
            let embed_ok = display_ok && policy.evaluate(Operation::Embed, now).is_ok();
            (
                state_from_policy(policy, now),
                index_ok as i64,
                embed_ok as i64,
            )
        }
        None => ("unknown".into(), 0, 0),
    };
    let tags = observation
        .payload
        .get("tags")
        .and_then(|v| v.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let title = observation
        .payload
        .get("title")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| format!("Observation {}", observation.id));
    let provenance = serde_json::json!({
        "source": "observation",
        "provider": observation.provider,
        "model": observation.model,
        "source_ref": observation.source_ref,
        "entity_id": observation.entity_id,
        "entity_kind": observation.entity_kind.as_str(),
    });
    let document_id = format!("obs:{}", observation.id);
    upsert_retrieval_document(
        store,
        &DocumentWrite {
            id: &document_id,
            project_id,
            entity_type: "observation",
            entity_id: &observation.id,
            source_id: &observation.source_ref,
            policy_snapshot_id,
            title: &title,
            body: &observation.payload.to_string(),
            tags: &tags,
            provenance: &provenance,
            evidence: &[],
            rights_state: &rights_state,
            can_index_text: can_index_text != 0,
            can_embed: can_embed != 0,
            confidence: observation.confidence,
            updated_at: observation.updated_at,
        },
    )
}

pub fn index_research_result(
    store: &SqliteStore,
    project_id: &str,
    result: &ResearchResult,
    policy_snapshot_id: &str,
) -> Result<(), AppError> {
    let now = Utc::now();
    let policy = load_policy(store, policy_snapshot_id)?;
    let (rights_state, can_index_text, can_embed) = match &policy {
        Some(policy) => {
            let display_ok = policy.evaluate(Operation::Display, now).is_ok();
            let index_ok = display_ok && policy.evaluate(Operation::IndexText, now).is_ok();
            let embed_ok = display_ok && policy.evaluate(Operation::Embed, now).is_ok();
            (
                state_from_policy(policy, now),
                index_ok as i64,
                embed_ok as i64,
            )
        }
        None => ("unknown".into(), 0, 0),
    };
    let provenance = serde_json::json!({
        "source": "research_result",
        "run_id": result.run_id,
        "entity_type": result.entity_type,
        "entity_id": result.entity_id,
    });
    let document_id = format!("research:{}", result.id);
    upsert_retrieval_document(
        store,
        &DocumentWrite {
            id: &document_id,
            project_id,
            entity_type: "research_result",
            entity_id: &result.id,
            source_id: &result.run_id,
            policy_snapshot_id,
            title: &result.title,
            body: &format!("{} {}", result.payload, result.score_breakdown),
            tags: &result.evidence_ids,
            provenance: &provenance,
            evidence: &result.evidence_ids,
            rights_state: &rights_state,
            can_index_text: can_index_text != 0,
            can_embed: can_embed != 0,
            confidence: result.confidence,
            updated_at: result.created_at,
        },
    )
}

struct DocumentWrite<'a> {
    id: &'a str,
    project_id: &'a str,
    entity_type: &'a str,
    entity_id: &'a str,
    source_id: &'a str,
    policy_snapshot_id: &'a str,
    title: &'a str,
    body: &'a str,
    tags: &'a [String],
    provenance: &'a serde_json::Value,
    evidence: &'a [String],
    rights_state: &'a str,
    can_index_text: bool,
    can_embed: bool,
    confidence: f64,
    updated_at: DateTime<Utc>,
}

fn upsert_retrieval_document(store: &SqliteStore, doc: &DocumentWrite<'_>) -> Result<(), AppError> {
    let retain_text = doc.can_index_text && rights_indexable(doc.rights_state);
    let empty_tags: &[String] = &[];
    let empty_evidence: &[String] = &[];
    let empty_provenance = serde_json::json!({});
    let title = if retain_text { doc.title } else { "" };
    let body = if retain_text { doc.body } else { "" };
    let tags_slice = if retain_text { doc.tags } else { empty_tags };
    let evidence_slice = if retain_text {
        doc.evidence
    } else {
        empty_evidence
    };
    let provenance = if retain_text {
        doc.provenance
    } else {
        &empty_provenance
    };
    let tags = serde_json::to_string(tags_slice).map_err(storage)?;
    let evidence = serde_json::to_string(evidence_slice).map_err(storage)?;
    let mut conn = store.conn();
    let tx = conn.transaction().map_err(storage)?;
    tx.execute(
        "INSERT INTO retrieval_documents(id, project_id, entity_type, entity_id, source_id,
             policy_snapshot_id, title, body, tags_json, provenance_json, evidence_json,
             rights_state, can_index_text, can_embed, confidence, updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)
         ON CONFLICT(entity_type, entity_id) DO UPDATE SET
            project_id = excluded.project_id, source_id = excluded.source_id,
            policy_snapshot_id = excluded.policy_snapshot_id, title = excluded.title,
            body = excluded.body, tags_json = excluded.tags_json,
            provenance_json = excluded.provenance_json, evidence_json = excluded.evidence_json,
            rights_state = excluded.rights_state, can_index_text = excluded.can_index_text,
            can_embed = excluded.can_embed, confidence = excluded.confidence,
            updated_at = excluded.updated_at",
        params![
            doc.id,
            doc.project_id,
            doc.entity_type,
            doc.entity_id,
            doc.source_id,
            doc.policy_snapshot_id,
            title,
            body,
            tags,
            provenance.to_string(),
            evidence,
            doc.rights_state,
            doc.can_index_text as i64,
            doc.can_embed as i64,
            doc.confidence,
            ts(doc.updated_at),
        ],
    )
    .map_err(storage)?;
    let actual_id: String = tx
        .query_row(
            "SELECT id FROM retrieval_documents WHERE entity_type=?1 AND entity_id=?2",
            params![doc.entity_type, doc.entity_id],
            |row| row.get(0),
        )
        .map_err(storage)?;
    tx.execute(
        "DELETE FROM retrieval_fts WHERE document_id = ?1",
        params![actual_id],
    )
    .map_err(storage)?;
    if retain_text {
        tx.execute(
            "INSERT INTO retrieval_fts(document_id, title, body, tags) VALUES (?1,?2,?3,?4)",
            params![actual_id, title, body, tags_slice.join(" ")],
        )
        .map_err(storage)?;
    }
    if !doc.can_embed || !rights_indexable(doc.rights_state) {
        tx.execute(
            "DELETE FROM retrieval_embeddings WHERE document_id = ?1",
            params![actual_id],
        )
        .map_err(storage)?;
    }
    tx.commit().map_err(storage)?;
    Ok(())
}

fn document_is_indexable(
    store: &SqliteStore,
    policy_id: &str,
    rights_state: &str,
    now: DateTime<Utc>,
) -> bool {
    if !rights_indexable(rights_state) {
        return false;
    }
    match load_policy(store, policy_id) {
        Ok(Some(policy)) => {
            policy.evaluate(Operation::Display, now).is_ok()
                && policy.evaluate(Operation::IndexText, now).is_ok()
        }
        _ => false,
    }
}

/// Rebuilds the FTS projection from current rights state. Revoked or expired policies
/// are never restored, and repeated rebuilds do not duplicate rows.
pub fn rebuild_index(store: &SqliteStore, now: DateTime<Utc>) -> Result<usize, AppError> {
    let rows: Vec<(String, String, String, String, String, String)> = {
        let conn = store.conn();
        let mut stmt = conn
            .prepare(
                "SELECT id, title, body, tags_json, policy_snapshot_id, rights_state
                 FROM retrieval_documents WHERE can_index_text = 1",
            )
            .map_err(storage)?;
        let mapped = stmt
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            })
            .map_err(storage)?;
        mapped.collect::<Result<Vec<_>, _>>().map_err(storage)?
    };
    let indexable: Vec<_> = rows
        .into_iter()
        .filter(|(_, _, _, _, policy_id, rights_state)| {
            document_is_indexable(store, policy_id, rights_state, now)
        })
        .collect();
    let mut conn = store.conn();
    let tx = conn.transaction().map_err(storage)?;
    tx.execute("DELETE FROM retrieval_fts", [])
        .map_err(storage)?;
    let mut inserted = 0usize;
    for (id, title, body, tags_json, _, _) in indexable {
        let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
        tx.execute(
            "INSERT INTO retrieval_fts(document_id, title, body, tags) VALUES (?1,?2,?3,?4)",
            params![id, title, body, tags.join(" ")],
        )
        .map_err(storage)?;
        inserted += 1;
    }
    tx.commit().map_err(storage)?;
    Ok(inserted)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMode {
    Lexical,
    Hybrid,
}

impl SearchMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Lexical => "lexical",
            Self::Hybrid => "hybrid",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SearchRequest {
    pub project_id: Option<String>,
    pub text: Option<String>,
    pub entity_types: Vec<String>,
    pub rights_states: Vec<String>,
    pub min_confidence_millionths: Option<u32>,
    pub tag: Option<String>,
    pub embedding: Option<Vec<f32>>,
    pub limit: u32,
    pub cursor: Option<String>,
}

impl Default for SearchRequest {
    fn default() -> Self {
        Self {
            project_id: None,
            text: None,
            entity_types: Vec::new(),
            rights_states: Vec::new(),
            min_confidence_millionths: None,
            tag: None,
            embedding: None,
            limit: 20,
            cursor: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    pub entity_type: String,
    pub entity_id: String,
    pub project_id: Option<String>,
    pub title: String,
    pub snippet: String,
    pub score: f64,
    pub lexical_score: f64,
    pub semantic_score: Option<f64>,
    pub provenance: serde_json::Value,
    pub evidence_ids: Vec<String>,
    pub rights_state: String,
    pub confidence: f64,
    pub policy_snapshot_id: Option<String>,
    pub source: String,
    pub explanation: String,
    pub limitations: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SearchPage {
    pub items: Vec<SearchHit>,
    pub next_cursor: Option<String>,
    pub mode: SearchMode,
    pub degraded_reason: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct CursorData {
    fingerprint: String,
    offset: usize,
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

impl SearchRequest {
    fn fingerprint(&self) -> String {
        let canonical = serde_json::json!({
            "project_id": self.project_id,
            "text": self.text.as_ref().map(|t| t.trim().to_lowercase()),
            "entity_types": self.entity_types,
            "rights_states": self.rights_states,
            "min_confidence_millionths": self.min_confidence_millionths,
            "tag": self.tag,
            "embedding": self.embedding,
        });
        hex_encode(&Sha256::digest(canonical.to_string().as_bytes()))
    }
}

struct Candidate {
    entity_type: String,
    entity_id: String,
    project_id: Option<String>,
    title: String,
    body: String,
    tags: Vec<String>,
    provenance: serde_json::Value,
    evidence_ids: Vec<String>,
    rights_state: String,
    confidence: f64,
    policy_snapshot_id: Option<String>,
    source: String,
    can_index_text: bool,
    can_embed: bool,
    document_id: Option<String>,
}

fn fts_query(text: &str) -> Option<String> {
    let terms: Vec<String> = text
        .split_whitespace()
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{}\"", t.replace('"', "\"\"")))
        .collect();
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" "))
    }
}

fn lexical_score(text: &str, title: &str, body: &str, tags: &[String]) -> f64 {
    let title_l = title.to_lowercase();
    let body_l = body.to_lowercase();
    let tags_l = tags.join(" ").to_lowercase();
    let mut score = 0.0f64;
    for term in text.split_whitespace().map(|t| t.to_lowercase()) {
        if title_l.contains(&term) {
            score += 3.0;
        }
        if tags_l.contains(&term) {
            score += 2.0;
        }
        if body_l.contains(&term) {
            score += 1.0;
        }
    }
    score
}

fn cosine(a: &[f32], b: &[f32]) -> Option<f64> {
    if a.is_empty() || a.len() != b.len() {
        return None;
    }
    let mut dot = 0.0f64;
    let mut na = 0.0f64;
    let mut nb = 0.0f64;
    for (x, y) in a.iter().zip(b.iter()) {
        let x = *x as f64;
        let y = *y as f64;
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 {
        return None;
    }
    Some((dot / (na.sqrt() * nb.sqrt())).clamp(-1.0, 1.0))
}

fn escape_like(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn policy_allows_display(
    store: &SqliteStore,
    policy_id: &Option<String>,
    now: DateTime<Utc>,
) -> bool {
    match policy_id {
        None => true,
        Some(id) => match load_policy(store, id) {
            Ok(Some(policy)) => policy.evaluate(Operation::Display, now).is_ok(),
            _ => false,
        },
    }
}

pub fn search(
    store: &SqliteStore,
    request: &SearchRequest,
    now: DateTime<Utc>,
) -> Result<SearchPage, AppError> {
    if !(1..=100).contains(&request.limit) {
        return Err(AppError::Validation("search limit must be 1..=100".into()));
    }
    let fingerprint = request.fingerprint();
    let offset = match request.cursor.as_deref() {
        None => 0usize,
        Some(cursor) => {
            let value: CursorData = serde_json::from_str(cursor)
                .map_err(|_| AppError::Validation("invalid search cursor".into()))?;
            if value.fingerprint != fingerprint {
                return Err(AppError::Validation(
                    "search cursor does not match request".into(),
                ));
            }
            value.offset
        }
    };
    let text = request
        .text
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let fts = text.and_then(fts_query);

    let mut candidates: Vec<Candidate> = Vec::new();
    {
        let conn = store.conn();
        // Library projection rows.
        let mut stmt = conn
            .prepare(
                "SELECT d.entity_type, d.entity_id, d.title, d.body, d.tags_json,
                        d.provenance_json, d.rights_state, d.can_index_text, d.confidence,
                        d.policy_snapshot_id
                 FROM library_documents d
                 WHERE (?1 IS NULL OR EXISTS (
                    SELECT 1 FROM library_fts lf
                    WHERE lf.entity_type = d.entity_type AND lf.entity_id = d.entity_id
                      AND library_fts MATCH ?1
                 ))",
            )
            .map_err(storage)?;
        let rows = stmt
            .query_map(params![fts.as_deref()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, i64>(7)?,
                    row.get::<_, f64>(8)?,
                    row.get::<_, Option<String>>(9)?,
                ))
            })
            .map_err(storage)?;
        for row in rows {
            let (
                entity_type,
                entity_id,
                title,
                body,
                tags_json,
                provenance_json,
                rights_state,
                can_index_text,
                confidence,
                policy_snapshot_id,
            ) = row.map_err(storage)?;
            let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
            let provenance: serde_json::Value =
                serde_json::from_str(&provenance_json).unwrap_or_default();
            candidates.push(Candidate {
                entity_type,
                entity_id,
                project_id: provenance
                    .get("project_id")
                    .and_then(|v| v.as_str())
                    .map(str::to_string),
                title,
                body,
                tags,
                provenance,
                evidence_ids: Vec::new(),
                rights_state,
                confidence,
                policy_snapshot_id,
                source: "library".into(),
                can_index_text: can_index_text != 0,
                can_embed: false,
                document_id: None,
            });
        }
        // Unified retrieval projection rows.
        let mut stmt = conn
            .prepare(
                "SELECT d.entity_type, d.entity_id, d.project_id, d.title, d.body,
                        d.tags_json, d.provenance_json, d.evidence_json, d.rights_state,
                        d.can_index_text, d.can_embed, d.confidence, d.policy_snapshot_id, d.id
                 FROM retrieval_documents d
                 WHERE (?1 IS NULL OR EXISTS (
                    SELECT 1 FROM retrieval_fts rf
                    WHERE rf.document_id = d.id AND retrieval_fts MATCH ?1
                 ))",
            )
            .map_err(storage)?;
        let rows = stmt
            .query_map(params![fts.as_deref()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, String>(8)?,
                    row.get::<_, i64>(9)?,
                    row.get::<_, i64>(10)?,
                    row.get::<_, f64>(11)?,
                    row.get::<_, String>(12)?,
                    row.get::<_, String>(13)?,
                ))
            })
            .map_err(storage)?;
        for row in rows {
            let (
                entity_type,
                entity_id,
                project_id,
                title,
                body,
                tags_json,
                provenance_json,
                evidence_json,
                rights_state,
                can_index_text,
                can_embed,
                confidence,
                policy_snapshot_id,
                document_id,
            ) = row.map_err(storage)?;
            let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
            let provenance: serde_json::Value =
                serde_json::from_str(&provenance_json).unwrap_or_default();
            let evidence_ids: Vec<String> =
                serde_json::from_str(&evidence_json).unwrap_or_default();
            candidates.push(Candidate {
                entity_type,
                entity_id,
                project_id,
                title,
                body,
                tags,
                provenance,
                evidence_ids,
                rights_state,
                confidence,
                policy_snapshot_id: Some(policy_snapshot_id),
                source: "retrieval".into(),
                can_index_text: can_index_text != 0,
                can_embed: can_embed != 0,
                document_id: Some(document_id),
            });
        }
    }

    // Metadata and authorization filters.
    let mut filtered = Vec::new();
    for c in candidates {
        if let Some(project_id) = &request.project_id {
            match &c.project_id {
                Some(doc_project) if doc_project != project_id => continue,
                None if c.source == "retrieval" => continue,
                _ => {}
            }
        }
        if !request.entity_types.is_empty()
            && !request
                .entity_types
                .iter()
                .any(|t| t.eq_ignore_ascii_case(&c.entity_type))
        {
            continue;
        }
        if !request.rights_states.is_empty()
            && !request
                .rights_states
                .iter()
                .any(|s| s.eq_ignore_ascii_case(&c.rights_state))
        {
            continue;
        }
        if let Some(min) = request.min_confidence_millionths {
            if (c.confidence * 1_000_000.0).round() < min as f64 {
                continue;
            }
        }
        if let Some(tag) = &request.tag {
            if !c.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
                continue;
            }
        }
        if text.is_some() && !c.can_index_text {
            continue;
        }
        if !rights_indexable(&c.rights_state) {
            continue;
        }
        if !policy_allows_display(store, &c.policy_snapshot_id, now) {
            continue;
        }
        filtered.push(c);
    }

    let mut embeddings_available = false;
    let mut hits: Vec<SearchHit> = Vec::new();
    for c in filtered {
        let lexical = match text {
            Some(t) => lexical_score(t, &c.title, &c.body, &c.tags),
            None => 0.0,
        };
        let mut semantic: Option<f64> = None;
        if let (Some(query_vec), Some(doc_id)) = (&request.embedding, &c.document_id) {
            if c.can_embed {
                let conn = store.conn();
                let vector: Option<String> = conn
                    .query_row(
                        "SELECT vector_json FROM retrieval_embeddings WHERE document_id=?1 LIMIT 1",
                        params![doc_id],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(storage)?;
                if let Some(vector) = vector {
                    if let Ok(stored) = serde_json::from_str::<Vec<f32>>(&vector) {
                        if let Some(score) = cosine(query_vec, &stored) {
                            semantic = Some(score);
                            embeddings_available = true;
                        }
                    }
                }
            }
        }
        let score = match semantic {
            Some(semantic) => lexical * 0.7 + semantic.max(0.0) * 0.3,
            None => lexical,
        };
        let mode_text = match semantic {
            Some(semantic) => format!(
                "matched lexical terms ({lexical:.3}) and embedding similarity ({semantic:.3})"
            ),
            None if request.embedding.is_some() => {
                format!("matched lexical terms ({lexical:.3}); no embedding available for this document, lexical fallback")
            }
            None => format!("matched lexical/metadata terms ({lexical:.3})"),
        };
        let snippet = {
            let end = c.body.char_indices().nth(240).map(|(i, _)| i);
            match end {
                Some(i) => c.body[..i].to_string(),
                None => c.body,
            }
        };
        let mut limitations = Vec::new();
        if c.evidence_ids.is_empty() {
            limitations.push("no_evidence_links".into());
        }
        if c.policy_snapshot_id.is_none() {
            limitations.push("no_policy_snapshot".into());
        }
        if request.embedding.is_some() && !c.can_embed {
            limitations.push("embedding_not_permitted".into());
        } else if request.embedding.is_some() && semantic.is_none() {
            limitations.push("semantic_signal_unavailable".into());
        }
        hits.push(SearchHit {
            entity_type: c.entity_type,
            entity_id: c.entity_id,
            project_id: c.project_id,
            title: c.title,
            snippet,
            score,
            lexical_score: lexical,
            semantic_score: semantic,
            provenance: c.provenance,
            evidence_ids: c.evidence_ids,
            rights_state: c.rights_state,
            confidence: c.confidence,
            policy_snapshot_id: c.policy_snapshot_id,
            source: c.source,
            explanation: mode_text,
            limitations,
        });
    }

    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.entity_type.cmp(&b.entity_type))
            .then_with(|| a.entity_id.cmp(&b.entity_id))
    });
    let total = hits.len();
    let start = offset.min(total);
    let end = (start + request.limit as usize).min(total);
    let items: Vec<SearchHit> = hits[start..end].to_vec();
    let next_cursor = if end < total {
        Some(
            serde_json::to_string(&CursorData {
                fingerprint,
                offset: end,
            })
            .map_err(storage)?,
        )
    } else {
        None
    };
    let degraded_reason = if request.embedding.is_some() && !embeddings_available {
        Some("no matching embeddings configured; used lexical/metadata search".into())
    } else {
        None
    };
    let mode = if embeddings_available {
        SearchMode::Hybrid
    } else {
        SearchMode::Lexical
    };
    Ok(SearchPage {
        items,
        next_cursor,
        mode,
        degraded_reason,
    })
}
