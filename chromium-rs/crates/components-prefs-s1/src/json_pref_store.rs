// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `JsonPrefStore`, from `components/prefs/json_pref_store.h` and `.cc`.
//!
//! This port runs on one task queue. Reads and writes that C++ runs on a
//! background thread run on that queue instead. Preloading reads the files
//! when `preload_prefs` is called, not on a thread pool, and `read_prefs` takes
//! a preloaded result first, as the C++ `ReadPrefs()` does.

use crate::dotted_path::{
    extract_by_dotted_path, find_by_dotted_path, find_by_dotted_path_mut, set_by_dotted_path,
};
use crate::important_file_writer::{
    restore_missing_file_if_needed, BackgroundDataSerializer, ImportantFileWriter,
};
use crate::persistent_pref_store::{PersistentPrefStore, PrefReadError, ReadErrorDelegate};
use crate::pref_filter::{OnWriteCallbackPair, PostFilterOnLoadCallback, PrefFilter};
use crate::pref_store::{PrefStore, PrefStoreObserver};
use crate::writeable_pref_store::{
    WriteablePrefStore, DEFAULT_PREF_WRITE_FLAGS, LOSSY_PREF_WRITE_FLAG,
};
use crate::{Dict, Value};
use chromium_base::feature::{Feature, FeatureList};
use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

/// `prefs::kSkipRestoreMissingPrefFile`. Off by default.
pub const SKIP_RESTORE_MISSING_PREF_FILE: Feature = Feature {
    name: "SkipRestoreMissingPrefFile",
    enabled_by_default: false,
};

/// The result of reading the file, as `JsonPrefStore::ReadResult`.
pub struct ReadResult {
    pub value: Option<Value>,
    pub error: PrefReadError,
    pub no_dir: bool,
    pub num_bytes_read: usize,
}

/// Why the file could not be turned into a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeserializeError {
    AccessDenied,
    CannotReadFile,
    NoSuchFile,
    /// The text is not JSON. Other errors also end up here, as in C++.
    Parse,
}

/// Reads and parses the file at `path`. The second value is the error, if any.
fn deserialize_json_file(path: &Path) -> (Option<Value>, Option<DeserializeError>, usize) {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            let kind = match error.kind() {
                std::io::ErrorKind::NotFound => DeserializeError::NoSuchFile,
                std::io::ErrorKind::PermissionDenied => DeserializeError::AccessDenied,
                _ => DeserializeError::CannotReadFile,
            };
            return (None, Some(kind), 0);
        }
    };
    let size = bytes.len();
    let value = String::from_utf8(bytes)
        .ok()
        .and_then(|text| Value::from_json(&text));
    match value {
        Some(value) => (Some(value), None, size),
        None => (None, Some(DeserializeError::Parse), size),
    }
}

/// `BackupPrefsFile`: moves the file aside, as "<name>.bad". Returns whether a
/// backup already existed.
fn backup_prefs_file(path: &Path) -> bool {
    let bad = path.with_extension("bad");
    let bad_existed = bad.exists();
    // The result is ignored, as `base::Move` is in C++.
    let _ = std::fs::rename(path, bad);
    bad_existed
}

/// `HandleReadErrors`: the read error for `value`, after a backup if the file
/// was corrupt.
fn handle_read_errors(
    value: Option<&Value>,
    path: &Path,
    error: Option<DeserializeError>,
) -> PrefReadError {
    let Some(value) = value else {
        return match error {
            Some(DeserializeError::AccessDenied) => PrefReadError::AccessDenied,
            Some(DeserializeError::CannotReadFile) => PrefReadError::FileOther,
            Some(DeserializeError::NoSuchFile) => PrefReadError::NoFile,
            // JSON errors mean the file is corrupt. It is moved aside, and the
            // store continues with empty preferences.
            Some(DeserializeError::Parse) | None => {
                if backup_prefs_file(path) {
                    PrefReadError::JsonRepeat
                } else {
                    PrefReadError::JsonParse
                }
            }
        };
    };
    if value.as_dict().is_none() {
        return PrefReadError::JsonType;
    }
    PrefReadError::None
}

