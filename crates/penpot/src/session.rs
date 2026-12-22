//! Session references, credential storage and redaction.
//!
//! A `SessionRef` names *which* connection a change was compiled against; it never carries a
//! secret. The secret itself lives in the OS credential store (macOS Keychain via `security`)
//! and is fetched only at the moment of a remote call.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionRef {
    /// Stable, non-secret identifier persisted in `penpot_links.session_ref_redacted`.
    pub session_id: String,
    pub base_url: String,
    pub file_ref: String,
    pub project_ref: String,
    /// Keychain service name; the account is `session_id`.
    pub credential_service: String,
}

impl SessionRef {
    /// The only string form that may be written to the database or an evidence file.
    pub fn redacted(&self) -> String {
        format!(
            "penpot:{}@{}#{}",
            self.session_id, self.base_url, self.file_ref
        )
    }
}

#[derive(Debug)]
pub enum CredentialError {
    Missing(String),
    StoreUnavailable(String),
    Redaction(String),
}

impl std::fmt::Display for CredentialError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing(id) => write!(f, "no credential stored for session {id}"),
            Self::StoreUnavailable(d) => write!(f, "credential store unavailable: {d}"),
            Self::Redaction(d) => write!(f, "cannot redact: {d}"),
        }
    }
}

impl std::error::Error for CredentialError {}

/// Secret source. Implementations must never log, echo or persist the value.
pub trait CredentialStore {
    fn get(&self, service: &str, account: &str) -> Result<String, CredentialError>;
    fn put(&self, service: &str, account: &str, secret: &str) -> Result<(), CredentialError>;
    fn delete(&self, service: &str, account: &str) -> Result<(), CredentialError>;
}

/// macOS Keychain (`security add-generic-password` / `find-generic-password`).
pub struct KeychainStore;

impl KeychainStore {
    fn run(args: &[&str]) -> Result<String, CredentialError> {
        let out = Command::new("security")
            .args(args)
            .output()
            .map_err(|e| CredentialError::StoreUnavailable(e.to_string()))?;
        if !out.status.success() {
            return Err(CredentialError::StoreUnavailable(
                String::from_utf8_lossy(&out.stderr).trim().to_string(),
            ));
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }
}

impl CredentialStore for KeychainStore {
    fn get(&self, service: &str, account: &str) -> Result<String, CredentialError> {
        Self::run(&["find-generic-password", "-s", service, "-a", account, "-w"]).map_err(|e| {
            match e {
                CredentialError::StoreUnavailable(_) => {
                    CredentialError::Missing(account.to_string())
                }
                other => other,
            }
        })
    }

    fn put(&self, service: &str, account: &str, secret: &str) -> Result<(), CredentialError> {
        // -U updates an existing item; the secret is passed on argv, so it must never be echoed.
        Self::run(&[
            "add-generic-password",
            "-U",
            "-s",
            service,
            "-a",
            account,
            "-w",
            secret,
        ])
        .map(|_| ())
    }

    fn delete(&self, service: &str, account: &str) -> Result<(), CredentialError> {
        Self::run(&["delete-generic-password", "-s", service, "-a", account]).map(|_| ())
    }
}

/// In-memory store for tests and for a run with no OS keychain.
#[derive(Default)]
pub struct MemoryStore(std::sync::Mutex<BTreeMap<(String, String), String>>);

impl CredentialStore for MemoryStore {
    fn get(&self, service: &str, account: &str) -> Result<String, CredentialError> {
        self.0
            .lock()
            .unwrap()
            .get(&(service.to_string(), account.to_string()))
            .cloned()
            .ok_or_else(|| CredentialError::Missing(account.to_string()))
    }
    fn put(&self, service: &str, account: &str, secret: &str) -> Result<(), CredentialError> {
        self.0.lock().unwrap().insert(
            (service.to_string(), account.to_string()),
            secret.to_string(),
        );
        Ok(())
    }
    fn delete(&self, service: &str, account: &str) -> Result<(), CredentialError> {
        self.0
            .lock()
            .unwrap()
            .remove(&(service.to_string(), account.to_string()));
        Ok(())
    }
}

/// Replaces anything shaped like a session token, MCP token or JWT.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_inclusive(char::is_whitespace) {
        let (body, tail) = match word.trim_end() {
            b if b.len() != word.len() => (&word[..b.len()], &word[b.len()..]),
            _ => (word, ""),
        };
        out.push_str(&redact_word(body));
        out.push_str(tail);
    }
    out
}

fn redact_word(word: &str) -> String {
    let lower = word.to_ascii_lowercase();
    for key in [
        "usertoken=",
        "auth-token=",
        "token=",
        "password=",
        "secret=",
    ] {
        if let Some(pos) = lower.find(key) {
            let value_start = pos + key.len();
            if value_start < word.len() {
                return "[REDACTED]".to_string();
            }
        }
    }
    // A JWT: three base64url segments with the first starting `eyJ`.
    let segments: Vec<&str> = word.split('.').collect();
    if segments.len() == 3
        && segments[0].starts_with("eyJ")
        && segments.iter().all(|s| {
            s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        })
    {
        return "[REDACTED_JWT]".to_string();
    }
    word.to_string()
}

/// Fails closed: a string that still looks like a secret must not be persisted.
pub fn assert_redacted(text: &str) -> Result<(), CredentialError> {
    let leaks = ["usertoken=", "auth-token=", "eyj"];
    let lower = text.to_ascii_lowercase();
    for needle in leaks {
        if lower.contains(needle) {
            return Err(CredentialError::Redaction(format!(
                "text still holds {needle}"
            )));
        }
    }
    Ok(())
}
