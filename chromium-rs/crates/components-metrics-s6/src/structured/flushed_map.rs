// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/metrics/structured/flushed_map.{h,cc}`.
//!
//! The C++ does its file work on a background sequence, and replies on the
//! calling sequence. Here both run on one [`TaskQueue`] that the caller passes
//! in, in the order the C++ would post them. Callbacks and deferred operations
//! hold a [`Weak`] to the shared state, as the C++ holds a `WeakPtr`: once the
//! map is dropped, the pending work does nothing.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::token::{Random, SystemRandom};
use chromium_proto::components::metrics::structured::proto::event_storage::EventsProto;
use chromium_proto::third_party::metrics_proto::structured_data::StructuredEventProto;
use chromium_proto::wire::Message;
use components_metrics_s4::structured::lib::event_buffer::{
    EventBuffer, FlushError, FlushedCallback, FlushedKey,
};
use components_metrics_s4::structured::lib::resource_info::ResourceInfo;

/// `FlushedMap::Purge`'s callback: it gets the keys that were purged.
pub type PurgeCallback = Box<dyn FnOnce(&[FlushedKey])>;

/// The state that the map and its pending work share.
struct State {
    /// The directory where events are flushed.
    flushed_dir: PathBuf,
    /// All the keys for flushed events.
    keys: Vec<FlushedKey>,
    /// Manages the amount of resource used by the map.
    resource_info: ResourceInfo,
    /// Runs the file work, and the replies to it.
    task_queue: TaskQueue,
    /// Whether `keys` have been loaded from disk.
    is_initialized: bool,
    /// Operations that wait for initialization.
    deferred_operations: Vec<Box<dyn FnOnce()>>,
}

/// `metrics::structured::FlushedMap`: the events that were flushed to disk.
pub struct FlushedMap {
    state: Rc<RefCell<State>>,
}

impl FlushedMap {
    /// Constructs the map and starts loading the keys of the events that
    /// previous sessions flushed to `flushed_dir`. Loading runs on
    /// `task_queue`, so the keys are ready after the queue has run.
    pub fn new(flushed_dir: PathBuf, max_size_bytes: u64, task_queue: TaskQueue) -> Self {
        let state = Rc::new(RefCell::new(State {
            flushed_dir: flushed_dir.clone(),
            keys: Vec::new(),
            resource_info: ResourceInfo::new(max_size_bytes),
            task_queue: task_queue.clone(),
            is_initialized: false,
            deferred_operations: Vec::new(),
        }));
        let weak = Rc::downgrade(&state);
        let reply_queue = task_queue.clone();
        // `PostTaskAndReplyWithResult(BuildKeysFromDirOnBackgroundThread,
        // OnKeysLoaded)`.
        let _ = task_queue.post(move || {
            let keys = build_keys_from_dir(&flushed_dir);
            let _ = reply_queue.post(move || on_keys_loaded(&weak, keys));
        });
        Self { state }
    }

    /// Deletes all flushed events from disk. `callback` gets the keys that were
    /// purged.
    pub fn purge(&self, callback: Option<PurgeCallback>) {
        purge(&Rc::downgrade(&self.state), callback);
    }

    /// Flushes `buffer` to disk. `callback` gets the key that identifies the
    /// on-disk events.
    pub fn flush(
        &self,
        buffer: &mut dyn EventBuffer<StructuredEventProto>,
        callback: FlushedCallback,
    ) {
        // The path is generated before the flush, and the flush depends on the
        // buffer.
        let path = self.generate_file_path();
        let weak = Rc::downgrade(&self.state);
        buffer.flush(
            &path,
            Box::new(move |result| on_flushed(&weak, callback, result)),
        );
    }

    /// Reads the events stored at `key`. Does file I/O, so it should be called
    /// from a background thread.
    ///
    /// Returns `None` if the file could not be read. A file that does not hold
    /// an `EventsProto` gives empty events.
    pub fn read_key(key: &FlushedKey) -> Option<EventsProto> {
        let content = fs::read(&key.path).ok()?;
        Some(EventsProto::decode(&content).unwrap_or_default())
    }

    /// Deletes the events of `key`.
    pub fn delete_key(&self, key: &FlushedKey) {
        self.delete_keys(vec![key.clone()]);
    }

