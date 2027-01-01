// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/directory_lister.h` and `net/base/directory_lister.cc`.
//!
//! [`DirectoryLister`] lists a directory asynchronously. The listing runs on a
//! background thread, and its results are delivered on the thread that owns the
//! [`TaskQueue`] that was given to [`DirectoryLister::new`]. That queue plays
//! the role of the origin sequence of the C++. The listing posts its result with
//! a [`RemotePoster`], so the callbacks of the delegate never run on the
//! background thread.
//!
//! The C++ `Core` is split in two. The part that the background thread uses is
//! [`Core::start_on_worker`]'s arguments, which are all `Send`. The part that
//! runs on the origin thread is the [`Core`] struct, which the registry of
//! origin cores points to by id.
//!
//! The comparison of file names is `base::i18n::LocaleAwareCompareFilenames`,
//! which uses the ICU collator. That collator is not in any crate, so the caller
//! gives it as a [`FilenameComparison`].

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering as AtomicOrdering};
use std::sync::Arc;
use std::time::SystemTime;

use chromium_base::task::TaskQueue;
use net_base_s2::net_error_list::{Error, ERR_FILE_NOT_FOUND, OK};

/// The comparison of file names that sorts the listing. It must be the
/// comparison of `LocaleAwareCompareFilenames`.
pub type FilenameComparison = Arc<dyn Fn(&OsStr, &OsStr) -> Ordering + Send + Sync>;

/// Represents one file that the listing found.
#[derive(Clone, Debug)]
pub struct DirectoryListerData {
    pub info: FileInfo,
    pub path: PathBuf,
    pub absolute_path: PathBuf,
}

/// The information about one entry, as `base::FileEnumerator::FileInfo`.
#[derive(Clone, Debug)]
pub struct FileInfo {
    name: OsString,
    is_directory: bool,
    size: u64,
    last_modified: Option<SystemTime>,
}

impl FileInfo {
    /// `GetName`: the name of the entry, without its directory.
    pub fn get_name(&self) -> &OsStr {
        &self.name
    }

    /// `IsDirectory`.
    pub fn is_directory(&self) -> bool {
        self.is_directory
    }

    /// `GetSize`: the size in bytes.
    pub fn get_size(&self) -> u64 {
        self.size
    }

    /// `GetLastModifiedTime`, if the file system gives one.
    pub fn get_last_modified_time(&self) -> Option<SystemTime> {
        self.last_modified
    }
}

/// Implement this trait to receive directory entries.
pub trait DirectoryListerDelegate {
    /// Called for each file found by the lister.
    fn on_list_file(&self, data: &DirectoryListerData);

    /// Called when the listing is complete. `error` is `OK`, or the net error.
    fn on_list_done(&self, error: Error);
}

/// The order of the listing.
///
/// `AlphaDirsFirst` is the default: directories first, in name order, then
/// files by name. `NoSortRecursive` is the only recursive listing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListingType {
    NoSort,
    NoSortRecursive,
    AlphaDirsFirst,
}

thread_local! {
    /// The origin cores of this thread, by id. A listing that finishes finds its
    /// core here. The cores are not `Send`, so they stay on the origin thread.
    static ORIGIN_CORES: RefCell<BTreeMap<u64, Weak<Core>>> = const { RefCell::new(BTreeMap::new()) };
}

/// Gives each lister an id that is unique in the process.
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// Lists the contents of a directory asynchronously.
///
/// Destroying the lister cancels the listing. The delegate is not called after
/// that. The lister must be used on the thread of its [`TaskQueue`].
pub struct DirectoryLister {
    core: Rc<Core>,
}

/// The part of the lister that the origin thread uses. It holds the delegate
/// only weakly.
struct Core {
    id: u64,
    dir: PathBuf,
    listing_type: ListingType,
    comparison: FilenameComparison,
    /// Set on cancellation. It stops the listing early, and keeps the delegate
    /// from being called after cancellation.
    cancelled: Arc<AtomicBool>,
    origin_task_queue: TaskQueue,
    // Only used on the origin thread.
    delegate: Weak<dyn DirectoryListerDelegate>,
}

