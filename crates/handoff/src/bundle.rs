//! Deterministic bundle writing and verification (P6-01). The zip holds `manifest.json` and every
//! artifact it lists; reading it back proves the two agree byte for byte.
use crate::export::sha256_hex;
use crate::manifest::{safe_bundle_path, HandoffManifest};
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

pub const MANIFEST_MEMBER: &str = "manifest.json";
const MAX_BUNDLE_MEMBERS: usize = 10_000;
const MAX_MEMBER_BYTES: u64 = 256 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug)]
pub struct BundleContents {
    pub manifest_json: String,
    pub manifest: HandoffManifest,
    /// Member path → bytes, manifest.json excluded.
    pub files: Vec<(String, Vec<u8>)>,
}

/// Writes the bundle. Fixed entry order and a zeroed timestamp keep the bytes reproducible.
pub fn write_bundle(
    manifest_json: &str,
    files: &[(String, Vec<u8>)],
) -> Result<(Vec<u8>, String), crate::export::HandoffError> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .last_modified_time(zip::DateTime::default())
            .unix_permissions(0o644);
        zip.start_file(MANIFEST_MEMBER, options)
            .map_err(|e| crate::export::HandoffError::Bundle(e.to_string()))?;
        zip.write_all(manifest_json.as_bytes())
            .map_err(|e| crate::export::HandoffError::Bundle(e.to_string()))?;
        for (path, bytes) in files {
            if !safe_bundle_path(path) || path == MANIFEST_MEMBER {
                return Err(crate::export::HandoffError::Bundle(format!(
                    "member path {path}"
                )));
            }
            zip.start_file(path.as_str(), options)
                .map_err(|e| crate::export::HandoffError::Bundle(e.to_string()))?;
            zip.write_all(bytes)
                .map_err(|e| crate::export::HandoffError::Bundle(e.to_string()))?;
        }
        zip.finish()
            .map_err(|e| crate::export::HandoffError::Bundle(e.to_string()))?;
    }
    let bytes = cursor.into_inner();
    let digest = sha256_hex(&bytes);
    Ok((bytes, digest))
}

/// Reads a bundle and proves it against its own manifest: every declared artifact is present with
/// the declared SHA-256 and length, and no undeclared member is present.
pub fn read_bundle(bytes: &[u8]) -> Result<BundleContents, crate::export::HandoffError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| crate::export::HandoffError::Bundle(e.to_string()))?;
    if archive.len() > MAX_BUNDLE_MEMBERS {
        return Err(crate::export::HandoffError::Bundle(format!(
            "bundle holds {} members (limit {MAX_BUNDLE_MEMBERS})",
            archive.len()
        )));
    }
    let mut members: Vec<(String, Vec<u8>)> = Vec::new();
    let mut total: u64 = 0;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| crate::export::HandoffError::Bundle(e.to_string()))?;
        let name = entry
            .name()
            .map_err(|e| crate::export::HandoffError::Bundle(e.to_string()))?
            .to_string();
        if name != MANIFEST_MEMBER && !safe_bundle_path(&name) {
            return Err(crate::export::HandoffError::Bundle(format!(
                "unsafe member path {name}"
            )));
        }
        if members.iter().any(|(existing, _)| existing == &name) {
            return Err(crate::export::HandoffError::Bundle(format!(
                "duplicate bundle member {name}"
            )));
        }
        if entry.size() > MAX_MEMBER_BYTES {
            return Err(crate::export::HandoffError::Bundle(format!(
                "member {name} declares {} bytes (limit {MAX_MEMBER_BYTES})",
                entry.size()
            )));
        }
        let remaining = MAX_TOTAL_BYTES.saturating_sub(total);
        let mut data = Vec::new();
        entry
            .by_ref()
            .take(remaining.min(MAX_MEMBER_BYTES).saturating_add(1))
            .read_to_end(&mut data)
            .map_err(|e| crate::export::HandoffError::Bundle(e.to_string()))?;
        if data.len() as u64 > MAX_MEMBER_BYTES {
            return Err(crate::export::HandoffError::Bundle(format!(
                "member {name} exceeds {MAX_MEMBER_BYTES} bytes"
            )));
        }
        total = total.saturating_add(data.len() as u64);
        if total > MAX_TOTAL_BYTES {
            return Err(crate::export::HandoffError::Bundle(format!(
                "bundle exceeds {MAX_TOTAL_BYTES} unpacked bytes"
            )));
        }
        members.push((name, data));
    }
    let manifest_json = members
        .iter()
        .find(|(name, _)| name == MANIFEST_MEMBER)
        .map(|(_, data)| {
            String::from_utf8(data.clone())
                .map_err(|e| crate::export::HandoffError::Bundle(e.to_string()))
        })
        .transpose()?
        .ok_or_else(|| crate::export::HandoffError::Bundle("manifest.json missing".into()))?;
    let manifest: HandoffManifest = serde_json::from_str(&manifest_json)
        .map_err(|e| crate::export::HandoffError::Bundle(format!("manifest.json: {e}")))?;

    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for artifact in &manifest.artifacts {
        if !safe_bundle_path(&artifact.path) || artifact.path == MANIFEST_MEMBER {
            return Err(crate::export::HandoffError::Bundle(format!(
                "unsafe artifact path {}",
                artifact.path
            )));
        }
        if files.iter().any(|(path, _)| path == &artifact.path) {
            return Err(crate::export::HandoffError::Bundle(format!(
                "duplicate artifact path {}",
                artifact.path
            )));
        }
        let data = members
            .iter()
            .find(|(name, _)| name == &artifact.path)
            .map(|(_, data)| data.clone())
            .ok_or_else(|| {
                crate::export::HandoffError::Bundle(format!(
                    "artifact {} ({}) is not in the bundle",
                    artifact.artifact_id, artifact.path
                ))
            })?;
        if data.len() as u64 != artifact.bytes {
            return Err(crate::export::HandoffError::Bundle(format!(
                "artifact {} holds {} bytes, manifest says {}",
                artifact.artifact_id,
                data.len(),
                artifact.bytes
            )));
        }
        let digest = sha256_hex(&data);
        if digest != artifact.sha256 {
            return Err(crate::export::HandoffError::Bundle(format!(
                "artifact {} sha256 {digest} does not match manifest {}",
                artifact.artifact_id, artifact.sha256
            )));
        }
        files.push((artifact.path.clone(), data));
    }
    let declared: usize = manifest.artifacts.len();
    if members.len() != declared + 1 {
        let mut names: Vec<&str> = members.iter().map(|(name, _)| name.as_str()).collect();
        names.sort();
        return Err(crate::export::HandoffError::Bundle(format!(
            "bundle holds {} members for {declared} artifacts: {}",
            members.len(),
            names.join(", ")
        )));
    }
    Ok(BundleContents {
        manifest_json,
        manifest,
        files,
    })
}