    /// Deletes a list of keys.
    pub fn delete_keys(&self, keys: Vec<FlushedKey>) {
        delete_keys(&Rc::downgrade(&self.state), keys);
    }

    /// The keys of the flushed events.
    pub fn keys(&self) -> Vec<FlushedKey> {
        self.state.borrow().keys.clone()
    }

    /// The resource usage of the map.
    pub fn resource_info(&self) -> ResourceInfo {
        self.state.borrow().resource_info
    }

    /// Whether the keys have been loaded from disk.
    pub fn is_initialized(&self) -> bool {
        self.state.borrow().is_initialized
    }

    /// Whether there are no keys.
    pub fn empty(&self) -> bool {
        self.state.borrow().keys.is_empty()
    }

    /// A new path under the flushed directory, named with a random UUID.
    fn generate_file_path(&self) -> PathBuf {
        let dir = self.state.borrow().flushed_dir.clone();
        dir.join(random_uuid_v4(&SystemRandom))
    }
}

/// `Purge`. Deferred until the keys are loaded.
fn purge(weak: &Weak<RefCell<State>>, callback: Option<PurgeCallback>) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    if !state.borrow().is_initialized {
        let weak = weak.clone();
        defer(&state, move || purge(&weak, callback));
        return;
    }
    let keys_copy = state.borrow().keys.clone();
    delete_keys(weak, keys_copy.clone());
    if let Some(callback) = callback {
        callback(&keys_copy);
    }
}

/// `DeleteKeys`. Deferred until the keys are loaded.
fn delete_keys(weak: &Weak<RefCell<State>>, keys_to_delete: Vec<FlushedKey>) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    if !state.borrow().is_initialized {
        let weak = weak.clone();
        defer(&state, move || delete_keys(&weak, keys_to_delete));
        return;
    }

    let mut paths_to_delete_set: BTreeSet<PathBuf> =
        keys_to_delete.iter().map(|key| key.path.clone()).collect();
    let mut paths_to_delete_on_disk = Vec::new();
    let task_queue = {
        let mut guard = state.borrow_mut();
        let guard = &mut *guard;
        let mut updated_keys = Vec::with_capacity(guard.keys.len());
        for key in guard.keys.drain(..) {
            // Erasing the path from the set tells whether the key is to be
            // deleted.
            if paths_to_delete_set.remove(&key.path) {
                // It is deleted from disk, and its resource use is released.
                paths_to_delete_on_disk.push(key.path.clone());
                // C++ subtracts from an unsigned count, so this wraps too.
                guard.resource_info.used_size_bytes = guard
                    .resource_info
                    .used_size_bytes
                    .wrapping_sub(key.size as u64);
            } else {
                updated_keys.push(key);
            }
        }
        guard.keys = updated_keys;
        guard.task_queue.clone()
    };
    // Any paths left in `paths_to_delete_set` were not found in the keys. The
    // C++ logs each of them.

    if paths_to_delete_on_disk.is_empty() {
        return;
    }
    let _ = task_queue.post(move || delete_files_on_background_thread(paths_to_delete_on_disk));
}

/// `OnFlushed`. The flush result is handled once the keys are loaded.
fn on_flushed(
    weak: &Weak<RefCell<State>>,
    callback: FlushedCallback,
    key: Result<FlushedKey, FlushError>,
) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    if !state.borrow().is_initialized {
        let weak = weak.clone();
        defer(&state, move || on_flushed(&weak, callback, key));
        return;
    }
    let key = match key {
        Err(error) => {
            // LOG(ERROR) "Flush failed with error".
            callback(Err(error));
            return;
        }
        Ok(key) => key,
    };

    // A key that is already in `keys` was loaded from disk during
    // initialization.
    let already_known = state.borrow().keys.iter().any(|k| k.path == key.path);
    if already_known {
        callback(Ok(key));
        return;
    }

    // Keep track of the key, and check whether there is room for its data.
    let under_quota = {
        let mut guard = state.borrow_mut();
        guard.keys.push(key.clone());
        let under_quota = guard.resource_info.has_room(key.size as u64);
        // The flush has used the resources, whether or not they fit.
        guard.resource_info.consume(key.size as u64);
        under_quota
    };

    // If this flush exceeds the quota, the key is not returned, but it stays in
    // `keys`.
    if under_quota {
        callback(Ok(key));
    } else {
        callback(Err(FlushError::QuotaExceeded));
    }
}

