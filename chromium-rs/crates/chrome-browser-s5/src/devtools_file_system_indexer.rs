// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/devtools/devtools_file_system_indexer.{h,cc}`.
//!
//! The C++ code has two sequences: the UI thread, where the caller runs and
//! where the callbacks are called, and a background sequence that reads the
//! files and owns the trigram index. Here the UI thread is the thread that
//! creates the indexer. Its callbacks are posted to the [`RemotePoster`] that
//! the caller gives, which runs them on that thread. The background sequence is
//! one process-wide thread with a [`TaskQueue`], as in C++.
//!
//! The C++ code keeps one trigram index for the whole process, shared by all
//! indexers. Here each [`DevToolsFileSystemIndexer`] owns its index, and the
//! index is dropped with it.
//!
//! The file system is a trait, [`IndexFileSystem`]. [`RealFileSystem`] reads the
//! disk with `std::fs`.
//!
//! File names are kept as bytes, as the C++ `FilePath` keeps them: a search
//! result is a `Vec<u8>`, and names are ordered by their bytes.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant, SystemTime};

use chromium_base::task::{RemotePoster, TaskQueue};
use chromium_base::time::{Time, TimeDelta, TimeTicks};

/// The number of characters that a trigram is made of. The characters are the
/// printable ASCII characters, with lower case letters folded onto the upper case
/// ones and the tab folded onto the space.
const TRIGRAM_CHARACTER_COUNT: usize =
    126 - (b'Z' as usize) - 1 + (b'A' as usize) - (b' ' as usize) + 1;
/// The number of possible trigrams.
const TRIGRAM_COUNT: usize =
    TRIGRAM_CHARACTER_COUNT * TRIGRAM_CHARACTER_COUNT * TRIGRAM_CHARACTER_COUNT;
/// The number of bytes that one read of a file asks for.
const MAX_READ_LENGTH: usize = 10 * 1024;
/// The least time, in milliseconds, between two notifications of work done.
const MIN_TIMEOUT_BETWEEN_WORKED_NOTIFICATION_MS: i64 = 200;

/// `TrigramChar`: a character of a trigram, or one of the two markers.
type TrigramChar = i8;
const UNDEFINED_TRIGRAM_CHAR: TrigramChar = -1;
const BINARY_TRIGRAM_CHAR: TrigramChar = -2;

/// `Trigram`: three characters, as one number.
type Trigram = i32;
const UNDEFINED_TRIGRAM: Trigram = -1;

/// `FileId`: a number for each indexed file. It wraps around, as in C++.
type FileId = u16;

/// `DevToolsFileSystemIndexer::TotalWorkCallback`. Runs on the UI thread.
pub type TotalWorkCallback = Box<dyn FnOnce(i32) + Send>;
/// `DevToolsFileSystemIndexer::WorkedCallback`. Runs on the UI thread.
pub type WorkedCallback = Arc<dyn Fn(i32) + Send + Sync>;
/// `DevToolsFileSystemIndexer::DoneCallback`. Runs on the UI thread.
pub type DoneCallback = Box<dyn FnOnce() + Send>;
/// `DevToolsFileSystemIndexer::SearchCallback`. Runs on the UI thread. Each
/// result is the bytes of a file name.
pub type SearchCallback = Box<dyn FnOnce(Vec<Vec<u8>>) + Send>;

/// One entry of a folder, as `base::FileEnumerator::GetInfo()` gives it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirEntryInfo {
    pub is_directory: bool,
    pub last_modified: Time,
}

/// `base::FileEnumerator` over the files and folders directly in one folder.
pub trait FileEnumerator: Send {
    /// The path of the next entry, or `None` when there are no more.
    fn next_path(&mut self) -> Option<PathBuf>;
    /// The information about the entry that `next_path` returned last.
    fn info(&self) -> DirEntryInfo;
}