impl DirectoryLister {
    /// Creates a lister of `dir` with the listing type `listing_type`.
    /// `comparison` sorts the names, as `LocaleAwareCompareFilenames` does.
    /// `task_queue` is the origin thread, which delivers the callbacks.
    pub fn new(
        dir: PathBuf,
        listing_type: ListingType,
        delegate: Weak<dyn DirectoryListerDelegate>,
        task_queue: &TaskQueue,
        comparison: FilenameComparison,
    ) -> Self {
        debug_assert!(delegate.upgrade().is_some());
        debug_assert!(!dir.as_os_str().is_empty());
        let id = NEXT_ID.fetch_add(1, AtomicOrdering::Relaxed);
        let core = Rc::new(Core {
            id,
            dir,
            listing_type,
            comparison,
            cancelled: Arc::new(AtomicBool::new(false)),
            origin_task_queue: task_queue.clone(),
            delegate,
        });
        ORIGIN_CORES.with(|cores| {
            cores.borrow_mut().insert(id, Rc::downgrade(&core));
        });
        Self { core }
    }

    /// The constructor without a listing type: `AlphaDirsFirst`.
    pub fn new_alpha_dirs_first(
        dir: PathBuf,
        delegate: Weak<dyn DirectoryListerDelegate>,
        task_queue: &TaskQueue,
        comparison: FilenameComparison,
    ) -> Self {
        Self::new(
            dir,
            ListingType::AlphaDirsFirst,
            delegate,
            task_queue,
            comparison,
        )
    }

    /// Starts the listing on a background thread. Its results come back on the
    /// origin thread, in a task that the origin thread runs.
    pub fn start(&self) {
        let core = &self.core;
        let poster = core.origin_task_queue.remote_poster();
        let dir = core.dir.clone();
        let listing_type = core.listing_type;
        let comparison = Arc::clone(&core.comparison);
        let cancelled = Arc::clone(&core.cancelled);
        let id = core.id;
        std::thread::spawn(move || {
            let Some((list, error)) =
                Core::start_on_worker(&dir, listing_type, &comparison, &cancelled)
            else {
                return;
            };
            poster.post(move || {
                let core = ORIGIN_CORES
                    .with(|cores| cores.borrow().get(&id).and_then(|core| core.upgrade()));
                if let Some(core) = core {
                    core.done_on_origin_sequence(&list, error);
                }
            });
        });
    }

    /// Stops the listing. The delegate is not called back.
    pub fn cancel(&self) {
        self.core.cancel_on_origin_sequence();
    }
}

impl Drop for DirectoryLister {
    /// Cancels the listing.
    fn drop(&mut self) {
        self.cancel();
    }
}

impl Core {
    /// `DirectoryLister::Core::CancelOnOriginSequence`. The delegate is not
    /// called after this.
    fn cancel_on_origin_sequence(&self) {
        self.cancelled.store(true, AtomicOrdering::Relaxed);
        ORIGIN_CORES.with(|cores| {
            cores.borrow_mut().remove(&self.id);
        });
    }

    /// `DirectoryLister::Core::IsCancelled`, on either thread.
    fn is_cancelled(cancelled: &AtomicBool) -> bool {
        cancelled.load(AtomicOrdering::Relaxed)
    }

    /// `DirectoryLister::Core::Start`, on the background thread. Returns the
    /// listing and its error, or `None` if the listing was cancelled, which
    /// posts nothing.
    fn start_on_worker(
        dir: &Path,
        listing_type: ListingType,
        comparison: &FilenameComparison,
        cancelled: &AtomicBool,
    ) -> Option<(Vec<DirectoryListerData>, Error)> {
        let mut list = Vec::new();
        if !dir.is_dir() {
            return Some((list, ERR_FILE_NOT_FOUND));
        }
        let recursive = listing_type == ListingType::NoSortRecursive;
        if !enumerate_directory(dir, recursive, !recursive, cancelled, &mut list) {
            return None;
        }
        sort_data(&mut list, listing_type, comparison.as_ref());
        Some((list, OK))
    }

