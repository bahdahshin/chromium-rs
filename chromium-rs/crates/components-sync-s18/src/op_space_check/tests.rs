// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

//! Port of `components/update_client/op_space_check_unittest.cc`.

use std::cell::{Cell, RefCell};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, Value};
use components_update_client_s1::protocol_definition::protocol_request::EVENT_DOWNLOAD;
use components_update_client_s1::protocol_parser::{Operation, Pipeline};
use components_update_client_s1::update_client_errors::{
    CategorizedError, CrxDownloaderError, ErrorCategory,
};
use components_zucchini_s2::utils::{
    get_partial_download_app_dir, get_partial_download_dir, PARTIAL_PAYLOAD_FILE_NAME,
    URL_FETCHER_PARTIAL_DIR,
};
use crypto_s1::reference::ReferencePrimitives;

use super::{space_check_operation, URL_FETCHER_PARTIAL_DOWNLOAD_RESUME};

const MATCHING_HASH: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const OTHER_HASH: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const EXPIRED_HASH: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
const FULL_HASH: &str = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";

/// A temporary directory that is removed when it goes out of scope.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "op-space-check-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `MakePartialPayloadPath`.
fn make_partial_payload_path(cache_root: &Path, app_id: &str, hash: &str) -> PathBuf {
    get_partial_download_dir(&ReferencePrimitives, cache_root, app_id, hash)
        .join(PARTIAL_PAYLOAD_FILE_NAME)
}

/// Writes `contents` to `path`, creating its parent directory.
fn write_file(path: &Path, contents: &[u8]) {
    fs::create_dir_all(path.parent().expect("parent")).expect("create dir");
    fs::write(path, contents).expect("write file");
}

/// `base::TouchFile` for the modification time.
fn touch(path: &Path, when: SystemTime) {
    File::options()
        .write(true)
        .open(path)
        .expect("open for touch")
        .set_modified(when)
        .expect("set modified");
}

fn op(type_: &str, sha256_out: &str, size: i64) -> Operation {
    Operation {
        type_: type_.to_owned(),
        sha256_out: sha256_out.to_owned(),
        size,
        ..Default::default()
    }
}

fn pipeline(operations: Vec<Operation>) -> Pipeline {
    Pipeline {
        operations,
        ..Default::default()
    }
}

/// What one call of [`space_check_operation`] reported.
struct Outcome {
    result: Rc<RefCell<Option<Result<PathBuf, CategorizedError>>>>,
    pings: Rc<RefCell<Vec<Dict>>>,
}

impl Outcome {
    fn pings(&self) -> Vec<Dict> {
        self.pings.borrow().clone()
    }

    fn result(&self) -> Result<PathBuf, CategorizedError> {
        self.result.borrow().clone().expect("the callback ran")
    }
}

/// Runs the check with the given space function and returns what it reported.
#[allow(clippy::too_many_arguments)]
fn run_check(
    pipeline: &Pipeline,
    get_available_space: impl Fn(&Path) -> i64 + 'static,
    same_volume: Option<bool>,
    download_cache_root: Option<&Path>,
    protected_download_hashes: Vec<&str>,
    path_in: &Path,
) -> Outcome {
    run_check_with(
        &FeatureList::default(),
        "app_id",
        pipeline,
        get_available_space,
        same_volume,
        download_cache_root,
        protected_download_hashes,
        path_in,
    )
}

/// [`run_check`] with the feature list and the app ID given.
#[allow(clippy::too_many_arguments)]
fn run_check_with(
    features: &FeatureList,
    id: &str,
    pipeline: &Pipeline,
    get_available_space: impl Fn(&Path) -> i64 + 'static,
    same_volume: Option<bool>,
    download_cache_root: Option<&Path>,
    protected_download_hashes: Vec<&str>,
    path_in: &Path,
) -> Outcome {
    let queue = TaskQueue::default();
    let result = Rc::new(RefCell::new(None));
    let pings = Rc::new(RefCell::new(Vec::new()));
    let result_sink = result.clone();
    let pings_sink = pings.clone();
    // The returned closure is `base::DoNothing()`, so it is not kept.
    let _ = space_check_operation(
        &ReferencePrimitives,
        features,
        &queue,
        pipeline,
        Rc::new(get_available_space),
        Rc::new(move |_: &Path, _: &Path| same_volume),
        Rc::new(move |ping: Dict| pings_sink.borrow_mut().push(ping)),
        id,
        download_cache_root.map(Path::to_path_buf),
        protected_download_hashes
            .into_iter()
            .map(str::to_owned)
            .collect(),
        path_in,
        Box::new(move |outcome| *result_sink.borrow_mut() = Some(outcome)),
    );
    queue.run_until_idle();
    Outcome { result, pings }
}