/// A `base::File` that is open for reading.
pub trait ReadableFile: Send {
    /// Reads at `offset` into `buffer`, as `base::File::Read` does. Returns the
    /// number of bytes read, which is at most the length of `buffer`, or `None`
    /// on an error.
    fn read(&mut self, offset: i64, buffer: &mut [u8]) -> Option<usize>;
}

/// The files that the indexer reads, and the clock that it uses.
pub trait IndexFileSystem: Send + Sync {
    /// The entries of `folder`, as `base::FileEnumerator` with files and
    /// folders. Folders are not searched recursively.
    fn enumerate(&self, folder: &Path) -> Box<dyn FileEnumerator>;
    /// Opens a file for reading, or `None` if it cannot be opened.
    fn open_for_read(&self, path: &Path) -> Option<Box<dyn ReadableFile>>;
    /// `base::TimeTicks::Now()`.
    fn now_ticks(&self) -> TimeTicks;
}

thread_local! {
    /// Whether this thread is the background sequence.
    static ON_IMPL_SEQUENCE: Cell<bool> = const { Cell::new(false) };
}

/// `impl_task_runner()`: the background sequence, which runs on one thread for the
/// whole process. `None` if the thread cannot be started.
fn impl_poster() -> Option<&'static RemotePoster> {
    static IMPL: OnceLock<Option<RemotePoster>> = OnceLock::new();
    IMPL.get_or_init(start_impl_sequence).as_ref()
}

fn start_impl_sequence() -> Option<RemotePoster> {
    let (sender, receiver) = mpsc::channel();
    let spawned = thread::Builder::new()
        .name("devtools-file-system-indexer".to_owned())
        .spawn(move || {
            ON_IMPL_SEQUENCE.with(|flag| flag.set(true));
            let queue = TaskQueue::default();
            if sender.send(queue.remote_poster()).is_err() {
                return;
            }
            // The queue runs the posted tasks for as long as the process lives.
            loop {
                queue.run_until_remote_task(Duration::from_secs(3600));
            }
        });
    spawned.ok()?;
    receiver.recv().ok()
}

/// Posts `task` to the background sequence.
fn post_to_impl(task: impl FnOnce() + Send + 'static) {
    let poster = impl_poster();
    assert!(
        poster.is_some(),
        "the file system indexer thread cannot start"
    );
    if let Some(poster) = poster {
        poster.post(task);
    }
}

/// `CHECK(impl_task_runner()->RunsTasksInCurrentSequence())`.
fn check_on_impl_sequence() {
    assert!(
        ON_IMPL_SEQUENCE.with(Cell::get),
        "must run on the file system indexer sequence"
    );
}

/// `CHECK_CURRENTLY_ON(BrowserThread::UI)`.
fn check_on_ui_thread(ui_thread: ThreadId) {
    assert_eq!(
        thread::current().id(),
        ui_thread,
        "must run on the UI thread"
    );
}

/// `TrigramCharForChar`: the character of a trigram for a byte, or one of the
/// two markers.
fn trigram_char_for_char(c: u8) -> TrigramChar {
    static TABLE: OnceLock<[TrigramChar; 256]> = OnceLock::new();
    TABLE.get_or_init(build_trigram_chars)[usize::from(c)]
}

fn build_trigram_chars() -> [TrigramChar; 256] {
    let mut chars = [UNDEFINED_TRIGRAM_CHAR; 256];
    for (i, slot) in chars.iter_mut().enumerate() {
        if i > 127 {
            continue;
        }
        let mut ch = i as i32;
        if ch == i32::from(b'\t') {
            ch = i32::from(b' ');
        }
        if (i32::from(b'A')..=i32::from(b'Z')).contains(&ch) {
            ch = ch - i32::from(b'A') + i32::from(b'a');
        }
        let is_binary = ch < 9 || (14..32).contains(&ch) || ch == 127;
        if is_binary {
            *slot = BINARY_TRIGRAM_CHAR;
            continue;
        }
        if ch < 32 {
            continue;
        }
        if ch >= i32::from(b'Z') {
            ch = ch - i32::from(b'Z') - 1 + i32::from(b'A');
        }
        ch -= i32::from(b' ');
        assert!(
            (0..TRIGRAM_CHARACTER_COUNT as i32).contains(&ch),
            "a trigram character is out of range"
        );
        *slot = ch as TrigramChar;
    }
    chars
}

