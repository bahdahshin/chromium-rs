// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `components/update_client/crx_cache_unittest.cc`.
//!
//! The C++ tests wait on a run loop. Here each test runs its task queue until
//! it is idle, which runs every callback that the test has posted.

use super::*;
use chromium_base::value::{JsonOptions, Value};
use components_zucchini_s2::utils::create_temp_directory;
use crypto_s1::reference::ReferencePrimitives;
use std::cell::Cell;
use std::os::unix::ffi::OsStrExt;

const SHA256_HEX_LENGTH: usize = 64;
const EMPTY_FILE_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// A directory that is deleted when the test ends.
struct TempDir {
    path: PathBuf,
    next_file: Cell<u64>,
}

impl TempDir {
    fn new() -> Self {
        let path = create_temp_directory("crx_cache_test").unwrap_or_default();
        Self {
            path,
            next_file: Cell::new(0),
        }
    }

    fn temp_path(&self, basename: &str) -> PathBuf {
        self.path.join(basename)
    }

    /// `MakeFile`: an empty file in the directory, with a name that is not used
    /// yet.
    fn make_file(&self) -> PathBuf {
        let n = self.next_file.get();
        self.next_file.set(n + 1);
        let path = self.path.join(format!("file{n}"));
        let _ = fs::write(&path, b"");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        components_zucchini_s2::utils::delete_path_recursively(&self.path);
    }
}

/// The test harness: a task queue, and the primitives for the hash checks.
struct Harness {
    temp: TempDir,
    queue: TaskQueue,
    primitives: Rc<dyn Primitives>,
}

impl Harness {
    fn new() -> Self {
        Self {
            temp: TempDir::new(),
            queue: TaskQueue::default(),
            primitives: Rc::new(ReferencePrimitives),
        }
    }

    fn cache(&self, cache_root: Option<PathBuf>) -> CrxCache {
        CrxCache::new(cache_root, self.primitives.clone(), self.queue.clone())
    }

    fn run(&self) {
        self.queue.run_until_idle();
    }

    fn discard(&self, cache: &CrxCache, file: &Path) {
        cache.discard(file, || {});
        self.run();
    }

    /// `ExpectDiscardExternalPaths`: checks what `discard` leaves alone and
    /// what it deletes, for paths outside the cache.
    fn expect_discard_external_paths(&self, cache: &CrxCache) {
        let root = self.temp.temp_path("external");
        assert!(fs::create_dir_all(&root).is_ok());

        // Empty and relative paths are ignored.
        self.discard(cache, Path::new(""));
        self.discard(cache, Path::new("relative_file"));

        // An empty external directory is left alone.
        let empty_dir = root.join("empty_dir");
        assert!(fs::create_dir_all(&empty_dir).is_ok());
        self.discard(cache, &empty_dir);
        assert!(empty_dir.is_dir());

        // A missing path ending in a separator leaves its empty parent intact.
        let trailing_sep_parent = root.join("trailing_sep_parent");
        assert!(fs::create_dir_all(&trailing_sep_parent).is_ok());
        let missing_with_sep = PathBuf::from(format!(
            "{}/",
            trailing_sep_parent.join("missing").display()
        ));
        self.discard(cache, &missing_with_sep);
        assert!(trailing_sep_parent.is_dir());

        // A missing file path without a trailing separator removes its empty
        // parent directory.
        let missing_file_parent = root.join("missing_file_parent");
        assert!(fs::create_dir_all(&missing_file_parent).is_ok());
        self.discard(cache, &missing_file_parent.join("missing"));
        assert!(!missing_file_parent.exists());

        // Paths that reference a parent directory are left alone.
        let sub_dir = root.join("sub_dir");
        assert!(fs::create_dir_all(&sub_dir).is_ok());
        let outside_file = root.join("outside_file");
        assert!(fs::write(&outside_file, b"keep").is_ok());
        self.discard(cache, &sub_dir.join("..").join("outside_file"));
        assert!(outside_file.exists());

        // An external file and its empty parent directory are deleted.
        let download_dir = root.join("download_dir");
        assert!(fs::create_dir_all(&download_dir).is_ok());
        let download_file = download_dir.join("crx");
        assert!(fs::write(&download_file, b"data").is_ok());
        self.discard(cache, &download_file);
        assert!(!download_file.exists());
        assert!(!download_dir.exists());

        // A non-empty parent directory is kept when a sibling remains.
        let shared_dir = root.join("shared_dir");
        assert!(fs::create_dir_all(&shared_dir).is_ok());
        let target_file = shared_dir.join("target");
        let sibling_file = shared_dir.join("sibling");
        assert!(fs::write(&target_file, b"target").is_ok());
        assert!(fs::write(&sibling_file, b"sibling").is_ok());
        self.discard(cache, &target_file);
        assert!(!target_file.exists());
        assert!(sibling_file.exists());
        assert!(shared_dir.is_dir());
    }
}