/// `OnKeysLoaded`: takes the keys from disk, then runs the deferred operations.
fn on_keys_loaded(weak: &Weak<RefCell<State>>, keys: Vec<FlushedKey>) {
    let Some(state) = weak.upgrade() else {
        return;
    };
    {
        let mut guard = state.borrow_mut();
        for key in &keys {
            guard.resource_info.consume(key.size as u64);
        }
        guard.keys = keys;
        guard.is_initialized = true;
    }
    let operations = std::mem::take(&mut state.borrow_mut().deferred_operations);
    for operation in operations {
        operation();
    }
}

/// Queues `operation` until the keys are loaded.
fn defer(state: &Rc<RefCell<State>>, operation: impl FnOnce() + 'static) {
    state
        .borrow_mut()
        .deferred_operations
        .push(Box::new(operation));
}

/// `BuildKeysFromDirOnBackgroundThread`: the keys of the files in `dir`, oldest
/// first. An empty list if the directory cannot be created.
fn build_keys_from_dir(dir: &Path) -> Vec<FlushedKey> {
    if fs::create_dir_all(dir).is_err() {
        // LOG(ERROR) "Failed to create directory for flushed events".
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut keys = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        // Only files: a directory is not a flushed event.
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let Ok(metadata) = fs::metadata(&path) else {
            // LOG(ERROR) "Failed to get file info".
            continue;
        };
        keys.push(FlushedKey {
            size: metadata.len() as i64,
            path,
            creation_time: ctime(&metadata),
        });
    }
    // The C++ sorts with std::sort, which is not stable. A stable sort keeps
    // the order of files with the same time.
    keys.sort_by_key(|key| key.creation_time);
    keys
}

/// `base::File::Info::creation_time` on Linux: the status change time.
fn ctime(metadata: &fs::Metadata) -> Time {
    let seconds = metadata.ctime();
    let nanos = metadata.ctime_nsec();
    let micros = nanos / 1_000;
    Time::UNIX_EPOCH + TimeDelta::from_secs(seconds) + TimeDelta::from_micros(micros)
}

/// `DeleteFilesOnBackgroundThread`.
fn delete_files_on_background_thread(paths: Vec<PathBuf>) {
    for path in paths {
        // base::DeleteFile: the result is not used.
        let _ = fs::remove_file(path);
    }
}