fn int_at(dict: &Dict, key: &str) -> Option<i32> {
    match dict.get(key) {
        Some(Value::Int(n)) => Some(*n),
        _ => None,
    }
}

fn expect_disk_full(outcome: &Outcome) {
    let error = outcome.result().expect_err("disk full");
    assert_eq!(error.category, ErrorCategory::Download);
    assert_eq!(error.code, CrxDownloaderError::DiskFull as i32);
}

#[test]
fn enough_space_for_full_update() {
    let cache_dir = TempDir::new();
    let partial_file = make_partial_payload_path(cache_dir.path(), "app_id", MATCHING_HASH);
    write_file(&partial_file, b"partial");

    let pipeline = pipeline(vec![op("download", "", 5000), op("crx3", "", 5000)]);
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(
        &pipeline,
        |_| 15000,
        Some(true),
        Some(cache_dir.path()),
        vec![],
        &path_in,
    );

    assert_eq!(outcome.result(), Ok(path_in));
    assert!(partial_file.exists());
    assert!(outcome.pings().is_empty());
}

#[test]
fn not_enough_space_for_full_update() {
    let cache_dir = TempDir::new();
    let app_partial = make_partial_payload_path(cache_dir.path(), "app_id", OTHER_HASH);
    let other_partial = make_partial_payload_path(cache_dir.path(), "other_app", MATCHING_HASH);
    write_file(&app_partial, b"partial");
    write_file(&other_partial, b"other");

    let pipeline = pipeline(vec![op("download", "", 5000), op("crx3", "", 5000)]);
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(
        &pipeline,
        |_| 8000,
        Some(true),
        Some(cache_dir.path()),
        vec![],
        &path_in,
    );
    expect_disk_full(&outcome);

    // Purging `app_partial` (7 bytes) cannot close the 2000-byte deficit, so both
    // fresh partials are preserved.
    assert!(app_partial.exists());
    assert!(other_partial.exists());

    let pings = outcome.pings();
    assert_eq!(pings.len(), 1);
    assert_eq!(int_at(&pings[0], "eventtype"), Some(EVENT_DOWNLOAD));
    assert_eq!(int_at(&pings[0], "eventresult"), Some(0));
    assert_eq!(
        int_at(&pings[0], "errorcode"),
        Some(CrxDownloaderError::DiskFull as i32)
    );
    assert!(!pings[0].contains_key("extracode1"));
}

#[test]
fn enough_space_for_diff_update() {
    let pipeline = pipeline(vec![op("download", "", 1000), op("crx3", "", 5000)]);
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(&pipeline, |_| 12000, Some(true), None, vec![], &path_in);

    assert_eq!(outcome.result(), Ok(path_in));
    assert!(outcome.pings().is_empty());
}

#[test]
fn not_enough_space_for_diff_update() {
    let pipeline = pipeline(vec![op("download", "", 1000), op("crx3", "", 5000)]);
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(&pipeline, |_| 10000, Some(true), None, vec![], &path_in);
    expect_disk_full(&outcome);

    let pings = outcome.pings();
    assert_eq!(pings.len(), 1);
    assert_eq!(int_at(&pings[0], "eventtype"), Some(EVENT_DOWNLOAD));
    assert_eq!(int_at(&pings[0], "eventresult"), Some(0));
    assert_eq!(
        int_at(&pings[0], "errorcode"),
        Some(CrxDownloaderError::DiskFull as i32)
    );
    assert!(!pings[0].contains_key("extracode1"));
}