/// `ShouldRestoreMissingFile`. Without a feature list, the feature is not
/// known, so the file is restored, as C++ does before `FeatureList` is set up.
fn should_restore_missing_file(features: Option<&FeatureList>) -> bool {
    match features {
        None => true,
        Some(features) => !features.is_enabled(&SKIP_RESTORE_MISSING_PREF_FILE),
    }
}

/// `ReadPrefsFromDisk`.
fn read_prefs_from_disk(path: &Path, restore_missing_file: bool) -> ReadResult {
    if restore_missing_file {
        restore_missing_file_if_needed(path);
    }
    let (value, error, num_bytes_read) = deserialize_json_file(path);
    let error = handle_read_errors(value.as_ref(), path, error);
    let no_dir = !path.parent().is_some_and(Path::exists);
    ReadResult {
        value,
        error,
        no_dir,
        num_bytes_read,
    }
}

/// `DoSerialize`: the JSON text of `value`.
fn do_serialize(value: &Value) -> String {
    value.to_json()
}

/// Called with the result of a write: runs `on_next_write_callback`, then
/// `on_next_write_reply` on `reply_queue`.
fn post_write_callback(
    on_next_write_callback: Option<Box<dyn FnOnce(bool)>>,
    on_next_write_reply: Box<dyn FnOnce(bool)>,
    reply_queue: TaskQueue,
) -> Box<dyn FnOnce(bool)> {
    Box::new(move |write_success| {
        if let Some(callback) = on_next_write_callback {
            callback(write_success);
        }
        reply_queue.post(move || on_next_write_reply(write_success));
    })
}

