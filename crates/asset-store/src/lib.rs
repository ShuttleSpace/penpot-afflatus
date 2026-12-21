//! Content-addressed asset store with namespace-bound dedupe, MIME/extension dual checking,
//! crash-safe staging, and path confinement helpers for ingestion.
pub mod cache;
pub use cache::BoundedAssetCache;

use di_domain::Sha256Digest;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("io error: {0}")]
    Io(String),
    #[error("file exceeds size limit: {size} > {limit}")]
    TooLarge { size: u64, limit: u64 },
    #[error("path has too many components: {0}")]
    TooDeep(usize),
    #[error("path escapes allowed root or is not relative: {0}")]
    PathEscape(String),
    #[error("extension is not allowed: {0}")]
    ExtensionNotAllowed(String),
    #[error("mime mismatch: extension {ext} expects {expected}, sniffed {sniffed}")]
    MimeMismatch {
        ext: String,
        expected: String,
        sniffed: String,
    },
    #[error("rights namespace mismatch: requested {requested}, store {store}")]
    RightsNamespaceMismatch { requested: String, store: String },
    #[error("invalid namespace: {0}")]
    InvalidNamespace(String),
    #[error("asset not found: {0}")]
    NotFound(String),
    #[error("corrupt staging journal: {0}")]
    CorruptJournal(String),
    #[error("hash mismatch for {path}: expected {expected}, got {actual}")]
    HashMismatch {
        path: String,
        expected: String,
        actual: String,
    },
    #[error("simulated crash at {0}")]
    SimulatedCrash(String),
}

impl From<std::io::Error> for StoreError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value.to_string())
    }
}

#[derive(Debug, Clone)]
pub struct StoreConfig {
    pub max_bytes: u64,
    pub max_depth: usize,
    pub max_files: usize,
    pub allowed_extensions: HashSet<String>,
    /// Rights namespace the store is bound to; dedupe lookups must match it.
    pub rights_namespace: String,
}