/// `TrigramAtIndex`: the trigram that starts at `index`, or the undefined trigram
/// if one of its three characters is undefined.
fn trigram_at_index(trigram_chars: &[TrigramChar], index: usize) -> Trigram {
    let (Some(&a), Some(&b), Some(&c)) = (
        trigram_chars.get(index),
        trigram_chars.get(index + 1),
        trigram_chars.get(index + 2),
    ) else {
        return UNDEFINED_TRIGRAM;
    };
    if a == UNDEFINED_TRIGRAM_CHAR || b == UNDEFINED_TRIGRAM_CHAR || c == UNDEFINED_TRIGRAM_CHAR {
        return UNDEFINED_TRIGRAM;
    }
    let count = TRIGRAM_CHARACTER_COUNT as i32;
    count * count * i32::from(a) + count * i32::from(b) + i32::from(c)
}

/// The key of a path in the maps of the index. The bytes of the name decide the
/// order, as `base::FilePath::operator<` does on Linux.
fn path_key(path: &Path) -> OsString {
    path.as_os_str().to_os_string()
}

/// `FilePath::IsParent`: whether `child` is inside `parent`, and is not `parent`.
fn is_parent(parent: &Path, child: &Path) -> bool {
    child != parent && child.starts_with(parent)
}

/// `std::set_intersection` of a set and a vector that may not be sorted, which is
/// what `base::STLSetIntersection` gives for the index lists before they are
/// normalized.
fn set_intersection(set: &BTreeSet<FileId>, values: &[FileId]) -> BTreeSet<FileId> {
    let sorted: Vec<FileId> = set.iter().copied().collect();
    let mut result = BTreeSet::new();
    let (mut i, mut j) = (0usize, 0usize);
    while let (Some(&a), Some(&b)) = (sorted.get(i), values.get(j)) {
        match a.cmp(&b) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                result.insert(a);
                i += 1;
                j += 1;
            }
        }
    }
    result
}

/// `Index`: the trigram index of the files that have been indexed.
#[derive(Debug, Default)]
pub struct TrigramIndex {
    file_ids: BTreeMap<OsString, FileId>,
    last_file_id: FileId,
    index: Vec<Vec<FileId>>,
    index_times: BTreeMap<OsString, Time>,
    is_normalized: Vec<bool>,
}

impl TrigramIndex {
    /// `Index::Index()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Index::Reset()`: forgets all files.
    pub fn reset(&mut self) {
        self.file_ids.clear();
        self.index.clear();
        self.index_times.clear();
        self.is_normalized.clear();
        self.last_file_id = 0;
    }

    /// `Index::EnsureInitialized()`: allocates the lists for all trigrams.
    pub fn ensure_initialized(&mut self) {
        if !self.index.is_empty() {
            return;
        }
        self.index = vec![Vec::new(); TRIGRAM_COUNT];
        self.is_normalized = vec![true; TRIGRAM_COUNT];
    }

    /// `Index::LastModifiedTimeForFile()`: the time of the file when it was
    /// indexed, or the null time if it is not indexed.
    pub fn last_modified_time_for_file(&mut self, file_path: &Path) -> Time {
        self.ensure_initialized();
        self.index_times
            .get(file_path.as_os_str())
            .copied()
            .unwrap_or_default()
    }

