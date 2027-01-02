// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `directory_lister.rs`, the port of
//! `net/base/directory_lister_unittest.cc`.
//!
//! Each test makes a tree of three levels in a new directory under the system
//! temporary directory, and removes it at the end. The file names are compared
//! in byte order. The C++ tests use `LocaleAwareCompareFilenames`, which is ICU
//! collation and is not in any crate.

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::VecDeque;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::sync::Arc;
use std::time::Duration;

use chromium_base::task::TaskQueue;
use net_base_s2::net_error_list::{Error, ERR_FILE_NOT_FOUND, OK};

use crate::directory_lister::{
    DirectoryLister, DirectoryListerData, DirectoryListerDelegate, FileInfo, FilenameComparison,
    ListingType,
};

/// The depth of the tree, the number of directories in each directory, and the
/// number of files in each directory.
const MAX_DEPTH: u32 = 3;
const BRANCHING_FACTOR: u32 = 4;
const FILES_PER_DIRECTORY: u32 = 5;

/// The comparison of the tests: byte order of the names.
fn byte_order() -> FilenameComparison {
    Arc::new(|a: &OsStr, b: &OsStr| -> Ordering { a.cmp(b) })
}

/// A directory under the system temporary directory, removed when dropped.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, AtomicOrdering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "directory_lister_test_{}_{}",
            std::process::id(),
            n
        ));
        // A leftover from an earlier run is removed first.
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create the temporary directory");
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

/// The delegate of the tests. It records each file and the final result.
struct ListerDelegate {
    type_: ListingType,
    cancel_lister_on_list_file: Cell<bool>,
    cancel_lister_on_list_done: Cell<bool>,
    lister: RefCell<Option<Weak<DirectoryLister>>>,
    quit: Cell<bool>,
    done: Cell<bool>,
    error: Cell<Error>,
    file_list: RefCell<Vec<FileInfo>>,
    paths: RefCell<Vec<PathBuf>>,
}

impl ListerDelegate {
    fn new(type_: ListingType) -> Rc<Self> {
        Rc::new(Self {
            type_,
            cancel_lister_on_list_file: Cell::new(false),
            cancel_lister_on_list_done: Cell::new(false),
            lister: RefCell::new(None),
            quit: Cell::new(false),
            done: Cell::new(false),
            error: Cell::new(-1),
            file_list: RefCell::new(Vec::new()),
            paths: RefCell::new(Vec::new()),
        })
    }

    fn cancel_lister(&self) {
        let lister = self.lister.borrow().as_ref().and_then(Weak::upgrade);
        if let Some(lister) = lister {
            lister.cancel();
        }
    }

    /// Checks that the files came in the right order.
    fn check_sort(&self) {
        let list = self.file_list.borrow();
        let comparison = byte_order();
        for pair in list.windows(2) {
            let (previous, current) = (&pair[0], &pair[1]);
            // Directories should come before files.
            if previous.is_directory() && !current.is_directory() {
                continue;
            }
            assert_ne!(OsStr::new(".."), current.get_name());
            assert_eq!(previous.is_directory(), current.is_directory());
            assert_eq!(
                Ordering::Less,
                comparison(previous.get_name(), current.get_name())
            );
        }
    }

    /// Starts the lister and runs the task queue until the listing has quit.
    fn run(self: &Rc<Self>, lister: &Rc<DirectoryLister>, tasks: &TaskQueue) {
        *self.lister.borrow_mut() = Some(Rc::downgrade(lister));
        lister.start();
        loop {
            tasks.run_until_idle();
            if self.quit.get() {
                break;
            }
            assert!(
                tasks.run_until_remote_task(Duration::from_secs(60)),
                "the listing did not finish"
            );
        }
    }

    fn error(&self) -> Error {
        self.error.get()
    }

    fn num_files(&self) -> usize {
        self.file_list.borrow().len()
    }

    fn done(&self) -> bool {
        self.done.get()
    }
}