#[test]
fn matching_partial_credits_required_space_and_preserves_progress() {
    let cache_dir = TempDir::new();
    let matching_partial = make_partial_payload_path(cache_dir.path(), "app_id", MATCHING_HASH);
    write_file(&matching_partial, &[b'a'; 3000]);

    let pipeline = pipeline(vec![
        op("download", MATCHING_HASH, 5000),
        op("crx3", "", 5000),
    ]);
    // Required space is 10000 - 3000 (matching partial) = 7000, so 8000 fits
    // without deleting anything.
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(
        &pipeline,
        |_| 8000,
        Some(true),
        Some(cache_dir.path()),
        vec![],
        &path_in,
    );

    assert_eq!(outcome.result(), Ok(path_in));
    assert!(matching_partial.exists());
    assert!(outcome.pings().is_empty());
}

#[test]
fn expired_partial_cleanup_recovers_space_and_preserves_fresh_sibling_and_other_app() {
    let cache_dir = TempDir::new();
    let fresh_sibling = make_partial_payload_path(cache_dir.path(), "app_id", FULL_HASH);
    let expired_partial = make_partial_payload_path(cache_dir.path(), "app_id", EXPIRED_HASH);
    let other_app_expired = make_partial_payload_path(cache_dir.path(), "other_app", EXPIRED_HASH);
    write_file(&fresh_sibling, b"fresh");
    write_file(&expired_partial, b"expired");
    write_file(&other_app_expired, b"other_expired");
    let expired_time =
        SystemTime::now() - Duration::from_secs(7 * 24 * 3600) - Duration::from_secs(3600);
    touch(&expired_partial, expired_time);
    touch(&other_app_expired, expired_time);

    let pipeline = pipeline(vec![
        op("download", MATCHING_HASH, 5000),
        op("crx3", "", 5000),
    ]);
    let probe = expired_partial.clone();
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(
        &pipeline,
        move |_| if probe.exists() { 8000 } else { 15000 },
        Some(true),
        Some(cache_dir.path()),
        vec![],
        &path_in,
    );

    assert_eq!(outcome.result(), Ok(path_in));
    assert!(!expired_partial.exists());
    assert!(fresh_sibling.exists());
    assert!(other_app_expired.exists());
    assert!(outcome.pings().is_empty());
}

#[test]
fn deleting_other_hash_partial_recovers_space_and_preserves_matching() {
    let cache_dir = TempDir::new();
    let matching_partial = make_partial_payload_path(cache_dir.path(), "app_id", MATCHING_HASH);
    let other_hash_partial = make_partial_payload_path(cache_dir.path(), "app_id", OTHER_HASH);
    write_file(&matching_partial, &[b'm'; 1000]);
    write_file(&other_hash_partial, &[b'o'; 2000]);
    let pipeline = pipeline(vec![
        op("download", MATCHING_HASH, 5000),
        op("crx3", "", 5000),
    ]);
    // Effective requirement is 10000 - 1000 = 9000. Initial available is 7500,
    // deficit is 1500, and `other_hash_partial` is 2000 bytes (>= 1500).
    let probe = other_hash_partial.clone();
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(
        &pipeline,
        move |_| if probe.exists() { 7500 } else { 9500 },
        Some(true),
        Some(cache_dir.path()),
        vec![],
        &path_in,
    );

    assert_eq!(outcome.result(), Ok(path_in));
    assert!(!other_hash_partial.exists());
    assert!(matching_partial.exists());
    assert!(outcome.pings().is_empty());
}

#[test]
fn deleting_other_hash_partials_deletes_oldest_first_and_stops_when_gap_covered() {
    let cache_dir = TempDir::new();
    let oldest_other = make_partial_payload_path(cache_dir.path(), "app_id", FULL_HASH);
    let newer_other = make_partial_payload_path(cache_dir.path(), "app_id", OTHER_HASH);
    write_file(&oldest_other, &[b'o'; 2000]);
    write_file(&newer_other, &[b'n'; 2000]);
    let now = SystemTime::now();
    touch(&oldest_other, now - Duration::from_secs(2 * 3600));
    touch(&newer_other, now);
    let pipeline = pipeline(vec![op("download", "", 5000), op("crx3", "", 5000)]);
    // Initial available is 8500 (gap 1500). Deleting `oldest_other` (2000 bytes)
    // closes the gap, so `newer_other` is preserved.
    let probe = oldest_other.clone();
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(
        &pipeline,
        move |_| if probe.exists() { 8500 } else { 10500 },
        Some(true),
        Some(cache_dir.path()),
        vec![],
        &path_in,
    );

    assert_eq!(outcome.result(), Ok(path_in));
    assert!(!oldest_other.exists());
    assert!(newer_other.exists());
    assert!(outcome.pings().is_empty());
}