/// `base::Uuid::GenerateRandomV4().AsLowercaseString()`: 8-4-4-4-12 hex digits,
/// with the version and variant bits set.
fn random_uuid_v4(random: &dyn Random) -> String {
    let mut bytes = [0_u8; 16];
    bytes[..8].copy_from_slice(&random.next_u64().to_be_bytes());
    bytes[8..].copy_from_slice(&random.next_u64().to_be_bytes());
    if let Some(byte) = bytes.get_mut(6) {
        *byte = (*byte & 0x0f) | 0x40;
    }
    if let Some(byte) = bytes.get_mut(8) {
        *byte = (*byte & 0x3f) | 0x80;
    }
    let mut text = String::with_capacity(36);
    for (index, byte) in bytes.iter().enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::path::Path;
    use std::rc::Rc;
    use std::time::Duration;

    use chromium_base::time::Time;
    use components_metrics_s4::structured::lib::event_buffer::EventBufferResult;

    use super::*;

    /// A buffer that keeps its events in memory, and flushes them as an
    /// `EventsProto`.
    struct TestEventBuffer {
        events: Vec<StructuredEventProto>,
        resource_info: ResourceInfo,
    }

    impl TestEventBuffer {
        fn new(ids: &[u64]) -> Self {
            let mut buffer = Self {
                events: Vec::new(),
                resource_info: ResourceInfo::new(1024),
            };
            for &id in ids {
                assert_eq!(
                    EventBufferResult::Ok,
                    buffer.add_event(build_test_event(id))
                );
            }
            buffer
        }

        fn events_proto(&self) -> EventsProto {
            EventsProto {
                events: self.events.clone(),
                ..EventsProto::default()
            }
        }
    }

    impl EventBuffer<StructuredEventProto> for TestEventBuffer {
        fn add_event(&mut self, event: StructuredEventProto) -> EventBufferResult {
            self.events.push(event);
            EventBufferResult::Ok
        }

        fn purge(&mut self) {
            self.events.clear();
        }

        fn size(&self) -> u64 {
            self.events.len() as u64
        }

        fn serialize(&mut self) -> Vec<StructuredEventProto> {
            self.events.clone()
        }

        fn flush(&mut self, path: &Path, callback: FlushedCallback) {
            let content = self.events_proto().encode();
            fs::write(path, &content).expect("write the flushed events");
            callback(Ok(FlushedKey {
                size: content.len() as i64,
                path: path.to_path_buf(),
                creation_time: Time::UNIX_EPOCH,
            }));
        }

        fn resource_info(&self) -> &ResourceInfo {
            &self.resource_info
        }
    }

    fn build_test_event(id: u64) -> StructuredEventProto {
        StructuredEventProto {
            device_project_id: Some(id),
            ..StructuredEventProto::default()
        }
    }

    /// A directory that is removed when dropped.
    struct TestDir {
        path: PathBuf,
    }

    impl TestDir {
        fn new(test_name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "components-metrics-s6-flushed-{}-{test_name}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create the test directory");
            Self { path }
        }

        /// The flushed directory, which the map creates or reads.
        fn events_dir(&self) -> PathBuf {
            self.path.join("events")
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn write_to_disk(path: &Path, events: &EventsProto) {
        fs::write(path, events.encode()).expect("write the events");
    }

    fn build_key(path: &Path) -> FlushedKey {
        let metadata = fs::metadata(path).expect("metadata");
        FlushedKey {
            size: metadata.len() as i64,
            path: path.to_path_buf(),
            creation_time: ctime(&metadata),
        }
    }

    fn build_events_proto(ids: &[u64]) -> EventsProto {
        EventsProto {
            events: ids.iter().map(|&id| build_test_event(id)).collect(),
            ..EventsProto::default()
        }
    }

    /// The results that a flush callback has recorded.
    type Results = Rc<RefCell<Vec<Result<FlushedKey, FlushError>>>>;

    /// Records the result of a flush, so that a test can check it.
    fn recording_callback() -> (FlushedCallback, Results) {
        let results = Rc::new(RefCell::new(Vec::new()));
        let sink = results.clone();
        let callback: FlushedCallback = Box::new(move |result| sink.borrow_mut().push(result));
        (callback, results)
    }

    fn new_map(dir: &TestDir, max_size: u64, queue: &TaskQueue) -> FlushedMap {
        FlushedMap::new(dir.events_dir(), max_size, queue.clone())
    }

    #[test]
    fn flush_file() {
        let dir = TestDir::new("flush_file");
        let queue = TaskQueue::default();
        let map = new_map(&dir, 2048, &queue);
        queue.run_until_idle();
        let mut buffer = TestEventBuffer::new(&[1, 2, 3]);
        let (callback, results) = recording_callback();
        map.flush(&mut buffer, callback);
        queue.run_until_idle();

        let results = results.borrow();
        let Some(Ok(flushed)) = results.first() else {
            panic!("the flush should succeed");
        };
        assert!(flushed.path.exists());
        let keys = map.keys();
        assert_eq!(1, keys.len());
        let file_size = fs::metadata(&keys[0].path).expect("metadata").len();
        assert_eq!(file_size as i64, keys[0].size);
    }

    #[test]
    fn read_file() {
        let dir = TestDir::new("read_file");
        let queue = TaskQueue::default();
        let map = new_map(&dir, 2048, &queue);
        queue.run_until_idle();
        let mut buffer = TestEventBuffer::new(&[1, 2, 3]);
        let events = buffer.events_proto();
        let (callback, _results) = recording_callback();
        map.flush(&mut buffer, callback);
        queue.run_until_idle();

        let key = map.keys().remove(0);
        let read_events = FlushedMap::read_key(&key).expect("the key should be read");
        assert_eq!(read_events.events.len(), events.events.len());
        for (read, original) in read_events.events.iter().zip(&events.events) {
            assert_eq!(read.device_project_id(), original.device_project_id());
        }
    }

    #[test]
    fn read_key_missing_file() {
        let dir = TestDir::new("read_key_missing_file");
        let key = FlushedKey {
            size: 0,
            path: dir.events_dir().join("nonexistent"),
            creation_time: Time::UNIX_EPOCH,
        };
        assert_eq!(None, FlushedMap::read_key(&key));
    }

    #[test]
    fn unique_flushes() {
        let dir = TestDir::new("unique_flushes");
        let queue = TaskQueue::default();
        let map = new_map(&dir, 2048, &queue);
        queue.run_until_idle();
        let mut events = TestEventBuffer::new(&[1, 2, 3]);
        let (callback, _results) = recording_callback();
        map.flush(&mut events, callback);
        queue.run_until_idle();
        let mut events2 = TestEventBuffer::new(&[4, 5, 6]);
        let (callback, _results) = recording_callback();
        map.flush(&mut events2, callback);
        queue.run_until_idle();

        let keys = map.keys();
        assert_eq!(2, keys.len());
        assert_ne!(keys[0].path, keys[1].path);
    }

    #[test]
    fn delete_key() {
        let dir = TestDir::new("delete_key");
        let queue = TaskQueue::default();
        let map = new_map(&dir, 2048, &queue);
        queue.run_until_idle();
        let mut events = TestEventBuffer::new(&[1, 2, 3]);
        let (callback, _results) = recording_callback();
        map.flush(&mut events, callback);
        queue.run_until_idle();

        let keys = map.keys();
        assert_eq!(1, keys.len());
        let key = keys[0].clone();
        assert!(key.path.exists());
        map.delete_key(&key);
        queue.run_until_idle();
        assert!(!key.path.exists());
    }

    #[test]
    fn load_previous_session_keys() {
        let dir = TestDir::new("load_previous_session_keys");
        fs::create_dir_all(dir.events_dir()).expect("create the directory");
        let path1 = dir.events_dir().join("events");
        let path2 = dir.events_dir().join("events2");
        write_to_disk(&path1, &build_events_proto(&[1, 2, 3]));
        // Force a small difference in the creation time of the two files.
        std::thread::sleep(Duration::from_secs(1));
        write_to_disk(&path2, &build_events_proto(&[4, 5, 6]));

        let queue = TaskQueue::default();
        let map = new_map(&dir, 2048, &queue);
        queue.run_until_idle();

        let keys = map.keys();
        assert_eq!(2, keys.len());
        let paths: Vec<PathBuf> = keys.iter().map(|key| key.path.clone()).collect();
        assert_eq!(vec![path1, path2], paths);
    }

    #[test]
    fn exceed_quota() {
        let dir = TestDir::new("exceed_quota");
        let queue = TaskQueue::default();
        let map = new_map(&dir, 64, &queue);
        queue.run_until_idle();

        let mut events = TestEventBuffer::new(&[1, 2, 3]);
        let (callback, first) = recording_callback();
        map.flush(&mut events, callback);
        queue.run_until_idle();
        assert!(matches!(first.borrow().first(), Some(Ok(_))));

        let mut events2 = TestEventBuffer::new(&[1, 2, 3]);
        let (callback, second) = recording_callback();
        map.flush(&mut events2, callback);
        queue.run_until_idle();
        assert_eq!(
            Some(&Err(FlushError::QuotaExceeded)),
            second.borrow().first()
        );
    }

    #[test]
    fn defer_purge_before_init() {
        let dir = TestDir::new("defer_purge_before_init");
        fs::create_dir_all(dir.events_dir()).expect("create the directory");
        let path = dir.events_dir().join("events");
        write_to_disk(&path, &build_events_proto(&[1, 2, 3]));

        let queue = TaskQueue::default();
        let map = new_map(&dir, 2048, &queue);
        let purged = Rc::new(Cell::new(None));
        let sink = purged.clone();
        map.purge(Some(Box::new(move |keys: &[FlushedKey]| {
            sink.set(Some(keys.len()));
        })));
        queue.run_until_idle();

        assert!(map.keys().is_empty());
        assert!(!path.exists());
        assert_eq!(Some(1), purged.get());
    }

    #[test]
    fn defer_delete_key_before_init() {
        let dir = TestDir::new("defer_delete_key_before_init");
        fs::create_dir_all(dir.events_dir()).expect("create the directory");
        let path = dir.events_dir().join("events");
        write_to_disk(&path, &build_events_proto(&[1, 2, 3]));

        let queue = TaskQueue::default();
        let map = new_map(&dir, 2048, &queue);
        map.delete_key(&build_key(&path));
        queue.run_until_idle();

        assert!(map.keys().is_empty());
        assert!(!path.exists());
    }

    #[test]
    fn defer_flush_before_init() {
        // The directory is created here, because the flush happens before the
        // map has created it.
        let dir = TestDir::new("defer_flush_before_init");
        fs::create_dir_all(dir.events_dir()).expect("create the directory");

        let queue = TaskQueue::default();
        let map = new_map(&dir, 2048, &queue);
        let mut buffer = TestEventBuffer::new(&[1, 2, 3]);
        let (callback, results) = recording_callback();
        map.flush(&mut buffer, callback);
        queue.run_until_idle();

        let results = results.borrow();
        let Some(Ok(key)) = results.first() else {
            panic!("the flush callback should have run with a key");
        };
        assert!(key.path.exists());
        assert_eq!(1, map.keys().len());
    }

    #[test]
    fn delete_keys_with_missing_keys() {
        let dir = TestDir::new("delete_keys_with_missing_keys");
        let queue = TaskQueue::default();
        let map = new_map(&dir, 2048, &queue);
        queue.run_until_idle();

        let mut buffer1 = TestEventBuffer::new(&[1]);
        let (callback, _results) = recording_callback();
        map.flush(&mut buffer1, callback);
        let mut buffer2 = TestEventBuffer::new(&[2]);
        let (callback, results2) = recording_callback();
        map.flush(&mut buffer2, callback);
        queue.run_until_idle();

        assert_eq!(2, map.keys().len());
        let path2 = match results2.borrow().first() {
            Some(Ok(key)) => key.path.clone(),
            _ => panic!("the second flush should succeed"),
        };

        let missing_key = FlushedKey {
            size: 0,
            path: dir.events_dir().join("missing"),
            creation_time: Time::UNIX_EPOCH,
        };
        let keys = map.keys();
        map.delete_keys(vec![keys[0].clone(), missing_key]);
        queue.run_until_idle();

        let remaining = map.keys();
        assert_eq!(1, remaining.len());
        assert_eq!(path2, remaining[0].path);
    }

    #[test]
    fn defer_multiple_operations() {
        // Two files are on disk before the map starts.
        let dir = TestDir::new("defer_multiple_operations");
        fs::create_dir_all(dir.events_dir()).expect("create the directory");
        let path1 = dir.events_dir().join("events1");
        let path2 = dir.events_dir().join("events2");
        write_to_disk(&path1, &build_events_proto(&[1, 2, 3]));
        write_to_disk(&path2, &build_events_proto(&[4, 5, 6]));

        let queue = TaskQueue::default();
        let map = new_map(&dir, 2048, &queue);
        // Before the map is initialized, one key is deleted and a new buffer is
        // flushed.
        map.delete_key(&build_key(&path1));
        let mut buffer = TestEventBuffer::new(&[7, 8, 9]);
        let (callback, _results) = recording_callback();
        map.flush(&mut buffer, callback);
        queue.run_until_idle();

        // After initialization there are two keys: the one that was not deleted,
        // and the new one.
        let keys = map.keys();
        assert_eq!(2, keys.len());
        assert!(keys.iter().any(|key| key.path == path2));
        assert!(keys.iter().all(|key| key.path != path1));
    }

    #[test]
    fn random_uuid_has_the_v4_form() {
        let random = chromium_base::token::TestRandom::default();
        let uuid = random_uuid_v4(&random);
        assert_eq!(36, uuid.len());
        let parts: Vec<&str> = uuid.split('-').collect();
        assert_eq!(
            vec![8, 4, 4, 4, 12],
            parts.iter().map(|p| p.len()).collect::<Vec<_>>()
        );
        assert!(parts[2].starts_with('4'));
        assert!(matches!(
            parts[3].chars().next(),
            Some('8' | '9' | 'a' | 'b')
        ));
        assert!(uuid
            .chars()
            .all(|c| c == '-' || c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    }
}