type Result = std::result::Result<PathBuf, UnpackerError>;

/// `ExpectPathExists`: the callback checks that the result is a path that
/// exists.
fn expect_path_exists() -> impl FnOnce(Result) + 'static {
    |result| match result {
        Ok(path) => assert!(path.exists(), "{}", path.display()),
        Err(error) => panic!("unexpected error {error:?}"),
    }
}

/// `ExpectError`: the callback checks the error.
fn expect_error(error: UnpackerError) -> impl FnOnce(Result) + 'static {
    move |result| match result {
        Ok(path) => panic!("unexpected path {}", path.display()),
        Err(actual) => assert_eq!(actual, error),
    }
}

/// `ExpectHashes`: the callback checks the app ID and hash pairs.
fn expect_hashes(expected: &[(&str, &str)]) -> impl FnOnce(HashesByAppId) + 'static {
    let expected: HashesByAppId = expected
        .iter()
        .map(|(app_id, hash)| (app_id.to_string(), hash.to_string()))
        .collect();
    move |hashes| assert_eq!(hashes, expected)
}

/// `PersistedAppId`: the app ID that `metadata.json` in `cache_dir` records for
/// `hash`. Panics if the file is missing or is not a JSON dictionary.
fn persisted_app_id(cache_dir: &Path, hash: &str) -> Option<String> {
    let json = fs::read_to_string(cache_dir.join("metadata.json"))
        .unwrap_or_else(|_| panic!("No metadata.json in {}", cache_dir.display()));
    let Some(Value::Dict(metadata)) = Value::from_json_with(&json, JsonOptions::default()) else {
        panic!("metadata.json is not a JSON dictionary: {json}");
    };
    let hashes = metadata.get("hashes").and_then(Value::as_dict)?;
    let entry = hashes.get(hash)?;
    entry.as_dict()?.get("appid")?.as_str().map(str::to_string)
}

#[test]
fn put_get() {
    let h = Harness::new();
    let cache = h.cache(Some(h.temp.temp_path("cache_dir")));
    cache.put(&h.temp.make_file(), "appid", "hash", expect_path_exists());
    cache.get_by_hash("hash", expect_path_exists());
    h.run();
}

#[test]
fn get_missing() {
    let h = Harness::new();
    let cache = h.cache(Some(h.temp.temp_path("cache_dir")));
    cache.put(&h.temp.make_file(), "appid", "hash", expect_path_exists());
    cache.get_by_hash("hash2", expect_error(UnpackerError::CrxCacheFileNotCached));
    h.run();
}

#[test]
fn put_replaces_by_app_id() {
    let h = Harness::new();
    let cache = h.cache(Some(h.temp.temp_path("cache_dir")));
    cache.put(&h.temp.make_file(), "appid", "hash", expect_path_exists());
    cache.get_by_hash("hash", expect_path_exists());
    h.run();
    cache.put(&h.temp.make_file(), "appid", "hash2", expect_path_exists());
    cache.get_by_hash("hash", expect_error(UnpackerError::CrxCacheFileNotCached));
    cache.get_by_hash("hash2", expect_path_exists());
    h.run();
}