#[test]
fn diff_fallback_preserves_full_crx_partial_when_purge_cannot_close_gap() {
    let cache_dir = TempDir::new();
    let full_partial = make_partial_payload_path(cache_dir.path(), "app_id", FULL_HASH);
    write_file(&full_partial, &[b'f'; 1000]);
    let diff_pipeline = pipeline(vec![
        op("download", MATCHING_HASH, 1000),
        op("crx3", "", 5000),
    ]);
    // Required is 11000; available is 9000 (deficit 2000). Purging the 1000-byte
    // full-CRX partial cannot reach 11000, so it must be preserved for fallback.
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(
        &diff_pipeline,
        |_| 9000,
        Some(true),
        Some(cache_dir.path()),
        vec![],
        &path_in,
    );
    expect_disk_full(&outcome);
    assert!(full_partial.exists());
}

#[test]
fn diff_fallback_preserves_protected_full_crx_partial_even_when_it_could_close_gap() {
    let cache_dir = TempDir::new();
    let full_partial = make_partial_payload_path(cache_dir.path(), "app_id", FULL_HASH);
    write_file(&full_partial, &[b'f'; 3000]);
    let diff_pipeline = pipeline(vec![
        op("download", MATCHING_HASH, 1000),
        op("crx3", "", 5000),
    ]);
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(
        &diff_pipeline,
        |_| 9000,
        Some(true),
        Some(cache_dir.path()),
        vec![FULL_HASH],
        &path_in,
    );
    expect_disk_full(&outcome);
    assert!(full_partial.exists());
}

#[test]
fn cache_with_room_still_credits_matching_partial() {
    let cache_dir = TempDir::new();
    let cache_root = cache_dir.path().to_path_buf();
    let matching_partial = make_partial_payload_path(cache_dir.path(), "app_id", MATCHING_HASH);
    write_file(&matching_partial, &[b'a'; 3000]);
    let pipeline = pipeline(vec![
        op("download", MATCHING_HASH, 5000),
        op("crx3", "", 5000),
    ]);
    // Cache volume already has >= 10000 free, while temp volume has 8000 (which
    // fits after the 3000-byte matching partial credit brings requirement to
    // 7000).
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(
        &pipeline,
        move |path| {
            if path.starts_with(&cache_root) {
                50000
            } else {
                8000
            }
        },
        Some(false),
        Some(cache_dir.path()),
        vec![],
        &path_in,
    );

    assert_eq!(outcome.result(), Ok(path_in));
    assert!(matching_partial.exists());
    assert!(outcome.pings().is_empty());
}

#[test]
fn different_volume_cache_with_space_preserves_partials() {
    let cache_dir = TempDir::new();
    let cache_root = cache_dir.path().to_path_buf();
    let expired_partial = make_partial_payload_path(cache_dir.path(), "app_id", EXPIRED_HASH);
    write_file(&expired_partial, b"expired");
    let expired_time =
        SystemTime::now() - Duration::from_secs(7 * 24 * 3600) - Duration::from_secs(3600);
    touch(&expired_partial, expired_time);
    let pipeline = pipeline(vec![op("download", "", 5000), op("crx3", "", 5000)]);
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(
        &pipeline,
        move |path| {
            if path.starts_with(&cache_root) {
                50000
            } else {
                8000
            }
        },
        Some(false),
        Some(cache_dir.path()),
        vec![],
        &path_in,
    );

    expect_disk_full(&outcome);
    assert!(expired_partial.exists());
}

#[test]
fn different_volumes_nothing_expired_preserves_other_hash_partial() {
    let cache_dir = TempDir::new();
    let cache_root = cache_dir.path().to_path_buf();
    let fresh_other = make_partial_payload_path(cache_dir.path(), "app_id", OTHER_HASH);
    write_file(&fresh_other, &[b'o'; 3000]);
    let pipeline = pipeline(vec![op("download", "", 5000), op("crx3", "", 5000)]);
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(
        &pipeline,
        move |path| {
            if path.starts_with(&cache_root) {
                7000
            } else {
                8000
            }
        },
        Some(false),
        Some(cache_dir.path()),
        vec![],
        &path_in,
    );

    expect_disk_full(&outcome);
    assert!(fresh_other.exists());
}

