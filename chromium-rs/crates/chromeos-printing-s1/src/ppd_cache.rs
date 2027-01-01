// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/printing/ppd_cache.h` and `.cc`.
//!
//! The cache stores each entry in a file named after the hex SHA-256 of its
//! key. The file holds the contents followed by their SHA-256 digest. The C++
//! runs the file operations on task runners. Here each runner is a
//! [`TaskQueue`], which runs on the thread that runs the queue.
//!
//! The SHA-256 computation is taken from the caller as a [`Primitives`] value,
//! since this crate has no cryptography of its own. The keys and contents are
//! bytes, as in C++.

use crate::printing_constants::MAX_PPD_SIZE_BYTES;
use chromium_base::strings::hex_encode;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use crypto_s1::primitives::Primitives;
use crypto_s1::sha2::{sha256_hash_string, SHA256_LENGTH};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The result of [`PpdCache::find`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FindResult {
    /// Did we find something? If this is false, none of the other fields are
    /// valid.
    pub success: bool,
    /// How old is this entry? Zero on failure.
    pub age: TimeDelta,
    /// Contents of the entry. Empty on failure.
    pub contents: Vec<u8>,
}

/// The callback of [`PpdCache::find`].
pub type FindCallback = Box<dyn FnOnce(&FindResult)>;

/// The interface of the cache. Each call runs its file operation on a task
/// runner.
pub trait PpdCache {
    /// Starts a find for the entry with `key`. `cb` is run with the result.
    fn find(&self, key: &[u8], cb: FindCallback);

    /// Stores `contents` under `key`. The file operation completes later.
    fn store(&self, key: &[u8], contents: &[u8]);

    /// Stores `contents` under `key`, and changes the file's last modified
    /// time to `age` before now.
    fn store_for_testing(&self, key: &[u8], contents: &[u8], age: TimeDelta);
}

/// Returns the time that is `micros` microseconds after the Unix epoch. Negative
/// values are before the epoch.
fn time_from_micros(micros: i64) -> SystemTime {
    let magnitude = Duration::from_micros(micros.unsigned_abs());
    if micros >= 0 {
        UNIX_EPOCH + magnitude
    } else {
        UNIX_EPOCH - magnitude
    }
}

/// Returns the number of microseconds from the Unix epoch to `time`.
fn micros_from_time(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_micros()).unwrap_or(i64::MAX),
        Err(before) => {
            let micros = i64::try_from(before.duration().as_micros()).unwrap_or(i64::MAX);
            -micros
        }
    }
}

/// `Time::Now() - delta`, as a time.
fn now_minus(delta: TimeDelta) -> SystemTime {
    time_from_micros(micros_from_time(SystemTime::now()).saturating_sub(delta.in_micros()))
}

/// `FilePathForKey`: the file of `key` in `base_dir`.
fn file_path_for_key(primitives: &dyn Primitives, base_dir: &Path, key: &[u8]) -> PathBuf {
    base_dir.join(hex_encode(&sha256_hash_string(primitives, key)))
}

/// `MaybeCreateCache`: creates the directory when it is missing. A failure is
/// ignored, as in C++.
fn maybe_create_cache(base_dir: &Path) {
    if !base_dir.exists() {
        let _ = fs::create_dir_all(base_dir);
    }
}

/// `FindImpl`: reads and checks the entry of `key`.
fn find_impl(primitives: &dyn Primitives, cache_dir: &Path, key: &[u8]) -> FindResult {
    let mut result = FindResult::default();
    if !cache_dir.exists() {
        return result;
    }
    let Ok(mut file) = fs::File::open(file_path_for_key(primitives, cache_dir, key)) else {
        return result;
    };
    let Ok(metadata) = file.metadata() else {
        return result;
    };
    let Ok(last_modified) = metadata.modified() else {
        return result;
    };
    let size = metadata.len();
    let digest_length = SHA256_LENGTH as u64;
    let max_size = MAX_PPD_SIZE_BYTES as u64 + digest_length;
    if size < digest_length || size > max_size {
        return result;
    }
    let Ok(size) = usize::try_from(size) else {
        return result;
    };
    let mut buf = vec![0u8; size];
    if file.read_exact(&mut buf).is_err() {
        return result;
    }
    let split = buf.len() - SHA256_LENGTH;
    let (contents, checksum) = buf.split_at(split);
    // The C++ logs an error for a bad checksum. Logging is left out.
    if sha256_hash_string(primitives, contents) != checksum {
        return result;
    }
    result.success = true;
    result.age = TimeDelta::from_micros(
        micros_from_time(SystemTime::now()).saturating_sub(micros_from_time(last_modified)),
    );
    result.contents = contents.to_vec();
    result
}