#[test]
fn put_already_cached() {
    let h = Harness::new();
    let cache = Rc::new(h.cache(Some(h.temp.temp_path("cache_dir"))));
    cache.put(&h.temp.make_file(), "appid", "hash", expect_path_exists());
    let inner_cache = cache.clone();
    cache.get_by_hash("hash", move |result| {
        let path = match result {
            Ok(path) => path,
            Err(error) => panic!("unexpected error {error:?}"),
        };
        let second_cache = inner_cache.clone();
        inner_cache.put(&path, "appid", "hash", move |result2| {
            match &result2 {
                Ok(_) => {}
                Err(error) => panic!("unexpected error {error:?}"),
            }
            second_cache.get_by_hash("hash", expect_path_exists());
        });
    });
    h.run();
}

#[test]
fn cache_not_provided() {
    let h = Harness::new();
    let cache = h.cache(None);
    cache.put(
        Path::new("crxcache_test_file"),
        "appid",
        "hash",
        expect_error(UnpackerError::CrxCacheNotProvided),
    );
    cache.get_by_hash("hash", expect_error(UnpackerError::CrxCacheNotProvided));
    cache.remove_all("appid", || {});
    cache.list_hashes_by_app_id(expect_hashes(&[]));
    h.run();
    h.expect_discard_external_paths(&cache);
}

#[test]
fn list_hashes_by_app_id() {
    let h = Harness::new();
    let cache = h.cache(Some(h.temp.temp_path("cache_dir")));
    cache.list_hashes_by_app_id(expect_hashes(&[]));
    cache.put(&h.temp.make_file(), "appid", "hash", expect_path_exists());
    cache.list_hashes_by_app_id(expect_hashes(&[("appid", "hash")]));
    cache.put(&h.temp.make_file(), "appid2", "hash2", expect_path_exists());
    cache.list_hashes_by_app_id(expect_hashes(&[("appid", "hash"), ("appid2", "hash2")]));
    h.run();
    cache.put(&h.temp.make_file(), "appid", "hash3", expect_path_exists());
    cache.list_hashes_by_app_id(expect_hashes(&[("appid", "hash3"), ("appid2", "hash2")]));
    h.run();
}

#[test]
fn remove_all() {
    let h = Harness::new();
    let cache = h.cache(Some(h.temp.temp_path("cache_dir")));
    cache.put(&h.temp.make_file(), "appid", "hash", expect_path_exists());
    cache.put(&h.temp.make_file(), "appid2", "hash2", expect_path_exists());
    cache.list_hashes_by_app_id(expect_hashes(&[("appid", "hash"), ("appid2", "hash2")]));
    h.run();
    cache.remove_all("appid", || {});
    cache.list_hashes_by_app_id(expect_hashes(&[("appid2", "hash2")]));
    h.run();
    cache.remove_all("appid2", || {});
    cache.list_hashes_by_app_id(expect_hashes(&[]));
    h.run();
}

#[test]
fn remove_if_not() {
    let h = Harness::new();
    let cache = h.cache(Some(h.temp.temp_path("cache_dir")));
    cache.put(&h.temp.make_file(), "appid", "hash", expect_path_exists());
    cache.put(&h.temp.make_file(), "appid2", "hash2", expect_path_exists());
    cache.put(&h.temp.make_file(), "appid3", "hash3", expect_path_exists());
    cache.list_hashes_by_app_id(expect_hashes(&[
        ("appid", "hash"),
        ("appid2", "hash2"),
        ("appid3", "hash3"),
    ]));
    h.run();
    cache.remove_if_not(&["appid2".to_string(), "appid4".to_string()], || {});
    cache.get_by_hash("hash", expect_error(UnpackerError::CrxCacheFileNotCached));
    cache.get_by_hash("hash2", expect_path_exists());
    cache.get_by_hash("hash3", expect_error(UnpackerError::CrxCacheFileNotCached));
    cache.list_hashes_by_app_id(expect_hashes(&[("appid2", "hash2")]));
    h.run();
}