/// A preference store that is a JSON file.
pub struct JsonPrefStore {
    weak_self: Weak<JsonPrefStore>,
    path: PathBuf,
    task_queue: TaskQueue,
    feature_list: RefCell<Option<FeatureList>>,
    prefs: RefCell<Dict>,
    read_only: Cell<bool>,
    writer: ImportantFileWriter,
    pref_filter: Option<Rc<RefCell<dyn PrefFilter>>>,
    observers: ObserverList<dyn PrefStoreObserver>,
    /// `None` if no delegate was set. `Some(None)` if it was set to nothing.
    error_delegate: RefCell<Option<Option<Box<dyn ReadErrorDelegate>>>>,
    initialized: Cell<bool>,
    filtering_in_progress: Cell<bool>,
    pending_lossy_write: Cell<bool>,
    read_error: Cell<PrefReadError>,
    has_pending_write_reply: Cell<bool>,
    on_next_successful_write_reply: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl JsonPrefStore {
    /// `pref_filename` is the file to read and write. Do not create two stores
    /// for the same file. Read-only stores never write. The filter, if any,
    /// changes the data on load and on write.
    pub fn new(
        pref_filename: PathBuf,
        pref_filter: Option<Rc<RefCell<dyn PrefFilter>>>,
        task_queue: TaskQueue,
        read_only: bool,
    ) -> Rc<Self> {
        debug_assert!(!pref_filename.as_os_str().is_empty());
        Rc::new_cyclic(|weak_self| Self {
            weak_self: weak_self.clone(),
            path: pref_filename.clone(),
            task_queue: task_queue.clone(),
            feature_list: RefCell::new(None),
            prefs: RefCell::default(),
            read_only: Cell::new(read_only),
            writer: ImportantFileWriter::new(pref_filename, task_queue),
            pref_filter,
            observers: ObserverList::default(),
            error_delegate: RefCell::new(None),
            initialized: Cell::new(false),
            filtering_in_progress: Cell::new(false),
            pending_lossy_write: Cell::new(false),
            read_error: Cell::new(PrefReadError::None),
            has_pending_write_reply: Cell::new(false),
            on_next_successful_write_reply: RefCell::new(None),
        })
    }

    /// Sets the features that decide whether a missing file is restored.
    pub fn set_feature_list(&self, features: FeatureList) {
        *self.feature_list.borrow_mut() = Some(features);
    }

    /// The weak pointer to this store, which callbacks hold.
    pub fn as_weak_ptr(&self) -> Weak<JsonPrefStore> {
        self.weak_self.clone()
    }

    /// Removes the value at `key`, and does not notify observers.
    pub fn remove_value_silently(&self, key: &str, flags: u32) {
        extract_by_dotted_path(&mut self.prefs.borrow_mut(), key);
        self.schedule_write(flags);
    }

    /// Calls `on_next_successful_write_reply` once, after the next successful
    /// write of the file.
    pub fn register_on_next_successful_write_reply(
        &self,
        on_next_successful_write_reply: Box<dyn FnOnce()>,
    ) {
        debug_assert!(self.on_next_successful_write_reply.borrow().is_none());
        *self.on_next_successful_write_reply.borrow_mut() = Some(on_next_successful_write_reply);
        // If a reply is already pending, it uses the callback set above.
        if !self.has_pending_write_reply.get() {
            self.has_pending_write_reply.set(true);
            let weak = self.weak_self.clone();
            let reply: Box<dyn FnOnce(bool)> = Box::new(move |write_success| {
                if let Some(store) = weak.upgrade() {
                    store.run_or_schedule_next_successful_write_callback(write_success);
                }
            });
            self.writer.register_on_next_write_callbacks(
                None,
                Some(post_write_callback(None, reply, self.task_queue.clone())),
            );
        }
    }

    /// Runs the successful-write callback if the write worked. Otherwise keeps it
    /// for the next successful write.
    fn run_or_schedule_next_successful_write_callback(&self, write_success: bool) {
        self.has_pending_write_reply.set(false);
        let callback = self.on_next_successful_write_reply.borrow_mut().take();
        if let Some(callback) = callback {
            if write_success {
                callback();
            } else {
                self.register_on_next_successful_write_reply(callback);
            }
        }
    }

    /// Registers the pair of callbacks for the next write: the first before, the
    /// second after.
    fn register_on_next_write_synchronous_callbacks(&self, callbacks: OnWriteCallbackPair) {
        self.has_pending_write_reply.set(true);
        let (before, after) = callbacks;
        let weak = self.weak_self.clone();
        let reply: Box<dyn FnOnce(bool)> = Box::new(move |write_success| {
            if let Some(store) = weak.upgrade() {
                store.run_or_schedule_next_successful_write_callback(write_success);
            }
        });
        self.writer.register_on_next_write_callbacks(
            before,
            Some(post_write_callback(after, reply, self.task_queue.clone())),
        );
    }

    /// Handles the result of a read: sets the read error, and hands the data to
    /// the filter, if there is one.
    fn on_file_read(&self, read_result: ReadResult) {
        let mut unfiltered_prefs = Dict::new();
        self.read_error.set(read_result.error);
        let initialization_successful = !read_result.no_dir;
        if initialization_successful {
            match read_result.error {
                PrefReadError::AccessDenied
                | PrefReadError::FileOther
                | PrefReadError::FileLocked
                | PrefReadError::JsonType
                | PrefReadError::FileNotSpecified => self.read_only.set(true),
                PrefReadError::None => {
                    self.writer
                        .set_previous_data_size(read_result.num_bytes_read);
                    if let Some(Value::Dict(dict)) = read_result.value {
                        unfiltered_prefs = dict;
                    }
                }
                // The file just does not exist, which may be a first run. Writing
                // defaults is harmless, so nothing else is done.
                PrefReadError::NoFile | PrefReadError::JsonParse | PrefReadError::JsonRepeat => {}
                // Only `ReadPrefs` returns these, never a read.
                PrefReadError::AsynchronousTaskIncomplete => {}
            }
        }
        match self.pref_filter.clone() {
            Some(filter) => {
                self.filtering_in_progress.set(true);
                let weak = self.weak_self.clone();
                let callback: PostFilterOnLoadCallback = Box::new(move |prefs, schedule_write| {
                    if let Some(store) = weak.upgrade() {
                        store.finalize_file_read(initialization_successful, prefs, schedule_write);
                    }
                });
                filter
                    .borrow_mut()
                    .filter_on_load(callback, unfiltered_prefs);
            }
            None => self.finalize_file_read(initialization_successful, unfiltered_prefs, false),
        }
    }

    /// Stores the read data, and reports that initialization is complete.
    fn finalize_file_read(
        &self,
        initialization_successful: bool,
        prefs: Dict,
        schedule_write: bool,
    ) {
        self.filtering_in_progress.set(false);
        if !initialization_successful {
            self.observers
                .notify(|observer| observer.on_initialization_completed(false));
            return;
        }
        *self.prefs.borrow_mut() = prefs;
        self.initialized.set(true);
        if schedule_write {
            self.schedule_write(DEFAULT_PREF_WRITE_FLAGS);
        }
        let read_error = self.read_error.get();
        if read_error != PrefReadError::None {
            if let Some(Some(delegate)) = self.error_delegate.borrow().as_ref() {
                delegate.on_error(read_error);
            }
        }
        self.observers
            .notify(|observer| observer.on_initialization_completed(true));
    }

    /// Schedules a write, unless the store is read-only. Lossy writes wait for a
    /// later flush.
    fn schedule_write(&self, flags: u32) {
        if self.read_only.get() {
            return;
        }
        if flags & LOSSY_PREF_WRITE_FLAG != 0 {
            self.pending_lossy_write.set(true);
        } else {
            self.writer
                .schedule_write_with_background_data_serializer(self.weak_serializer());
        }
    }

    fn weak_serializer(&self) -> Weak<dyn BackgroundDataSerializer> {
        self.weak_self.clone()
    }

    /// Writes the file, if changes are pending, when the store goes away.
    fn write_pending_on_drop(&self) {
        if self.read_only.get() {
            return;
        }
        if self.pending_lossy_write.get() {
            self.pending_lossy_write.set(false);
        } else if !self.writer.has_pending_write() {
            return;
        }
        self.writer.clear_pending_write();
        let producer = self.get_serialized_data_producer_for_background_sequence();
        self.writer.write_now_with_producer(producer);
    }
}

/// `GetHistogramSuffix()`: the name that histograms use for the pref file, for
/// a few known files. Other files, and names that are not ASCII, give "". The
/// histograms are not in this crate, so only the name is computed.
pub fn get_histogram_suffix(path: &Path) -> &'static str {
    let basename = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    // `MaybeAsASCII()` gives the empty string for a name that is not ASCII.
    let ascii = if basename.is_ascii() { basename } else { "" };
    let spaceless = ascii.replace(' ', "_");
    // Entries here should be reflected in the ImportantFileClients variant in
    // histograms.xml.
    const ALLOW_LIST: [&str; 4] = [
        "Secure_Preferences",
        "Preferences",
        "Local_State",
        "AccountPreferences",
    ];
    ALLOW_LIST
        .into_iter()
        .find(|name| *name == spaceless)
        .unwrap_or("")
}