#[test]
fn different_volumes_temp_fits_after_credit_reclaims_cache_volume() {
    let cache_dir = TempDir::new();
    let cache_root = cache_dir.path().to_path_buf();
    let matching_partial = make_partial_payload_path(cache_dir.path(), "app_id", MATCHING_HASH);
    let expired_partial = make_partial_payload_path(cache_dir.path(), "app_id", EXPIRED_HASH);
    let fresh_other = make_partial_payload_path(cache_dir.path(), "app_id", OTHER_HASH);
    write_file(&matching_partial, &[b'm'; 3000]);
    write_file(&expired_partial, &[b'e'; 1000]);
    write_file(&fresh_other, &[b'o'; 3000]);
    let expired_time =
        SystemTime::now() - Duration::from_secs(7 * 24 * 3600) - Duration::from_secs(3600);
    touch(&expired_partial, expired_time);
    let pipeline = pipeline(vec![
        op("download", MATCHING_HASH, 5000),
        op("crx3", "", 5000),
    ]);
    // Effective requirement is 10000 - 3000 = 7000. Temp already fits at 8000.
    // Cache starts at 5000, rises to 6000 after deleting `expired_partial`, then
    // rises to 9000 after deleting `fresh_other`.
    let expired_probe = expired_partial.clone();
    let fresh_probe = fresh_other.clone();
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(
        &pipeline,
        move |path| {
            if !path.starts_with(&cache_root) {
                return 8000;
            }
            let mut space = 5000;
            if !expired_probe.exists() {
                space += 1000;
            }
            if !fresh_probe.exists() {
                space += 3000;
            }
            space
        },
        Some(false),
        Some(cache_dir.path()),
        vec![],
        &path_in,
    );

    assert_eq!(outcome.result(), Ok(path_in));
    assert!(matching_partial.exists());
    assert!(!expired_partial.exists());
    assert!(!fresh_other.exists());
    assert!(outcome.pings().is_empty());
}

#[test]
fn different_volumes_both_short_stops_after_expired_cleanup() {
    let cache_dir = TempDir::new();
    let cache_root = cache_dir.path().to_path_buf();
    let expired_partial = make_partial_payload_path(cache_dir.path(), "app_id", EXPIRED_HASH);
    let fresh_other = make_partial_payload_path(cache_dir.path(), "app_id", OTHER_HASH);
    write_file(&expired_partial, b"expired");
    write_file(&fresh_other, &[b'o'; 3000]);
    let expired_time =
        SystemTime::now() - Duration::from_secs(7 * 24 * 3600) - Duration::from_secs(3600);
    touch(&expired_partial, expired_time);
    let pipeline = pipeline(vec![op("download", "", 5000), op("crx3", "", 5000)]);
    let probe = expired_partial.clone();
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(
        &pipeline,
        move |path| {
            if path.starts_with(&cache_root) {
                if probe.exists() {
                    8000
                } else {
                    12000
                }
            } else {
                8000
            }
        },
        Some(true),
        Some(cache_dir.path()),
        vec![],
        &path_in,
    );

    expect_disk_full(&outcome);
    // Even though `are_same_volume` reported the same volume, expired cleanup
    // increased cache space without increasing temp space, vetoing deletion of
    // `fresh_other`.
    assert!(!expired_partial.exists());
    assert!(fresh_other.exists());
}

#[test]
fn unknown_volume_infers_same_volume_when_both_readings_rise() {
    let cache_dir = TempDir::new();
    let expired_partial = make_partial_payload_path(cache_dir.path(), "app_id", EXPIRED_HASH);
    let fresh_other = make_partial_payload_path(cache_dir.path(), "app_id", OTHER_HASH);
    write_file(&expired_partial, &[b'e'; 1000]);
    write_file(&fresh_other, &[b'o'; 3000]);
    let expired_time =
        SystemTime::now() - Duration::from_secs(7 * 24 * 3600) - Duration::from_secs(3600);
    touch(&expired_partial, expired_time);
    let pipeline = pipeline(vec![op("download", "", 5000), op("crx3", "", 5000)]);
    let expired_probe = expired_partial.clone();
    let fresh_probe = fresh_other.clone();
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(
        &pipeline,
        move |_| {
            let mut space = 7000;
            if !expired_probe.exists() {
                space += 1000;
            }
            if !fresh_probe.exists() {
                space += 3000;
            }
            space
        },
        None,
        Some(cache_dir.path()),
        vec![],
        &path_in,
    );

    assert_eq!(outcome.result(), Ok(path_in));
    assert!(!expired_partial.exists());
    assert!(!fresh_other.exists());
    assert!(outcome.pings().is_empty());
}