// `Put()`, `RemoveAll()` and `RemoveIfNot()` persist `metadata.json` before
// their callbacks run, so the new metadata is on disk when the callback runs.
#[test]
fn put_commits_metadata_immediately() {
    let h = Harness::new();
    let cache_dir = h.temp.temp_path("cache_dir");
    let cache = h.cache(Some(cache_dir.clone()));
    cache.put(&h.temp.make_file(), "appid", "hash", expect_path_exists());
    h.run();
    assert_eq!(
        persisted_app_id(&cache_dir, "hash"),
        Some("appid".to_string())
    );
}

#[test]
fn failed_put_commits_eviction_immediately() {
    let h = Harness::new();
    let cache_dir = h.temp.temp_path("cache_dir");
    let cache = h.cache(Some(cache_dir.clone()));
    cache.put(&h.temp.make_file(), "appid", "hash", expect_path_exists());
    h.run();
    assert_eq!(
        persisted_app_id(&cache_dir, "hash"),
        Some("appid".to_string())
    );

    // `Put()` evicts the entries of the app before it moves the new file. The
    // move fails because the file does not exist.
    cache.put(
        &h.temp.temp_path("missing_file"),
        "appid",
        "hash2",
        expect_error(UnpackerError::FailedToAddToCache),
    );
    h.run();

    assert_eq!(persisted_app_id(&cache_dir, "hash"), None);
    assert_eq!(persisted_app_id(&cache_dir, "hash2"), None);
}

#[test]
fn remove_all_commits_metadata_immediately() {
    let h = Harness::new();
    let cache_dir = h.temp.temp_path("cache_dir");
    let cache = h.cache(Some(cache_dir.clone()));
    cache.put(&h.temp.make_file(), "appid", "hash", expect_path_exists());
    cache.put(&h.temp.make_file(), "appid2", "hash2", expect_path_exists());
    h.run();
    assert_eq!(
        persisted_app_id(&cache_dir, "hash"),
        Some("appid".to_string())
    );
    assert_eq!(
        persisted_app_id(&cache_dir, "hash2"),
        Some("appid2".to_string())
    );

    cache.remove_all("appid", || {});
    h.run();

    assert_eq!(persisted_app_id(&cache_dir, "hash"), None);
    assert_eq!(
        persisted_app_id(&cache_dir, "hash2"),
        Some("appid2".to_string())
    );
}

#[test]
fn remove_if_not_commits_metadata_immediately() {
    let h = Harness::new();
    let cache_dir = h.temp.temp_path("cache_dir");
    let cache = h.cache(Some(cache_dir.clone()));
    cache.put(&h.temp.make_file(), "appid", "hash", expect_path_exists());
    cache.put(&h.temp.make_file(), "appid2", "hash2", expect_path_exists());
    h.run();
    assert_eq!(
        persisted_app_id(&cache_dir, "hash"),
        Some("appid".to_string())
    );
    assert_eq!(
        persisted_app_id(&cache_dir, "hash2"),
        Some("appid2".to_string())
    );

    cache.remove_if_not(&["appid2".to_string()], || {});
    h.run();

    assert_eq!(persisted_app_id(&cache_dir, "hash"), None);
    assert_eq!(
        persisted_app_id(&cache_dir, "hash2"),
        Some("appid2".to_string())
    );
}

#[test]
fn flush_persists_metadata_for_subsequent_cache() {
    let h = Harness::new();
    let cache_dir = h.temp.temp_path("cache_dir");
    {
        let cache = h.cache(Some(cache_dir.clone()));
        cache.put(&h.temp.make_file(), "appid", "hash", |_| {});
        cache.flush(Some(Box::new(|| {})), None);
        h.run();

        // `metadata.json` must already be on disk before `cache` is dropped.
        assert_eq!(
            persisted_app_id(&cache_dir, "hash"),
            Some("appid".to_string())
        );
    }

    // A new cache on the same directory sees the entry and keeps its file.
    let cache2 = h.cache(Some(cache_dir.clone()));
    cache2.get_by_hash("hash", expect_path_exists());
    h.run();
}