/// `TryPreloadPrefsFromDisk()`. Reads the file only if it holds a dictionary.
/// Returns `None` for a missing, unreadable or other file, so that `ReadPrefs()`
/// reads it itself and reports the error.
fn try_preload_prefs_from_disk(path: &Path) -> Option<ReadResult> {
    let (value, _error, num_bytes_read) = deserialize_json_file(path);
    let value = value.filter(|value| value.as_dict().is_some())?;
    Some(ReadResult {
        value: Some(value),
        error: PrefReadError::None,
        no_dir: false,
        num_bytes_read,
    })
}

/// The state of a [`PreloadedEntry`], as the C++ `PreloadedEntry::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PreloadState {
    /// Not read yet.
    Pending,
    /// Read, or being read. The result is set.
    Running,
    /// Dropped before it was read.
    Cancelled,
}

/// One preloaded pref file, `PreloadedEntry`. The C++ reads the file on a
/// worker of the thread pool, and then signals `done`. Here the read runs in
/// [`PreloadedEntry::try_preload`] on the calling thread, so nothing waits. The
/// states and the transitions between them are the same as in C++.
struct PreloadedEntry {
    state: Cell<PreloadState>,
    result: RefCell<Option<ReadResult>>,
}

impl PreloadedEntry {
    fn new() -> PreloadedEntry {
        PreloadedEntry {
            state: Cell::new(PreloadState::Pending),
            result: RefCell::new(None),
        }
    }