    /// `Index::SetTrigramsForFile()`.
    pub fn set_trigrams_for_file(&mut self, file_path: &Path, trigrams: &[Trigram], time: Time) {
        self.ensure_initialized();
        let file_id = self.get_file_id(file_path);
        for &trigram in trigrams {
            let Ok(slot) = usize::try_from(trigram) else {
                continue;
            };
            if let (Some(list), Some(normalized)) =
                (self.index.get_mut(slot), self.is_normalized.get_mut(slot))
            {
                list.push(file_id);
                *normalized = false;
            }
        }
        self.index_times.insert(path_key(file_path), time);
    }

    /// `Index::Search()`: the indexed files that have every trigram of `query`.
    /// A query without trigrams matches every indexed file.
    pub fn search(&mut self, query: &[u8]) -> Vec<OsString> {
        self.ensure_initialized();
        let trigram_chars: Vec<TrigramChar> = query
            .iter()
            .map(|&c| match trigram_char_for_char(c) {
                BINARY_TRIGRAM_CHAR => UNDEFINED_TRIGRAM_CHAR,
                other => other,
            })
            .collect();
        let mut trigrams = Vec::new();
        for i in 0..query.len().saturating_sub(2) {
            let trigram = trigram_at_index(&trigram_chars, i);
            if trigram != UNDEFINED_TRIGRAM {
                trigrams.push(trigram);
            }
        }
        let mut file_ids: BTreeSet<FileId> = BTreeSet::new();
        for (n, trigram) in trigrams.iter().enumerate() {
            let list: &[FileId] = usize::try_from(*trigram)
                .ok()
                .and_then(|slot| self.index.get(slot))
                .map_or(&[], Vec::as_slice);
            if n == 0 {
                file_ids.extend(list.iter().copied());
            } else {
                file_ids = set_intersection(&file_ids, list);
            }
        }
        self.file_ids
            .iter()
            .filter(|(_, id)| trigrams.is_empty() || file_ids.contains(id))
            .map(|(path, _)| path.clone())
            .collect()
    }

    /// `Index::GetFileId()`: the number of a file, which is given when the file is
    /// first seen. The numbers wrap around after 65535 files, as in C++.
    pub fn get_file_id(&mut self, file_path: &Path) -> FileId {
        self.ensure_initialized();
        if let Some(&id) = self.file_ids.get(file_path.as_os_str()) {
            return id;
        }
        self.last_file_id = self.last_file_id.wrapping_add(1);
        let id = self.last_file_id;
        self.file_ids.insert(path_key(file_path), id);
        id
    }

    /// `Index::NormalizeVectors()`: sorts the lists that changed, so that searches
    /// can intersect them.
    pub fn normalize_vectors(&mut self) {
        self.ensure_initialized();
        for (list, normalized) in self.index.iter_mut().zip(self.is_normalized.iter_mut()) {
            if !*normalized {
                list.sort_unstable();
                list.shrink_to_fit();
                *normalized = true;
            }
        }
    }
}

/// Locks the index of an indexer. A poisoned lock is used anyway, since the index
/// is only lists of numbers.
fn lock_index(index: &Mutex<TrigramIndex>) -> MutexGuard<'_, TrigramIndex> {
    index.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The state of an indexing job that the background sequence changes.
struct JobState {
    /// Folders that are waiting to be listed. The last one is listed next.
    pending_folders: Vec<PathBuf>,
    total_work_callback: Option<TotalWorkCallback>,
    worked_callback: WorkedCallback,
    done_callback: Option<DoneCallback>,
    file_enumerator: Option<Box<dyn FileEnumerator>>,
    /// The files to index, with their times, in the order of their names.
    file_path_times: BTreeMap<OsString, Time>,
    /// The files to index, in the order that they are read.
    indexing: Vec<(PathBuf, Time)>,
    indexing_pos: usize,
    current_file: Option<Box<dyn ReadableFile>>,
    current_file_offset: i64,
    current_trigrams: Vec<Trigram>,
    current_trigrams_set: Vec<bool>,
    last_worked_notification_time: TimeTicks,
    files_indexed: i32,
    stopped: bool,
}

