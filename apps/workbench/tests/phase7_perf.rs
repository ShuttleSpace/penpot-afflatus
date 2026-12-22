//! P7-02 performance, memory and large-library hardening benchmarks.
//! Run in release for the recorded budget check:
//!   cargo test --release -p di-workbench --test phase7_perf -- --nocapture --test-threads=1
use chrono::Utc;
use di_asset_store::BoundedAssetCache;
use di_retrieval::{rebuild_index, upsert_document, LibraryQuery, LibraryRecord, LibrarySort};
use di_workbench::phase2::Workspace;
use di_workbench::phase7::visible_window;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

static PERF_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn perf_guard() -> std::sync::MutexGuard<'static, ()> {
    PERF_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn migrations_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/design-intelligence-workbench/database/migrations")
}

fn p95(samples: &mut [f64]) -> f64 {
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let idx = ((samples.len() as f64 * 0.95).ceil() as usize).saturating_sub(1);
    samples[idx.min(samples.len() - 1)]
}

fn library_record(i: usize, now: chrono::DateTime<Utc>) -> LibraryRecord {
    LibraryRecord {
        entity_type: "screen".into(),
        entity_id: format!("screen-perf-{i:05}"),
        title: format!("Screen {i:05}"),
        body: format!(
            "checkout flow review note number {i} with shared keyword alpha-beta and detail {i}"
        ),
        tags: vec![format!("group-{}", i % 20)],
        provenance: serde_json::json!({"source": "perf-fixture", "index": i}),
        rights_state: "approved".into(),
        can_index_text: true,
        confidence: 0.5 + (i % 50) as f64 / 100.0,
        policy_snapshot_id: None,
        updated_at: now,
    }
}

#[test]
fn cold_start_benchmark() {
    let _perf = perf_guard();
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("cold.sqlite");
    let mut runs = Vec::new();
    for _ in 0..5 {
        let start = Instant::now();
        let ws = Workspace::open(&db, &migrations_dir()).unwrap();
        let _ = ws
            .library_search(&LibraryQuery::default(), None, 50)
            .unwrap();
        runs.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    let median_ms = {
        let mut r = runs.clone();
        r.sort_by(|a, b| a.partial_cmp(b).unwrap());
        r[r.len() / 2]
    };
    println!("PERF cold_start median_ms={median_ms:.3} runs_ms={runs:?} budget_ms=2000");
    assert!(
        median_ms <= 2000.0,
        "cold start {median_ms:.3}ms exceeds 2s budget"
    );
}

#[cfg(unix)]
#[test]
fn idle_cpu_rss_sampling() {
    let _perf = perf_guard();
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(&dir.path().join("idle.sqlite"), &migrations_dir()).unwrap();
    // Warm one search so the measurement is steady-state idle.
    let _ = ws
        .library_search(&LibraryQuery::default(), None, 20)
        .unwrap();

    fn usage() -> (f64, u64) {
        let mut u: libc::rusage = unsafe { std::mem::zeroed() };
        assert_eq!(unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) }, 0);
        let cpu = u.ru_utime.tv_sec as f64
            + u.ru_utime.tv_usec as f64 / 1_000_000.0
            + u.ru_stime.tv_sec as f64
            + u.ru_stime.tv_usec as f64 / 1_000_000.0;
        let rss = if cfg!(target_os = "macos") {
            u.ru_maxrss as u64
        } else {
            u.ru_maxrss as u64 * 1024
        };
        (cpu, rss)
    }

    let (cpu0, _) = usage();
    let t0 = Instant::now();
    std::thread::sleep(Duration::from_millis(1500));
    let elapsed = t0.elapsed().as_secs_f64();
    let (cpu1, rss_bytes) = usage();
    let cpu_seconds = (cpu1 - cpu0).max(0.0);
    let cpu_percent = cpu_seconds / elapsed * 100.0;
    let rss_mb = rss_bytes as f64 / (1024.0 * 1024.0);
    println!(
        "PERF idle elapsed_s={elapsed:.3} cpu_seconds={cpu_seconds:.4} idle_cpu_percent={cpu_percent:.3} rss_mb={rss_mb:.2} budget_rss_mb=200"
    );
    assert!(
        rss_mb <= 200.0,
        "idle RSS {rss_mb:.2}MB exceeds 200MB budget"
    );
    assert!(
        cpu_percent < 5.0,
        "idle CPU {cpu_percent:.3}% is not near zero"
    );
}