    /// Changes `Pending` to `Running`, reads and parses `path`. Does nothing if
    /// the entry is not pending.
    fn try_preload(&self, path: &Path) {
        if self.state.get() != PreloadState::Pending {
            return;
        }
        self.state.set(PreloadState::Running);
        *self.result.borrow_mut() = try_preload_prefs_from_disk(path);
    }

    /// Changes `Pending` to `Cancelled`. Does nothing if the entry has started.
    fn try_cancel(&self) {
        if self.state.get() == PreloadState::Pending {
            self.state.set(PreloadState::Cancelled);
        }
    }

    /// Cancels the entry if it has not started, and returns false. Otherwise
    /// returns true if it ran, so that `result` may be taken. The C++
    /// `WaitIfRunning()` waits here, but the read has already finished.
    fn wait_if_running(&self) -> bool {
        match self.state.get() {
            PreloadState::Pending => {
                self.state.set(PreloadState::Cancelled);
                false
            }
            PreloadState::Running => true,
            PreloadState::Cancelled => false,
        }
    }
}

/// One file that a preload reads, `PreloadWorkItem`. Dropping it before it runs
/// cancels its entry, so that no consumer waits for it.
struct PreloadWorkItem {
    path: PathBuf,
    entry: Option<Rc<PreloadedEntry>>,
}

impl PreloadWorkItem {
    fn new(path: PathBuf, entry: Rc<PreloadedEntry>) -> PreloadWorkItem {
        PreloadWorkItem {
            path,
            entry: Some(entry),
        }
    }

    /// `PreloadWorkItem::Run()`. Reads the file, and then forgets the entry, so
    /// that dropping the item does not cancel it.
    fn run(&mut self) {
        if let Some(entry) = self.entry.take() {
            entry.try_preload(&self.path);
        }
    }
}

impl Drop for PreloadWorkItem {
    fn drop(&mut self) {
        if let Some(entry) = &self.entry {
            entry.try_cancel();
        }
    }
}

/// The preloaded files by path, `PreloadCache`. Each entry is removed when it
/// is taken, or when the preloads are cleared. The C++ keeps it for the whole
/// process: here it is per thread.
#[derive(Default)]
struct PreloadCache {
    entries: BTreeMap<PathBuf, Rc<PreloadedEntry>>,
}

thread_local! {
    static PRELOAD_CACHE: RefCell<PreloadCache> = RefCell::new(PreloadCache::default());
}

/// `GetPreloadCache()`, which the C++ guards with a lock. Runs `f` with the
/// cache of this thread. Returns `None` if the cache is already in use.
fn with_preload_cache<R>(f: impl FnOnce(&mut PreloadCache) -> R) -> Option<R> {
    PRELOAD_CACHE.with(|cache| {
        let mut cache = cache.try_borrow_mut().ok()?;
        Some(f(&mut cache))
    })
}

/// `TakePreloadedReadResult()`. Removes the preloaded entry for `path` and
/// returns its result. Returns `None` on a cache miss, a cancelled entry, or a
/// failed read.
fn take_preloaded_read_result(path: &Path) -> Option<ReadResult> {
    let entry = with_preload_cache(|cache| cache.entries.remove(path)).flatten()?;
    if !entry.wait_if_running() {
        return None;
    }
    let result = entry.result.borrow_mut().take();
    result
}