#[test]
fn flush_persists_eviction() {
    let h = Harness::new();
    let cache_dir = h.temp.temp_path("cache_dir");
    {
        let cache = h.cache(Some(cache_dir.clone()));
        cache.put(&h.temp.make_file(), "appid", "hash", |_| {});
        cache.flush(Some(Box::new(|| {})), None);
        h.run();
        assert_eq!(
            persisted_app_id(&cache_dir, "hash"),
            Some("appid".to_string())
        );

        cache.remove_all("appid", || {});
        cache.flush(Some(Box::new(|| {})), None);
        h.run();

        // A new cache drops the entry of a missing file whether or not the
        // eviction was persisted, so check `metadata.json` itself.
        assert_eq!(persisted_app_id(&cache_dir, "hash"), None);
    }

    let cache2 = h.cache(Some(cache_dir.clone()));
    cache2.get_by_hash("hash", expect_error(UnpackerError::CrxCacheFileNotCached));
    h.run();
}

#[test]
fn flush_synchronous_done_callback_does_not_pump_current_sequence() {
    let h = Harness::new();
    let cache_dir = h.temp.temp_path("cache_dir");
    let cache = h.cache(Some(cache_dir.clone()));

    let queued_task_ran = Rc::new(Cell::new(false));
    let flag = queued_task_ran.clone();
    h.queue.post(move || flag.set(true));

    cache.put(&h.temp.make_file(), "appid", "hash", |_| {});
    let flushed = Rc::new(Cell::new(false));
    let flushed_flag = flushed.clone();
    cache.flush(None, Some(Box::new(move || flushed_flag.set(true))));

    assert!(flushed.get());
    assert_eq!(
        persisted_app_id(&cache_dir, "hash"),
        Some("appid".to_string())
    );
    assert!(!queued_task_ran.get());
}

#[test]
fn flush_cache_not_provided() {
    let h = Harness::new();
    let cache = h.cache(None);
    let synchronous_done = Rc::new(Cell::new(false));
    let flag = synchronous_done.clone();
    let replied = Rc::new(Cell::new(false));
    let replied_flag = replied.clone();
    cache.flush(
        Some(Box::new(move || replied_flag.set(true))),
        Some(Box::new(move || flag.set(true))),
    );
    h.run();
    assert!(synchronous_done.get());
    assert!(replied.get());
}

#[test]
fn startup_reconciles_stale_metadata_and_orphans() {
    let h = Harness::new();
    let cache_dir = h.temp.temp_path("cache_dir");
    {
        let cache = h.cache(Some(cache_dir.clone()));
        cache.put(&h.temp.make_file(), "appid", "hash", |_| {});
        cache.put(&h.temp.make_file(), "appid2", "hash2", |_| {});
        cache.flush(Some(Box::new(|| {})), None);
        h.run();
    }

    // Delete `hash` on disk, and plant an orphan that is not in the metadata.
    assert!(fs::remove_file(cache_dir.join("hash")).is_ok());
    let orphan_file = cache_dir.join("orphan");
    assert!(fs::write(&orphan_file, b"orphan").is_ok());

    let cache2 = h.cache(Some(cache_dir.clone()));
    cache2.flush(Some(Box::new(|| {})), None);
    h.run();

    assert!(!orphan_file.exists());
    assert!(cache_dir.join("hash2").exists());
    assert_eq!(persisted_app_id(&cache_dir, "hash"), None);
    assert_eq!(
        persisted_app_id(&cache_dir, "hash2"),
        Some("appid2".to_string())
    );
}

#[test]
fn startup_restores_missing_metadata_from_temp_file() {
    let h = Harness::new();
    let cache_dir = h.temp.temp_path("cache_dir");
    assert!(fs::create_dir_all(&cache_dir).is_ok());
    let cached_file = cache_dir.join("hash");
    assert!(fs::write(&cached_file, b"payload").is_ok());

    // A temporary file of the metadata, as a crash may leave one.
    let temp_metadata_path = cache_dir.join("metadata.json.restore.tmp");
    assert!(fs::write(
        &temp_metadata_path,
        r#"{"hashes":{"hash":{"appid":"appid"}}}"#
    )
    .is_ok());

    let cache = h.cache(Some(cache_dir.clone()));
    cache.get_by_hash("hash", expect_path_exists());
    h.run();

    assert!(cached_file.exists());
    assert_eq!(
        persisted_app_id(&cache_dir, "hash"),
        Some("appid".to_string())
    );
}