#[test]
fn unknown_volume_without_evidence_preserves_other_hash_partial() {
    let cache_dir = TempDir::new();
    let fresh_other = make_partial_payload_path(cache_dir.path(), "app_id", OTHER_HASH);
    write_file(&fresh_other, &[b'o'; 3000]);
    let pipeline = pipeline(vec![op("download", "", 5000), op("crx3", "", 5000)]);
    let probe = fresh_other.clone();
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(
        &pipeline,
        move |_| {
            if probe.exists() {
                7500
            } else {
                10500
            }
        },
        None,
        Some(cache_dir.path()),
        vec![],
        &path_in,
    );

    expect_disk_full(&outcome);
    assert!(fresh_other.exists());
}

#[test]
fn cache_root_without_partial_dir_skips_cleanup() {
    let cache_dir = TempDir::new();
    let cache_root = cache_dir.path().to_path_buf();
    let pipeline = pipeline(vec![op("download", "", 5000), op("crx3", "", 5000)]);
    let measure_calls = Rc::new(Cell::new(0));
    let calls = measure_calls.clone();
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(
        &pipeline,
        move |path| {
            calls.set(calls.get() + 1);
            assert!(!path.starts_with(&cache_root));
            8000
        },
        Some(true),
        Some(cache_dir.path()),
        vec![],
        &path_in,
    );

    expect_disk_full(&outcome);
    assert_eq!(measure_calls.get(), 1);
}

#[cfg(unix)]
#[test]
fn symlinked_partial_dir_skips_cleanup() {
    let cache_dir = TempDir::new();
    let link_target = TempDir::new();
    // `get_partial_download_app_dir` names the directory of the app in the
    // cache, which is copied into the target.
    let app_dir_name =
        get_partial_download_app_dir(&ReferencePrimitives, cache_dir.path(), "app_id")
            .file_name()
            .expect("app dir name")
            .to_os_string();
    let target_partial = link_target
        .path()
        .join(app_dir_name)
        .join(EXPIRED_HASH)
        .join(PARTIAL_PAYLOAD_FILE_NAME);
    write_file(&target_partial, b"expired");
    let expired_time =
        SystemTime::now() - Duration::from_secs(7 * 24 * 3600) - Duration::from_secs(3600);
    touch(&target_partial, expired_time);
    std::os::unix::fs::symlink(
        link_target.path(),
        cache_dir.path().join(URL_FETCHER_PARTIAL_DIR),
    )
    .expect("create symlink");
    let pipeline = pipeline(vec![op("download", "", 5000), op("crx3", "", 5000)]);
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(
        &pipeline,
        |_| 8000,
        Some(true),
        Some(cache_dir.path()),
        vec![],
        &path_in,
    );

    expect_disk_full(&outcome);
    assert!(target_partial.exists());
}

#[test]
fn empty_id_skips_cleanup() {
    let cache_dir = TempDir::new();
    let other_app_partial = make_partial_payload_path(cache_dir.path(), "other_app", EXPIRED_HASH);
    write_file(&other_app_partial, b"expired");
    let expired_time =
        SystemTime::now() - Duration::from_secs(7 * 24 * 3600) - Duration::from_secs(3600);
    touch(&other_app_partial, expired_time);
    let pipeline = pipeline(vec![op("download", "", 5000), op("crx3", "", 5000)]);
    let path_in = PathBuf::from("some_path");
    let outcome = run_check_with(
        &FeatureList::default(),
        "",
        &pipeline,
        |_| 8000,
        Some(true),
        Some(cache_dir.path()),
        vec![],
        &path_in,
    );

    expect_disk_full(&outcome);
    assert!(other_app_partial.exists());
}