/// `DevToolsFileSystemIndexer::FileSystemIndexingJob`: indexes the files of one
/// folder, on the background sequence. Its callbacks run on the UI thread.
pub struct FileSystemIndexingJob {
    ui: RemotePoster,
    ui_thread: ThreadId,
    fs: Arc<dyn IndexFileSystem>,
    index: Arc<Mutex<TrigramIndex>>,
    excluded_folders: Vec<PathBuf>,
    state: Mutex<JobState>,
}

impl FileSystemIndexingJob {
    /// `FileSystemIndexingJob::FileSystemIndexingJob`.
    fn new(
        indexer: &DevToolsFileSystemIndexer,
        file_system_path: PathBuf,
        excluded_folders: Vec<PathBuf>,
        total_work_callback: TotalWorkCallback,
        worked_callback: WorkedCallback,
        done_callback: DoneCallback,
    ) -> Arc<Self> {
        Arc::new(Self {
            ui: indexer.ui.clone(),
            ui_thread: indexer.ui_thread,
            fs: Arc::clone(&indexer.fs),
            index: Arc::clone(&indexer.index),
            excluded_folders,
            state: Mutex::new(JobState {
                pending_folders: vec![file_system_path],
                total_work_callback: Some(total_work_callback),
                worked_callback,
                done_callback: Some(done_callback),
                file_enumerator: None,
                file_path_times: BTreeMap::new(),
                indexing: Vec::new(),
                indexing_pos: 0,
                current_file: None,
                current_file_offset: 0,
                current_trigrams: Vec::new(),
                current_trigrams_set: vec![false; TRIGRAM_COUNT],
                last_worked_notification_time: TimeTicks::default(),
                files_indexed: 0,
                stopped: false,
            }),
        })
    }

