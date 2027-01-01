// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/sync_file_system/local/local_file_sync_status.{h,cc}`.
//!
//! The status manages two flags per file: a writing counter, which says which
//! paths have writers, and a syncing flag, which says which paths are being
//! synced. Sync is exclusive: it never overlaps with a write or another sync.
//!
//! The methods take `&self`, because observers may call back into the status
//! while they are notified. The state is in `RefCell`s, and no borrow is held
//! while an observer runs. The C++ thread checks (the IO thread) are not
//! ported: the caller must use the status from one thread.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound::{Excluded, Unbounded};
use std::rc::{Rc, Weak};

use storage_browser_s1::file_path::FilePath;
use storage_browser_s1::file_system_types::FileSystemType;
use storage_browser_s1::file_system_url::FileSystemURL;
use storage_browser_s1::file_system_util::VirtualPath;
use url_parse_s1::Url;

/// The origin and type of a URL. The origin is kept as its URL text, as the C++
/// `std::pair<GURL, FileSystemType>` compares it.
type OriginAndType = (Vec<u8>, FileSystemType);
/// Paths of one origin and type, each with its writer count.
type PathBucket = BTreeMap<FilePath, i64>;
type URLBucket = BTreeMap<OriginAndType, PathBucket>;
type URLSet = BTreeMap<OriginAndType, BTreeSet<FilePath>>;

/// `LocalFileSyncStatus::Observer`.
pub trait Observer {
    fn on_sync_enabled(&self, url: &FileSystemURL);
    fn on_write_enabled(&self, url: &FileSystemURL);
}

/// The keys of a set or a map of paths, which the lookups below need.
trait PathKeys {
    /// The first key that is greater than `path`, as `upper_bound` gives it.
    fn first_after(&self, path: &FilePath) -> Option<&FilePath>;
    fn has(&self, path: &FilePath) -> bool;
}

impl PathKeys for BTreeSet<FilePath> {
    fn first_after(&self, path: &FilePath) -> Option<&FilePath> {
        self.range((Excluded(path), Unbounded)).next()
    }
    fn has(&self, path: &FilePath) -> bool {
        self.contains(path)
    }
}

impl PathKeys for PathBucket {
    fn first_after(&self, path: &FilePath) -> Option<&FilePath> {
        self.range((Excluded(path), Unbounded))
            .next()
            .map(|(key, _)| key)
    }
    fn has(&self, path: &FilePath) -> bool {
        self.contains_key(path)
    }
}

fn get_origin_and_type(url: &FileSystemURL) -> OriginAndType {
    let origin_url = url.origin().get_url(&Url::default());
    (origin_url.spec().to_vec(), url.type_())
}

/// Ensures `path` has a single trailing separator, so that a prefix match finds
/// the descendants of `path` in an ordered container.
fn normalize_path(path: &FilePath) -> FilePath {
    let mut bytes = path.strip_trailing_separators().value().to_vec();
    bytes.push(VirtualPath::SEPARATOR);
    FilePath::from_bytes(bytes)
}

/// Returns true if `paths` has a child of `path`, or `path` or one of its
/// ancestors.
fn contains_child_or_parent<K: PathKeys>(paths: &K, path: &FilePath) -> bool {
    let mut normalized_path = normalize_path(path);
    // Descendants of `normalized_path` are stored right after it, since it has
    // a trailing separator.
    if let Some(upper) = paths.first_after(&normalized_path) {
        if normalized_path.is_parent(upper) {
            return true;
        }
    }
    // Check whether any ancestor of `normalized_path` is in `paths`.
    loop {
        if paths.has(&normalized_path) {
            return true;
        }
        if VirtualPath::is_root_path(&normalized_path) {
            return false;
        }
        normalized_path = normalize_path(&VirtualPath::dir_name(&normalized_path));
    }
}

/// Represents the local file sync status.
#[derive(Default)]
pub struct LocalFileSyncStatus {
    /// If a count is non-zero, there are ongoing write operations.
    writing: RefCell<URLBucket>,
    /// If a path is in a set, the sync process is running on it.
    syncing: RefCell<URLSet>,
    /// Observers are not owned: a dropped observer is skipped.
    observers: RefCell<Vec<Weak<dyn Observer>>>,
}

impl LocalFileSyncStatus {
    pub fn new() -> Self {
        Self::default()
    }

    /// Increments the writing counter for `url`. Must not be called while `url`
    /// is syncing, or its parent or child is.
    ///
    /// # Panics
    ///
    /// Panics if the URL or its parent or child is syncing.
    pub fn start_writing(&self, url: &FileSystemURL) {
        assert!(
            !self.is_child_or_parent_syncing(url),
            "writing on a path that is syncing"
        );
        let origin = get_origin_and_type(url);
        let path = normalize_path(url.path());
        *self
            .writing
            .borrow_mut()
            .entry(origin)
            .or_default()
            .entry(path)
            .or_insert(0) += 1;
    }