impl JsonPrefStore {
    /// `JsonPrefStore::PreloadPrefs()`. Reads the files in `paths`, so that the
    /// next `ReadPrefs()` of each one uses the result. A path that is already
    /// queued is skipped. The C++ reads them on the thread pool, which this
    /// crate does not have, so they are read here, before this call returns.
    pub fn preload_prefs(paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let mut items = Vec::with_capacity(paths.len());
        let _ = with_preload_cache(|cache| {
            for path in paths {
                if cache.entries.contains_key(&path) {
                    continue;
                }
                let entry = Rc::new(PreloadedEntry::new());
                cache.entries.insert(path.clone(), entry.clone());
                items.push(PreloadWorkItem::new(path, entry));
            }
        });
        for item in &mut items {
            item.run();
        }
    }

    /// `JsonPrefStore::ClearPreloadedPrefs()`. Drops the preloaded results that
    /// have not been taken, and cancels the entries that have not run.
    pub fn clear_preloaded_prefs() {
        let _ = with_preload_cache(|cache| {
            for entry in cache.entries.values() {
                entry.try_cancel();
            }
            cache.entries.clear();
        });
    }

    /// `JsonPrefStore::get_writer()`: the writer of the file.
    pub fn get_writer(&self) -> &ImportantFileWriter {
        &self.writer
    }
}

impl Drop for JsonPrefStore {
    fn drop(&mut self) {
        self.write_pending_on_drop();
    }
}

impl BackgroundDataSerializer for JsonPrefStore {
    fn get_serialized_data_producer_for_background_sequence(&self) -> Box<dyn FnOnce() -> String> {
        self.pending_lossy_write.set(false);
        if let Some(filter) = self.pref_filter.clone() {
            let callbacks = filter
                .borrow_mut()
                .filter_serialize_data(&mut self.prefs.borrow_mut());
            if callbacks.0.is_some() || callbacks.1.is_some() {
                self.register_on_next_write_synchronous_callbacks(callbacks);
            }
        }
        let snapshot = Value::Dict(self.prefs.borrow().clone());
        Box::new(move || do_serialize(&snapshot))
    }
}

impl PrefStore for JsonPrefStore {
    fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.remove(observer);
    }

    fn has_observers(&self) -> bool {
        !self.observers.is_empty()
    }

    fn is_initialization_complete(&self) -> bool {
        self.initialized.get()
    }

    fn get_value(&self, key: &str) -> Option<Value> {
        find_by_dotted_path(&self.prefs.borrow(), key).cloned()
    }

    fn get_values(&self) -> Dict {
        self.prefs.borrow().clone()
    }
}

impl WriteablePrefStore for JsonPrefStore {
    fn set_value(&self, key: &str, value: Value, flags: u32) {
        let changed = match find_by_dotted_path(&self.prefs.borrow(), key) {
            Some(old) => *old != value,
            None => true,
        };
        if changed {
            set_by_dotted_path(&mut self.prefs.borrow_mut(), key, value);
            self.report_value_changed(key, flags);
        }
    }

    fn remove_value(&self, key: &str, flags: u32) {
        if extract_by_dotted_path(&mut self.prefs.borrow_mut(), key).is_some() {
            self.report_value_changed(key, flags);
        }
    }

    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        match find_by_dotted_path_mut(&mut self.prefs.borrow_mut(), key) {
            Some(value) => {
                visit(value);
                true
            }
            None => false,
        }
    }

    fn report_value_changed(&self, key: &str, flags: u32) {
        if let Some(filter) = self.pref_filter.clone() {
            filter.borrow_mut().filter_update(key);
        }
        self.observers
            .notify(|observer| observer.on_pref_value_changed(key));
        self.schedule_write(flags);
    }

    fn set_value_silently(&self, key: &str, value: Value, flags: u32) {
        let changed = match find_by_dotted_path(&self.prefs.borrow(), key) {
            Some(old) => *old != value,
            None => true,
        };
        if changed {
            set_by_dotted_path(&mut self.prefs.borrow_mut(), key, value);
            self.schedule_write(flags);
        }
    }

    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        self.remove_value_silently(prefix, DEFAULT_PREF_WRITE_FLAGS);
    }
}