    fn lock_state(&self) -> MutexGuard<'_, JobState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn post_to_ui(&self, task: impl FnOnce() + Send + 'static) {
        self.ui.post(task);
    }

    /// `FileSystemIndexingJob::Start`.
    fn start(self: &Arc<Self>) {
        check_on_ui_thread(self.ui_thread);
        let job = Arc::clone(self);
        post_to_impl(move || job.collect_files_to_index());
    }

    /// `FileSystemIndexingJob::Stop`.
    pub fn stop(self: &Arc<Self>) {
        check_on_ui_thread(self.ui_thread);
        let job = Arc::clone(self);
        post_to_impl(move || job.stop_on_impl_sequence());
    }

    /// `FileSystemIndexingJob::StopOnImplSequence`.
    fn stop_on_impl_sequence(self: &Arc<Self>) {
        check_on_impl_sequence();
        self.lock_state().stopped = true;
    }

    fn post_collect_files_to_index(self: &Arc<Self>) {
        let job = Arc::clone(self);
        post_to_impl(move || job.collect_files_to_index());
    }

    /// `FileSystemIndexingJob::CollectFilesToIndex`: lists the folders, one entry
    /// per task, and then starts indexing.
    fn collect_files_to_index(self: &Arc<Self>) {
        check_on_impl_sequence();
        let mut guard = self.lock_state();
        let state = &mut *guard;
        if state.stopped {
            return;
        }
        let enumerator = state.file_enumerator.get_or_insert_with(|| {
            let folder = state.pending_folders.pop().unwrap_or_default();
            self.fs.enumerate(&folder)
        });
        match enumerator.next_path() {
            None if !state.pending_folders.is_empty() => {
                let folder = state.pending_folders.pop().unwrap_or_default();
                state.file_enumerator = Some(self.fs.enumerate(&folder));
                drop(guard);
                self.post_collect_files_to_index();
            }
            None => {
                state.indexing = state
                    .file_path_times
                    .iter()
                    .map(|(path, time)| (PathBuf::from(path), *time))
                    .collect();
                state.indexing_pos = 0;
                // `size_t` to `int`, as the C++ conversion does.
                let total = state.indexing.len() as i32;
                if let Some(total_work) = state.total_work_callback.take() {
                    self.post_to_ui(move || total_work(total));
                }
                self.index_files_locked(state);
            }
            Some(file_path) => {
                let info = enumerator.info();
                if info.is_directory {
                    let excluded = self
                        .excluded_folders
                        .iter()
                        .any(|folder| is_parent(folder, &file_path));
                    if !excluded {
                        state.pending_folders.push(file_path);
                    }
                    drop(guard);
                    self.post_collect_files_to_index();
                    return;
                }
                let saved_last_modified_time =
                    lock_index(&self.index).last_modified_time_for_file(&file_path);
                if info.last_modified >= saved_last_modified_time {
                    state
                        .file_path_times
                        .insert(path_key(&file_path), info.last_modified);
                }
                drop(guard);
                self.post_collect_files_to_index();
            }
        }
    }

    /// `FileSystemIndexingJob::IndexFiles`: starts on the next file, or finishes.
    fn index_files(self: &Arc<Self>) {
        check_on_impl_sequence();
        let mut state = self.lock_state();
        self.index_files_locked(&mut state);
    }

    fn index_files_locked(self: &Arc<Self>, state: &mut JobState) {
        if state.stopped {
            return;
        }
        let Some((file_path, _)) = state.indexing.get(state.indexing_pos).cloned() else {
            lock_index(&self.index).normalize_vectors();
            if let Some(done) = state.done_callback.take() {
                self.post_to_ui(done);
            }
            return;
        };
        let Some(file) = self.fs.open_for_read(&file_path) else {
            self.finish_file_indexing_locked(state, false);
            return;
        };
        state.current_file = Some(file);
        state.current_file_offset = 0;
        state.current_trigrams.clear();
        state.current_trigrams_set.fill(false);
        self.read_from_file_locked(state);
    }

    /// `FileSystemIndexingJob::ReadFromFile`: reads the next block of the current
    /// file, and collects its trigrams.
    fn read_from_file(self: &Arc<Self>) {
        check_on_impl_sequence();
        let mut state = self.lock_state();
        self.read_from_file_locked(&mut state);
    }

    fn read_from_file_locked(self: &Arc<Self>, state: &mut JobState) {
        if state.stopped {
            close_file(state);
            return;
        }
        let mut data = vec![0u8; MAX_READ_LENGTH];
        let offset = state.current_file_offset;
        let read = match state.current_file.as_mut() {
            Some(file) => file.read(offset, &mut data),
            None => None,
        };
        let Some(bytes) = read.and_then(|size| data.get(..size)) else {
            self.finish_file_indexing_locked(state, false);
            return;
        };
        let size = bytes.len();
        if size < 3 {
            self.finish_file_indexing_locked(state, true);
            return;
        }
        let mut trigram_chars = Vec::with_capacity(size);
        for &byte in bytes {
            let trigram_char = trigram_char_for_char(byte);
            if trigram_char == BINARY_TRIGRAM_CHAR {
                // A binary file is indexed without any trigram.
                state.current_trigrams.clear();
                self.finish_file_indexing_locked(state, true);
                return;
            }
            trigram_chars.push(trigram_char);
        }
        for i in 0..size - 2 {
            let trigram = trigram_at_index(&trigram_chars, i);
            if trigram == UNDEFINED_TRIGRAM {
                continue;
            }
            let seen = usize::try_from(trigram)
                .ok()
                .and_then(|slot| state.current_trigrams_set.get_mut(slot));
            if let Some(seen) = seen {
                if !*seen {
                    *seen = true;
                    state.current_trigrams.push(trigram);
                }
            }
        }
        state.current_file_offset += i64::try_from(size - 2).unwrap_or(i64::MAX);
        let job = Arc::clone(self);
        post_to_impl(move || job.read_from_file());
    }

    /// `FileSystemIndexingJob::FinishFileIndexing`: records the file if it was read
    /// completely, reports the work, and goes on with the next file.
    fn finish_file_indexing_locked(self: &Arc<Self>, state: &mut JobState, success: bool) {
        close_file(state);
        if success {
            if let Some((file_path, time)) = state.indexing.get(state.indexing_pos).cloned() {
                lock_index(&self.index).set_trigrams_for_file(
                    &file_path,
                    &state.current_trigrams,
                    time,
                );
            }
        }
        self.report_worked_locked(state);
        state.indexing_pos += 1;
        let job = Arc::clone(self);
        post_to_impl(move || job.index_files());
    }

    /// `FileSystemIndexingJob::ReportWorked`: counts a file as done, and tells the
    /// UI thread at most once every 200 milliseconds.
    fn report_worked_locked(&self, state: &mut JobState) {
        let current_time = self.fs.now_ticks();
        let mut should_send_worked_notification = true;
        if !state.last_worked_notification_time.is_null() {
            let delta = current_time - state.last_worked_notification_time;
            if delta.in_millis() < MIN_TIMEOUT_BETWEEN_WORKED_NOTIFICATION_MS {
                should_send_worked_notification = false;
            }
        }
        state.files_indexed += 1;
        if should_send_worked_notification {
            state.last_worked_notification_time = current_time;
            let worked = Arc::clone(&state.worked_callback);
            let files_indexed = state.files_indexed;
            self.post_to_ui(move || (*worked)(files_indexed));
            state.files_indexed = 0;
        }
    }
}

