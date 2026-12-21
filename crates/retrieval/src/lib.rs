//! Reference library browsing and rebuildable FTS projection.
pub mod phase3;
use chrono::{DateTime, Utc};
use di_application::AppError;
use di_domain::EntityKind;
use di_storage::SqliteStore;
use rusqlite::{params, types::Value as SqlValue, OptionalExtension};
use sha2::{Digest, Sha256};
use std::time::Instant;

#[derive(Debug, Clone, PartialEq)]
pub struct LibraryRecord {
    pub entity_type: String,
    pub entity_id: String,
    pub title: String,
    pub body: String,
    pub tags: Vec<String>,
    pub provenance: serde_json::Value,
    pub rights_state: String,
    pub can_index_text: bool,
    pub confidence: f64,
    pub policy_snapshot_id: Option<String>,
    pub updated_at: DateTime<Utc>,
}

impl LibraryRecord {
    pub fn validate(&self) -> Result<(), AppError> {
        EntityKind::parse(&self.entity_type)?;
        if self.entity_id.trim().is_empty() || self.entity_id.len() > 128 {
            return Err(AppError::Validation("library entity_id is invalid".into()));
        }
        if self.title.trim().is_empty() {
            return Err(AppError::Validation("library title is required".into()));
        }
        if self.rights_state.trim().is_empty() {
            return Err(AppError::Validation(
                "library rights_state is required".into(),
            ));
        }
        if !self.confidence.is_finite() || !(0.0..=1.0).contains(&self.confidence) {
            return Err(AppError::Validation(
                "library confidence must be 0..=1".into(),
            ));
        }
        Ok(())
    }
}

fn storage(e: impl std::fmt::Display) -> AppError {
    AppError::Storage(e.to_string())
}

fn ts(dt: DateTime<Utc>) -> String {
    dt.to_rfc3339_opts(chrono::SecondsFormat::AutoSi, true)
}

fn parse_dt(v: &str) -> Result<DateTime<Utc>, AppError> {
    DateTime::parse_from_rfc3339(v)
        .map(|d| d.with_timezone(&Utc))
        .map_err(storage)
}

fn rights_indexable(state: &str) -> bool {
    !matches!(
        state,
        "unknown" | "pending_review" | "quarantined" | "revoked" | "expired" | "denied"
    )
}

/// Upserts a document and updates the FTS projection only when `can_index_text` is true.
pub fn upsert_document(store: &SqliteStore, record: &LibraryRecord) -> Result<(), AppError> {
    record.validate()?;
    let tags = serde_json::to_string(&record.tags).map_err(storage)?;
    let mut conn = store.conn();
    let tx = conn.transaction().map_err(storage)?;
    tx.execute(
        "INSERT INTO library_documents(entity_type, entity_id, title, body, tags_json, provenance_json,
             rights_state, can_index_text, confidence, policy_snapshot_id, updated_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
         ON CONFLICT(entity_type, entity_id) DO UPDATE SET
            title = excluded.title, body = excluded.body, tags_json = excluded.tags_json,
            provenance_json = excluded.provenance_json, rights_state = excluded.rights_state,
            can_index_text = excluded.can_index_text, confidence = excluded.confidence,
            policy_snapshot_id = excluded.policy_snapshot_id, updated_at = excluded.updated_at",
        params![
            record.entity_type,
            record.entity_id,
            record.title,
            record.body,
            tags,
            record.provenance.to_string(),
            record.rights_state,
            record.can_index_text as i64,
            record.confidence,
            record.policy_snapshot_id,
            ts(record.updated_at),
        ],
    )
    .map_err(storage)?;
    tx.execute(
        "DELETE FROM library_fts WHERE entity_type = ?1 AND entity_id = ?2",
        params![record.entity_type, record.entity_id],
    )
    .map_err(storage)?;
    if record.can_index_text && rights_indexable(&record.rights_state) {
        let tags_join = record.tags.join(" ");
        tx.execute(
            "INSERT INTO library_fts(entity_type, entity_id, title, body, tags)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                record.entity_type,
                record.entity_id,
                record.title,
                record.body,
                tags_join
            ],
        )
        .map_err(storage)?;
    }
    tx.commit().map_err(storage)?;
    Ok(())
}