impl DirectoryListerDelegate for ListerDelegate {
    fn on_list_file(&self, data: &DirectoryListerData) {
        assert!(!self.done.get());
        self.file_list.borrow_mut().push(data.info.clone());
        self.paths.borrow_mut().push(data.path.clone());
        if self.cancel_lister_on_list_file.get() {
            self.cancel_lister();
            self.quit.set(true);
        }
    }

    fn on_list_done(&self, error: Error) {
        assert!(!self.done.get());
        self.done.set(true);
        self.error.set(error);
        if self.type_ == ListingType::AlphaDirsFirst {
            self.check_sort();
        }
        if self.cancel_lister_on_list_done.get() {
            self.cancel_lister();
        }
        self.quit.set(true);
    }
}

/// The tree of a test, and the counts that the listings must give.
struct Fixture {
    tasks: TaskQueue,
    root: TempDir,
    /// The files and directories created, below the root too.
    total_created: usize,
    /// The files and directories directly in the root.
    created_in_root: usize,
}

impl Fixture {
    /// `SetUp`: a directory tree of depth three, with files and directories.
    fn new() -> Self {
        let root = TempDir::new();
        let mut total_created = 0;
        let mut created_in_root = 0;
        let mut directories: VecDeque<(PathBuf, u32)> = VecDeque::new();
        directories.push_back((root.path().to_path_buf(), 0));
        while let Some((dir, depth)) = directories.pop_front() {
            let is_root = dir == root.path();
            for i in 0..FILES_PER_DIRECTORY {
                let file_path = dir.join(format!("file_id_{i}"));
                fs::File::create(&file_path).expect("create a file");
                total_created += 1;
                if is_root {
                    created_in_root += 1;
                }
            }
            if depth < MAX_DEPTH - 1 {
                for i in 0..BRANCHING_FACTOR {
                    let dir_path = dir.join(format!("child_dir_{i}"));
                    fs::create_dir(&dir_path).expect("create a directory");
                    total_created += 1;
                    if is_root {
                        created_in_root += 1;
                    }
                    directories.push_back((dir_path, depth + 1));
                }
            }
        }
        Self {
            tasks: TaskQueue::default(),
            root,
            total_created,
            created_in_root,
        }
    }

    fn root_path(&self) -> PathBuf {
        self.root.path().to_path_buf()
    }

    /// The list has everything below the root, and not "..".
    fn expected_list_length_recursive(&self) -> usize {
        self.total_created
    }

    /// The list has everything in the root, and "..".
    fn expected_list_length_non_recursive(&self) -> usize {
        self.created_in_root + 1
    }

    fn lister(
        &self,
        dir: PathBuf,
        listing_type: ListingType,
        delegate: &Rc<ListerDelegate>,
    ) -> Rc<DirectoryLister> {
        let weak: Weak<dyn DirectoryListerDelegate> = Rc::downgrade(delegate) as Weak<_>;
        Rc::new(DirectoryLister::new(
            dir,
            listing_type,
            weak,
            &self.tasks,
            byte_order(),
        ))
    }
}

/// A new directory with no entries.
fn empty_dir() -> TempDir {
    TempDir::new()
}

#[test]
fn big_dir_test() {
    let fixture = Fixture::new();
    let delegate = ListerDelegate::new(ListingType::AlphaDirsFirst);
    let lister = fixture.lister(fixture.root_path(), ListingType::AlphaDirsFirst, &delegate);
    delegate.run(&lister, &fixture.tasks);
    assert!(delegate.done());
    assert_eq!(OK, delegate.error());
    assert_eq!(
        fixture.expected_list_length_non_recursive(),
        delegate.num_files()
    );
}

#[test]
fn big_dir_recursive_test() {
    let fixture = Fixture::new();
    let delegate = ListerDelegate::new(ListingType::NoSortRecursive);
    let lister = fixture.lister(fixture.root_path(), ListingType::NoSortRecursive, &delegate);
    delegate.run(&lister, &fixture.tasks);
    assert!(delegate.done());
    assert_eq!(OK, delegate.error());
    assert_eq!(
        fixture.expected_list_length_recursive(),
        delegate.num_files()
    );
}

