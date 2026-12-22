use di_asset_store::StoreError;
use di_ingestion::{extract_zip, ExtractLimits, IngestionError};
use std::fs;
use std::io::Write;
use zip::write::SimpleFileOptions;

fn zip_with(entries: &[(&str, &[u8], Option<u32>)]) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        for (name, data, mode) in entries {
            let mut options = SimpleFileOptions::default();
            if let Some(mode) = mode {
                options = options.unix_permissions(*mode);
            }
            writer.start_file(*name, options).unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap();
    }
    cursor.into_inner()
}

#[test]
fn zip_slip_test() {
    let dest = tempfile::tempdir().unwrap();
    let parent = dest.path().parent().unwrap().to_path_buf();
    let outside_path = parent.join("diw-evil.txt");
    let _ = fs::remove_file(&outside_path);
    let limits = ExtractLimits::new(1024, 4096, 8, 16);

    for name in ["../diw-evil.txt", "/absolute.txt", "a/../../diw-evil.txt"] {
        let archive = zip_with(&[(name, b"evil", None)]);
        let result = extract_zip(&archive, dest.path(), &limits);
        assert!(
            matches!(result, Err(IngestionError::ZipSlip(_))),
            "entry {name} should be rejected, got {result:?}"
        );
        assert!(!outside_path.exists());
    }
    assert_eq!(fs::read_dir(dest.path()).unwrap().count(), 0);
}

#[test]
fn symlink_escape_test() {
    let dest = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let limits = ExtractLimits::new(1024, 4096, 8, 16);

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(outside.path(), dest.path().join("link")).unwrap();
        let archive = zip_with(&[("link/evil.txt", b"escape", None)]);
        let result = extract_zip(&archive, dest.path(), &limits);
        assert!(
            matches!(
                result,
                Err(IngestionError::Store(StoreError::PathEscape(_)))
            ),
            "got {result:?}"
        );
        assert!(!outside.path().join("evil.txt").exists());

        // A ZIP entry carrying a symlink mode is rejected before extraction.
        let mut cursor = std::io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut cursor);
            writer
                .add_symlink("ln.txt", "../../outside.txt", SimpleFileOptions::default())
                .unwrap();
            writer.finish().unwrap();
        }
        let archive = cursor.into_inner();
        let result = extract_zip(&archive, dest.path(), &limits);
        assert!(
            matches!(result, Err(IngestionError::SymlinkEntry(_))),
            "got {result:?}"
        );
        assert!(fs::read_dir(outside.path()).unwrap().count() == 0);
    }
}

#[test]
fn large_file_quota_test() {
    let dest = tempfile::tempdir().unwrap();
    let limits = ExtractLimits::new(1024, 4096, 8, 16);
    let large = vec![b'a'; 2048];
    let archive = zip_with(&[("large.txt", &large, None)]);
    let result = extract_zip(&archive, dest.path(), &limits);
    assert!(
        matches!(result, Err(IngestionError::QuotaExceeded { .. })),
        "got {result:?}"
    );
    assert_eq!(fs::read_dir(dest.path()).unwrap().count(), 0);

    // Total quota across multiple files.
    let part = vec![b'a'; 700];
    let archive = zip_with(&[("a.txt", &part, None), ("b.txt", &part, None)]);
    let limits_total = ExtractLimits::new(1024, 1024, 8, 16);
    let result = extract_zip(&archive, dest.path(), &limits_total);
    assert!(
        matches!(result, Err(IngestionError::QuotaExceeded { .. })),
        "got {result:?}"
    );
}

#[test]
fn failed_extract_preserves_existing_files_and_stages_cleanly() {
    let dest = tempfile::tempdir().unwrap();
    fs::write(dest.path().join("a.txt"), b"original").unwrap();
    let limits = ExtractLimits::new(16, 24, 8, 16);
    let archive = zip_with(&[("a.txt", b"new", None), ("big.txt", &[b'x'; 20], None)]);
    let result = extract_zip(&archive, dest.path(), &limits);
    assert!(matches!(result, Err(IngestionError::QuotaExceeded { .. })));
    assert_eq!(fs::read(dest.path().join("a.txt")).unwrap(), b"original");
    assert_eq!(fs::read_dir(dest.path()).unwrap().count(), 1);

    // A successful commit replaces an existing file and removes the staging directory.
    let limits = ExtractLimits::new(16, 24, 8, 16);
    let archive = zip_with(&[("a.txt", b"new", None)]);
    extract_zip(&archive, dest.path(), &limits).unwrap();
    assert_eq!(fs::read(dest.path().join("a.txt")).unwrap(), b"new");
    assert_eq!(fs::read_dir(dest.path()).unwrap().count(), 1);
}

#[test]
fn depth_file_count_and_extension_limits_are_enforced() {
    let dest = tempfile::tempdir().unwrap();
    let limits = ExtractLimits::new(1024, 4096, 2, 1);

    let archive = zip_with(&[("a/b/c.txt", b"deep", None)]);
    assert!(matches!(
        extract_zip(&archive, dest.path(), &limits),
        Err(IngestionError::TooDeep(_, _))
    ));

    let archive = zip_with(&[("a.txt", b"one", None), ("b.txt", b"two", None)]);
    assert!(matches!(
        extract_zip(&archive, dest.path(), &limits),
        Err(IngestionError::TooManyFiles { .. })
    ));

    let archive = zip_with(&[("a.sh", b"bad", None)]);
    assert!(matches!(
        extract_zip(&archive, dest.path(), &limits),
        Err(IngestionError::ExtensionNotAllowed(_))
    ));

    // Valid archive extracts and preserves paths.
    let archive = zip_with(&[("dir/ok.txt", b"ok", None)]);
    let report = extract_zip(&archive, dest.path(), &limits).unwrap();
    assert_eq!(report.files.len(), 1);
    assert_eq!(report.files[0].path, "dir/ok.txt");
    assert_eq!(report.total_bytes, 2);
    assert_eq!(fs::read(dest.path().join("dir/ok.txt")).unwrap(), b"ok");
}
