use di_asset_store::{sha256_hex, AssetStore, FailPoint, SafeRoot, StoreConfig, StoreError};
use std::fs;

fn png_bytes(label: &str) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend_from_slice(label.as_bytes());
    bytes
}

fn store(dir: &tempfile::TempDir) -> AssetStore {
    let mut config = StoreConfig::new("ns-a");
    config.max_bytes = 1024 * 1024;
    AssetStore::open(dir.path(), config).unwrap()
}

#[test]
fn hash_consistency_and_namespace_bound_dedupe() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(&dir);
    let bytes = png_bytes("frame-1");
    let expected = sha256_hex(&bytes);

    let first = store.put("ns-a", "frame.png", &bytes).unwrap();
    assert_eq!(first.digest.as_str(), expected);
    assert!(!first.deduped);
    assert_eq!(first.mime, "image/png");
    assert_eq!(first.size, bytes.len() as u64);

    let second = store.put("ns-a", "renamed.png", &bytes).unwrap();
    assert_eq!(second.digest, first.digest);
    assert!(second.deduped, "same content in same namespace must dedupe");
    assert_eq!(store.open_blob("ns-a", &first.digest).unwrap(), bytes);

    let wrong_ns = store.put("ns-b", "frame.png", &bytes);
    assert!(matches!(
        wrong_ns,
        Err(StoreError::RightsNamespaceMismatch { .. })
    ));
    let wrong_ns_read = store.open_blob("ns-b", &first.digest);
    assert!(matches!(
        wrong_ns_read,
        Err(StoreError::RightsNamespaceMismatch { .. })
    ));

    // A content digest recorded only under another namespace is not readable here.
    let other_dir = tempfile::tempdir().unwrap();
    let other = AssetStore::open(other_dir.path(), StoreConfig::new("ns-b")).unwrap();
    let other_bytes = png_bytes("frame-other-namespace");
    let other_asset = other.put("ns-b", "frame.png", &other_bytes).unwrap();
    assert_eq!(other_asset.digest.as_str(), sha256_hex(&other_bytes));
    assert!(matches!(
        store.open_blob("ns-a", &other_asset.digest),
        Err(StoreError::NotFound(_))
    ));
}

#[test]
fn mime_sniff_and_extension_dual_validation() {
    let dir = tempfile::tempdir().unwrap();
    let mut config = StoreConfig::new("ns-a");
    config.max_bytes = 16;
    let store = AssetStore::open(dir.path(), config).unwrap();

    // Real PNG signature accepted.
    assert!(store
        .put("ns-a", "ok.png", b"\x89PNG\r\n\x1a\n1234")
        .is_ok());
    // .png extension with text payload must fail even though text is valid in general.
    assert!(matches!(
        store.put("ns-a", "fake.png", b"plain text"),
        Err(StoreError::MimeMismatch { .. })
    ));
    // Disallowed extension.
    assert!(matches!(
        store.put("ns-a", "run.sh", b"#!/bin/sh"),
        Err(StoreError::ExtensionNotAllowed(_))
    ));
    // Size quota.
    let big = vec![b'a'; 32];
    assert!(matches!(
        store.put("ns-a", "big.txt", &big),
        Err(StoreError::TooLarge { .. })
    ));
    // Text extension with text payload accepted.
    let text = store.put("ns-a", "note.txt", b"hello").unwrap();
    assert_eq!(text.mime, "text/plain");
}

#[test]
fn crash_injection_recovery_and_staging_cleanup() {
    let dir = tempfile::tempdir().unwrap();
    let store = store(&dir);
    let bytes = png_bytes("crash");
    let staged = store.stage("ns-a", "crash.png", &bytes).unwrap();
    let digest = sha256_hex(&bytes);

    // Crash after the CAS blob rename but before the namespace marker was written.
    let err = staged
        .commit_with_failpoint(FailPoint::AfterBlobBeforeMarker)
        .unwrap_err();
    assert!(matches!(err, StoreError::SimulatedCrash(_)));
    assert!(!store
        .open_blob(
            "ns-a",
            &di_domain::Sha256Digest::parse(digest.clone()).unwrap()
        )
        .is_ok());
    assert_eq!(fs::read_dir(dir.path().join("staging")).unwrap().count(), 1);

    let report = store.recover().unwrap();
    assert_eq!(report.completed, 1);
    assert_eq!(report.cleaned, 0);
    assert_eq!(
        store
            .open_blob("ns-a", &di_domain::Sha256Digest::parse(digest).unwrap())
            .unwrap(),
        bytes
    );
    assert_eq!(fs::read_dir(dir.path().join("staging")).unwrap().count(), 0);

    // Uncommitted staging is cleaned when dropped (no leak into CAS).
    let before_objects = fs::read_dir(dir.path().join("objects")).unwrap().count();
    let staged2 = store.stage("ns-a", "drop.png", &png_bytes("drop")).unwrap();
    assert_eq!(fs::read_dir(dir.path().join("staging")).unwrap().count(), 2);
    drop(staged2);
    assert_eq!(fs::read_dir(dir.path().join("staging")).unwrap().count(), 0);
    assert_eq!(
        fs::read_dir(dir.path().join("objects")).unwrap().count(),
        before_objects
    );

    let recover_clean = store.recover().unwrap();
    assert_eq!(recover_clean.completed, 0);
    assert_eq!(recover_clean.cleaned, 0);
}

#[test]
fn symlink_escape_test() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("secret.txt"), b"outside").unwrap();
    let root = SafeRoot::new(dir.path(), 8).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(outside.path(), dir.path().join("escape")).unwrap();
        assert!(matches!(
            root.resolve(std::path::Path::new("escape/secret.txt")),
            Err(StoreError::PathEscape(_))
        ));
        assert!(matches!(
            root.resolve(std::path::Path::new("escape")),
            Err(StoreError::PathEscape(_))
        ));
        assert!(matches!(
            root.resolve(std::path::Path::new("../outside")),
            Err(StoreError::PathEscape(_))
        ));
        assert!(matches!(
            root.resolve(outside.path()),
            Err(StoreError::PathEscape(_))
        ));
    }
    let inside = root.resolve(std::path::Path::new("a/b/c.txt")).unwrap();
    assert!(inside.starts_with(root.root()));
    assert!(matches!(
        root.resolve(std::path::Path::new("a/b/c/d/e/f/g/h/i.txt")),
        Err(StoreError::TooDeep(_))
    ));
}