/// `FileSystemIndexingJob::CloseFile`.
fn close_file(state: &mut JobState) {
    state.current_file = None;
}

/// `DevToolsFileSystemIndexer`: indexes folders, and searches the indexed files.
/// Create it on the UI thread. Its callbacks run on the thread of `ui`.
pub struct DevToolsFileSystemIndexer {
    ui: RemotePoster,
    ui_thread: ThreadId,
    fs: Arc<dyn IndexFileSystem>,
    index: Arc<Mutex<TrigramIndex>>,
}

impl DevToolsFileSystemIndexer {
    /// `DevToolsFileSystemIndexer()`. `ui` posts to the UI thread, where the
    /// callbacks run, and `fs` is the file system to index.
    pub fn new(ui: RemotePoster, fs: Arc<dyn IndexFileSystem>) -> Self {
        Self {
            ui,
            ui_thread: thread::current().id(),
            fs,
            index: Arc::new(Mutex::new(TrigramIndex::new())),
        }
    }

    /// `IndexPath`: starts indexing the files under `file_system_path`, except
    /// those in `excluded_folders`. The job is returned so that it can be stopped.
    pub fn index_path(
        &self,
        file_system_path: &str,
        excluded_folders: &[String],
        total_work_callback: TotalWorkCallback,
        worked_callback: WorkedCallback,
        done_callback: DoneCallback,
    ) -> Arc<FileSystemIndexingJob> {
        check_on_ui_thread(self.ui_thread);
        let excluded: Vec<PathBuf> = excluded_folders.iter().map(PathBuf::from).collect();
        let job = FileSystemIndexingJob::new(
            self,
            PathBuf::from(file_system_path),
            excluded,
            total_work_callback,
            worked_callback,
            done_callback,
        );
        job.start();
        job
    }

    /// `SearchInPath`: finds the indexed files under `file_system_path` that
    /// contain every trigram of `query`.
    pub fn search_in_path(&self, file_system_path: &str, query: &str, callback: SearchCallback) {
        check_on_ui_thread(self.ui_thread);
        let index = Arc::clone(&self.index);
        let ui = self.ui.clone();
        let file_system_path = file_system_path.to_owned();
        let query = query.to_owned();
        post_to_impl(move || {
            search_in_path_on_impl_sequence(&index, &ui, &file_system_path, &query, callback);
        });
    }
}

