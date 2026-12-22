//! SQLite persistence for Phase 4 direction proposals and token-set versions.
use super::{ts, SqliteStore};
use chrono::Utc;
use di_application::phase4::{DirectionPort, TokenPort};
use di_application::AppError;
use di_domain::TokenSet;
use di_intelligence::DirectionProposal;
use rusqlite::{params, OptionalExtension, Row};

fn storage_err(e: impl std::fmt::Display) -> AppError {
    AppError::Storage(e.to_string())
}

fn sql_json(e: serde_json::Error) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
}

fn row_to_direction(row: &Row<'_>) -> rusqlite::Result<DirectionProposal> {
    let json: String = row.get(0)?;
    serde_json::from_str(&json).map_err(sql_json)
}

fn row_to_token_set(row: &Row<'_>) -> rusqlite::Result<TokenSet> {
    let json: String = row.get(0)?;
    serde_json::from_str(&json).map_err(sql_json)
}

impl DirectionPort for SqliteStore {
    fn insert_direction(&self, proposal: &DirectionProposal) -> Result<(), AppError> {
        let conn = self.guard();
        let exists: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM direction_proposals WHERE id = ?1 OR (project_id = ?2 AND version = ?3)",
                params![proposal.id, proposal.project_id, proposal.version as i64],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage_err)?;
        if exists.is_some() {
            return Err(AppError::Conflict(format!(
                "direction {}@{} already exists",
                proposal.project_id, proposal.version
            )));
        }
        let json = serde_json::to_string(proposal).map_err(storage_err)?;
        let now = ts(proposal.created_at);
        conn.execute(
            "INSERT INTO direction_proposals(id, project_id, version, status, proposal_json, created_at, updated_at)
             VALUES (?1,?2,?3,?4,?5,?6,?6)",
            params![
                proposal.id,
                proposal.project_id,
                proposal.version as i64,
                proposal.status.as_str(),
                json,
                now
            ],
        )
        .map_err(storage_err)?;
        Ok(())
    }

    fn update_direction(&self, proposal: &DirectionProposal) -> Result<(), AppError> {
        let conn = self.guard();
        let json = serde_json::to_string(proposal).map_err(storage_err)?;
        let changed = conn
            .execute(
                "UPDATE direction_proposals
                 SET status = ?2, proposal_json = ?3, updated_at = ?4
                 WHERE id = ?1",
                params![proposal.id, proposal.status.as_str(), json, ts(Utc::now())],
            )
            .map_err(storage_err)?;
        if changed == 0 {
            return Err(AppError::NotFound(format!("direction {}", proposal.id)));
        }
        Ok(())
    }

    fn get_direction(&self, id: &str) -> Result<Option<DirectionProposal>, AppError> {
        let conn = self.guard();
        conn.query_row(
            "SELECT proposal_json FROM direction_proposals WHERE id = ?1",
            params![id],
            row_to_direction,
        )
        .optional()
        .map_err(storage_err)
    }

    fn list_directions(&self, project_id: &str) -> Result<Vec<DirectionProposal>, AppError> {
        let conn = self.guard();
        let mut stmt = conn
            .prepare(
                "SELECT proposal_json FROM direction_proposals
                 WHERE project_id = ?1 ORDER BY version ASC, id ASC",
            )
            .map_err(storage_err)?;
        let rows = stmt
            .query_map(params![project_id], row_to_direction)
            .map_err(storage_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(storage_err)
    }
}

impl TokenPort for SqliteStore {
    fn insert_token_set(&self, set: &TokenSet) -> Result<(), AppError> {
        let conn = self.guard();
        let exists: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM token_sets WHERE project_id = ?1 AND version = ?2",
                params![set.project_id, set.version as i64],
                |row| row.get(0),
            )
            .optional()
            .map_err(storage_err)?;
        if exists.is_some() {
            return Err(AppError::Conflict(format!(
                "token set {}@{} already exists",
                set.project_id, set.version
            )));
        }
        let json = serde_json::to_string(set).map_err(storage_err)?;
        conn.execute(
            "INSERT INTO token_sets(project_id, version, approved, token_set_json, updated_at)
             VALUES (?1,?2,?3,?4,?5)",
            params![
                set.project_id,
                set.version as i64,
                set.approved as i64,
                json,
                ts(Utc::now())
            ],
        )
        .map_err(storage_err)?;
        Ok(())
    }

    fn get_token_set(&self, project_id: &str, version: u32) -> Result<Option<TokenSet>, AppError> {
        let conn = self.guard();
        conn.query_row(
            "SELECT token_set_json FROM token_sets WHERE project_id = ?1 AND version = ?2",
            params![project_id, version as i64],
            row_to_token_set,
        )
        .optional()
        .map_err(storage_err)
    }

    fn latest_token_set(&self, project_id: &str) -> Result<Option<TokenSet>, AppError> {
        let conn = self.guard();
        conn.query_row(
            "SELECT token_set_json FROM token_sets
             WHERE project_id = ?1 ORDER BY version DESC LIMIT 1",
            params![project_id],
            row_to_token_set,
        )
        .optional()
        .map_err(storage_err)
    }

    fn list_token_sets(&self, project_id: &str) -> Result<Vec<TokenSet>, AppError> {
        let conn = self.guard();
        let mut stmt = conn
            .prepare(
                "SELECT token_set_json FROM token_sets
                 WHERE project_id = ?1 ORDER BY version ASC",
            )
            .map_err(storage_err)?;
        let rows = stmt
            .query_map(params![project_id], row_to_token_set)
            .map_err(storage_err)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(storage_err)
    }

    fn set_token_set_approval(
        &self,
        project_id: &str,
        version: u32,
        approved: bool,
    ) -> Result<(), AppError> {
        let conn = self.guard();
        let mut set: TokenSet = conn
            .query_row(
                "SELECT token_set_json FROM token_sets WHERE project_id = ?1 AND version = ?2",
                params![project_id, version as i64],
                row_to_token_set,
            )
            .optional()
            .map_err(storage_err)?
            .ok_or_else(|| AppError::NotFound(format!("token set {project_id}@{version}")))?;
        set.approved = approved;
        let json = serde_json::to_string(&set).map_err(storage_err)?;
        conn.execute(
            "UPDATE token_sets SET approved = ?3, token_set_json = ?4, updated_at = ?5
             WHERE project_id = ?1 AND version = ?2",
            params![
                project_id,
                version as i64,
                approved as i64,
                json,
                ts(Utc::now())
            ],
        )
        .map_err(storage_err)?;
        Ok(())
    }
}