impl PersistentPrefStore for JsonPrefStore {
    fn read_only(&self) -> bool {
        self.read_only.get()
    }

    fn get_read_error(&self) -> PrefReadError {
        self.read_error.get()
    }

    fn read_prefs(&self) -> PrefReadError {
        let restore = should_restore_missing_file(self.feature_list.borrow().as_ref());
        let read_result = match take_preloaded_read_result(&self.path) {
            Some(read_result) => read_result,
            None => read_prefs_from_disk(&self.path, restore),
        };
        self.on_file_read(read_result);
        if self.filtering_in_progress.get() {
            PrefReadError::AsynchronousTaskIncomplete
        } else {
            self.read_error.get()
        }
    }

    fn read_prefs_async(&self, error_delegate: Option<Box<dyn ReadErrorDelegate>>) {
        self.initialized.set(false);
        *self.error_delegate.borrow_mut() = Some(error_delegate);
        let path = self.path.clone();
        let restore = should_restore_missing_file(self.feature_list.borrow().as_ref());
        // The read is bound weakly, so that it does not run after the store is gone.
        let weak = self.weak_self.clone();
        self.task_queue.post(move || {
            let read_result = read_prefs_from_disk(&path, restore);
            if let Some(store) = weak.upgrade() {
                store.on_file_read(read_result);
            }
        });
    }

    /// Writes pending changes now. The callbacks run on this store's task
    /// queue, which is the sequence in this port. `_task_queue` is not used.
    fn commit_pending_write(
        &self,
        reply_callback: Option<Box<dyn FnOnce()>>,
        synchronous_done_callback: Option<Box<dyn FnOnce()>>,
        _task_queue: &TaskQueue,
    ) {
        self.schedule_pending_lossy_writes();
        if self.writer.has_pending_write() && !self.read_only.get() {
            self.writer.do_scheduled_write();
        }
        if let Some(done) = synchronous_done_callback {
            self.task_queue.post(done);
        }
        if let Some(reply) = reply_callback {
            self.task_queue.post(reply);
        }
    }

    fn schedule_pending_lossy_writes(&self) {
        if self.read_only.get() {
            return;
        }
        if self.pending_lossy_write.get() {
            self.writer
                .schedule_write_with_background_data_serializer(self.weak_serializer());
        }
    }

    fn on_store_deletion_from_disk(&self) {
        if let Some(filter) = self.pref_filter.clone() {
            filter.borrow_mut().on_store_deletion_from_disk();
        }
    }

    fn has_read_error_delegate(&self) -> bool {
        self.error_delegate.borrow().is_some()
    }

    fn get_filter(&self) -> Option<Rc<RefCell<dyn PrefFilter>>> {
        self.pref_filter.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_file_is_a_no_file_error() {
        let dir = std::env::temp_dir().join("json_pref_store_missing_test");
        let _ = std::fs::create_dir_all(&dir);
        let result = read_prefs_from_disk(&dir.join("absent.json"), false);
        assert_eq!(PrefReadError::NoFile, result.error);
        assert!(result.value.is_none());
        assert!(!result.no_dir);
    }

    /// The JSON that the preload tests write. C++ `kReadJson`.
    const READ_JSON: &str = "{\"homepage\": \"http://www.cnn.com\"}";
    const OTHER_JSON: &str = "{\"homepage\": \"http://example.com\"}";

    /// A file that the test owns, in a directory of its own.
    fn test_file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "json_pref_store_preload_{}_{name}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        dir.join("Preferences")
    }

    fn write_test_file(path: &Path, text: &str) {
        assert!(std::fs::write(path, text).is_ok());
    }

    fn homepage(store: &JsonPrefStore) -> Option<String> {
        match store.get_value("homepage") {
            Some(Value::String(text)) => Some(text),
            _ => None,
        }
    }