/// `StoreImpl`: writes `contents` and its digest to the file of `key`.
fn store_impl(
    primitives: &dyn Primitives,
    cache_dir: &Path,
    key: &[u8],
    contents: &[u8],
    age: TimeDelta,
) {
    maybe_create_cache(cache_dir);
    // The C++ logs an error and does not store a large entry.
    if contents.len() > MAX_PPD_SIZE_BYTES {
        return;
    }
    let path = file_path_for_key(primitives, cache_dir, key);
    let checksum = sha256_hash_string(primitives, contents);
    let created = fs::File::create(&path).and_then(|mut file| {
        file.write_all(contents)?;
        file.write_all(&checksum)?;
        Ok(file)
    });
    match created {
        Ok(file) => {
            if age != TimeDelta::ZERO {
                let mod_time = now_minus(age);
                let times = fs::FileTimes::new()
                    .set_accessed(mod_time)
                    .set_modified(mod_time);
                // A failure to set the times is ignored, as in C++.
                let _ = file.set_times(times);
            }
        }
        Err(_) => {
            // The C++ logs an error and removes the partial file.
            let _ = fs::remove_file(&path);
        }
    }
}

/// `PpdCacheImpl`: the cache that the runners serve.
struct PpdCacheImpl {
    cache_base_dir: PathBuf,
    primitives: Rc<dyn Primitives>,
    fetch_task_runner: TaskQueue,
    store_task_runner: TaskQueue,
}

impl PpdCacheImpl {
    /// The constructor of the C++ class.
    fn new(
        cache_base_dir: &Path,
        fetch_task_runner: TaskQueue,
        store_task_runner: TaskQueue,
        primitives: Rc<dyn Primitives>,
    ) -> Self {
        Self {
            cache_base_dir: cache_base_dir.to_path_buf(),
            primitives,
            fetch_task_runner,
            store_task_runner,
        }
    }
}

impl PpdCache for PpdCacheImpl {
    fn find(&self, key: &[u8], cb: FindCallback) {
        let primitives = Rc::clone(&self.primitives);
        let cache_dir = self.cache_base_dir.clone();
        let key = key.to_vec();
        self.fetch_task_runner.post(move || {
            let result = find_impl(primitives.as_ref(), &cache_dir, &key);
            cb(&result);
        });
    }

    fn store(&self, key: &[u8], contents: &[u8]) {
        self.store_for_testing(key, contents, TimeDelta::ZERO);
    }

    fn store_for_testing(&self, key: &[u8], contents: &[u8], age: TimeDelta) {
        let primitives = Rc::clone(&self.primitives);
        let cache_dir = self.cache_base_dir.clone();
        let key = key.to_vec();
        let contents = contents.to_vec();
        self.store_task_runner.post(move || {
            store_impl(primitives.as_ref(), &cache_dir, &key, &contents, age);
        });
    }
}

/// Creates a cache that stores its state in `cache_base_dir`. The directory is
/// created the first time that the cache stores something.
pub fn create(cache_base_dir: &Path, primitives: Rc<dyn Primitives>) -> Rc<dyn PpdCache> {
    Rc::new(PpdCacheImpl::new(
        cache_base_dir,
        TaskQueue::default(),
        TaskQueue::default(),
        primitives,
    ))
}