impl Drop for DevToolsFileSystemIndexer {
    /// The index is reset on the background sequence, after the tasks that are
    /// already posted to it.
    fn drop(&mut self) {
        let index = Arc::clone(&self.index);
        if let Some(poster) = impl_poster() {
            poster.post(move || lock_index(&index).reset());
        }
    }
}

/// `SearchInPathOnImplSequence`.
fn search_in_path_on_impl_sequence(
    index: &Mutex<TrigramIndex>,
    ui: &RemotePoster,
    file_system_path: &str,
    query: &str,
    callback: SearchCallback,
) {
    check_on_impl_sequence();
    let file_paths = lock_index(index).search(query.as_bytes());
    let path = PathBuf::from(file_system_path);
    let result: Vec<Vec<u8>> = file_paths
        .into_iter()
        .filter(|file_path| is_parent(&path, Path::new(file_path)))
        .map(OsStringExt::into_vec)
        .collect();
    ui.post(move || callback(result));
}

/// The file system of the disk.
#[derive(Clone, Copy, Debug, Default)]
pub struct RealFileSystem;

struct DirectoryEnumerator {
    entries: Option<fs::ReadDir>,
    current: Option<fs::DirEntry>,
}

impl FileEnumerator for DirectoryEnumerator {
    fn next_path(&mut self) -> Option<PathBuf> {
        self.current = None;
        let entries = self.entries.as_mut()?;
        // Entries that cannot be read are skipped.
        let entry = entries.by_ref().flatten().next()?;
        let path = entry.path();
        self.current = Some(entry);
        Some(path)
    }

    fn info(&self) -> DirEntryInfo {
        let Some(entry) = self.current.as_ref() else {
            return DirEntryInfo::default();
        };
        match fs::metadata(entry.path()) {
            Ok(metadata) => DirEntryInfo {
                is_directory: metadata.is_dir(),
                last_modified: metadata
                    .modified()
                    .map_or(Time::default(), system_time_to_time),
            },
            Err(_) => DirEntryInfo::default(),
        }
    }
}

struct DiskFile(fs::File);

impl ReadableFile for DiskFile {
    fn read(&mut self, offset: i64, buffer: &mut [u8]) -> Option<usize> {
        let offset = u64::try_from(offset).ok()?;
        self.0.read_at(buffer, offset).ok()
    }
}

fn micros(duration: Duration) -> i64 {
    i64::try_from(duration.as_micros()).unwrap_or(i64::MAX)
}

/// The wall-clock time of a system time. Times before 1970 are kept as well.
fn system_time_to_time(time: SystemTime) -> Time {
    match time.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(since_epoch) => Time::UNIX_EPOCH + TimeDelta::from_micros(micros(since_epoch)),
        Err(before) => Time::UNIX_EPOCH - TimeDelta::from_micros(micros(before.duration())),
    }
}

impl IndexFileSystem for RealFileSystem {
    fn enumerate(&self, folder: &Path) -> Box<dyn FileEnumerator> {
        Box::new(DirectoryEnumerator {
            entries: fs::read_dir(folder).ok(),
            current: None,
        })
    }

    fn open_for_read(&self, path: &Path) -> Option<Box<dyn ReadableFile>> {
        let file = fs::File::open(path).ok()?;
        Some(Box::new(DiskFile(file)))
    }

    fn now_ticks(&self) -> TimeTicks {
        static START: OnceLock<Instant> = OnceLock::new();
        let start = START.get_or_init(Instant::now);
        // One microsecond after the first call, so that the time is not null.
        TimeTicks::from_origin(TimeDelta::from_micros(micros(start.elapsed()) + 1))
    }
}

#[cfg(test)]
mod tests;