    /// `DirectoryLister::Core::DoneOnOriginSequence`, run on the origin thread.
    fn done_on_origin_sequence(&self, list: &[DirectoryListerData], error: Error) {
        // Checked first, because the listing may have been cancelled before this.
        if Core::is_cancelled(&self.cancelled) {
            return;
        }
        for data in list {
            self.on_list_file(data);
            // The listing may be cancelled during the callback.
            if Core::is_cancelled(&self.cancelled) {
                return;
            }
        }
        self.on_list_done(error);
    }

    /// `DirectoryLister::OnListFile`: calls the delegate, if it still exists.
    fn on_list_file(&self, data: &DirectoryListerData) {
        if let Some(delegate) = self.delegate.upgrade() {
            delegate.on_list_file(data);
        }
    }

    /// `DirectoryLister::OnListDone`: calls the delegate, if it still exists.
    fn on_list_done(&self, error: Error) {
        if let Some(delegate) = self.delegate.upgrade() {
            delegate.on_list_done(error);
        }
    }
}

/// `IsDotDot`: the entry is the parent directory, `..`.
fn is_dot_dot(name: &OsStr) -> bool {
    name == OsStr::new("..")
}

/// `CompareAlphaDirsFirst` as a "less than" test: the parent directory first,
/// then directories, then files, each by name.
fn less_alpha_dirs_first(
    a: &DirectoryListerData,
    b: &DirectoryListerData,
    comparison: &dyn Fn(&OsStr, &OsStr) -> Ordering,
) -> bool {
    // Parent directory before all else.
    if is_dot_dot(b.info.get_name()) {
        return false;
    }
    if is_dot_dot(a.info.get_name()) {
        return true;
    }
    // Directories before regular files.
    let a_is_directory = a.info.is_directory();
    let b_is_directory = b.info.is_directory();
    if a_is_directory != b_is_directory {
        return a_is_directory;
    }
    comparison(a.info.get_name(), b.info.get_name()) == Ordering::Less
}

/// `SortData`: sorts the listing for `ALPHA_DIRS_FIRST`. The other two
/// listing types keep the order of the enumeration.
fn sort_data(
    data: &mut [DirectoryListerData],
    listing_type: ListingType,
    comparison: &dyn Fn(&OsStr, &OsStr) -> Ordering,
) {
    if listing_type == ListingType::AlphaDirsFirst {
        data.sort_by(|a, b| {
            if less_alpha_dirs_first(a, b, comparison) {
                Ordering::Less
            } else if less_alpha_dirs_first(b, a, comparison) {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        });
    }
}

/// Appends the entries of `dir` to `out`: files and directories, and the
/// parent directory `..` if `include_dot_dot`. A recursive listing also
/// descends into the directories. Returns false if the listing was cancelled.
/// An entry whose information cannot be read is skipped.
fn enumerate_directory(
    dir: &Path,
    recursive: bool,
    include_dot_dot: bool,
    cancelled: &AtomicBool,
    out: &mut Vec<DirectoryListerData>,
) -> bool {
    if include_dot_dot {
        let path = dir.join("..");
        if let Some(data) = directory_data(&path, OsString::from("..")) {
            out.push(data);
        }
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return true;
    };
    for entry in entries.flatten() {
        // Stop early on cancellation. This is for speed only: the check in
        // `done_on_origin_sequence` keeps the delegate from being called.
        if Core::is_cancelled(cancelled) {
            return false;
        }
        let path = entry.path();
        let is_real_dir = entry.file_type().is_ok_and(|t| t.is_dir());
        if let Some(data) = directory_data(&path, entry.file_name()) {
            let descend = recursive && is_real_dir;
            out.push(data);
            if descend && !enumerate_directory(&path, true, false, cancelled, out) {
                return false;
            }
        }
    }
    true
}

/// The listing data of one path. Returns `None` if the path cannot be read.
fn directory_data(path: &Path, name: OsString) -> Option<DirectoryListerData> {
    let metadata = fs::metadata(path).ok()?;
    Some(DirectoryListerData {
        info: FileInfo {
            name,
            is_directory: metadata.is_dir(),
            size: metadata.len(),
            last_modified: metadata.modified().ok(),
        },
        path: path.to_path_buf(),
        absolute_path: fs::canonicalize(path).unwrap_or_default(),
    })
}