    #[test]
    fn preloaded_result_is_used_by_read_prefs() {
        let path = test_file("used_by_read_prefs");
        write_test_file(&path, READ_JSON);
        JsonPrefStore::preload_prefs(vec![path.clone()]);
        // Overwrite the file after preloading: ReadPrefs() must use the preload.
        write_test_file(&path, OTHER_JSON);
        let store = JsonPrefStore::new(path.clone(), None, TaskQueue::default(), false);
        assert_eq!(store.read_prefs(), PrefReadError::None);
        assert!(store.is_initialization_complete());
        assert_eq!(homepage(&store).as_deref(), Some("http://www.cnn.com"));
        // The preloaded entry is consumed once, so a second store reads the disk.
        let second = JsonPrefStore::new(path, None, TaskQueue::default(), false);
        assert_eq!(second.read_prefs(), PrefReadError::None);
        assert_eq!(homepage(&second).as_deref(), Some("http://example.com"));
    }

    #[test]
    fn preload_of_a_missing_directory_falls_back() {
        let path = test_file("missing_directory").with_file_name("Preferences");
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);
        JsonPrefStore::preload_prefs(vec![path.clone()]);
        // The failure is not kept, so the read still happens, and it is a
        // missing file once the directory exists.
        let _ = std::fs::create_dir_all(&dir);
        let store = JsonPrefStore::new(path, None, TaskQueue::default(), false);
        assert_eq!(store.read_prefs(), PrefReadError::NoFile);
        assert!(store.is_initialization_complete());
    }

    #[test]
    fn clear_preloaded_prefs_drops_entries() {
        let path = test_file("clear");
        write_test_file(&path, READ_JSON);
        JsonPrefStore::preload_prefs(vec![path.clone()]);
        JsonPrefStore::clear_preloaded_prefs();
        write_test_file(&path, OTHER_JSON);
        let store = JsonPrefStore::new(path, None, TaskQueue::default(), false);
        assert_eq!(store.read_prefs(), PrefReadError::None);
        assert_eq!(homepage(&store).as_deref(), Some("http://example.com"));
    }

    #[test]
    fn duplicate_preloads_keep_the_first_entry() {
        let path = test_file("dedup");
        write_test_file(&path, READ_JSON);
        JsonPrefStore::preload_prefs(vec![path.clone(), path.clone()]);
        write_test_file(&path, OTHER_JSON);
        JsonPrefStore::preload_prefs(vec![path.clone()]);
        let store = JsonPrefStore::new(path, None, TaskQueue::default(), false);
        assert_eq!(store.read_prefs(), PrefReadError::None);
        assert!(store.is_initialization_complete());
        assert_eq!(homepage(&store).as_deref(), Some("http://www.cnn.com"));
    }

    #[test]
    fn preload_that_never_ran_is_cancelled_and_falls_back() {
        let path = test_file("cancelled");
        write_test_file(&path, READ_JSON);
        let entry = Rc::new(PreloadedEntry::new());
        let item = PreloadWorkItem::new(path.clone(), entry.clone());
        // Dropping the item before it runs cancels the entry, as in C++.
        drop(item);
        assert_eq!(entry.state.get(), PreloadState::Cancelled);
        assert!(!entry.wait_if_running());
        write_test_file(&path, OTHER_JSON);
        let store = JsonPrefStore::new(path, None, TaskQueue::default(), false);
        assert_eq!(store.read_prefs(), PrefReadError::None);
        assert_eq!(homepage(&store).as_deref(), Some("http://example.com"));
    }

    #[test]
    fn histogram_suffix_is_chosen_from_the_allow_list() {
        assert_eq!(
            get_histogram_suffix(Path::new("/p/Secure Preferences")),
            "Secure_Preferences"
        );
        assert_eq!(
            get_histogram_suffix(Path::new("/p/Preferences")),
            "Preferences"
        );
        assert_eq!(
            get_histogram_suffix(Path::new("/p/Local State")),
            "Local_State"
        );
        assert_eq!(get_histogram_suffix(Path::new("/p/Other")), "");
    }
}
