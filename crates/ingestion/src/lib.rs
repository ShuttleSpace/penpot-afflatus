//! Safe ingestion primitives: bounded ZIP extraction with zip-slip, symlink escape,
//! depth, file-count, extension allowlist and size quota enforcement.
use di_asset_store::{SafeRoot, StoreError};
use std::collections::HashSet;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use thiserror::Error;
use zip::ZipArchive;

#[derive(Debug, Error)]
pub enum IngestionError {
    #[error("store error: {0}")]
    Store(#[from] StoreError),
    #[error("invalid zip archive: {0}")]
    Zip(String),
    #[error("zip slip / unsafe archive path rejected: {0}")]
    ZipSlip(String),
    #[error("archive symlink entry rejected: {0}")]
    SymlinkEntry(String),
    #[error("archive too deep: {0} > {1}")]
    TooDeep(usize, usize),
    #[error("archive contains too many files: {count} > {limit}")]
    TooManyFiles { count: usize, limit: usize },
    #[error("size quota exceeded: {size} > {limit}")]
    QuotaExceeded { size: u64, limit: u64 },
    #[error("extension is not allowed: {0}")]
    ExtensionNotAllowed(String),
    #[error("duplicate archive path: {0}")]
    DuplicatePath(String),
    #[error("io error: {0}")]
    Io(String),
}

impl From<std::io::Error> for IngestionError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value.to_string())
    }
}

impl From<zip::result::ZipError> for IngestionError {
    fn from(value: zip::result::ZipError) -> Self {
        Self::Zip(value.to_string())
    }
}

#[derive(Debug, Clone)]
pub struct ExtractLimits {
    pub max_bytes: u64,
    pub max_total_bytes: u64,
    pub max_depth: usize,
    pub max_files: usize,
    pub allowed_extensions: HashSet<String>,
}