#[test]
fn empty_dir_test() {
    let tasks = TaskQueue::default();
    let dir = empty_dir();
    let delegate = ListerDelegate::new(ListingType::AlphaDirsFirst);
    let weak: Weak<dyn DirectoryListerDelegate> = Rc::downgrade(&delegate) as Weak<_>;
    let lister = Rc::new(DirectoryLister::new(
        dir.path().to_path_buf(),
        ListingType::AlphaDirsFirst,
        weak,
        &tasks,
        byte_order(),
    ));
    delegate.run(&lister, &tasks);
    assert!(delegate.done());
    assert_eq!(OK, delegate.error());
    // Contains only the parent directory ("..").
    assert_eq!(1, delegate.num_files());
}

// This does not test much, except that cancelling before any callback runs does
// not crash.
#[test]
fn basic_cancel_test() {
    let fixture = Fixture::new();
    let delegate = ListerDelegate::new(ListingType::AlphaDirsFirst);
    let lister = fixture.lister(fixture.root_path(), ListingType::AlphaDirsFirst, &delegate);
    lister.start();
    lister.cancel();
    fixture.tasks.run_until_idle();
    assert!(!delegate.done());
    assert_eq!(0, delegate.num_files());
}

#[test]
fn cancel_on_list_file_test() {
    let fixture = Fixture::new();
    let delegate = ListerDelegate::new(ListingType::AlphaDirsFirst);
    let lister = fixture.lister(fixture.root_path(), ListingType::AlphaDirsFirst, &delegate);
    delegate.cancel_lister_on_list_file.set(true);
    delegate.run(&lister, &fixture.tasks);
    assert!(!delegate.done());
    assert_eq!(1, delegate.num_files());
}

#[test]
fn cancel_on_list_done_test() {
    let fixture = Fixture::new();
    let delegate = ListerDelegate::new(ListingType::AlphaDirsFirst);
    let lister = fixture.lister(fixture.root_path(), ListingType::AlphaDirsFirst, &delegate);
    delegate.cancel_lister_on_list_done.set(true);
    delegate.run(&lister, &fixture.tasks);
    assert!(delegate.done());
    assert_eq!(OK, delegate.error());
    assert_eq!(
        fixture.expected_list_length_non_recursive(),
        delegate.num_files()
    );
}

#[test]
fn cancel_on_last_element_test() {
    let tasks = TaskQueue::default();
    let dir = empty_dir();
    let delegate = ListerDelegate::new(ListingType::AlphaDirsFirst);
    let weak: Weak<dyn DirectoryListerDelegate> = Rc::downgrade(&delegate) as Weak<_>;
    let lister = Rc::new(DirectoryLister::new(
        dir.path().to_path_buf(),
        ListingType::AlphaDirsFirst,
        weak,
        &tasks,
        byte_order(),
    ));
    delegate.cancel_lister_on_list_file.set(true);
    delegate.run(&lister, &tasks);
    assert!(!delegate.done());
    // Contains only the parent directory ("..").
    assert_eq!(1, delegate.num_files());
}

#[test]
fn no_such_dir_test() {
    let tasks = TaskQueue::default();
    let dir = empty_dir();
    let delegate = ListerDelegate::new(ListingType::AlphaDirsFirst);
    let weak: Weak<dyn DirectoryListerDelegate> = Rc::downgrade(&delegate) as Weak<_>;
    let lister = Rc::new(DirectoryLister::new(
        dir.path().join("this_path_does_not_exist"),
        ListingType::AlphaDirsFirst,
        weak,
        &tasks,
        byte_order(),
    ));
    delegate.run(&lister, &tasks);
    assert_eq!(ERR_FILE_NOT_FOUND, delegate.error());
    assert_eq!(0, delegate.num_files());
}