    /// Decrements the writing counter for `url`. When it reaches zero, the
    /// observers are told that sync is enabled.
    pub fn end_writing(&self, url: &FileSystemURL) {
        let normalized_path = normalize_path(url.path());
        let origin_and_type = get_origin_and_type(url);
        let count = {
            let mut writing = self.writing.borrow_mut();
            let bucket = writing.entry(origin_and_type.clone()).or_default();
            let count = bucket.entry(normalized_path.clone()).or_insert(0);
            *count -= 1;
            let count = *count;
            if count == 0 {
                bucket.remove(&normalized_path);
                let now_empty = bucket.is_empty();
                if now_empty {
                    writing.remove(&origin_and_type);
                }
            }
            count
        };
        if count == 0 {
            self.notify_sync_enabled(url);
        }
    }

    /// Starts syncing `url` and disables writing on it. Must not be called while
    /// `url` is syncing or writing.
    ///
    /// # Panics
    ///
    /// Panics if the URL or its parent or child is writing or syncing.
    pub fn start_syncing(&self, url: &FileSystemURL) {
        assert!(
            !self.is_child_or_parent_writing(url),
            "syncing a path that is writing"
        );
        assert!(
            !self.is_child_or_parent_syncing(url),
            "syncing a path that is syncing"
        );
        self.syncing
            .borrow_mut()
            .entry(get_origin_and_type(url))
            .or_default()
            .insert(normalize_path(url.path()));
    }

    /// Clears the syncing flag for `url` and enables writing on it.
    pub fn end_syncing(&self, url: &FileSystemURL) {
        let normalized_path = normalize_path(url.path());
        let origin_and_type = get_origin_and_type(url);
        {
            let mut syncing = self.syncing.borrow_mut();
            let bucket = syncing.entry(origin_and_type.clone()).or_default();
            bucket.remove(&normalized_path);
            let now_empty = bucket.is_empty();
            if now_empty {
                syncing.remove(&origin_and_type);
            }
        }
        self.notify_sync_enabled(url);
        self.notify_write_enabled(url);
    }

    /// Returns true if `url` or its parent or child is being written.
    pub fn is_writing(&self, url: &FileSystemURL) -> bool {
        self.is_child_or_parent_writing(url)
    }

    /// Returns true if `url` is enabled for writing, that is, not syncing.
    pub fn is_writable(&self, url: &FileSystemURL) -> bool {
        !self.is_child_or_parent_syncing(url)
    }

    /// Returns true if `url` is enabled for syncing, that is, neither syncing nor
    /// writing.
    pub fn is_syncable(&self, url: &FileSystemURL) -> bool {
        !self.is_child_or_parent_syncing(url) && !self.is_child_or_parent_writing(url)
    }