impl ExtractLimits {
    pub fn new(max_bytes: u64, max_total_bytes: u64, max_depth: usize, max_files: usize) -> Self {
        Self {
            max_bytes,
            max_total_bytes,
            max_depth,
            max_files,
            allowed_extensions: ["txt", "png", "jpg", "jpeg", "svg", "json", "pdf", "gif"]
                .into_iter()
                .map(str::to_string)
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedFile {
    pub path: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractReport {
    pub files: Vec<ExtractedFile>,
    pub total_bytes: u64,
}

fn validate_entry_path(name: &str, limits: &ExtractLimits) -> Result<PathBuf, IngestionError> {
    if name.is_empty() || name.contains('\\') || name.starts_with('/') || name.contains(':') {
        return Err(IngestionError::ZipSlip(name.to_string()));
    }
    let path = Path::new(name);
    if path.is_absolute() {
        return Err(IngestionError::ZipSlip(name.to_string()));
    }
    let mut depth = 0usize;
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                if part.is_empty() {
                    return Err(IngestionError::ZipSlip(name.to_string()));
                }
                depth += 1;
                clean.push(part);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(IngestionError::ZipSlip(name.to_string()));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(IngestionError::ZipSlip(name.to_string()));
    }
    if depth > limits.max_depth {
        return Err(IngestionError::TooDeep(depth, limits.max_depth));
    }
    Ok(clean)
}

fn check_extension(path: &Path, limits: &ExtractLimits) -> Result<(), IngestionError> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext.is_empty() || !limits.allowed_extensions.contains(&ext) {
        return Err(IngestionError::ExtensionNotAllowed(ext));
    }
    Ok(())
}

static STAGE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Extract a ZIP into `destination` through a private staging directory. Validation or extraction
/// failures leave every pre-existing destination file untouched; commit replaces targets only after
/// the whole archive is staged and restores backups if a commit rename fails.
pub fn extract_zip(
    archive_bytes: &[u8],
    destination: impl AsRef<Path>,
    limits: &ExtractLimits,
) -> Result<ExtractReport, IngestionError> {
    let destination = destination.as_ref();
    let safe_root = SafeRoot::new(destination, limits.max_depth)?;
    let mut archive = ZipArchive::new(Cursor::new(archive_bytes))?;
    if archive.len() > limits.max_files {
        return Err(IngestionError::TooManyFiles {
            count: archive.len(),
            limit: limits.max_files,
        });
    }

    let stage_dir = loop {
        let seq = STAGE_SEQ.fetch_add(1, Ordering::Relaxed);
        let candidate = destination.join(format!(".extract-stage-{}-{seq}", std::process::id()));
        match fs::create_dir(&candidate) {
            Ok(()) => break candidate,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    };

    let outcome = (|| -> Result<ExtractReport, IngestionError> {
        let stage_root = SafeRoot::new(&stage_dir, limits.max_depth)?;
        let mut staged: Vec<(String, PathBuf, PathBuf, u64)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut files = Vec::new();
        let mut total_bytes = 0u64;

        for index in 0..archive.len() {
            let mut entry = archive.by_index(index)?;
            let raw_name = entry.name().map_err(IngestionError::from)?.to_string();
            if let Some(mode) = entry.unix_mode() {
                // S_IFLNK (0o120000) entries can point outside the extraction root.
                if mode & 0o170000 == 0o120000 {
                    return Err(IngestionError::SymlinkEntry(raw_name));
                }
            }
            if entry.is_dir() {
                continue;
            }
            let clean = validate_entry_path(&raw_name, limits)?;
            check_extension(&clean, limits)?;
            let normalized = clean.to_string_lossy().replace('\\', "/");
            if !seen.insert(normalized.clone()) {
                return Err(IngestionError::DuplicatePath(normalized));
            }
            let declared = entry.size();
            if declared > limits.max_bytes {
                return Err(IngestionError::QuotaExceeded {
                    size: declared,
                    limit: limits.max_bytes,
                });
            }
            if total_bytes.saturating_add(declared) > limits.max_total_bytes {
                return Err(IngestionError::QuotaExceeded {
                    size: total_bytes + declared,
                    limit: limits.max_total_bytes,
                });
            }
            // Validate the final path before staging so pre-existing symlinks are caught early.
            let _ = safe_root.resolve(&clean)?;
            let mut buffer = Vec::new();
            let read_limit = limits.max_bytes.saturating_add(1);
            entry.by_ref().take(read_limit).read_to_end(&mut buffer)?;
            let actual = buffer.len() as u64;
            if actual > limits.max_bytes {
                return Err(IngestionError::QuotaExceeded {
                    size: actual,
                    limit: limits.max_bytes,
                });
            }
            total_bytes += actual;
            if total_bytes > limits.max_total_bytes {
                return Err(IngestionError::QuotaExceeded {
                    size: total_bytes,
                    limit: limits.max_total_bytes,
                });
            }
            let staged_path = stage_root.resolve(&clean)?;
            let parent = staged_path
                .parent()
                .ok_or_else(|| IngestionError::ZipSlip(raw_name.clone()))?;
            fs::create_dir_all(parent)?;
            let staged_path = stage_root.resolve(&clean)?;
            {
                let mut f = fs::File::create(&staged_path)?;
                f.write_all(&buffer)?;
                f.sync_all()?;
            }
            staged.push((normalized.clone(), clean, staged_path, actual));
            files.push(ExtractedFile {
                path: normalized,
                size: actual,
            });
        }

        let mut placed: Vec<(PathBuf, Option<PathBuf>)> = Vec::new();
        let commit = (|| -> Result<(), IngestionError> {
            for (_normalized, clean, staged_path, _size) in &staged {
                let target = safe_root.resolve(clean)?;
                let parent = target
                    .parent()
                    .ok_or_else(|| IngestionError::ZipSlip(clean.display().to_string()))?;
                fs::create_dir_all(parent)?;
                let target = safe_root.resolve(clean)?;
                let backup = if target.exists() {
                    let backup_path = stage_dir.join(".backup").join(clean);
                    if let Some(parent) = backup_path.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    fs::rename(&target, &backup_path)?;
                    Some(backup_path)
                } else {
                    None
                };
                if let Err(e) = fs::rename(staged_path, &target) {
                    if let Some(backup_path) = &backup {
                        let _ = fs::rename(backup_path, &target);
                    }
                    return Err(IngestionError::Io(e.to_string()));
                }
                placed.push((target, backup));
            }
            Ok(())
        })();

        if let Err(error) = commit {
            for (target, backup) in placed.into_iter().rev() {
                let _ = fs::remove_file(&target);
                if let Some(backup_path) = backup {
                    let _ = fs::rename(backup_path, &target);
                }
            }
            return Err(error);
        }
        Ok(ExtractReport { files, total_bytes })
    })();

    let _ = fs::remove_dir_all(&stage_dir);
    outcome
}