/// Rebuildable projection: FTS rows are derived only from library_documents.can_index_text=1.
pub fn rebuild_index(store: &SqliteStore) -> Result<usize, AppError> {
    let mut conn = store.conn();
    let tx = conn.transaction().map_err(storage)?;
    tx.execute("DELETE FROM library_fts", []).map_err(storage)?;
    let inserted = tx
        .execute(
            "INSERT INTO library_fts(entity_type, entity_id, title, body, tags)
             SELECT entity_type, entity_id, title, body, tags_json
             FROM library_documents
             WHERE can_index_text = 1
               AND rights_state NOT IN ('unknown','pending_review','quarantined','revoked','expired','denied')",
            [],
        )
        .map_err(storage)?;
    tx.commit().map_err(storage)?;
    Ok(inserted)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibrarySort {
    UpdatedDesc,
    TitleAsc,
    ConfidenceDesc,
}

impl LibrarySort {
    fn as_str(self) -> &'static str {
        match self {
            Self::UpdatedDesc => "updated_desc",
            Self::TitleAsc => "title_asc",
            Self::ConfidenceDesc => "confidence_desc",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryQuery {
    pub entity_types: Vec<String>,
    pub rights_states: Vec<String>,
    pub min_confidence_millionths: Option<u32>,
    pub tag: Option<String>,
    pub text: Option<String>,
    pub sort: LibrarySort,
}

impl Default for LibraryQuery {
    fn default() -> Self {
        Self {
            entity_types: Vec::new(),
            rights_states: Vec::new(),
            min_confidence_millionths: None,
            tag: None,
            text: None,
            sort: LibrarySort::UpdatedDesc,
        }
    }
}

impl LibraryQuery {
    fn fingerprint(&self) -> Result<String, AppError> {
        let mut types = self.entity_types.clone();
        types.sort();
        let mut rights = self.rights_states.clone();
        rights.sort();
        let canonical = serde_json::json!({
            "entity_types": types,
            "rights_states": rights,
            "min_confidence_millionths": self.min_confidence_millionths,
            "tag": self.tag,
            "text": self.text.as_ref().map(|t| t.trim().to_lowercase()),
            "sort": self.sort.as_str(),
        });
        Ok(hex_encode(&Sha256::digest(
            canonical.to_string().as_bytes(),
        )))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LibraryPage {
    pub items: Vec<LibraryRecord>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone)]
struct CursorData {
    fingerprint: String,
    sort_value: String,
    entity_type: String,
    entity_id: String,
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn hex_decode(text: &str) -> Result<Vec<u8>, AppError> {
    if text.len() % 2 != 0 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(AppError::Validation("CURSOR_INVALID".into()));
    }
    (0..text.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&text[i..i + 2], 16)
                .map_err(|_| AppError::Validation("CURSOR_INVALID".into()))
        })
        .collect()
}

fn encode_cursor(data: &CursorData) -> String {
    let payload = serde_json::json!({
        "fp": data.fingerprint,
        "sv": data.sort_value,
        "et": data.entity_type,
        "eid": data.entity_id,
    })
    .to_string();
    format!("v1:{}", hex_encode(payload.as_bytes()))
}

fn decode_cursor(cursor: &str) -> Result<CursorData, AppError> {
    let body = cursor
        .strip_prefix("v1:")
        .ok_or_else(|| AppError::Validation("CURSOR_INVALID".into()))?;
    let bytes = hex_decode(body)?;
    let text =
        String::from_utf8(bytes).map_err(|_| AppError::Validation("CURSOR_INVALID".into()))?;
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|_| AppError::Validation("CURSOR_INVALID".into()))?;
    let field = |k: &str| {
        value
            .get(k)
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .ok_or_else(|| AppError::Validation("CURSOR_INVALID".into()))
    };
    Ok(CursorData {
        fingerprint: field("fp")?,
        sort_value: field("sv")?,
        entity_type: field("et")?,
        entity_id: field("eid")?,
    })
}

fn row_to_record(row: &rusqlite::Row<'_>) -> rusqlite::Result<LibraryRecord> {
    let tags_json: String = row.get(4)?;
    let provenance_json: String = row.get(5)?;
    let updated: String = row.get(10)?;
    let parse_err = |e: Box<dyn std::error::Error + Send + Sync>| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, e)
    };
    let updated_at = DateTime::parse_from_rfc3339(&updated)
        .map(|d| d.with_timezone(&Utc))
        .map_err(|e| parse_err(Box::new(e)))?;
    Ok(LibraryRecord {
        entity_type: row.get(0)?,
        entity_id: row.get(1)?,
        title: row.get(2)?,
        body: row.get(3)?,
        tags: serde_json::from_str(&tags_json).map_err(|e| parse_err(Box::new(e)))?,
        provenance: serde_json::from_str(&provenance_json).map_err(|e| parse_err(Box::new(e)))?,
        rights_state: row.get(6)?,
        can_index_text: row.get::<_, i64>(7)? != 0,
        confidence: row.get(8)?,
        policy_snapshot_id: row.get(9)?,
        updated_at,
    })
}