#[test]
fn large_corpus_fts() {
    let _perf = perf_guard();
    let dir = tempfile::tempdir().unwrap();
    let ws = Workspace::open(&dir.path().join("corpus.sqlite"), &migrations_dir()).unwrap();
    let now = Utc::now();
    let total = 5000usize;
    let seed_start = Instant::now();
    for i in 0..total {
        upsert_document(ws.store(), &library_record(i, now)).unwrap();
    }
    rebuild_index(ws.store()).unwrap();
    let seed_ms = seed_start.elapsed().as_secs_f64() * 1000.0;

    let query = LibraryQuery {
        text: Some("checkout".into()),
        sort: LibrarySort::TitleAsc,
        ..LibraryQuery::default()
    };
    let mut latencies = Vec::new();
    for run in 0..50 {
        let start = Instant::now();
        let page = ws
            .library_search(&query, None, 50)
            .unwrap_or_else(|e| panic!("query run {run}: {e}"));
        latencies.push(start.elapsed().as_secs_f64() * 1000.0);
        if run == 0 {
            assert_eq!(page.items.len(), 50);
            let cursor = page.next_cursor.clone().expect("next cursor");
            let page2 = ws.library_search(&query, Some(&cursor), 50).unwrap();
            assert_eq!(page2.items.len(), 50);
            let first_page_ids: Vec<String> =
                page.items.iter().map(|r| r.entity_id.clone()).collect();
            let second_page_ids: Vec<String> =
                page2.items.iter().map(|r| r.entity_id.clone()).collect();
            assert!(first_page_ids
                .iter()
                .all(|id| !second_page_ids.contains(id)));
            let bad = ws
                .library_search(
                    &LibraryQuery {
                        text: Some("different".into()),
                        ..LibraryQuery::default()
                    },
                    Some(&cursor),
                    50,
                )
                .unwrap_err();
            assert!(bad.to_string().contains("CURSOR_BINDING_MISMATCH"));
        }
    }
    let p95_ms = p95(&mut latencies);
    println!(
        "PERF large_corpus_fts docs={total} seed_ms={seed_ms:.1} queries=50 page_size=50 p95_ms={p95_ms:.3} budget_p95_ms=200"
    );
    assert!(
        p95_ms <= 200.0,
        "FTS p95 {p95_ms:.3}ms exceeds 200ms budget"
    );
}

#[test]
fn gallery_scroll_profile() {
    let _perf = perf_guard();
    let total = 50_000usize;
    let row_height: f64 = 120.0;
    let viewport_height: f64 = 800.0;
    let overscan = 4usize;
    let max_fetched = (viewport_height / row_height).ceil() as usize + 2 * overscan;
    let mut frames = Vec::new();
    let mut max_window_fetched = 0usize;
    let mut cache = BoundedAssetCache::new(64, 256 * 1024);
    let mut materialized = 0usize;
    let max_scroll = total as f64 * row_height;
    for frame in 0..300 {
        let scroll_y = max_scroll * frame as f64 / 299.0;
        let start = Instant::now();
        let window = visible_window(total, scroll_y, row_height, viewport_height, overscan);
        for row in window.start..window.end {
            let key = format!("thumb-{row}");
            if cache.get(&key).is_none() {
                // Thumbnail bytes are synthesized here; real loads would hit the asset store.
                cache.insert(key, vec![0u8; 1024]);
                materialized += 1;
            }
        }
        frames.push(start.elapsed().as_secs_f64() * 1000.0);
        max_window_fetched = max_window_fetched.max(window.fetched);
    }
    let p95_ms = p95(&mut frames);
    println!(
        "PERF gallery_scroll rows={total} frames=300 viewport_px={viewport_height} row_px={row_height} overscan={overscan} max_window_rows={max_window_fetched} materialized={materialized} cache_entries={} cache_bytes={} cache_evictions={} p95_ms={p95_ms:.4} budget_p95_ms=16",
        cache.len(),
        cache.bytes(),
        cache.evictions()
    );
    assert!(max_window_fetched <= max_fetched);
    assert!(
        materialized <= 300 * max_fetched,
        "gallery materialized rows outside viewport"
    );
    assert!(cache.len() <= 64 && cache.bytes() <= 256 * 1024);
    assert!(cache.evictions() > 0, "stress expected cache evictions");
    assert!(
        p95_ms < 16.0,
        "scroll frame p95 {p95_ms:.4}ms exceeds 16ms budget"
    );
}