    /// Adds `observer`. The status keeps only a weak reference to it.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.borrow_mut().push(Rc::downgrade(observer));
    }

    /// Removes `observer`, if it was added.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        let target = Rc::downgrade(observer);
        self.observers
            .borrow_mut()
            .retain(|added| !Weak::ptr_eq(added, &target));
    }

    fn is_child_or_parent_writing(&self, url: &FileSystemURL) -> bool {
        let writing = self.writing.borrow();
        match writing.get(&get_origin_and_type(url)) {
            None => false,
            Some(bucket) => contains_child_or_parent(bucket, url.path()),
        }
    }

    fn is_child_or_parent_syncing(&self, url: &FileSystemURL) -> bool {
        let syncing = self.syncing.borrow();
        match syncing.get(&get_origin_and_type(url)) {
            None => false,
            Some(paths) => contains_child_or_parent(paths, url.path()),
        }
    }

    /// Calls `callback` for each observer, in the order they were added. The
    /// observers are collected first, so no borrow is held while they run.
    fn notify_observers(&self, callback: impl Fn(&dyn Observer)) {
        let observers: Vec<Rc<dyn Observer>> = self
            .observers
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for observer in observers {
            callback(observer.as_ref());
        }
    }

    fn notify_sync_enabled(&self, url: &FileSystemURL) {
        self.notify_observers(|observer| observer.on_sync_enabled(url));
    }

    fn notify_write_enabled(&self, url: &FileSystemURL) {
        self.notify_observers(|observer| observer.on_write_enabled(url));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    const PARENT: &str = "filesystem:http://foo.com/test/dir a";
    const FILE: &str = "filesystem:http://foo.com/test/dir a/dir b";
    const CHILD: &str = "filesystem:http://foo.com/test/dir a/dir b/file";
    const HAS_PERIOD: &str = "filesystem:http://foo.com/test/dir a.dir b";
    const OTHER1: &str = "filesystem:http://foo.com/test/dir b";
    const OTHER2: &str = "filesystem:http://foo.com/temporary/dir a";

    fn url(spec: &str) -> FileSystemURL {
        FileSystemURL::create_for_test(&gurl(spec))
    }

    #[test]
    fn writing_simple() {
        let status = LocalFileSyncStatus::new();
        status.start_writing(&url(FILE));
        status.start_writing(&url(FILE));
        status.end_writing(&url(FILE));
        assert!(status.is_writing(&url(FILE)));
        assert!(status.is_writing(&url(PARENT)));
        assert!(status.is_writing(&url(CHILD)));
        assert!(!status.is_writing(&url(OTHER1)));
        assert!(!status.is_writing(&url(OTHER2)));

        // Adding writers does not change the entry's writability.
        assert!(status.is_writable(&url(FILE)));
        assert!(status.is_writable(&url(PARENT)));
        assert!(status.is_writable(&url(CHILD)));
        assert!(status.is_writable(&url(OTHER1)));
        assert!(status.is_writable(&url(OTHER2)));

        // Adding writers makes the entry non-syncable.
        assert!(!status.is_syncable(&url(FILE)));
        assert!(!status.is_syncable(&url(PARENT)));
        assert!(!status.is_syncable(&url(CHILD)));
        assert!(status.is_syncable(&url(OTHER1)));
        assert!(status.is_syncable(&url(OTHER2)));

        status.end_writing(&url(FILE));
        assert!(!status.is_writing(&url(FILE)));
        assert!(!status.is_writing(&url(PARENT)));
        assert!(!status.is_writing(&url(CHILD)));
    }

    #[test]
    fn syncing_simple() {
        let status = LocalFileSyncStatus::new();
        status.start_syncing(&url(FILE));
        assert!(!status.is_writable(&url(FILE)));
        assert!(!status.is_writable(&url(PARENT)));
        assert!(!status.is_writable(&url(CHILD)));
        assert!(status.is_writable(&url(OTHER1)));
        assert!(status.is_writable(&url(OTHER2)));

        // A new sync cannot start for entries that are already syncing.
        assert!(!status.is_syncable(&url(FILE)));
        assert!(!status.is_syncable(&url(PARENT)));
        assert!(!status.is_syncable(&url(CHILD)));
        assert!(status.is_syncable(&url(OTHER1)));
        assert!(status.is_syncable(&url(OTHER2)));

        status.end_syncing(&url(FILE));
        assert!(status.is_writable(&url(FILE)));
        assert!(status.is_writable(&url(PARENT)));
        assert!(status.is_writable(&url(CHILD)));
    }

    #[test]
    fn writing_on_paths_with_period() {
        let status = LocalFileSyncStatus::new();
        status.start_writing(&url(PARENT));
        status.start_writing(&url(HAS_PERIOD));
        assert!(status.is_child_or_parent_writing(&url(FILE)));
        status.end_writing(&url(PARENT));
        status.start_writing(&url(FILE));
        assert!(status.is_child_or_parent_writing(&url(PARENT)));
    }

    #[test]
    fn syncing_on_paths_with_period() {
        let status = LocalFileSyncStatus::new();
        status.start_syncing(&url(PARENT));
        status.start_syncing(&url(HAS_PERIOD));
        assert!(status.is_child_or_parent_syncing(&url(FILE)));
        status.end_syncing(&url(PARENT));
        status.start_syncing(&url(FILE));
        assert!(status.is_child_or_parent_syncing(&url(PARENT)));
    }

    #[derive(Default)]
    struct RecordingObserver {
        events: RefCell<Vec<&'static str>>,
    }

    impl Observer for RecordingObserver {
        fn on_sync_enabled(&self, _url: &FileSystemURL) {
            self.events.borrow_mut().push("sync");
        }
        fn on_write_enabled(&self, _url: &FileSystemURL) {
            self.events.borrow_mut().push("write");
        }
    }

    #[test]
    fn observers_are_notified_in_order() {
        let status = LocalFileSyncStatus::new();
        let observer: Rc<dyn Observer> = Rc::new(RecordingObserver::default());
        let recording = Rc::new(RecordingObserver::default());
        let recording_dyn: Rc<dyn Observer> = recording.clone();
        status.add_observer(&observer);
        status.add_observer(&recording_dyn);

        status.start_writing(&url(FILE));
        status.end_writing(&url(FILE));
        status.start_syncing(&url(FILE));
        status.end_syncing(&url(FILE));
        assert_eq!(vec!["sync", "sync", "write"], *recording.events.borrow());

        status.remove_observer(&recording_dyn);
        status.start_syncing(&url(OTHER1));
        status.end_syncing(&url(OTHER1));
        assert_eq!(vec!["sync", "sync", "write"], *recording.events.borrow());
    }

    #[test]
    #[should_panic]
    fn writing_while_syncing_panics() {
        let status = LocalFileSyncStatus::new();
        status.start_syncing(&url(FILE));
        status.start_writing(&url(CHILD));
    }
}