#[test]
fn discard_external_paths() {
    let h = Harness::new();
    let cache_dir = h.temp.temp_path("cache_dir");
    let cache = h.cache(Some(cache_dir.clone()));
    cache.put(&h.temp.make_file(), "appid", "hash", expect_path_exists());
    cache.put(
        &h.temp.make_file(),
        "appid2",
        EMPTY_FILE_SHA256,
        expect_path_exists(),
    );
    h.run();

    h.expect_discard_external_paths(&cache);

    cache.list_hashes_by_app_id(expect_hashes(&[
        ("appid", "hash"),
        ("appid2", EMPTY_FILE_SHA256),
    ]));
    h.run();
}

#[test]
fn discard_cache_ownership() {
    let h = Harness::new();
    let cache_dir = h.temp.temp_path("cache_dir");
    let cache = h.cache(Some(cache_dir.clone()));
    cache.put(&h.temp.make_file(), "appid", "hash", expect_path_exists());
    cache.put(
        &h.temp.make_file(),
        "appid2",
        EMPTY_FILE_SHA256,
        expect_path_exists(),
    );
    h.run();

    // An existing empty cache directory, with or without a trailing separator,
    // is left alone.
    {
        let empty_cache_dir = h.temp.temp_path("empty_cache_dir");
        let empty_cache = h.cache(Some(empty_cache_dir.clone()));
        h.discard(&empty_cache, &empty_cache_dir);
        h.discard(&empty_cache, &with_separator(&empty_cache_dir));
        assert!(empty_cache_dir.is_dir());
    }

    // A populated cache directory, with or without a trailing separator, is left
    // alone.
    h.discard(&cache, &cache_dir);
    h.discard(&cache, &with_separator(&cache_dir));
    assert!(cache_dir.is_dir());

    // If the cache directory is missing from disk, discarding its path still
    // leaves the empty parent directory alone.
    {
        let missing_cache_parent = h.temp.temp_path("missing_cache_parent");
        assert!(fs::create_dir_all(&missing_cache_parent).is_ok());
        let missing_cache_dir = missing_cache_parent.join("cache_dir");
        let missing_cache = h.cache(Some(missing_cache_dir.clone()));
        missing_cache.flush(Some(Box::new(|| {})), None);
        h.run();
        assert!(fs::remove_dir(&missing_cache_dir).is_ok());
        h.discard(&missing_cache, &missing_cache_dir);
        assert!(missing_cache_parent.is_dir());
    }

    // An orphaned file inside the cache directory is left alone.
    let orphan_file = cache_dir.join("orphan");
    assert!(fs::write(&orphan_file, b"orphan").is_ok());
    h.discard(&cache, &orphan_file);
    assert!(orphan_file.exists());

    // A trailing separator on a valid cached file leaves the file and entry
    // intact.
    h.discard(&cache, &with_separator(&cache_dir.join(EMPTY_FILE_SHA256)));

    // Non-ASCII and non-UTF-8 basenames inside the cache directory do not crash
    // and leave the cached entries intact.
    h.discard(&cache, &cache_dir.join("\u{e9}"));
    h.discard(
        &cache,
        &cache_dir.join(std::ffi::OsStr::from_bytes(b"\xff")),
    );

    // A key that is not 64 hex digits skips eviction and stays in the cache.
    h.discard(&cache, &cache_dir.join("hash"));
    cache.list_hashes_by_app_id(expect_hashes(&[
        ("appid", "hash"),
        ("appid2", EMPTY_FILE_SHA256),
    ]));
    h.run();
    assert!(cache_dir.is_dir());
    assert!(cache_dir.join("hash").exists());
    assert!(cache_dir.join(EMPTY_FILE_SHA256).exists());
}