/// Creates a cache whose finds and stores run on `io_task_runner`.
pub fn create_for_testing(
    cache_base_dir: &Path,
    io_task_runner: TaskQueue,
    primitives: Rc<dyn Primitives>,
) -> Rc<dyn PpdCache> {
    Rc::new(PpdCacheImpl::new(
        cache_base_dir,
        io_task_runner.clone(),
        io_task_runner,
        primitives,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;
    use std::cell::{Cell, RefCell};
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A temporary directory, removed when dropped.
    struct ScopedTempDir {
        path: PathBuf,
    }

    impl ScopedTempDir {
        fn new() -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "ppd-cache-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::SeqCst)
            ));
            fs::create_dir_all(&path).unwrap();
            Self { path }
        }
    }

    impl Drop for ScopedTempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    /// Makes a cache in a subdirectory that does not exist yet, which tests
    /// the lazy creation of the directory.
    fn create_test_cache(queue: &TaskQueue, dir: &ScopedTempDir) -> Rc<dyn PpdCache> {
        create_for_testing(
            &dir.path.join("Cache"),
            queue.clone(),
            Rc::new(ReferencePrimitives),
        )
    }

    /// Finds `key`, runs the queue, and returns what the callback captured.
    fn find_and_run(
        queue: &TaskQueue,
        cache: &dyn PpdCache,
        key: &[u8],
    ) -> Rc<RefCell<Vec<FindResult>>> {
        let captured = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&captured);
        cache.find(
            key,
            Box::new(move |result| sink.borrow_mut().push(result.clone())),
        );
        queue.run_until_idle();
        captured
    }

    #[test]
    fn simple_miss() {
        let dir = ScopedTempDir::new();
        let queue = TaskQueue::default();
        let cache = create_test_cache(&queue, &dir);
        let captured = find_and_run(&queue, cache.as_ref(), b"foo");
        let captured = captured.borrow();
        assert_eq!(captured.len(), 1);
        assert!(!captured[0].success);
    }

    #[test]
    fn miss_then_hit() {
        let dir = ScopedTempDir::new();
        let queue = TaskQueue::default();
        let cache = create_test_cache(&queue, &dir);
        let test_key = b"My totally awesome key";
        let test_key2 = b"A different key";
        let test_contents = b"Like, totally awesome contents";

        let first = find_and_run(&queue, cache.as_ref(), test_key);
        assert_eq!(first.borrow().len(), 1);
        assert!(!first.borrow()[0].success);

        cache.store(test_key, test_contents);
        queue.run_until_idle();

        let second = find_and_run(&queue, cache.as_ref(), test_key);
        assert_eq!(second.borrow().len(), 1);
        let hit = second.borrow()[0].clone();
        assert!(hit.success);
        assert_eq!(hit.contents, test_contents);
        assert!(hit.age < TimeDelta::from_secs(5 * 60));

        let third = find_and_run(&queue, cache.as_ref(), test_key2);
        assert_eq!(third.borrow().len(), 1);
        assert!(!third.borrow()[0].success);
    }

    #[test]
    fn hit_age() {
        let dir = ScopedTempDir::new();
        let queue = TaskQueue::default();
        let cache = create_test_cache(&queue, &dir);
        let test_key = b"My totally awesome key";
        let test_contents = b"Like, totally awesome contents";
        cache.store(test_key, test_contents);
        queue.run_until_idle();

        let captured = find_and_run(&queue, cache.as_ref(), test_key);
        let captured = captured.borrow();
        assert_eq!(captured.len(), 1);
        // The age should be well under a second, but accept anything under an hour.
        assert!(captured[0].age < TimeDelta::from_secs(60 * 60));
    }

    #[test]
    fn store_for_testing_sets_the_age() {
        let dir = ScopedTempDir::new();
        let queue = TaskQueue::default();
        let cache = create_test_cache(&queue, &dir);
        let key = b"aged key";
        cache.store_for_testing(key, b"old contents", TimeDelta::from_secs(3 * 60 * 60));
        queue.run_until_idle();
        let captured = find_and_run(&queue, cache.as_ref(), key);
        let hit = captured.borrow()[0].clone();
        assert!(hit.success);
        assert!(hit.age >= TimeDelta::from_secs(2 * 60 * 60));
    }

    #[test]
    fn find_callback_runs_once() {
        let dir = ScopedTempDir::new();
        let queue = TaskQueue::default();
        let cache = create_test_cache(&queue, &dir);
        let calls = Rc::new(Cell::new(0));
        let counter = Rc::clone(&calls);
        cache.find(b"k", Box::new(move |_| counter.set(counter.get() + 1)));
        assert_eq!(calls.get(), 0);
        queue.run_until_idle();
        assert_eq!(calls.get(), 1);
    }
}