impl StoreConfig {
    pub fn new(rights_namespace: impl Into<String>) -> Self {
        Self {
            max_bytes: 64 * 1024 * 1024,
            max_depth: 16,
            max_files: 10_000,
            allowed_extensions: [
                "png", "jpg", "jpeg", "gif", "svg", "json", "txt", "pdf", "zip",
            ]
            .into_iter()
            .map(str::to_string)
            .collect(),
            rights_namespace: rights_namespace.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredAsset {
    pub digest: Sha256Digest,
    pub namespace: String,
    pub size: u64,
    pub mime: String,
    pub extension: String,
    pub filename: String,
    pub deduped: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Journal {
    id: String,
    namespace: String,
    digest: String,
    filename: String,
    extension: String,
    mime: String,
    size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct NamespaceMarker {
    digest: String,
    namespace: String,
    size: u64,
    mime: String,
    extension: String,
    filename: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryReport {
    pub completed: usize,
    pub cleaned: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailPoint {
    AfterBlobBeforeMarker,
}

#[derive(Debug, Clone)]
pub struct AssetStore {
    root: PathBuf,
    config: StoreConfig,
}

impl AssetStore {
    pub fn open(root: impl AsRef<Path>, config: StoreConfig) -> Result<Self, StoreError> {
        validate_namespace(&config.rights_namespace)?;
        let root = root.as_ref();
        fs::create_dir_all(root)?;
        let root = fs::canonicalize(root)?;
        fs::create_dir_all(root.join("objects"))?;
        fs::create_dir_all(root.join("namespaces"))?;
        fs::create_dir_all(root.join("staging"))?;
        Ok(Self { root, config })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config(&self) -> &StoreConfig {
        &self.config
    }

    pub fn stage(
        &self,
        namespace: &str,
        filename: &str,
        bytes: &[u8],
    ) -> Result<StagedWrite<'_>, StoreError> {
        self.check_namespace(namespace)?;
        if bytes.len() as u64 > self.config.max_bytes {
            return Err(StoreError::TooLarge {
                size: bytes.len() as u64,
                limit: self.config.max_bytes,
            });
        }
        let (extension, expected_mime) = extension_and_mime(filename, &self.config)?;
        let sniffed = sniff_mime(bytes);
        if sniffed != expected_mime {
            return Err(StoreError::MimeMismatch {
                ext: extension.clone(),
                expected: expected_mime.to_string(),
                sniffed: sniffed.to_string(),
            });
        }
        let digest = sha256_hex(bytes);
        let id = format!("{}-{}", digest, std::process::id());
        let part = self.root.join("staging").join(format!("{id}.part"));
        let journal = self.root.join("staging").join(format!("{id}.json"));
        let mut f = fs::File::create(&part)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        let record = Journal {
            id,
            namespace: namespace.to_string(),
            digest: digest.clone(),
            filename: filename.to_string(),
            extension: extension.clone(),
            mime: expected_mime.to_string(),
            size: bytes.len() as u64,
        };
        let mut jf = fs::File::create(&journal)?;
        jf.write_all(serde_json::to_string(&record).unwrap().as_bytes())?;
        jf.sync_all()?;
        Ok(StagedWrite {
            store: self,
            part,
            journal,
            record,
            committed: false,
            armed: true,
        })
    }

    pub fn put(
        &self,
        namespace: &str,
        filename: &str,
        bytes: &[u8],
    ) -> Result<StoredAsset, StoreError> {
        self.stage(namespace, filename, bytes)?.commit()
    }

    fn check_namespace(&self, namespace: &str) -> Result<(), StoreError> {
        validate_namespace(namespace)?;
        if namespace != self.config.rights_namespace {
            return Err(StoreError::RightsNamespaceMismatch {
                requested: namespace.to_string(),
                store: self.config.rights_namespace.clone(),
            });
        }
        Ok(())
    }

    fn blob_path(&self, digest: &str) -> PathBuf {
        self.root
            .join("objects")
            .join(&digest[..2])
            .join(&digest[2..])
    }

    fn marker_path(&self, namespace: &str, digest: &str) -> PathBuf {
        self.root
            .join("namespaces")
            .join(namespace)
            .join(format!("{digest}.json"))
    }

    fn write_marker(&self, journal: &Journal) -> Result<bool, StoreError> {
        let marker_path = self.marker_path(&journal.namespace, &journal.digest);
        if marker_path.exists() {
            return Ok(true);
        }
        let parent = marker_path.parent().unwrap();
        fs::create_dir_all(parent)?;
        let marker = NamespaceMarker {
            digest: journal.digest.clone(),
            namespace: journal.namespace.clone(),
            size: journal.size,
            mime: journal.mime.clone(),
            extension: journal.extension.clone(),
            filename: journal.filename.clone(),
        };
        let tmp = parent.join(format!(".{}.tmp", journal.id));
        let mut f = fs::File::create(&tmp)?;
        f.write_all(serde_json::to_vec(&marker).unwrap().as_slice())?;
        f.sync_all()?;
        fs::rename(&tmp, &marker_path)?;
        Ok(false)
    }

    pub fn open_blob(&self, namespace: &str, digest: &Sha256Digest) -> Result<Vec<u8>, StoreError> {
        self.check_namespace(namespace)?;
        if !self.marker_path(namespace, digest.as_str()).exists() {
            return Err(StoreError::NotFound(digest.to_string()));
        }
        Ok(fs::read(self.blob_path(digest.as_str()))?)
    }

    pub fn recover(&self) -> Result<RecoveryReport, StoreError> {
        let mut report = RecoveryReport {
            completed: 0,
            cleaned: 0,
        };
        for entry in fs::read_dir(self.root.join("staging"))? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let raw = fs::read_to_string(&path)?;
            let journal: Journal = serde_json::from_str(&raw)
                .map_err(|e| StoreError::CorruptJournal(format!("{}: {e}", path.display())))?;
            let part = self
                .root
                .join("staging")
                .join(format!("{}.part", journal.id));
            let blob = self.blob_path(&journal.digest);
            let marker = self.marker_path(&journal.namespace, &journal.digest);
            let part_valid = part.exists() && sha256_hex(&fs::read(&part)?) == journal.digest;
            if marker.exists() {
                if part.exists() {
                    fs::remove_file(&part)?;
                }
                fs::remove_file(&path)?;
                report.cleaned += 1;
            } else if blob.exists() {
                if sha256_hex(&fs::read(&blob)?) != journal.digest {
                    return Err(StoreError::HashMismatch {
                        path: blob.display().to_string(),
                        expected: journal.digest.clone(),
                        actual: sha256_hex(&fs::read(&blob)?),
                    });
                }
                self.write_marker(&journal)?;
                if part.exists() {
                    fs::remove_file(&part)?;
                }
                fs::remove_file(&path)?;
                report.completed += 1;
            } else if part_valid {
                // Crash before the blob was committed: clean up the uncommitted staging file.
                fs::remove_file(&part)?;
                fs::remove_file(&path)?;
                report.cleaned += 1;
            } else {
                if part.exists() {
                    fs::remove_file(&part)?;
                }
                fs::remove_file(&path)?;
                report.cleaned += 1;
            }
        }
        Ok(report)
    }
}

pub struct StagedWrite<'a> {
    store: &'a AssetStore,
    part: PathBuf,
    journal: PathBuf,
    record: Journal,
    committed: bool,
    armed: bool,
}

impl StagedWrite<'_> {
    pub fn commit(mut self) -> Result<StoredAsset, StoreError> {
        self.finish(None)
    }

    /// Simulates a crash at a commit point; the journal and part remain for `recover()`.
    pub fn commit_with_failpoint(mut self, point: FailPoint) -> Result<StoredAsset, StoreError> {
        self.finish(Some(point))
    }

    fn finish(&mut self, fail: Option<FailPoint>) -> Result<StoredAsset, StoreError> {
        let blob = self.store.blob_path(&self.record.digest);
        if let Some(parent) = blob.parent() {
            fs::create_dir_all(parent)?;
        }
        let deduped = blob.exists();
        if deduped {
            let actual = sha256_hex(&fs::read(&blob)?);
            if actual != self.record.digest {
                return Err(StoreError::HashMismatch {
                    path: blob.display().to_string(),
                    expected: self.record.digest.clone(),
                    actual,
                });
            }
        } else {
            fs::rename(&self.part, &blob)?;
            fs::File::open(&blob)?.sync_all()?;
        }
        if fail == Some(FailPoint::AfterBlobBeforeMarker) {
            self.armed = false; // leave staging journal for crash recovery
            return Err(StoreError::SimulatedCrash(
                "after_blob_before_marker".into(),
            ));
        }
        self.store.write_marker(&self.record)?;
        if self.part.exists() {
            fs::remove_file(&self.part)?;
        }
        if self.journal.exists() {
            fs::remove_file(&self.journal)?;
        }
        self.committed = true;
        Ok(StoredAsset {
            digest: Sha256Digest::parse(self.record.digest.clone())
                .map_err(|e| StoreError::CorruptJournal(e.to_string()))?,
            namespace: self.record.namespace.clone(),
            size: self.record.size,
            mime: self.record.mime.clone(),
            extension: self.record.extension.clone(),
            filename: self.record.filename.clone(),
            deduped,
        })
    }
}

impl Drop for StagedWrite<'_> {
    fn drop(&mut self) {
        if !self.committed && self.armed {
            let _ = fs::remove_file(&self.part);
            let _ = fs::remove_file(&self.journal);
        }
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn validate_namespace(namespace: &str) -> Result<(), StoreError> {
    if namespace.is_empty()
        || namespace.len() > 64
        || !namespace
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return Err(StoreError::InvalidNamespace(namespace.to_string()));
    }
    Ok(())
}

fn extension_and_mime(
    filename: &str,
    config: &StoreConfig,
) -> Result<(String, &'static str), StoreError> {
    let extension = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if extension.is_empty() || !config.allowed_extensions.contains(&extension) {
        return Err(StoreError::ExtensionNotAllowed(extension));
    }
    let mime = match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "json" => "application/json",
        "txt" => "text/plain",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        _ => return Err(StoreError::ExtensionNotAllowed(extension)),
    };
    Ok((extension, mime))
}

pub fn sniff_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return "image/png";
    }
    if bytes.starts_with(b"\xff\xd8\xff") {
        return "image/jpeg";
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return "image/gif";
    }
    if bytes.starts_with(b"%PDF-") {
        return "application/pdf";
    }
    if bytes.starts_with(b"PK\x03\x04") {
        return "application/zip";
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        let trimmed = text.trim_start();
        if trimmed.starts_with("<svg") || (trimmed.starts_with("<?xml") && trimmed.contains("<svg"))
        {
            return "image/svg+xml";
        }
        if trimmed.starts_with('{') || trimmed.starts_with('[') {
            return "application/json";
        }
        if !text.contains('\0') {
            return "text/plain";
        }
    }
    "application/octet-stream"
}

/// Canonical root that rejects traversal (`..`), absolute paths, and symlinks escaping the root.
pub struct SafeRoot {
    root: PathBuf,
    max_depth: usize,
}

impl SafeRoot {
    pub fn new(root: impl AsRef<Path>, max_depth: usize) -> Result<Self, StoreError> {
        fs::create_dir_all(root.as_ref())?;
        let root = fs::canonicalize(root.as_ref())?;
        Ok(Self { root, max_depth })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn resolve(&self, relative: &Path) -> Result<PathBuf, StoreError> {
        let mut depth = 0usize;
        let mut current = self.root.clone();
        for component in relative.components() {
            match component {
                Component::Normal(name) => {
                    depth += 1;
                    if depth > self.max_depth {
                        return Err(StoreError::TooDeep(depth));
                    }
                    if name.is_empty() {
                        return Err(StoreError::PathEscape(relative.display().to_string()));
                    }
                    current.push(name);
                    if current.exists() {
                        let canonical = fs::canonicalize(&current)?;
                        if !canonical.starts_with(&self.root) {
                            return Err(StoreError::PathEscape(relative.display().to_string()));
                        }
                        current = canonical;
                    }
                }
                Component::CurDir => {}
                _ => {
                    return Err(StoreError::PathEscape(relative.display().to_string()));
                }
            }
        }
        if !current.starts_with(&self.root) {
            return Err(StoreError::PathEscape(relative.display().to_string()));
        }
        Ok(current)
    }
}