#[test]
fn discard_eviction() {
    let h = Harness::new();
    let mismatched_sha256 = "e".repeat(SHA256_HEX_LENGTH);
    let missing_file_sha256 = "a".repeat(SHA256_HEX_LENGTH);
    let cache_dir = h.temp.temp_path("cache_dir");
    let cache = h.cache(Some(cache_dir.clone()));
    cache.put(
        &h.temp.make_file(),
        "appid",
        &mismatched_sha256,
        expect_path_exists(),
    );
    cache.put(
        &h.temp.make_file(),
        "appid2",
        EMPTY_FILE_SHA256,
        expect_path_exists(),
    );
    cache.put(
        &h.temp.make_file(),
        "appid3",
        &missing_file_sha256,
        expect_path_exists(),
    );
    h.run();
    assert!(fs::remove_file(cache_dir.join(&missing_file_sha256)).is_ok());

    // External paths do not evict cached entries, even when an entry's digest
    // does not match. An external file and its empty parent are deleted.
    let uncached_dir = h.temp.temp_path("uncached_dir");
    assert!(fs::create_dir_all(&uncached_dir).is_ok());
    let uncached_file = uncached_dir.join("file");
    assert!(fs::write(&uncached_file, b"data").is_ok());
    h.discard(&cache, &uncached_file);
    assert!(!uncached_file.exists());
    assert!(!uncached_dir.exists());

    // A nested path inside the cache directory is neither deleted nor treated
    // as a cached entry, even when its basename matches a mismatched entry.
    let nested_dir = cache_dir.join("sub");
    assert!(fs::create_dir_all(&nested_dir).is_ok());
    let nested_file = nested_dir.join(&mismatched_sha256);
    assert!(fs::write(&nested_file, b"nested").is_ok());
    h.discard(&cache, &nested_file);
    assert!(nested_file.exists());

    cache.list_hashes_by_app_id(expect_hashes(&[
        ("appid", mismatched_sha256.as_str()),
        ("appid2", EMPTY_FILE_SHA256),
        ("appid3", missing_file_sha256.as_str()),
    ]));
    h.run();

    // A valid entry whose SHA-256 matches its key is kept.
    h.discard(&cache, &cache_dir.join(EMPTY_FILE_SHA256));
    // A corrupted entry whose SHA-256 does not match its key is evicted.
    h.discard(&cache, &cache_dir.join(&mismatched_sha256));
    // An entry whose file is missing from disk is evicted from the metadata.
    h.discard(&cache, &cache_dir.join(&missing_file_sha256));
    // Discarding an evicted path is a no-op, and keeps the cache directory.
    h.discard(&cache, &cache_dir.join(&mismatched_sha256));

    cache.get_by_hash(
        &mismatched_sha256,
        expect_error(UnpackerError::CrxCacheFileNotCached),
    );
    cache.get_by_hash(
        &missing_file_sha256,
        expect_error(UnpackerError::CrxCacheFileNotCached),
    );
    cache.get_by_hash(EMPTY_FILE_SHA256, expect_path_exists());
    cache.list_hashes_by_app_id(expect_hashes(&[("appid2", EMPTY_FILE_SHA256)]));
    h.run();
    assert!(cache_dir.is_dir());
    assert!(!cache_dir.join(&mismatched_sha256).exists());
    assert!(cache_dir.join(EMPTY_FILE_SHA256).exists());
    assert_eq!(persisted_app_id(&cache_dir, &mismatched_sha256), None);
    assert_eq!(persisted_app_id(&cache_dir, &missing_file_sha256), None);
    assert_eq!(
        persisted_app_id(&cache_dir, EMPTY_FILE_SHA256),
        Some("appid2".to_string())
    );

    drop(cache);
    let cache2 = h.cache(Some(cache_dir.clone()));
    cache2.list_hashes_by_app_id(expect_hashes(&[("appid2", EMPTY_FILE_SHA256)]));
    h.run();
}

/// `path.AsEndingWithSeparator()`.
fn with_separator(path: &Path) -> PathBuf {
    PathBuf::from(format!("{}/", path.display()))
}