#[test]
fn failed_space_measurement_preserves_partials() {
    let cache_dir = TempDir::new();
    let partial_file = make_partial_payload_path(cache_dir.path(), "app_id", MATCHING_HASH);
    write_file(&partial_file, b"partial");
    let pipeline = pipeline(vec![op("download", "", 5000), op("crx3", "", 5000)]);
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(
        &pipeline,
        |_| -1,
        Some(true),
        Some(cache_dir.path()),
        vec![],
        &path_in,
    );

    expect_disk_full(&outcome);
    assert!(partial_file.exists());
}

#[test]
fn failed_cache_volume_measurement_preserves_partials() {
    let cache_dir = TempDir::new();
    let cache_root = cache_dir.path().to_path_buf();
    let expired_partial = make_partial_payload_path(cache_dir.path(), "app_id", EXPIRED_HASH);
    write_file(&expired_partial, b"expired");
    let expired_time =
        SystemTime::now() - Duration::from_secs(7 * 24 * 3600) - Duration::from_secs(3600);
    touch(&expired_partial, expired_time);
    let pipeline = pipeline(vec![op("download", "", 5000), op("crx3", "", 5000)]);
    let path_in = PathBuf::from("some_path");
    let outcome = run_check(
        &pipeline,
        move |path| {
            if path.starts_with(&cache_root) {
                -1
            } else {
                8000
            }
        },
        Some(true),
        Some(cache_dir.path()),
        vec![],
        &path_in,
    );

    expect_disk_full(&outcome);
    assert!(expired_partial.exists());
}

#[test]
fn failed_remeasurement_after_cleanup_fails() {
    for fail_on_call in [3, 4] {
        let cache_dir = TempDir::new();
        let expired_partial = make_partial_payload_path(cache_dir.path(), "app_id", EXPIRED_HASH);
        let fresh_other = make_partial_payload_path(cache_dir.path(), "app_id", OTHER_HASH);
        write_file(&expired_partial, b"expired");
        write_file(&fresh_other, &[b'o'; 10001]);
        let expired_time =
            SystemTime::now() - Duration::from_secs(7 * 24 * 3600) - Duration::from_secs(3600);
        touch(&expired_partial, expired_time);
        let pipeline = pipeline(vec![op("download", "", 5000), op("crx3", "", 5000)]);
        let calls = Rc::new(Cell::new(0));
        let call_count = calls.clone();
        let path_in = PathBuf::from("some_path");
        let outcome = run_check(
            &pipeline,
            move |_| {
                call_count.set(call_count.get() + 1);
                if call_count.get() == fail_on_call {
                    -1
                } else {
                    8000
                }
            },
            Some(true),
            Some(cache_dir.path()),
            vec![],
            &path_in,
        );

        expect_disk_full(&outcome);
        assert!(!expired_partial.exists());
        assert!(fresh_other.exists());
    }
}

#[test]
fn feature_disabled_does_not_credit_or_protect_partial_downloads() {
    let mut features = FeatureList::default();
    features.set_enabled(&URL_FETCHER_PARTIAL_DOWNLOAD_RESUME, false);
    let cache_dir = TempDir::new();
    let matching_partial = make_partial_payload_path(cache_dir.path(), "app_id", MATCHING_HASH);
    let protected_partial = make_partial_payload_path(cache_dir.path(), "app_id", FULL_HASH);
    write_file(&matching_partial, &[b'm'; 1500]);
    write_file(&protected_partial, &[b'f'; 1500]);
    let pipeline = pipeline(vec![
        op("download", MATCHING_HASH, 5000),
        op("crx3", "", 5000),
    ]);
    // Both files must be reclaimed to close the 2000-byte deficit, proving
    // neither matching credit nor hash protection applies when disabled.
    let matching_probe = matching_partial.clone();
    let protected_probe = protected_partial.clone();
    let path_in = PathBuf::from("some_path");
    let outcome = run_check_with(
        &features,
        "app_id",
        &pipeline,
        move |_| {
            let mut reclaimed = 0;
            if !matching_probe.exists() {
                reclaimed += 1500;
            }
            if !protected_probe.exists() {
                reclaimed += 1500;
            }
            8000 + reclaimed
        },
        Some(true),
        Some(cache_dir.path()),
        vec![FULL_HASH],
        &path_in,
    );

    assert_eq!(outcome.result(), Ok(path_in));
    assert!(!matching_partial.exists());
    assert!(!protected_partial.exists());
}