/// Cursor pagination with no offset: cursor is cryptographically bound to filters and sort.
pub fn search(
    store: &SqliteStore,
    query: &LibraryQuery,
    cursor: Option<&str>,
    limit: usize,
) -> Result<LibraryPage, AppError> {
    if limit == 0 || limit > 100 {
        return Err(AppError::Validation("limit must be 1..=100".into()));
    }
    for t in &query.entity_types {
        EntityKind::parse(t)?;
    }
    let fingerprint = query.fingerprint()?;
    let cursor_data = match cursor {
        Some(raw) => {
            let data = decode_cursor(raw)?;
            if data.fingerprint != fingerprint {
                return Err(AppError::Validation("CURSOR_BINDING_MISMATCH".into()));
            }
            Some(data)
        }
        None => None,
    };
    let mut sql = String::from(
        "SELECT d.entity_type, d.entity_id, d.title, d.body, d.tags_json, d.provenance_json,
                d.rights_state, d.can_index_text, d.confidence, d.policy_snapshot_id, d.updated_at
         FROM library_documents d ",
    );
    let mut args: Vec<SqlValue> = Vec::new();
    let text = query
        .text
        .as_ref()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    if text.is_some() {
        sql.push_str(
            "JOIN library_fts f ON f.entity_type = d.entity_type AND f.entity_id = d.entity_id ",
        );
    }
    sql.push_str("WHERE d.can_index_text = 1 AND d.rights_state NOT IN ('unknown','pending_review','quarantined','revoked','expired','denied') ");
    if let Some(text) = &text {
        let fts_query = text
            .split_whitespace()
            .map(|term| format!("\"{}\"", term.replace('"', "\"\"")))
            .collect::<Vec<_>>()
            .join(" AND ");
        sql.push_str("AND library_fts MATCH ? ");
        args.push(SqlValue::Text(fts_query));
    }
    if !query.entity_types.is_empty() {
        let placeholders = vec!["?"; query.entity_types.len()].join(",");
        sql.push_str(&format!("AND d.entity_type IN ({placeholders}) "));
        for t in &query.entity_types {
            args.push(SqlValue::Text(t.clone()));
        }
    }
    if !query.rights_states.is_empty() {
        let placeholders = vec!["?"; query.rights_states.len()].join(",");
        sql.push_str(&format!("AND d.rights_state IN ({placeholders}) "));
        for r in &query.rights_states {
            args.push(SqlValue::Text(r.clone()));
        }
    }
    if let Some(min) = query.min_confidence_millionths {
        if min > 1_000_000 {
            return Err(AppError::Validation("min confidence out of range".into()));
        }
        sql.push_str("AND d.confidence >= ? ");
        args.push(SqlValue::Real(min as f64 / 1_000_000.0));
    }
    if let Some(tag) = &query.tag {
        sql.push_str("AND d.tags_json LIKE ? ");
        let needle = format!("%\"{}\"%", tag.replace('"', "\\\""));
        args.push(SqlValue::Text(needle));
    }
    if let Some(c) = &cursor_data {
        let (cmp, key_expr) = match query.sort {
            LibrarySort::UpdatedDesc => ("<", "d.updated_at"),
            LibrarySort::TitleAsc => (">", "d.title"),
            LibrarySort::ConfidenceDesc => ("<", "d.confidence"),
        };
        sql.push_str(&format!(
            "AND ({key_expr} {cmp} ? OR ({key_expr} = ? AND (d.entity_type > ? OR (d.entity_type = ? AND d.entity_id > ?)))) "
        ));
        args.push(sort_sql_value(query.sort, &c.sort_value)?);
        args.push(sort_sql_value(query.sort, &c.sort_value)?);
        args.push(SqlValue::Text(c.entity_type.clone()));
        args.push(SqlValue::Text(c.entity_type.clone()));
        args.push(SqlValue::Text(c.entity_id.clone()));
    }
    match query.sort {
        LibrarySort::UpdatedDesc => {
            sql.push_str("ORDER BY d.updated_at DESC, d.entity_type ASC, d.entity_id ASC ")
        }
        LibrarySort::TitleAsc => {
            sql.push_str("ORDER BY d.title ASC, d.entity_type ASC, d.entity_id ASC ")
        }
        LibrarySort::ConfidenceDesc => {
            sql.push_str("ORDER BY d.confidence DESC, d.entity_type ASC, d.entity_id ASC ")
        }
    }
    sql.push_str("LIMIT ?");
    args.push(SqlValue::Integer((limit as i64) + 1));
    let conn = store.conn();
    let mut stmt = conn.prepare(&sql).map_err(storage)?;
    let rows = stmt
        .query_map(rusqlite::params_from_iter(args.iter()), row_to_record)
        .map_err(storage)?;
    let mut items = rows.collect::<Result<Vec<_>, _>>().map_err(storage)?;
    let has_more = items.len() > limit;
    if has_more {
        items.truncate(limit);
    }
    let next_cursor = if has_more {
        items.last().map(|last| {
            let sort_value = match query.sort {
                LibrarySort::UpdatedDesc => ts(last.updated_at),
                LibrarySort::TitleAsc => last.title.clone(),
                LibrarySort::ConfidenceDesc => last.confidence.to_string(),
            };
            encode_cursor(&CursorData {
                fingerprint: fingerprint.clone(),
                sort_value,
                entity_type: last.entity_type.clone(),
                entity_id: last.entity_id.clone(),
            })
        })
    } else {
        None
    };
    Ok(LibraryPage { items, next_cursor })
}