#[test]
fn asset_cache_stress() {
    let _perf = perf_guard();
    // Bounded cache under insertion/update/remove/purge pressure.
    let mut cache = BoundedAssetCache::new(128, 64 * 1024);
    for i in 0..20_000usize {
        cache.insert(
            format!("asset-{i}"),
            vec![(i % 251) as u8; 512 + (i % 1024)],
        );
        if i % 7 == 0 {
            cache.insert(format!("asset-{}", i / 2), vec![0u8; 256]);
        }
        if i % 13 == 0 {
            cache.remove(&format!("asset-{}", i.saturating_sub(500)));
        }
        assert!(cache.len() <= 128);
        assert!(cache.bytes() <= 64 * 1024);
    }
    let entries = cache.len();
    let bytes = cache.bytes();
    let evictions = cache.evictions();
    assert!(evictions > 0);
    let purged = cache.purge();
    assert_eq!(purged, entries);
    assert_eq!(cache.len(), 0);
    assert_eq!(cache.bytes(), 0);

    // Background task must not block UI frame computation: a worker thread runs heavy FTS
    // queries on the same profile while the main thread times gallery window frames.
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("bg.sqlite");
    let migrations = migrations_dir();
    let ws = Workspace::open(&db, &migrations).unwrap();
    let now = Utc::now();
    for i in 0..2000 {
        upsert_document(ws.store(), &library_record(i, now)).unwrap();
    }
    rebuild_index(ws.store()).unwrap();
    drop(ws);

    let stop = Arc::new(AtomicBool::new(false));
    let stop_worker = Arc::clone(&stop);
    let db_worker = db.clone();
    let migrations_worker = migrations.clone();
    let worker = std::thread::spawn(move || {
        let ws = Workspace::open(&db_worker, &migrations_worker).unwrap();
        let query = LibraryQuery {
            text: Some("checkout".into()),
            ..LibraryQuery::default()
        };
        let mut queries = 0usize;
        while !stop_worker.load(Ordering::Relaxed) {
            let _ = ws.library_search(&query, None, 50).unwrap();
            queries += 1;
        }
        queries
    });
    // Give the worker time to enter its loop.
    std::thread::sleep(Duration::from_millis(50));
    let mut frame_times = Vec::new();
    for frame in 0..240 {
        let start = Instant::now();
        let window = visible_window(
            10_000,
            (10_000.0 * 100.0) * frame as f64 / 239.0,
            100.0,
            800.0,
            3,
        );
        assert!(window.fetched <= 14);
        frame_times.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    stop.store(true, Ordering::Relaxed);
    let background_queries = worker.join().unwrap();
    let frames_p95 = p95(&mut frame_times);
    println!(
        "PERF asset_cache entries={entries} bytes={bytes} evictions={evictions} purge_ok=true background_queries={background_queries} ui_frame_p95_ms={frames_p95:.4} budget_ui_frame_ms=16"
    );
    assert!(background_queries > 0);
    assert!(
        frames_p95 < 16.0,
        "UI frame p95 {frames_p95:.4}ms exceeded while background task ran"
    );
}