fn sort_sql_value(sort: LibrarySort, raw: &str) -> Result<SqlValue, AppError> {
    Ok(match sort {
        LibrarySort::UpdatedDesc | LibrarySort::TitleAsc => SqlValue::Text(raw.to_string()),
        LibrarySort::ConfidenceDesc => SqlValue::Real(
            raw.parse::<f64>()
                .map_err(|_| AppError::Validation("CURSOR_INVALID".into()))?,
        ),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct LibraryDetail {
    pub record: LibraryRecord,
    pub provenance: serde_json::Value,
    pub rights_state: String,
    pub confidence: f64,
}

/// Detail view always carries provenance, rights and confidence for display.
pub fn detail(
    store: &SqliteStore,
    entity_type: &str,
    entity_id: &str,
) -> Result<LibraryDetail, AppError> {
    EntityKind::parse(entity_type)?;
    let conn = store.conn();
    let record = conn
        .query_row(
            "SELECT entity_type, entity_id, title, body, tags_json, provenance_json, rights_state,
                    can_index_text, confidence, policy_snapshot_id, updated_at
             FROM library_documents WHERE entity_type = ?1 AND entity_id = ?2",
            params![entity_type, entity_id],
            row_to_record,
        )
        .optional()
        .map_err(storage)?
        .ok_or_else(|| AppError::NotFound(format!("library document {entity_type}/{entity_id}")))?;
    Ok(LibraryDetail {
        provenance: record.provenance.clone(),
        rights_state: record.rights_state.clone(),
        confidence: record.confidence,
        record,
    })
}

/// Search with a timing receipt for performance evidence.
pub fn timed_search(
    store: &SqliteStore,
    query: &LibraryQuery,
    cursor: Option<&str>,
    limit: usize,
) -> Result<(LibraryPage, f64), AppError> {
    let start = Instant::now();
    let page = search(store, query, cursor, limit)?;
    Ok((page, start.elapsed().as_secs_f64()))
}

/// Rights filtering is also enforced in query guards even if a stale FTS row remains.
pub fn rights_indexable_for_query(state: &str) -> bool {
    rights_indexable(state)
}
