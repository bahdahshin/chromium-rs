// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `drivefs_pinning_manager_unittest.cc`, with the same inputs and
//! expected values.
//!
//! The C++ tests use a mojo fake of DriveFS, mock D-Bus clients and a task
//! environment with mock time. Here the host is a [`Harness`]. It takes the
//! commands that the manager queues, answers the ones that a test scripts,
//! and keeps the others pending, as a mock with no action does. Timers are
//! run by [`Harness::advance`], which moves the [`TestClock`] like
//! `FastForwardBy`.

use std::cell::RefCell;
use std::collections::{BTreeSet, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicI64, Ordering};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock, TimeDelta, TimeTicks};

use super::{histogram, Command, Observer, PinningManager, Timer};
use crate::file_error::FileError;
use crate::file_path::FilePath;
use crate::mojom::{
    CanPinStatus, DocsOfflineEnableStatus, DriveError, DriveErrorType, FileChange, FileChangeType,
    FileMetadata, ItemType, LookupStatus, ProgressEvent, QueryItem, QueryParameters,
    ShortcutDetails,
};
use crate::pinning_types::{stage_to_string, Id, Progress, Speedometer, Stage};

/// `kMaxQueueSize` in the C++ test.
const MAX_QUEUE_SIZE: i64 = 200;

/// The speedometer is not in this slice. Its numbers are not checked by these
/// tests, so this one reports no estimate.
struct FakeSpeedometer;

impl Speedometer for FakeSpeedometer {
    fn set_total_bytes(&mut self, _total_bytes: i64) {}
    fn update(&mut self, _bytes: i64) -> bool {
        false
    }
    fn remaining_time(&self) -> TimeDelta {
        TimeDelta::MAX
    }
}

/// An observer that keeps every progress it is told about.
#[derive(Default)]
struct Recorder {
    calls: Vec<Progress>,
}

impl Observer for Recorder {
    fn on_progress(&mut self, progress: &Progress) {
        self.calls.push(progress.clone());
    }
}

/// `DriveItem` of the C++ test: a shorthand for a Drive file.
static NEXT_STABLE_ID: AtomicI64 = AtomicI64::new(1);

#[derive(Clone, Debug)]
struct DriveItem {
    stable_id: i64,
    size: i64,
    /// Empty means "/root/file.txt" when it is listed.
    path: String,
    item_type: ItemType,
    pinned: bool,
    available_offline: bool,
}

impl DriveItem {
    /// `DriveItem{.size = size}`, with a new stable ID.
    fn new(size: i64) -> Self {
        Self::with_id(NEXT_STABLE_ID.fetch_add(1, Ordering::Relaxed), size)
    }

    /// `DriveItem{.stable_id = stable_id, .size = size}`.
    fn with_id(stable_id: i64, size: i64) -> Self {
        Self {
            stable_id,
            size,
            path: String::new(),
            item_type: ItemType::File,
            pinned: false,
            available_offline: false,
        }
    }

    /// `MakeMetadata`.
    fn metadata(&self) -> FileMetadata {
        FileMetadata {
            item_type: self.item_type,
            size: self.size,
            available_offline: self.available_offline,
            pinned: self.pinned,
            trashed: false,
            stable_id: self.stable_id,
            can_pin: CanPinStatus::Ok,
            shortcut_details: None,
        }
    }
}

/// `PopulateSearchItems`: the query items for a page of search results.
fn query_items(items: &[DriveItem]) -> Vec<QueryItem> {
    items
        .iter()
        .map(|item| QueryItem {
            metadata: item.metadata(),
            path: if item.path.is_empty() {
                FilePath::new("/root/file.txt")
            } else {
                FilePath::new(item.path.clone())
            },
        })
        .collect()
}

/// `FileMetadata` with the defaults of the C++ test, for a file of `size`.
fn file_metadata(stable_id: i64, size: i64) -> FileMetadata {
    DriveItem::with_id(stable_id, size).metadata()
}

fn progress_event(stable_id: i64, file_path: FilePath, progress: u8) -> ProgressEvent {
    ProgressEvent {
        stable_id,
        path: String::new(),
        progress,
        file_path: Some(file_path),
    }
}

fn file_change(change_type: FileChangeType, stable_id: i64, path: &str) -> FileChange {
    FileChange {
        path: FilePath::new(path),
        change_type,
        stable_id,
    }
}

/// The host side of the manager, with the scripted answers of the C++ mocks.
struct Harness {
    clock: TestClock,
    histograms: Histograms,
    manager: PinningManager,
    mount: FilePath,
    gcache: FilePath,
    /// The stages that the completion callback was given, in order.
    completions: Rc<RefCell<Vec<Stage>>>,
    /// Answers for `GetFreeSpace`, in order. When empty, the command stays
    /// pending.
    space: VecDeque<i64>,
    /// Answers for `GetNextPage`, in order. When empty, the command stays
    /// pending.
    pages: VecDeque<(FileError, Option<Vec<QueryItem>>)>,
    /// Commands the test must answer itself, in the order they were queued.
    pending: Vec<Command>,
    /// Timers posted by the manager: when they are due, their epoch, and what
    /// they run.
    timers: Vec<(TimeTicks, u64, Timer)>,
    /// Parameters of every search query started.
    started: Vec<QueryParameters>,
    /// Every query that was closed.
    closed: Vec<u64>,
    /// How many times Docs offline was enabled.
    docs_offline_calls: usize,
}

impl Harness {
    fn new() -> Self {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        // As in the C++ fixture, the profile is a folder in the mount.
        let mount = FilePath::new("/mount");
        let profile = mount.append_ascii("Profile");
        let mut manager = PinningManager::new(
            profile.clone(),
            mount.clone(),
            MAX_QUEUE_SIZE,
            Rc::new(clock.clone()),
            histograms.clone(),
            Box::new(FakeSpeedometer),
        );
        let completions = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&completions);
        manager.set_completion_callback(move |stage| sink.borrow_mut().push(stage));
        Self {
            clock,
            histograms,
            manager,
            mount,
            gcache: profile.append_ascii("GCache"),
            completions,
            space: VecDeque::new(),
            pages: VecDeque::new(),
            pending: Vec::new(),
            timers: Vec::new(),
            started: Vec::new(),
            closed: Vec::new(),
            docs_offline_calls: 0,
        }
    }

    /// Hands the queued commands to the host until none are left. Commands
    /// the test has not scripted stay in `pending`.
    fn pump(&mut self) {
        loop {
            let commands = self.manager.take_commands();
            if commands.is_empty() {
                break;
            }
            for command in commands {
                match command {
                    // The fake power manager reports that the battery is ok,
                    // which is also the state of a new manager.
                    Command::GetBatterySaverState { .. } => {}
                    Command::StartSearchQuery { params, .. } => self.started.push(params),
                    Command::CloseQuery { query } => self.closed.push(query),
                    Command::PostDelayed {
                        timer,
                        delay,
                        epoch,
                    } => {
                        let due = self.clock.now_ticks() + delay;
                        self.timers.push((due, epoch, timer));
                    }
                    Command::SetDocsOfflineEnabled => {
                        self.docs_offline_calls += 1;
                        self.manager.reply_docs_offline_enabled(
                            FileError::Ok,
                            DocsOfflineEnableStatus::Success,
                        );
                    }
                    Command::GetFreeSpace { path, reply, epoch } => match self.space.pop_front() {
                        Some(free_space) => {
                            assert_eq!(path, self.gcache, "free space of the wrong folder");
                            self.manager.reply_free_space(epoch, reply, free_space);
                        }
                        None => self
                            .pending
                            .push(Command::GetFreeSpace { path, reply, epoch }),
                    },
                    Command::GetNextPage {
                        query,
                        dir_id,
                        dir_path,
                        epoch,
                    } => match self.pages.pop_front() {
                        Some((error, items)) => self.manager.reply_next_page(
                            epoch,
                            query,
                            dir_id,
                            dir_path,
                            error,
                            items.unwrap_or_default(),
                        ),
                        None => self.pending.push(Command::GetNextPage {
                            query,
                            dir_id,
                            dir_path,
                            epoch,
                        }),
                    },
                    other => self.pending.push(other),
                }
            }
        }
    }

    /// Moves time forward by `delta`, running every timer that is due, in
    /// order. This is `FastForwardBy`.
    fn advance(&mut self, delta: TimeDelta) {
        let target = self.clock.now_ticks() + delta;
        loop {
            let next = self
                .timers
                .iter()
                .enumerate()
                .filter(|(_, (due, _, _))| *due <= target)
                .min_by_key(|(index, (due, _, _))| (*due, *index))
                .map(|(index, _)| index);
            let Some(index) = next else { break };
            let (due, epoch, timer) = self.timers.remove(index);
            let now = self.clock.now_ticks();
            if due > now {
                self.clock.advance(due - now);
            }
            self.manager.fire_timer(epoch, timer);
            self.pump();
        }
        let now = self.clock.now_ticks();
        if target > now {
            self.clock.advance(target - now);
        }
    }

    /// Hands over the commands the manager queued, then returns the ones that
    /// wait for the test.
    fn take_pending(&mut self) -> Vec<Command> {
        self.pump();
        std::mem::take(&mut self.pending)
    }

    fn pending_free_space(&mut self) -> usize {
        self.pump();
        self.pending
            .iter()
            .filter(|c| matches!(c, Command::GetFreeSpace { .. }))
            .count()
    }

    fn pending_metadata(&mut self, id: Id) -> usize {
        self.pump();
        self.pending
            .iter()
            .filter(|c| matches!(c, Command::GetMetadata { id: i, .. } if *i == id))
            .count()
    }

    fn pending_set_pinned(&mut self, id: Id) -> usize {
        self.pump();
        self.pending
            .iter()
            .filter(|c| matches!(c, Command::SetPinned { id: i, .. } if *i == id))
            .count()
    }

    fn pending_set_pinned_total(&mut self) -> usize {
        self.pump();
        self.pending
            .iter()
            .filter(|c| matches!(c, Command::SetPinned { .. }))
            .count()
    }

    /// Answers the oldest pending `GetMetadata` for `id`, as the mock callback
    /// does.
    fn answer_metadata(&mut self, id: Id, error: FileError, metadata: Option<FileMetadata>) {
        self.pump();
        let index = self
            .pending
            .iter()
            .position(|c| matches!(c, Command::GetMetadata { id: i, .. } if *i == id))
            .expect("a pending GetMetadata for the item");
        let Command::GetMetadata {
            id,
            path,
            purpose,
            epoch,
        } = self.pending.remove(index)
        else {
            unreachable!("position matched a GetMetadata")
        };
        self.manager
            .reply_metadata(epoch, id, &path, purpose, error, metadata);
        self.pump();
    }

    /// Runs `OnFilePinned` for `id` at `path`, as if the answer had arrived.
    fn on_file_pinned(&mut self, id: Id, path: &FilePath, error: FileError) {
        let epoch = self.manager.epoch;
        self.manager.reply_set_pinned(epoch, id, path, error);
        self.pump();
    }

    fn file(&self, id: Id) -> &super::File {
        self.manager
            .files_to_track
            .get(&id)
            .expect("the item is tracked")
    }

    fn stages(&self) -> Vec<Stage> {
        self.completions.borrow().clone()
    }

    /// Makes the search query and page answers of the listing tests.
    fn script_listing(&mut self, pages: Vec<(FileError, Vec<QueryItem>)>) {
        for (error, items) in pages {
            self.pages.push_back((error, Some(items)));
        }
    }
}

/// The shortcut details of a query item, which the test has set.
fn shortcut_of(item: &mut QueryItem) -> &mut ShortcutDetails {
    item.metadata
        .shortcut_details
        .as_mut()
        .expect("the item is a shortcut")
}

/// Runs `CalculateRequiredSpace` or `Start` with the free space `space`, as
/// the mocks in the listing tests do.
fn start_with_space(h: &mut Harness, space: i64) {
    h.space.push_back(space);
    h.manager.start();
    h.pump();
}

// Tests ToString(Stage). The C++ test also passes `Stage(-1)` and `Stage(-2)`,
// which are not values of the Rust enum, so they are not checked here.
#[test]
fn stage() {
    let mut labels = BTreeSet::new();
    for stage in [
        Stage::Stopped,
        Stage::PausedOffline,
        Stage::PausedBatterySaver,
        Stage::GettingFreeSpace,
        Stage::ListingFiles,
        Stage::Syncing,
        Stage::Success,
        Stage::CannotGetFreeSpace,
        Stage::CannotListFiles,
        Stage::NotEnoughSpace,
    ] {
        let label = stage_to_string(stage);
        assert_ne!(label, "");
        assert!(labels.insert(label), "Not unique: {label:?}");
    }
}

// Tests Progress::IsError().
#[test]
fn is_error() {
    for stage in [
        Stage::CannotGetFreeSpace,
        Stage::CannotListFiles,
        Stage::NotEnoughSpace,
    ] {
        let progress = Progress {
            stage,
            ..Progress::default()
        };
        assert!(progress.is_error(), "for {stage:?}");
    }

    for stage in [
        Stage::Stopped,
        Stage::PausedOffline,
        Stage::PausedBatterySaver,
        Stage::GettingFreeSpace,
        Stage::ListingFiles,
        Stage::Syncing,
        Stage::Success,
    ] {
        let progress = Progress {
            stage,
            ..Progress::default()
        };
        assert!(!progress.is_error(), "for {stage:?}");
    }
}

// Tests PinningManager::CanPin(). The C++ path only appears in log messages,
// so `can_pin` takes no path.
#[test]
fn can_pin() {
    let mut md = FileMetadata {
        item_type: ItemType::File,
        size: 1456754,
        can_pin: CanPinStatus::Ok,
        pinned: false,
        available_offline: false,
        trashed: false,
        stable_id: 57,
        shortcut_details: None,
    };

    // Non-empty file can be pinned.
    assert!(super::can_pin(&md));

    // Hosted doc can't be pinned.
    md.size = 0;
    md.item_type = ItemType::Hosted;
    assert!(!super::can_pin(&md));

    // Directory cannot be pinned.
    md.item_type = ItemType::Directory;
    assert!(!super::can_pin(&md));

    // Back to pinnable case.
    md.item_type = ItemType::File;
    md.size = 1;
    assert!(super::can_pin(&md));

    // Zero-sized file can be pinned.
    md.size = 0;
    assert!(super::can_pin(&md));
    md.size = 1456754;
    assert!(super::can_pin(&md));

    // Unpinnable file cannot be pinned.
    md.can_pin = CanPinStatus::Disabled;
    assert!(!super::can_pin(&md));
    md.can_pin = CanPinStatus::Ok;
    assert!(super::can_pin(&md));

    // Already pinned and cached file does not need to be pinned.
    md.pinned = true;
    md.available_offline = true;
    assert!(!super::can_pin(&md));

    // Already pinned file that is not cached yet should be monitored as if it
    // was just pinned.
    md.pinned = true;
    md.available_offline = false;
    assert!(super::can_pin(&md));

    // Unpinned file should be pinned even if it is already cached.
    md.pinned = false;
    md.available_offline = true;
    assert!(super::can_pin(&md));
    md.available_offline = false;
    assert!(super::can_pin(&md));

    // Trashed item shouldn't be pinned.
    md.trashed = true;
    assert!(!super::can_pin(&md));
    md.trashed = false;
    assert!(super::can_pin(&md));

    // Shortcut cannot be pinned.
    md.shortcut_details = Some(ShortcutDetails {
        target_stable_id: 987,
        target_lookup_status: LookupStatus::Ok,
    });
    assert!(!super::can_pin(&md));
    md.shortcut_details = None;
    assert!(super::can_pin(&md));

    // File that is not under /root/... can be pinned.
    assert!(super::can_pin(&md));
}

// Tests PinningManager::Add().
#[test]
fn add() {
    let mut h = Harness::new();
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, 0);
        assert_eq!(progress.bytes_to_pin, 0);
        assert_eq!(progress.required_space, 0);
        assert_eq!(progress.skipped_items, 0);
    }

    let id1 = Id(101);
    let path1 = FilePath::new("/root/Path 1");
    let size1: i64 = 698248964;

    let id2 = Id(102);
    let path2 = FilePath::new("/root/Path 2");
    let size2: i64 = 78964533;

    let id3 = Id(103);
    let path3 = FilePath::new("/root/Path 3");
    let size3: i64 = 896545;

    let id4 = Id(104);
    let path4 = FilePath::new("/root/Path 4");
    let size4: i64 = 8645;

    assert!(h.manager.files_to_pin.is_empty());
    assert!(h.manager.files_to_track.is_empty());

    // Add an item.
    let md = FileMetadata {
        item_type: ItemType::File,
        size: size1,
        can_pin: CanPinStatus::Ok,
        pinned: false,
        available_offline: false,
        ..file_metadata(id1.0, 0)
    };
    assert!(h.manager.add(&md, &path1));

    assert_eq!(h.manager.files_to_pin, BTreeSet::from([id1]));
    assert_eq!(h.manager.files_to_track.len(), 1);

    // Try to add a conflicting item with the same ID, but different path and
    // size.
    let md = FileMetadata {
        size: size2,
        ..file_metadata(id1.0, size2)
    };
    assert!(!h.manager.add(&md, &path2));

    assert_eq!(h.manager.files_to_pin, BTreeSet::from([id1]));
    assert_eq!(h.manager.files_to_track.len(), 1);
    {
        let file = h.file(id1);
        assert_eq!(file.path, path1);
        assert_eq!(file.total, size1);
        assert_eq!(file.transferred, 0);
        assert!(!file.pinned);
        assert!(file.in_progress);
    }
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, 0);
        assert_eq!(progress.bytes_to_pin, size1);
        assert_eq!(progress.required_space, 698249216);
        assert_eq!(progress.syncing_files, 0);
        assert_eq!(progress.files_to_pin, 1);
        assert_eq!(progress.skipped_items, 0);
    }

    // Add a second item, but which is already pinned this time.
    let md = FileMetadata {
        pinned: true,
        ..file_metadata(id2.0, size2)
    };
    assert!(h.manager.add(&md, &path2));

    assert_eq!(h.manager.files_to_pin, BTreeSet::from([id1]));
    assert_eq!(h.manager.files_to_track.len(), 2);
    {
        let file = h.file(id2);
        assert_eq!(file.path, path2);
        assert_eq!(file.total, size2);
        assert_eq!(file.transferred, 0);
        assert!(file.in_progress);
        assert!(file.pinned);
    }
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, 0);
        assert_eq!(progress.bytes_to_pin, size1 + size2);
        assert_eq!(progress.required_space, 777216000);
        assert_eq!(progress.syncing_files, 1);
        assert_eq!(progress.files_to_pin, 2);
        assert_eq!(progress.skipped_items, 0);
    }

    // Add a third item, but which is not pinned yet, although already
    // available offline.
    let md = FileMetadata {
        available_offline: true,
        ..file_metadata(id3.0, size3)
    };
    assert!(h.manager.add(&md, &path3));

    assert_eq!(h.manager.files_to_pin, BTreeSet::from([id1, id3]));
    assert_eq!(h.manager.files_to_track.len(), 3);
    {
        let file = h.file(id3);
        assert_eq!(file.path, path3);
        assert_eq!(file.total, size3);
        assert_eq!(file.transferred, size3);
        assert!(file.in_progress);
        assert!(!file.pinned);
    }
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, size3);
        assert_eq!(progress.bytes_to_pin, size1 + size2 + size3);
        assert_eq!(progress.required_space, 777216000);
        assert_eq!(progress.syncing_files, 1);
        assert_eq!(progress.files_to_pin, 3);
        assert_eq!(progress.skipped_items, 0);
    }

    // Try to add a forth item, but which is both pinned and already available
    // offline. This should be skipped.
    let md = FileMetadata {
        pinned: true,
        available_offline: true,
        ..file_metadata(id4.0, size4)
    };
    assert!(!h.manager.add(&md, &path4));

    assert_eq!(h.manager.files_to_pin, BTreeSet::from([id1, id3]));
    assert_eq!(h.manager.files_to_track.len(), 3);
    {
        let file = h.file(id3);
        assert_eq!(file.path, path3);
        assert_eq!(file.total, size3);
        assert_eq!(file.transferred, size3);
        assert!(file.in_progress);
        assert!(!file.pinned);
    }
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, size3);
        assert_eq!(progress.bytes_to_pin, size1 + size2 + size3);
        assert_eq!(progress.required_space, 777216000);
        assert_eq!(progress.syncing_files, 1);
        assert_eq!(progress.files_to_pin, 3);
        assert_eq!(progress.skipped_items, 1);
    }

    // Pretend that all the files have already been synchronised.
    assert!(!h.manager.progress.emptied_queue);
    h.manager.progress.pinned_files = 3;
    h.manager.progress.pinned_bytes = size1 + size2 + size3;
    h.manager.progress.files_to_pin = 0;
    h.manager.progress.required_space = 0;
    h.manager.progress.syncing_files = 0;
    h.manager.progress.emptied_queue = true;
    h.manager.files_to_pin.clear();
    h.manager.files_to_track.clear();

    // Add an item.
    let md = FileMetadata {
        ..file_metadata(id1.0, size1)
    };
    assert!(h.manager.add(&md, &path1));

    // The pinned files and bytes should have been reset.
    let progress = &h.manager.progress;
    assert_eq!(progress.pinned_files, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.bytes_to_pin, size1);
    assert_eq!(progress.required_space, 698249216);
    assert_eq!(progress.syncing_files, 0);
    assert_eq!(progress.files_to_pin, 1);
}

// Tests PinningManager::Update().
#[test]
fn update() {
    let mut h = Harness::new();
    h.manager.progress.pinned_bytes = 5000;
    h.manager.progress.bytes_to_pin = 10000;
    h.manager.progress.required_space = 20480;
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, 5000);
        assert_eq!(progress.bytes_to_pin, 10000);
        assert_eq!(progress.required_space, 20480);
    }

    let id1 = Id(549);
    let path1 = FilePath::new("Path 1");
    let size1: i64 = 2000;
    let id2 = Id(17);
    let path2 = FilePath::new("Path 2");
    let size2: i64 = 5000;

    // Put in place a file to track.
    h.manager.files_to_track.insert(
        id1,
        super::File {
            path: path1.clone(),
            transferred: 0,
            total: size1,
            pinned: false,
            in_progress: false,
        },
    );
    h.manager.progress.syncing_files += 1;
    assert_eq!(h.manager.files_to_track.len(), 1);

    // Try to update an unknown file.
    assert!(!h.manager.update_entry(id2, &path2, size2, size2));
    assert_eq!(h.manager.files_to_track.len(), 1);
    {
        let file = h.file(id1);
        assert_eq!(file.path, path1);
        assert_eq!(file.total, size1);
        assert_eq!(file.transferred, 0);
        assert!(!file.in_progress);
    }
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, 5000);
        assert_eq!(progress.bytes_to_pin, 10000);
        assert_eq!(progress.required_space, 20480);
    }

    // These updates should not modify anything.
    assert!(!h.manager.update_entry(id1, &path1, -1, -1));
    assert!(!h.manager.update_entry(id1, &path1, 0, -1));
    assert!(!h.manager.update_entry(id1, &path1, -1, size1));
    assert!(!h.manager.update_entry(id1, &path1, 0, size1));
    assert_eq!(h.manager.files_to_track.len(), 1);
    {
        let file = h.file(id1);
        assert_eq!(file.path, path1);
        assert_eq!(file.total, size1);
        assert_eq!(file.transferred, 0);
        assert!(!file.in_progress);
    }
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, 5000);
        assert_eq!(progress.bytes_to_pin, 10000);
        assert_eq!(progress.required_space, 20480);
    }

    // Update total size.
    assert!(h.manager.update_entry(id1, &path1, -1, size2));
    assert_eq!(h.manager.files_to_track.len(), 1);
    {
        let file = h.file(id1);
        assert_eq!(file.path, path1);
        assert_eq!(file.total, size2);
        assert_eq!(file.transferred, 0);
        assert!(file.in_progress);
    }
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, 5000);
        assert_eq!(progress.bytes_to_pin, 13000);
        assert_eq!(progress.required_space, 24576);
    }

    // Update transferred bytes.
    assert!(h.manager.update_entry(id1, &path1, size1, -1));
    assert_eq!(h.manager.files_to_track.len(), 1);
    {
        let file = h.file(id1);
        assert_eq!(file.path, path1);
        assert_eq!(file.total, size2);
        assert_eq!(file.transferred, size1);
        assert!(file.in_progress);
    }
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, 7000);
        assert_eq!(progress.bytes_to_pin, 13000);
        assert_eq!(progress.required_space, 20480);
    }

    // Update path.
    assert!(h.manager.update_entry(id1, &path2, -1, -1));
    assert_eq!(h.manager.files_to_track.len(), 1);
    {
        let file = h.file(id1);
        assert_eq!(file.path, path2);
        assert_eq!(file.total, size2);
        assert_eq!(file.transferred, size1);
        assert!(file.in_progress);
    }
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, 7000);
        assert_eq!(progress.bytes_to_pin, 13000);
        assert_eq!(progress.required_space, 20480);
    }

    // Progress goes backwards.
    assert!(h.manager.update_entry(id1, &path2, 1000, -1));
    assert_eq!(h.manager.files_to_track.len(), 1);
    {
        let file = h.file(id1);
        assert_eq!(file.path, path2);
        assert_eq!(file.total, size2);
        assert_eq!(file.transferred, 1000);
        assert!(file.in_progress);
    }
    let progress = &h.manager.progress;
    assert_eq!(progress.pinned_files, 0);
    assert_eq!(progress.pinned_bytes, 6000);
    assert_eq!(progress.bytes_to_pin, 13000);
    assert_eq!(progress.required_space, 20480);
}

// Tests PinningManager::Remove().
#[test]
fn remove() {
    let mut h = Harness::new();
    h.manager.progress.pinned_bytes = 5000;
    h.manager.progress.bytes_to_pin = 10000;
    h.manager.progress.required_space = 20480;
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, 5000);
        assert_eq!(progress.bytes_to_pin, 10000);
        assert_eq!(progress.required_space, 20480);
    }

    let id1 = Id(549);
    let path1 = FilePath::new("Path 1");
    let id2 = Id(17);
    let path2 = FilePath::new("Path 2");

    // Put in place a file to track.
    h.manager.files_to_track.insert(
        id1,
        super::File {
            path: path1.clone(),
            transferred: 1200,
            total: 3000,
            pinned: true,
            in_progress: true,
        },
    );
    h.manager.progress.syncing_files += 1;
    assert_eq!(h.manager.files_to_track.len(), 1);
    assert_eq!(h.manager.progress.syncing_files, 1);

    // Try to remove an unknown file.
    assert!(!h.manager.remove(id2, &path2, -1));
    assert_eq!(h.manager.files_to_track.len(), 1);
    assert_eq!(h.manager.progress.syncing_files, 1);
    {
        let file = h.file(id1);
        assert_eq!(file.path, path1);
        assert_eq!(file.total, 3000);
        assert_eq!(file.transferred, 1200);
        assert!(file.in_progress);
    }
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, 5000);
        assert_eq!(progress.bytes_to_pin, 10000);
        assert_eq!(progress.required_space, 20480);
        assert_eq!(progress.syncing_files, 1);
    }

    // Remove file with default final size.
    assert!(h.manager.remove(id1, &path2, -1));
    assert!(h.manager.files_to_track.is_empty());
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, 6800);
        assert_eq!(progress.bytes_to_pin, 10000);
        assert_eq!(progress.required_space, 20480);
        assert_eq!(progress.syncing_files, 0);
    }

    // Put in place a file to track.
    h.manager.files_to_track.insert(
        id1,
        super::File {
            path: path1.clone(),
            transferred: 1200,
            total: 3000,
            pinned: false,
            in_progress: true,
        },
    );
    assert!(h.manager.files_to_pin.insert(id1));
    assert_eq!(h.manager.files_to_pin, BTreeSet::from([id1]));
    assert_eq!(h.manager.files_to_track.len(), 1);

    // Remove file while setting size to zero.
    assert!(h.manager.remove(id1, &path2, 0));
    assert!(h.manager.files_to_pin.is_empty());
    assert!(h.manager.files_to_track.is_empty());
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, 5600);
        assert_eq!(progress.bytes_to_pin, 7000);
        assert_eq!(progress.required_space, 20480);
        assert_eq!(progress.syncing_files, 0);
    }

    // Put in place a file to track.
    h.manager.files_to_track.insert(
        id1,
        super::File {
            path: path1.clone(),
            transferred: 5000,
            total: 6000,
            pinned: true,
            in_progress: true,
        },
    );
    h.manager.progress.syncing_files += 1;
    assert_eq!(h.manager.files_to_track.len(), 1);

    // Remove file while setting size to a different value that the expected
    // one.
    assert!(h.manager.remove(id1, &path1, 10000));
    assert!(h.manager.files_to_track.is_empty());
    let progress = &h.manager.progress;
    assert_eq!(progress.pinned_files, 0);
    assert_eq!(progress.pinned_bytes, 10600);
    assert_eq!(progress.bytes_to_pin, 11000);
    assert_eq!(progress.required_space, 20480);
    assert_eq!(progress.syncing_files, 0);
}

// Tests PinningManager::OnFileCreated().
#[test]
fn on_file_created() {
    let mut h = Harness::new();
    assert_eq!(h.manager.progress.stage, Stage::Stopped);

    let item = DriveItem::new(2487);
    let mut event = file_change(FileChangeType::Create, item.stable_id, "/root/Path 1");

    // Should not have any effect since the Pin manager is in kStopped stage.
    h.manager.on_file_created(&event);
    assert_eq!(h.pending_metadata(Id(item.stable_id)), 0);
    assert!(h.take_pending().is_empty());
    let progress = &h.manager.progress;
    assert_eq!(progress.pinned_files, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.bytes_to_pin, 0);
    assert_eq!(progress.required_space, 0);
    assert_eq!(progress.syncing_files, 0);

    // Switch to kListingFiles stage.
    h.manager.progress.stage = Stage::ListingFiles;
    h.manager.on_file_created(&event);
    assert_eq!(h.pending_metadata(Id(item.stable_id)), 1);
    h.answer_metadata(Id(item.stable_id), FileError::Ok, Some(item.metadata()));
    let progress = &h.manager.progress;
    assert_eq!(progress.pinned_files, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.bytes_to_pin, 2487);
    assert_eq!(progress.required_space, 4096);
    assert_eq!(progress.syncing_files, 0);
    assert_eq!(h.manager.files_to_pin, BTreeSet::from([Id(item.stable_id)]));
    assert_eq!(h.manager.files_to_track.len(), 1);

    // Calling OnFileCreated again with an already tracked ID should not have
    // any effect.
    event.path = FilePath::new("/root/Path 2");
    h.manager.on_file_created(&event);
    assert_eq!(h.pending_metadata(Id(item.stable_id)), 0);
    let progress = &h.manager.progress;
    assert_eq!(progress.pinned_files, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.bytes_to_pin, 2487);
    assert_eq!(progress.required_space, 4096);
    assert_eq!(progress.syncing_files, 0);
    assert_eq!(h.manager.files_to_pin, BTreeSet::from([Id(item.stable_id)]));
    assert_eq!(h.manager.files_to_track.len(), 1);

    // Events with path outside /root should be ignored.
    event.path = FilePath::new("/.files-by-id/54853");
    event.stable_id += 1;
    h.manager.on_file_created(&event);
    assert!(h.take_pending().is_empty());
    let progress = &h.manager.progress;
    assert_eq!(progress.pinned_files, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.bytes_to_pin, 2487);
    assert_eq!(progress.required_space, 4096);
    assert_eq!(progress.syncing_files, 0);
    assert_eq!(h.manager.files_to_pin, BTreeSet::from([Id(item.stable_id)]));
    assert_eq!(h.manager.files_to_track.len(), 1);

    // Spurious events with no stable_id should be ignored (b/268419828).
    event.stable_id = 0;
    h.manager.on_file_created(&event);
    assert!(h.take_pending().is_empty());
    let progress = &h.manager.progress;
    assert_eq!(progress.pinned_files, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.bytes_to_pin, 2487);
    assert_eq!(progress.required_space, 4096);
    assert_eq!(progress.syncing_files, 0);
    assert_eq!(h.manager.files_to_pin, BTreeSet::from([Id(item.stable_id)]));
    assert_eq!(h.manager.files_to_track.len(), 1);

    h.manager.progress.stage = Stage::Stopped;
}

// Tests PinningManager::OnFileDeleted().
#[test]
fn on_file_deleted() {
    let mut h = Harness::new();
    h.manager.progress.stage = Stage::Syncing;

    let item = DriveItem::new(2487);
    let path = FilePath::new("/root/Path 1");
    let event = file_change(FileChangeType::Delete, item.stable_id, "/root/Path 1");

    // Add a tracked file.
    assert!(h.manager.add(&item.metadata(), &path));
    assert_eq!(h.manager.files_to_pin.len(), 1);
    assert_eq!(h.manager.files_to_track.len(), 1);
    assert_eq!(h.manager.progress.failed_files, 0);

    // Notify that the file has been deleted.
    h.manager.on_file_deleted(&event);

    // The file should have been removed from the tracked files.
    assert!(h.manager.files_to_pin.is_empty());
    assert!(h.manager.files_to_track.is_empty());
    assert_eq!(h.manager.progress.failed_files, 1);

    // Receiving a delete notification for an untracked file shouldn't do
    // anything.
    h.manager.on_file_deleted(&event);
    assert!(h.manager.files_to_pin.is_empty());
    assert!(h.manager.files_to_track.is_empty());
    assert_eq!(h.manager.progress.failed_files, 1);

    h.manager.stop();
}

// Tests PinningManager::OnFilesChanged().
#[test]
fn on_files_changed() {
    let mut h = Harness::new();
    h.manager.progress.stage = Stage::Syncing;

    let id: i64 = 101;
    // The C++ test also sends a change of an undefined type, which the Rust
    // enum cannot hold. The manager ignores that event in the C++ code.
    let events = vec![
        file_change(FileChangeType::Create, id, "/root/Path 1"),
        file_change(FileChangeType::Modify, id, "/root/Path 1"),
        file_change(FileChangeType::Delete, id, "/root/Path 1"),
    ];
    h.manager.on_files_changed(&events);

    // Only the creation asks for the metadata, once.
    h.pump();
    let asks = h
        .pending
        .iter()
        .filter(|c| matches!(c, Command::GetMetadata { id: i, .. } if i.0 == id))
        .count();
    assert_eq!(asks, 1);
    h.manager.stop();
}

// Tests PinningManager::OnFilePinned().
#[test]
fn on_file_pinned() {
    let mut h = Harness::new();
    h.manager.progress.stage = Stage::Syncing;

    let id = Id(61);
    let path = FilePath::new("/root/Path 1");
    let size: i64 = 2000;

    // Cannot pin an unknown file.
    h.on_file_pinned(id, &path, FileError::NotFound);
    assert_eq!(h.manager.progress.pinned_files, 0);
    assert_eq!(h.manager.progress.syncing_files, 0);
    assert_eq!(h.manager.progress.failed_files, 0);

    // Add a file to track.
    h.manager.files_to_track.insert(
        id,
        super::File {
            path: path.clone(),
            total: size,
            pinned: true,
            transferred: 0,
            in_progress: false,
        },
    );
    h.manager.progress.syncing_files += 1;
    h.manager.progress.bytes_to_pin += size;
    h.manager.progress.required_space += 4096;
    assert_eq!(h.manager.files_to_track.len(), 1);

    // Cannot pin a known file.
    h.on_file_pinned(id, &path, FileError::NotFound);
    let progress = &h.manager.progress;
    assert_eq!(progress.pinned_files, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.bytes_to_pin, 0);
    assert_eq!(progress.syncing_files, 0);
    assert_eq!(progress.failed_files, 1);
    assert_eq!(progress.required_space, 0);
    assert!(h.manager.files_to_track.is_empty());
    h.manager.progress.failed_files = 0;

    // Pinned an unknown file.
    h.on_file_pinned(id, &path, FileError::Ok);
    let progress = &h.manager.progress;
    assert_eq!(progress.pinned_files, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.bytes_to_pin, 0);
    assert_eq!(progress.syncing_files, 0);
    assert_eq!(progress.failed_files, 0);
    assert_eq!(progress.required_space, 0);
    assert!(h.manager.files_to_track.is_empty());

    // Add a file to track.
    h.manager.files_to_track.insert(
        id,
        super::File {
            path: path.clone(),
            total: size,
            pinned: true,
            transferred: 0,
            in_progress: false,
        },
    );
    h.manager.progress.syncing_files += 1;
    h.manager.progress.bytes_to_pin += size;
    h.manager.progress.required_space += 4096;

    // Pinned a known file.
    h.on_file_pinned(id, &path, FileError::Ok);
    let progress = &h.manager.progress;
    assert_eq!(progress.pinned_files, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.bytes_to_pin, 2000);
    assert_eq!(progress.syncing_files, 1);
    assert_eq!(progress.failed_files, 0);
    assert_eq!(progress.required_space, 4096);
    assert_eq!(h.manager.files_to_track.len(), 1);

    // Pinned a known file that hasn't been asked to be pinned.
    h.manager.files_to_track.get_mut(&id).unwrap().pinned = false;
    h.manager.files_to_pin.insert(id);
    h.on_file_pinned(id, &path, FileError::Ok);
    let progress = &h.manager.progress;
    assert_eq!(progress.pinned_files, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.bytes_to_pin, 2000);
    assert_eq!(progress.syncing_files, 1);
    assert_eq!(progress.failed_files, 0);
    assert_eq!(progress.required_space, 4096);
    assert_eq!(h.manager.files_to_track.len(), 1);
    assert!(h.manager.files_to_pin.is_empty());

    h.manager.stop();
}

// Tests PinningManager::OnMetadataForCreatedFile().
#[test]
fn on_metadata_for_created_file() {
    let mut h = Harness::new();
    assert!(h.manager.files_to_pin.is_empty());
    assert!(h.manager.files_to_track.is_empty());
    assert_eq!(h.manager.progress.failed_files, 0);
    assert_eq!(h.manager.progress.pinned_files, 0);
    h.manager.progress.stage = Stage::ListingFiles;

    let id = Id(101);
    let path = FilePath::new("/root/Path 1");
    let item = DriveItem::with_id(id.0, 2487);

    // Cannot get metadata for an untracked file.
    h.manager
        .on_metadata_for_created_file(id, &path, FileError::AccessDenied, None);
    assert!(h.manager.files_to_pin.is_empty());
    assert!(h.manager.files_to_track.is_empty());
    assert_eq!(h.manager.progress.failed_files, 0);
    assert_eq!(h.manager.progress.pinned_files, 0);

    // Add a tracked file.
    assert!(h.manager.add(&item.metadata(), &path));
    assert_eq!(h.manager.files_to_pin, BTreeSet::from([id]));
    assert_eq!(h.manager.files_to_track.len(), 1);
    assert_eq!(h.manager.progress.failed_files, 0);
    assert_eq!(h.manager.progress.pinned_files, 0);

    // Cannot get metadata for a tracked file.
    h.manager
        .on_metadata_for_created_file(id, &path, FileError::AccessDenied, None);
    assert!(h.manager.files_to_pin.is_empty());
    assert!(h.manager.files_to_track.is_empty());
    assert_eq!(h.manager.progress.failed_files, 1);
    assert_eq!(h.manager.progress.pinned_files, 0);

    // Get metadata for an untracked file.
    h.manager.progress.failed_files = 0;
    h.manager
        .on_metadata_for_created_file(id, &path, FileError::Ok, Some(item.metadata()));
    assert_eq!(h.manager.files_to_pin, BTreeSet::from([id]));
    assert_eq!(h.manager.files_to_track.len(), 1);
    assert_eq!(h.manager.progress.failed_files, 0);
    assert_eq!(h.manager.progress.pinned_files, 0);

    h.manager.progress.stage = Stage::Stopped;
}

// Tests PinningManager::OnFileModified().
#[test]
fn on_file_modified() {
    let mut h = Harness::new();
    assert_eq!(h.manager.progress.stage, Stage::Stopped);

    let item = DriveItem::new(2487);
    let id = Id(item.stable_id);
    let path1 = FilePath::new("/root/Path 1");
    let event = file_change(FileChangeType::Modify, item.stable_id, "/root/Path 1");

    // Should not have any effect since this file is not tracked.
    h.manager.on_file_modified(&event);
    assert!(h.manager.files_to_pin.is_empty());
    assert!(h.manager.files_to_track.is_empty());
    assert!(h.take_pending().is_empty());
    let progress = &h.manager.progress;
    assert_eq!(progress.pinned_files, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.bytes_to_pin, 0);
    assert_eq!(progress.required_space, 0);
    assert_eq!(progress.syncing_files, 0);

    // Add a tracked file.
    let path2 = FilePath::new("/root/Path 2");
    assert!(h.manager.add(&item.metadata(), &path2));
    assert_eq!(h.manager.files_to_pin, BTreeSet::from([id]));
    assert_eq!(h.manager.files_to_track.len(), 1);
    let progress = &h.manager.progress;
    assert_eq!(progress.failed_files, 0);
    assert_eq!(progress.pinned_files, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.bytes_to_pin, 2487);
    assert_eq!(progress.required_space, 4096);
    assert_eq!(progress.syncing_files, 0);
    assert_eq!(h.file(id).path, path2);

    // Should modify the path.
    h.manager.on_file_modified(&event);
    assert_eq!(h.pending_metadata(id), 1);
    h.answer_metadata(id, FileError::Ok, Some(item.metadata()));
    assert_eq!(h.manager.files_to_pin, BTreeSet::from([id]));
    assert_eq!(h.manager.files_to_track.len(), 1);
    let progress = &h.manager.progress;
    assert_eq!(progress.failed_files, 0);
    assert_eq!(progress.pinned_files, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.bytes_to_pin, 2487);
    assert_eq!(progress.required_space, 4096);
    assert_eq!(progress.syncing_files, 0);
    assert_eq!(h.file(id).path, path1);
}

// Tests PinningManager::OnMetadataForModifiedFile().
#[test]
fn on_metadata_for_modified_file() {
    let mut h = Harness::new();
    assert!(h.manager.files_to_pin.is_empty());
    assert!(h.manager.files_to_track.is_empty());
    assert_eq!(h.manager.progress.failed_files, 0);
    assert_eq!(h.manager.progress.pinned_files, 0);
    h.manager.progress.stage = Stage::ListingFiles;

    let id = Id(101);
    let path = FilePath::new("/root/Path 1");
    let mut item = DriveItem::with_id(id.0, 2487);

    // Cannot get metadata for an untracked file.
    h.manager
        .on_metadata_for_modified_file(id, &path, FileError::AccessDenied, None);
    assert!(h.manager.files_to_pin.is_empty());
    assert!(h.manager.files_to_track.is_empty());
    assert_eq!(h.manager.progress.failed_files, 0);
    assert_eq!(h.manager.progress.pinned_files, 0);

    // Add a tracked and unpinned file.
    assert!(h.manager.add(&item.metadata(), &path));
    assert_eq!(h.manager.files_to_pin, BTreeSet::from([id]));
    assert_eq!(h.manager.files_to_track.len(), 1);
    assert_eq!(h.manager.progress.failed_files, 0);
    assert_eq!(h.manager.progress.pinned_files, 0);

    // Cannot get metadata for a tracked file.
    h.manager
        .on_metadata_for_modified_file(id, &path, FileError::AccessDenied, None);
    assert!(h.manager.files_to_pin.is_empty());
    assert!(h.manager.files_to_track.is_empty());
    assert_eq!(h.manager.progress.failed_files, 1);
    assert_eq!(h.manager.progress.pinned_files, 0);

    // Get metadata for an untracked file.
    h.manager.progress.failed_files = 0;
    h.manager
        .on_metadata_for_modified_file(id, &path, FileError::Ok, Some(item.metadata()));
    assert!(h.manager.files_to_pin.is_empty());
    assert!(h.manager.files_to_track.is_empty());
    assert_eq!(h.manager.progress.failed_files, 0);
    assert_eq!(h.manager.progress.pinned_files, 0);

    // Add a tracked file.
    assert!(h.manager.add(&item.metadata(), &path));
    assert_eq!(h.manager.files_to_pin, BTreeSet::from([id]));
    assert_eq!(h.manager.files_to_track.len(), 1);
    assert_eq!(h.manager.progress.failed_files, 0);
    assert_eq!(h.manager.progress.pinned_files, 0);
    assert_eq!(h.manager.progress.pinned_bytes, 0);
    assert_eq!(h.manager.progress.bytes_to_pin, 2487);
    assert_eq!(h.manager.progress.required_space, 4096);
    assert_eq!(h.manager.progress.syncing_files, 0);
    assert_eq!(h.file(id).path, path);

    // Metadata indicates that the file is still not pinned.
    h.manager
        .on_metadata_for_modified_file(id, &path, FileError::Ok, Some(item.metadata()));
    assert_eq!(h.manager.files_to_pin, BTreeSet::from([id]));
    assert_eq!(h.manager.files_to_track.len(), 1);
    let progress = &h.manager.progress;
    assert_eq!(progress.failed_files, 0);
    assert_eq!(progress.pinned_files, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.bytes_to_pin, 2487);
    assert_eq!(progress.required_space, 4096);
    assert_eq!(progress.syncing_files, 0);
    assert!(!h.file(id).pinned);

    // Metadata indicates that the file is pinned but not available offline.
    item.pinned = true;
    h.manager
        .on_metadata_for_modified_file(id, &path, FileError::Ok, Some(item.metadata()));
    assert_eq!(h.manager.files_to_pin, BTreeSet::from([id]));
    assert_eq!(h.manager.files_to_track.len(), 1);
    let progress = &h.manager.progress;
    assert_eq!(progress.failed_files, 0);
    assert_eq!(progress.pinned_files, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.bytes_to_pin, 2487);
    assert_eq!(progress.required_space, 4096);
    assert_eq!(progress.syncing_files, 0);

    // Metadata indicates that the file is pinned and available offline.
    item.available_offline = true;
    item.size = 87489;
    h.manager
        .on_metadata_for_modified_file(id, &path, FileError::Ok, Some(item.metadata()));
    assert!(h.manager.files_to_pin.is_empty());
    assert!(h.manager.files_to_track.is_empty());
    let progress = &h.manager.progress;
    assert_eq!(progress.failed_files, 0);
    assert_eq!(progress.pinned_files, 1);
    assert_eq!(progress.pinned_bytes, 87489);
    assert_eq!(progress.bytes_to_pin, 87489);
    assert_eq!(progress.required_space, 0);
    assert_eq!(progress.syncing_files, 0);

    // Reset counters.
    h.manager.progress.pinned_files = 0;
    h.manager.progress.pinned_bytes = 0;
    h.manager.progress.bytes_to_pin = 0;

    // Add a tracked and pinned file.
    item.pinned = true;
    item.available_offline = false;
    assert!(h.manager.add(&item.metadata(), &path));
    assert!(h.manager.files_to_pin.is_empty());
    assert_eq!(h.manager.files_to_track.len(), 1);

    // Metadata indicates that the file has been unexpectedly unpinned.
    item.pinned = false;
    h.manager
        .on_metadata_for_modified_file(id, &path, FileError::Ok, Some(item.metadata()));
    assert!(h.manager.files_to_pin.is_empty());
    assert!(h.manager.files_to_track.is_empty());
    let progress = &h.manager.progress;
    assert_eq!(progress.failed_files, 1);
    assert_eq!(progress.pinned_files, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.bytes_to_pin, 0);
    assert_eq!(progress.required_space, 0);
    assert_eq!(progress.syncing_files, 0);

    h.manager.progress.stage = Stage::Stopped;
}

// Tests PinningManager::OnItemProgress().
#[test]
fn on_item_progress() {
    let mut h = Harness::new();
    h.manager.progress.bytes_to_pin = 30000;
    h.manager.progress.required_space = 32768;
    h.manager.progress.stage = Stage::Syncing;
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.failed_files, 0);
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, 0);
        assert_eq!(progress.bytes_to_pin, 30000);
        assert_eq!(progress.required_space, 32768);
    }

    let id1 = Id(549);
    let path1 = h.mount.append_ascii("Path 1");
    let id2 = Id(17);
    let path2 = h.mount.append_ascii("Path 2");

    // Put in place a couple of files to track.
    h.manager.files_to_track.insert(
        id1,
        super::File {
            path: FilePath::new("/Path 1"),
            total: 10000,
            pinned: true,
            transferred: 0,
            in_progress: false,
        },
    );
    h.manager.progress.syncing_files += 1;
    h.manager.files_to_track.insert(
        id2,
        super::File {
            path: FilePath::new("/Path 2"),
            total: 20000,
            pinned: true,
            transferred: 0,
            in_progress: false,
        },
    );
    h.manager.progress.syncing_files += 1;
    assert_eq!(h.manager.files_to_track.len(), 2);
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.syncing_files, 2);
        assert_eq!(progress.failed_files, 0);
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, 0);
        assert_eq!(progress.bytes_to_pin, 30000);
        assert_eq!(progress.required_space, 32768);
    }

    // Mark file 1 as queued.
    h.manager
        .on_item_progress(&progress_event(id1.0, path1.clone(), 0));
    assert_eq!(h.manager.files_to_track.len(), 2);
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.syncing_files, 2);
        assert_eq!(progress.failed_files, 0);
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, 0);
        assert_eq!(progress.bytes_to_pin, 30000);
        assert_eq!(progress.required_space, 32768);
    }
    {
        let file = h.file(id1);
        assert_eq!(file.path, FilePath::new("/Path 1"));
        assert_eq!(file.total, 10000);
        assert_eq!(file.transferred, 0);
        assert!(file.pinned);
        assert!(!file.in_progress);
    }

    // Mark file 1 as in progress.
    h.manager
        .on_item_progress(&progress_event(id1.0, path1.clone(), 20));
    assert_eq!(h.manager.files_to_track.len(), 2);
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.syncing_files, 2);
        assert_eq!(progress.failed_files, 0);
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, 2000);
        assert_eq!(progress.bytes_to_pin, 30000);
        assert_eq!(progress.required_space, 28672);
    }
    {
        let file = h.file(id1);
        assert_eq!(file.path, FilePath::new("/Path 1"));
        assert_eq!(file.total, 10000);
        assert_eq!(file.transferred, 2000);
        assert!(file.pinned);
        assert!(file.in_progress);
    }

    // Mark file 2 as in progress.
    h.manager
        .on_item_progress(&progress_event(id2.0, path2.clone(), 50));
    assert_eq!(h.manager.files_to_track.len(), 2);
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.syncing_files, 2);
        assert_eq!(progress.failed_files, 0);
        assert_eq!(progress.pinned_files, 0);
        assert_eq!(progress.pinned_bytes, 12000);
        assert_eq!(progress.bytes_to_pin, 30000);
        assert_eq!(progress.required_space, 16384);
    }
    {
        let file = h.file(id2);
        assert_eq!(file.path, FilePath::new("/Path 2"));
        assert_eq!(file.total, 20000);
        assert_eq!(file.transferred, 10000);
        assert!(file.pinned);
        assert!(file.in_progress);
    }

    // Mark file 1 as completed.
    h.manager
        .on_item_progress(&progress_event(id1.0, path1.clone(), 100));
    assert_eq!(h.manager.files_to_track.len(), 1);
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.syncing_files, 1);
        assert_eq!(progress.failed_files, 0);
        assert_eq!(progress.pinned_files, 1);
        assert_eq!(progress.pinned_bytes, 20000);
        assert_eq!(progress.bytes_to_pin, 30000);
        assert_eq!(progress.required_space, 8192);
    }
    assert!(!h.manager.files_to_track.contains_key(&id1));

    // Paths not parented at the `mount` should be ignored.
    h.manager.on_item_progress(&progress_event(
        329,
        h.mount.append_ascii("Profile").append_ascii("Path 3"),
        0,
    ));
    assert_eq!(h.manager.files_to_track.len(), 1);
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.syncing_files, 1);
        assert_eq!(progress.failed_files, 0);
        assert_eq!(progress.pinned_files, 1);
        assert_eq!(progress.pinned_bytes, 20000);
        assert_eq!(progress.bytes_to_pin, 30000);
        assert_eq!(progress.required_space, 8192);
    }

    // Untracked ids should not increment the pinned file count.
    h.manager
        .on_item_progress(&progress_event(458, h.mount.append_ascii("Path 2"), 100));
    assert_eq!(h.manager.files_to_track.len(), 1);
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.syncing_files, 1);
        assert_eq!(progress.failed_files, 0);
        assert_eq!(progress.pinned_files, 1);
        assert_eq!(progress.pinned_bytes, 20000);
        assert_eq!(progress.bytes_to_pin, 30000);
        assert_eq!(progress.required_space, 8192);
    }

    h.manager.stop();

    // Events received when the PinningManager is stopped are ignored.
    h.manager
        .on_item_progress(&progress_event(id2.0, path2.clone(), 80));
    let progress = &h.manager.progress;
    assert_eq!(progress.stage, Stage::Stopped);
    assert_eq!(progress.syncing_files, 0);
    assert_eq!(progress.failed_files, 0);
    assert_eq!(progress.pinned_files, 1);
    assert_eq!(progress.pinned_bytes, 20000);
    assert_eq!(progress.bytes_to_pin, 30000);
    assert_eq!(progress.required_space, 8192);
}

// Tests what happens when PinningManager cannot get free space during initial
// setup.
#[test]
fn cannot_get_free_space1() {
    let mut h = Harness::new();
    start_with_space(&mut h, -1);
    assert_eq!(h.stages(), vec![Stage::CannotGetFreeSpace]);
    assert!(h.started.is_empty());
    let progress = h.manager.get_progress();
    assert_eq!(progress.stage, Stage::CannotGetFreeSpace);
    assert_eq!(progress.free_space, 0);
    assert_eq!(progress.required_space, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.pinned_files, 0);
}

// Tests what happens when PinningManager cannot get free space during the
// periodic check.
#[test]
fn cannot_get_free_space2() {
    let mut h = Harness::new();
    h.manager.progress.stage = Stage::Syncing;
    h.space.push_back(-1);
    h.manager.check_free_space();
    h.pump();
    assert_eq!(h.stages(), vec![Stage::CannotGetFreeSpace]);
    let progress = h.manager.get_progress();
    assert_eq!(progress.stage, Stage::CannotGetFreeSpace);
    assert_eq!(progress.free_space, 0);
    assert_eq!(progress.required_space, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.pinned_files, 0);
}

#[test]
fn cannot_list_files() {
    let mut h = Harness::new();
    h.pages.push_back((FileError::Failed, None));
    start_with_space(&mut h, 1 << 30); // 1 GB.
    assert_eq!(h.started.len(), 1);
    assert_eq!(h.stages(), vec![Stage::CannotListFiles]);
    let progress = h.manager.get_progress();
    assert_eq!(progress.stage, Stage::CannotListFiles);
    assert_eq!(progress.free_space, 1 << 30);
    assert_eq!(progress.required_space, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.pinned_files, 0);
}

// Tests what happens when PinningManager cannot get enough free space during
// the initial setup.
#[test]
fn not_enough_space() {
    let mut h = Harness::new();
    // Mock Drive search to return 3 unpinned files that total just above 512
    // MB. The available space of 2.5 GB is not enough if you take in account
    // the 2 GB margin.
    let items = vec![
        DriveItem::new(300 << 20),
        DriveItem::new(212 << 20),
        DriveItem::new(1),
    ];
    h.script_listing(vec![
        (FileError::Ok, query_items(&items)),
        (FileError::Ok, vec![]),
    ]);
    start_with_space(&mut h, 2560 << 20); // 2.5 GB.
    assert_eq!(h.started.len(), 1);
    assert_eq!(h.stages(), vec![Stage::NotEnoughSpace]);
    let progress = h.manager.get_progress();
    assert_eq!(progress.stage, Stage::NotEnoughSpace);
    assert_eq!(progress.free_space, 2560 << 20);
    assert_eq!(progress.required_space, (512 << 20) + (4 << 10));
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.pinned_files, 0);
}

// Tests what happens when PinningManager cannot get enough free space during
// the periodic check.
#[test]
fn not_enough_space2() {
    let mut h = Harness::new();
    h.manager.progress.stage = Stage::Syncing;
    h.space.push_back(200 << 20); // 200 MB.
    h.manager.check_free_space();
    h.pump();
    assert_eq!(h.stages(), vec![Stage::NotEnoughSpace]);
    let progress = h.manager.get_progress();
    assert_eq!(progress.stage, Stage::NotEnoughSpace);
    assert_eq!(progress.free_space, 200 << 20);
    assert_eq!(progress.required_space, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.pinned_files, 0);
}

// Tests what happens when PinningManager cannot get enough free space that has
// been emitted by the `LowDiskSpace` message sent via cryptohome UserDataAuth
// service.
#[test]
fn not_enough_space3() {
    let mut h = Harness::new();
    h.manager.progress.stage = Stage::Syncing;
    h.manager.on_low_disk_space(200 << 20);
    h.pump();
    assert_eq!(h.stages(), vec![Stage::NotEnoughSpace]);
    let progress = h.manager.get_progress();
    assert_eq!(progress.stage, Stage::NotEnoughSpace);
    assert_eq!(progress.free_space, 200 << 20);
    assert_eq!(progress.required_space, 0);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.pinned_files, 0);
}

#[test]
fn on_space_update() {
    let mut h = Harness::new();
    h.manager.progress.stage = Stage::Syncing;

    h.manager.on_space_update(2 << 30);
    assert_eq!(h.manager.progress.stage, Stage::Syncing);
    assert_eq!(h.manager.progress.free_space, 2 << 30);
    assert_eq!(h.manager.progress.required_space, 0);
    assert_eq!(h.manager.progress.pinned_bytes, 0);
    assert_eq!(h.manager.progress.pinned_files, 0);
    assert!(!h.manager.monitoring_space);

    h.manager.set_spaced_connected(true);

    // Transition to kNotEnoughSpace.
    h.manager.on_space_update(1 << 30);
    assert_eq!(h.manager.progress.stage, Stage::NotEnoughSpace);
    assert_eq!(h.manager.progress.free_space, 1 << 30);
    assert_eq!(h.manager.progress.required_space, 0);
    assert_eq!(h.manager.progress.pinned_bytes, 0);
    assert_eq!(h.manager.progress.pinned_files, 0);
    assert!(h.manager.monitoring_space);

    // Still in kNotEnoughSpace.
    h.manager.on_space_update(0);
    assert_eq!(h.manager.progress.stage, Stage::NotEnoughSpace);
    assert_eq!(h.manager.progress.free_space, 0);
    assert_eq!(h.manager.progress.required_space, 0);
    assert_eq!(h.manager.progress.pinned_bytes, 0);
    assert_eq!(h.manager.progress.pinned_files, 0);
    assert!(h.manager.monitoring_space);

    // Go back to enough space.
    h.manager.on_space_update(2 << 30);
    assert_eq!(h.manager.progress.stage, Stage::Success);
    assert_eq!(h.manager.progress.free_space, 2 << 30);
    assert_eq!(h.manager.progress.required_space, 0);
    assert_eq!(h.manager.progress.pinned_bytes, 0);
    assert_eq!(h.manager.progress.pinned_files, 0);
    assert!(!h.manager.monitoring_space);

    h.manager.progress.stage = Stage::Stopped;
}

#[test]
fn start_monitoring_space() {
    let mut h = Harness::new();
    h.manager.progress.stage = Stage::Syncing;
    assert!(!h.manager.monitoring_space);

    // If SpacedClient is not connected, then StartMonitoringSpace should fail.
    h.manager.set_spaced_connected(false);
    assert!(!h.manager.start_monitoring_space());
    assert!(!h.manager.monitoring_space);

    // If SpacedClient is connected, then StartMonitoringSpace should succeed.
    h.manager.set_spaced_connected(true);
    assert!(h.manager.start_monitoring_space());
    assert!(h.manager.monitoring_space);

    // StartMonitoringSpace called when it is already monitoring.
    assert!(h.manager.start_monitoring_space());
    assert!(h.manager.monitoring_space);

    // Stop monitoring.
    h.manager.stop_monitoring_space();
    assert!(!h.manager.monitoring_space);

    // Stop monitoring when it is already stopped.
    h.manager.stop_monitoring_space();
    assert!(!h.manager.monitoring_space);

    h.manager.progress.stage = Stage::Stopped;
}

#[test]
fn calculate_required_space() {
    let mut h = Harness::new();
    assert!(h.manager.progress.should_pin);

    // Pin manager not in the right stage to start calculating required space.
    for stage in [
        Stage::GettingFreeSpace,
        Stage::ListingFiles,
        Stage::Syncing,
        Stage::PausedOffline,
        Stage::PausedBatterySaver,
    ] {
        h.manager.progress.stage = stage;
        assert!(!h.manager.calculate_required_space());
        assert!(h.manager.progress.should_pin);
        assert_eq!(h.manager.progress.stage, stage);
    }

    // Pin manager already calculating required space.
    for stage in [Stage::GettingFreeSpace, Stage::ListingFiles, Stage::Syncing] {
        h.manager.progress.should_pin = false;
        h.manager.progress.stage = stage;
        assert!(h.manager.calculate_required_space());
        assert!(!h.manager.progress.should_pin);
        assert_eq!(h.manager.progress.stage, stage);
    }

    // Pin manager is stopped. Start calculating required space.
    h.manager.progress.should_pin = true;
    h.manager.progress.stage = Stage::Stopped;
    h.take_pending();
    assert!(h.manager.calculate_required_space());
    assert_eq!(h.pending_free_space(), 1);
    assert!(!h.manager.progress.should_pin);
    assert_eq!(h.manager.progress.stage, Stage::GettingFreeSpace);

    for stage in [
        Stage::Success,
        Stage::CannotListFiles,
        Stage::CannotGetFreeSpace,
        Stage::CannotEnableDocsOffline,
    ] {
        h.manager.progress.should_pin = true;
        h.manager.progress.stage = stage;
        h.take_pending();
        assert!(h.manager.calculate_required_space());
        assert_eq!(h.pending_free_space(), 1);
        assert!(!h.manager.progress.should_pin);
        assert_eq!(h.manager.progress.stage, Stage::GettingFreeSpace);
    }
    h.manager.progress.stage = Stage::Stopped;
}

#[test]
fn just_check_required_space() {
    let mut h = Harness::new();
    // Mock Drive search to return 2 unpinned files that total to 512 MB. The
    // available space of 2.5GB is just enough if you take in account the 2 GB
    // margin.
    let items = vec![DriveItem::new(300 << 20), DriveItem::new(212 << 20)];
    h.script_listing(vec![
        (FileError::Ok, query_items(&items)),
        (FileError::Ok, vec![]),
    ]);
    h.space.push_back(2560 << 20); // 2.5 GB.
    assert!(h.manager.calculate_required_space());
    h.pump();

    assert_eq!(h.started.len(), 1);
    assert_eq!(h.stages(), vec![Stage::Success]);
    let progress = h.manager.get_progress();
    assert_eq!(progress.stage, Stage::Success);
    assert_eq!(progress.free_space, 2560 << 20);
    assert_eq!(progress.required_space, 512 << 20);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.pinned_files, 0);
    assert_eq!(
        h.histograms.samples(histogram::TIME_SPENT_LISTING),
        vec![progress.time_spent_listing_items.in_millis()]
    );
}

#[test]
fn when_more_results_returned_next_page_is_attempted() {
    let mut h = Harness::new();
    let items_1 = vec![DriveItem::new(100 << 20), DriveItem::new(100 << 20)];
    let items_2 = vec![DriveItem::new(100 << 20), DriveItem::new(100 << 20)];
    h.script_listing(vec![
        (FileError::Ok, query_items(&items_1)),
        (FileError::OkWithMoreResults, vec![]),
        (FileError::Ok, query_items(&items_2)),
        (FileError::Ok, vec![]),
    ]);
    h.space.push_back(2560 << 20); // 2.5 GB.
    assert!(h.manager.calculate_required_space());
    h.pump();

    assert_eq!(h.started.len(), 1);
    assert_eq!(h.stages(), vec![Stage::Success]);
    let progress = h.manager.get_progress();
    assert_eq!(progress.stage, Stage::Success);
    assert_eq!(progress.free_space, 2560 << 20);
    assert_eq!(progress.required_space, 400 << 20);
    assert_eq!(progress.pinned_bytes, 0);
    assert_eq!(progress.pinned_files, 0);
}

// Tests PinningManager::SetOnline() and BatterySaverModeStateChanged().
#[test]
fn set_online_and_battery_ok() {
    let mut h = Harness::new();
    let set_online = |h: &mut Harness, online: bool| {
        h.manager.set_online(online);
        assert_eq!(h.manager.is_online, online);
    };
    let set_battery_ok = |h: &mut Harness, ok: bool| {
        h.manager.on_battery_saver_mode_changed(!ok);
        assert_eq!(h.manager.is_battery_ok, ok);
    };

    assert_eq!(h.manager.progress.stage, Stage::Stopped);
    assert!(h.manager.is_online);
    assert!(h.manager.is_battery_ok);

    // Online or battery change before starting should remain in Stopped state.
    set_online(&mut h, false);
    assert_eq!(h.manager.progress.stage, Stage::Stopped);
    set_online(&mut h, true);
    assert_eq!(h.manager.progress.stage, Stage::Stopped);
    set_battery_ok(&mut h, false);
    assert_eq!(h.manager.progress.stage, Stage::Stopped);
    set_battery_ok(&mut h, true);
    assert_eq!(h.manager.progress.stage, Stage::Stopped);

    // Start when not online should go to PausedOffline.
    set_online(&mut h, false);
    set_battery_ok(&mut h, true);
    h.manager.start();
    assert_eq!(h.manager.progress.stage, Stage::PausedOffline);
    h.manager.stop();
    assert_eq!(h.manager.progress.stage, Stage::Stopped);

    // Start when battery saver should go to PausedBatterySaver.
    set_online(&mut h, true);
    set_battery_ok(&mut h, false);
    h.manager.start();
    assert_eq!(h.manager.progress.stage, Stage::PausedBatterySaver);
    h.manager.stop();
    assert_eq!(h.manager.progress.stage, Stage::Stopped);

    // Start should go to state GettingFreeSpace.
    set_online(&mut h, true);
    set_battery_ok(&mut h, true);
    h.take_pending();
    h.manager.start();
    assert_eq!(h.manager.progress.stage, Stage::GettingFreeSpace);
    assert_eq!(h.pending_free_space(), 1);

    // Once started, going offline should toggle pause.
    set_online(&mut h, true);
    assert_eq!(h.manager.progress.stage, Stage::GettingFreeSpace);
    set_online(&mut h, false);
    assert_eq!(h.manager.progress.stage, Stage::PausedOffline);
    h.take_pending();
    set_online(&mut h, true);
    assert_eq!(h.manager.progress.stage, Stage::GettingFreeSpace);
    assert_eq!(h.pending_free_space(), 1);

    // Once started, battery saver should toggle pause.
    set_battery_ok(&mut h, true);
    assert_eq!(h.manager.progress.stage, Stage::GettingFreeSpace);
    set_battery_ok(&mut h, false);
    assert_eq!(h.manager.progress.stage, Stage::PausedBatterySaver);
    h.take_pending();
    set_battery_ok(&mut h, true);
    assert_eq!(h.manager.progress.stage, Stage::GettingFreeSpace);
    assert_eq!(h.pending_free_space(), 1);

    // When both offline and battery saver are set, we should remain in the
    // current Paused state. Resolving one of them should leave us in correct
    // Paused state.
    set_online(&mut h, false);
    assert_eq!(h.manager.progress.stage, Stage::PausedOffline);
    set_battery_ok(&mut h, false);
    assert_eq!(h.manager.progress.stage, Stage::PausedOffline);
    set_battery_ok(&mut h, true);
    assert_eq!(h.manager.progress.stage, Stage::PausedOffline);
    set_battery_ok(&mut h, false);
    assert_eq!(h.manager.progress.stage, Stage::PausedOffline);
    set_online(&mut h, true);
    assert_eq!(h.manager.progress.stage, Stage::PausedBatterySaver);
    h.take_pending();
    set_battery_ok(&mut h, true);
    assert_eq!(h.manager.progress.stage, Stage::GettingFreeSpace);
    assert_eq!(h.pending_free_space(), 1);
    set_battery_ok(&mut h, false);
    assert_eq!(h.manager.progress.stage, Stage::PausedBatterySaver);
    set_online(&mut h, false);
    assert_eq!(h.manager.progress.stage, Stage::PausedBatterySaver);
    set_online(&mut h, true);
    assert_eq!(h.manager.progress.stage, Stage::PausedBatterySaver);
    set_online(&mut h, false);
    assert_eq!(h.manager.progress.stage, Stage::PausedBatterySaver);
    set_battery_ok(&mut h, true);
    assert_eq!(h.manager.progress.stage, Stage::PausedOffline);
    h.take_pending();
    set_online(&mut h, true);
    assert_eq!(h.manager.progress.stage, Stage::GettingFreeSpace);
    assert_eq!(h.pending_free_space(), 1);

    // Stop should go to state Stopped.
    h.manager.stop();
    assert_eq!(h.manager.progress.stage, Stage::Stopped);
}

// Tests PinningManager::HandleQueryItem().
#[test]
fn handle_query_item() {
    let mut h = Harness::new();
    h.manager.progress.stage = Stage::ListingFiles;
    h.manager.progress.max_active_queries = 2;
    h.manager.progress.active_queries = 2;
    h.manager.progress.total_queries = 2;

    let saved_progress = h.manager.progress.clone();
    // Clears the progress and the lists, as the C++ `reset` lambda does.
    let reset = |h: &mut Harness| {
        h.manager.progress = saved_progress.clone();
        h.manager.listed_items.clear();
        h.manager.files_to_pin.clear();
        h.manager.files_to_track.clear();
    };

    // The C++ call also passes the folder path, which only appears in logs.
    let dir_id = Id(101);
    let mut item = QueryItem {
        path: FilePath::new("/root/Folder/Item"),
        metadata: FileMetadata {
            stable_id: 102,
            size: 0,
            pinned: false,
            available_offline: false,
            ..file_metadata(102, 0)
        },
    };

    // The C++ test also sends an item of an undefined type, which the Rust
    // enum cannot hold.

    // Broken shortcuts.
    item.metadata.shortcut_details = Some(ShortcutDetails {
        target_stable_id: 201,
        target_lookup_status: LookupStatus::Unknown,
    });
    item.metadata.item_type = ItemType::File;
    item.metadata.stable_id += 1;
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.listed_shortcuts, 0);
        assert_eq!(progress.broken_shortcuts, 0);
        assert_eq!(progress.listed_dirs, 0);
        assert_eq!(progress.listed_files, 0);
        assert_eq!(progress.listed_docs, 0);
    }
    h.manager.handle_query_item(dir_id, &mut item);
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.skipped_items, 1);
        assert_eq!(progress.listed_shortcuts, 1);
        assert_eq!(progress.broken_shortcuts, 1);
        assert_eq!(progress.listed_dirs, 0);
        assert_eq!(progress.listed_files, 0);
        assert_eq!(progress.listed_docs, 0);
    }
    assert!(h.manager.listed_items.is_empty());
    reset(&mut h);

    shortcut_of(&mut item).target_lookup_status = LookupStatus::PermissionDenied;
    shortcut_of(&mut item).target_stable_id += 1;
    item.metadata.stable_id += 1;
    h.manager.handle_query_item(dir_id, &mut item);
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.skipped_items, 1);
        assert_eq!(progress.listed_shortcuts, 1);
        assert_eq!(progress.broken_shortcuts, 1);
        assert_eq!(progress.listed_dirs, 0);
        assert_eq!(progress.listed_files, 0);
        assert_eq!(progress.listed_docs, 0);
    }
    assert!(h.manager.listed_items.is_empty());
    reset(&mut h);

    shortcut_of(&mut item).target_lookup_status = LookupStatus::NotFound;
    shortcut_of(&mut item).target_stable_id += 1;
    item.metadata.stable_id += 1;
    h.manager.handle_query_item(dir_id, &mut item);
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.skipped_items, 1);
        assert_eq!(progress.listed_shortcuts, 1);
        assert_eq!(progress.broken_shortcuts, 1);
        assert_eq!(progress.listed_dirs, 0);
        assert_eq!(progress.listed_files, 0);
        assert_eq!(progress.listed_docs, 0);
    }
    assert!(h.manager.listed_items.is_empty());
    reset(&mut h);

    // Shortcut to trashed item.
    shortcut_of(&mut item).target_lookup_status = LookupStatus::Ok;
    shortcut_of(&mut item).target_stable_id += 1;
    item.metadata.trashed = true;
    item.metadata.stable_id += 1;
    h.manager.handle_query_item(dir_id, &mut item);
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.skipped_items, 1);
        assert_eq!(progress.listed_shortcuts, 1);
        assert_eq!(progress.broken_shortcuts, 1);
        assert_eq!(progress.listed_dirs, 0);
        assert_eq!(progress.listed_files, 0);
        assert_eq!(progress.listed_docs, 0);
    }
    assert!(h.manager.listed_items.is_empty());
    reset(&mut h);
    item.metadata.trashed = false;

    // Valid shortcut to file.
    shortcut_of(&mut item).target_stable_id += 1;
    let target_id = Id(shortcut_of(&mut item).target_stable_id);
    item.metadata.stable_id += 1;
    let stable_id = Id(item.metadata.stable_id);
    assert_ne!(target_id, stable_id);
    shortcut_of(&mut item).target_lookup_status = LookupStatus::Ok;
    item.metadata.item_type = ItemType::File;
    item.metadata.size = 10000;
    h.manager.handle_query_item(dir_id, &mut item);
    assert!(item.metadata.shortcut_details.is_none());
    assert_eq!(Id(item.metadata.stable_id), target_id);
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.skipped_items, 0);
        assert_eq!(progress.listed_shortcuts, 1);
        assert_eq!(progress.broken_shortcuts, 0);
        assert_eq!(progress.listed_dirs, 0);
        assert_eq!(progress.listed_files, 1);
        assert_eq!(progress.listed_docs, 0);
        assert_eq!(progress.pinned_bytes, 0);
    }
    assert_eq!(h.manager.listed_items.len(), 1);
    assert_eq!(h.manager.listed_items.get(&target_id), Some(&dir_id));
    assert_eq!(h.manager.files_to_pin, BTreeSet::from([target_id]));
    reset(&mut h);

    // Shortcut to hosted doc, that gets skipped.
    item.metadata.shortcut_details = Some(ShortcutDetails {
        target_lookup_status: LookupStatus::Ok,
        target_stable_id: target_id.0,
    });
    item.metadata.stable_id = stable_id.0;
    item.metadata.item_type = ItemType::Hosted;
    item.metadata.size = 0;
    h.manager.handle_query_item(dir_id, &mut item);
    assert!(item.metadata.shortcut_details.is_none());
    assert_eq!(Id(item.metadata.stable_id), target_id);
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.skipped_items, 1);
        assert_eq!(progress.listed_shortcuts, 1);
        assert_eq!(progress.listed_dirs, 0);
        assert_eq!(progress.listed_files, 0);
        assert_eq!(progress.listed_docs, 1);
        assert_eq!(progress.pinned_bytes, 0);
    }
    assert_eq!(h.manager.listed_items.len(), 1);
    assert_eq!(h.manager.listed_items.get(&target_id), Some(&dir_id));
    assert!(h.manager.files_to_pin.is_empty());
    reset(&mut h);

    // Valid shortcut to directory to directory outside My drive. The C++ item
    // also names a target path, which does not change the outcome.
    item.metadata.shortcut_details = Some(ShortcutDetails {
        target_lookup_status: LookupStatus::Ok,
        target_stable_id: target_id.0,
    });
    item.metadata.stable_id = stable_id.0;
    item.metadata.item_type = ItemType::Directory;
    item.path = FilePath::new("/root/Folder");
    item.metadata.size = 0;
    h.manager.handle_query_item(dir_id, &mut item);
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.skipped_items, 1);
        assert_eq!(progress.listed_shortcuts, 1);
        assert_eq!(progress.broken_shortcuts, 0);
        assert_eq!(progress.listed_dirs, 0);
        assert_eq!(progress.listed_files, 0);
        assert_eq!(progress.listed_docs, 0);
    }
    assert!(h.manager.listed_items.is_empty());
    assert!(h.manager.files_to_pin.is_empty());
    assert!(item.metadata.shortcut_details.is_some());
    assert_ne!(Id(item.metadata.stable_id), target_id);
    reset(&mut h);

    // Unexpected path.
    item.metadata.shortcut_details = None;
    item.metadata.item_type = ItemType::File;
    item.metadata.stable_id = stable_id.0;
    item.path = FilePath::new("/root/Unexpected");
    assert_eq!(h.manager.progress.files_to_pin, 0);
    h.manager.handle_query_item(dir_id, &mut item);
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.skipped_items, 0);
        assert_eq!(progress.listed_shortcuts, 0);
        assert_eq!(progress.listed_dirs, 0);
        assert_eq!(progress.listed_files, 1);
        assert_eq!(progress.listed_docs, 0);
        assert_eq!(progress.files_to_pin, 1);
    }
    assert_eq!(h.manager.listed_items.len(), 1);
    reset(&mut h);

    // File.
    item.metadata.stable_id += 1;
    item.metadata.item_type = ItemType::File;
    item.path = FilePath::new("/root/Folder/File");
    h.manager.handle_query_item(dir_id, &mut item);
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.skipped_items, 0);
        assert_eq!(progress.listed_shortcuts, 0);
        assert_eq!(progress.listed_dirs, 0);
        assert_eq!(progress.listed_files, 1);
        assert_eq!(progress.listed_docs, 0);
        assert_eq!(progress.files_to_pin, 1);
    }
    assert_eq!(h.manager.listed_items.len(), 1);
    reset(&mut h);

    // Hosted doc.
    item.metadata.stable_id += 1;
    item.metadata.item_type = ItemType::Hosted;
    item.path = FilePath::new("/root/Folder/Doc");
    h.manager.handle_query_item(dir_id, &mut item);
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.skipped_items, 1);
        assert_eq!(progress.listed_shortcuts, 0);
        assert_eq!(progress.listed_dirs, 0);
        assert_eq!(progress.listed_files, 0);
        assert_eq!(progress.listed_docs, 1);
        assert_eq!(progress.files_to_pin, 0);
    }
    assert_eq!(h.manager.listed_items.len(), 1);
    reset(&mut h);

    // Directory.
    item.metadata.stable_id += 1;
    item.metadata.item_type = ItemType::Directory;
    item.path = FilePath::new("/root/Folder/Dir");
    h.manager.handle_query_item(dir_id, &mut item);
    h.pump();
    assert_eq!(h.started.len(), 1);
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.skipped_items, 0);
        assert_eq!(progress.listed_shortcuts, 0);
        assert_eq!(progress.listed_dirs, 1);
        assert_eq!(progress.listed_files, 0);
        assert_eq!(progress.listed_docs, 0);
        assert_eq!(progress.files_to_pin, 0);
        assert_eq!(progress.max_active_queries, 3);
        assert_eq!(progress.active_queries, 3);
        assert_eq!(progress.total_queries, 3);
    }
    assert_eq!(h.manager.listed_items.len(), 1);

    // Already visited directory.
    h.manager.handle_query_item(dir_id, &mut item);
    {
        let progress = &h.manager.progress;
        assert_eq!(progress.skipped_items, 1);
        assert_eq!(progress.listed_shortcuts, 0);
        assert_eq!(progress.listed_dirs, 1);
        assert_eq!(progress.listed_files, 0);
        assert_eq!(progress.listed_docs, 0);
        assert_eq!(progress.files_to_pin, 0);
        assert_eq!(progress.max_active_queries, 3);
        assert_eq!(progress.active_queries, 3);
        assert_eq!(progress.total_queries, 3);
    }
    assert_eq!(h.manager.listed_items.len(), 1);

    h.manager.stop();
}

// Tests PinningManager::OnNextPage() when a query is dropped before the
// response is received.
#[test]
fn drop_query() {
    let mut h = Harness::new();
    h.manager.progress.stage = Stage::ListingFiles;
    h.manager.progress.max_active_queries = 2;
    h.manager.progress.active_queries = 2;

    // Start a query for the folder, as listing does, so that the manager holds
    // it. The page request stays pending, as the mojo reply does in the C++
    // test.
    let dir_id = Id(101);
    let dir_path = FilePath::new("/root/My Folder");
    h.manager.list_items(dir_id, dir_path.clone());
    h.pump();
    assert_eq!(h.started.len(), 1);
    let (query, epoch) = h
        .pending
        .iter()
        .find_map(|c| match c {
            Command::GetNextPage { query, epoch, .. } => Some((*query, *epoch)),
            _ => None,
        })
        .expect("a pending GetNextPage");

    // Stop() drops the query. The response then arrives, and is ignored.
    h.manager.stop();
    h.pump();
    assert!(h.closed.contains(&query));
    h.manager
        .reply_next_page(epoch, query, dir_id, dir_path, FileError::Ok, vec![]);
    h.pump();
    assert_eq!(h.manager.progress.stage, Stage::Stopped);
    assert_eq!(h.manager.progress.active_queries, 0);
    assert_eq!(h.closed.iter().filter(|q| **q == query).count(), 1);
}

// Tests PinningManager::OnSearchResult() when a query finishes and there are
// still other active queries.
#[test]
fn on_search_result() {
    let mut h = Harness::new();
    h.manager.progress.stage = Stage::ListingFiles;
    h.manager.progress.max_active_queries = 2;
    h.manager.progress.active_queries = 2;

    // Query 0 is the null query of the C++ test: no manager query has it.
    h.manager.on_search_result(
        0,
        Id(101),
        FilePath::new("/root/My Folder"),
        FileError::Ok,
        vec![],
    );
    assert_eq!(h.manager.progress.stage, Stage::ListingFiles);
    assert_eq!(h.manager.progress.max_active_queries, 2);
    assert_eq!(h.manager.progress.active_queries, 1);

    h.manager
        .on_search_result(0, Id(100), FilePath::new("/root"), FileError::Ok, vec![]);
    assert_eq!(h.manager.progress.stage, Stage::NotEnoughSpace);
    assert_eq!(h.manager.progress.max_active_queries, 2);
    assert_eq!(h.manager.progress.active_queries, 0);
    h.manager.stop();
}

// Tests PinningManager::OnSearchResult() with transient errors.
#[test]
fn on_transient_error() {
    let mut h = Harness::new();
    h.manager.progress.stage = Stage::ListingFiles;

    h.pages.push_back((FileError::NoConnection, None));
    h.manager.list_items(Id::NONE, FilePath::new("/root"));
    h.pump();
    assert_eq!(h.started.len(), 1);
    assert_eq!(h.manager.progress.stage, Stage::ListingFiles);

    h.advance(TimeDelta::from_secs(4));
    assert_eq!(h.manager.progress.stage, Stage::ListingFiles);

    h.pages.push_back((FileError::ServiceUnavailable, None));
    h.advance(TimeDelta::from_secs(1));
    assert_eq!(h.manager.progress.stage, Stage::ListingFiles);

    h.advance(TimeDelta::from_secs(4));
    assert_eq!(h.manager.progress.stage, Stage::ListingFiles);

    h.pages.push_back((FileError::NoMemory, None));
    h.advance(TimeDelta::from_secs(1));
    assert_eq!(h.manager.progress.stage, Stage::CannotListFiles);
}

// Tests PinningManager::OnError().
#[test]
fn on_error() {
    let mut h = Harness::new();
    h.manager.progress.stage = Stage::Syncing;

    let error = |error_type: DriveErrorType| DriveError {
        error_type,
        path: FilePath::new("My Path"),
        stable_id: 214,
    };

    // These error types should just be logged.
    for error_type in [
        DriveErrorType::CantUploadStorageFull,
        DriveErrorType::CantUploadStorageFullOrganization,
        DriveErrorType::CantUploadSharedDriveStorageFull,
    ] {
        h.manager.on_error(&error(error_type));
        assert_eq!(h.manager.progress.stage, Stage::Syncing);
    }

    // Error of type kPinningFailedDiskFull should stop the pin manager.
    h.manager
        .on_error(&error(DriveErrorType::PinningFailedDiskFull));
    assert_eq!(h.manager.progress.stage, Stage::NotEnoughSpace);

    // Stopping the pin manager should retain the existing error stage.
    h.manager.stop();
    assert_eq!(h.manager.progress.stage, Stage::NotEnoughSpace);

    // Error of type kPinningFailedDiskFull should not have any effect if the
    // pin manager is already stopped.
    h.manager
        .on_error(&error(DriveErrorType::PinningFailedDiskFull));
    assert_eq!(h.manager.progress.stage, Stage::NotEnoughSpace);
}

// Tests that calling PinningManager::Start() when the PinningManager is already
// in progress does not have any effect.
#[test]
fn start_when_in_progress() {
    let mut h = Harness::new();
    h.manager.progress.stage = Stage::GettingFreeSpace;
    assert_eq!(h.manager.progress.stage, Stage::GettingFreeSpace);
    h.take_pending();
    h.manager.start();
    assert_eq!(h.manager.progress.stage, Stage::GettingFreeSpace);
    assert!(h.take_pending().is_empty());
    h.manager.stop();
}

// Tests PinningManager::StartPinning().
#[test]
fn start_pinning() {
    let mut h = Harness::new();
    h.manager.progress.stage = Stage::ListingFiles;
    h.manager.progress.free_space = 4 << 30; // 4 GB
    h.manager.progress.should_pin = false;
    h.manager.start_pinning();
    assert_eq!(h.manager.progress.stage, Stage::Success);
    // The C++ test expects Docs offline to be enabled once, by the second call.
    assert_eq!(h.docs_offline_calls, 0);

    h.manager.progress.stage = Stage::ListingFiles;
    h.manager.progress.should_pin = true;

    let id1 = Id(101);
    let path1 = FilePath::new("/root/Path 1");
    let size1: i64 = 6248964;
    assert!(h.manager.files_to_pin.is_empty());
    assert!(h.manager.files_to_track.is_empty());

    // Add an item.
    let md = FileMetadata {
        ..file_metadata(id1.0, size1)
    };
    assert!(h.manager.add(&md, &path1));
    assert_eq!(h.manager.files_to_pin, BTreeSet::from([id1]));
    assert_eq!(h.manager.files_to_track.len(), 1);

    h.take_pending();
    h.manager.start_pinning();
    h.pump();
    assert_eq!(h.manager.progress.stage, Stage::Syncing);
    assert_eq!(h.docs_offline_calls, 1);
    assert_eq!(h.pending_free_space(), 1);
    assert_eq!(h.pending_set_pinned(id1), 1);
    assert!(h.manager.files_to_pin.is_empty());
    assert_eq!(h.manager.files_to_track.len(), 1);
    {
        let file = h.file(id1);
        assert_eq!(file.path, path1);
        assert_eq!(file.total, size1);
        assert_eq!(file.transferred, 0);
        assert!(file.pinned);
        assert!(file.in_progress);
    }

    h.advance(TimeDelta::from_secs(19));
    assert_eq!(h.pending_metadata(id1), 0);
    h.advance(TimeDelta::from_secs(1));
    assert_eq!(h.pending_metadata(id1), 1);

    h.manager.stop();
}

// Tests PinningManager::PinSomeFiles().
#[test]
fn pin_some_files() {
    let mut h = Harness::new();
    h.manager.progress.stage = Stage::Syncing;
    h.manager.progress.free_space = 1 << 30; // 1 GB

    let id1 = Id(101);
    let path1 = FilePath::new("/root/Path 1");
    let size1: i64 = 6248964;
    assert!(h.manager.files_to_pin.is_empty());
    assert!(h.manager.files_to_track.is_empty());

    // Add an item.
    let md = FileMetadata {
        ..file_metadata(id1.0, size1)
    };
    assert!(h.manager.add(&md, &path1));
    assert_eq!(h.manager.files_to_pin, BTreeSet::from([id1]));
    assert_eq!(h.manager.files_to_track.len(), 1);
    assert_eq!(h.manager.progress.syncing_files, 0);

    h.take_pending();
    h.manager.pin_some_files();
    assert_eq!(h.manager.progress.stage, Stage::Syncing);
    assert_eq!(h.pending_set_pinned(id1), 1);
    assert!(h.manager.files_to_pin.is_empty());
    assert_eq!(h.manager.files_to_track.len(), 1);
    assert_eq!(h.manager.progress.syncing_files, 1);
    {
        let file = h.file(id1);
        assert_eq!(file.path, path1);
        assert_eq!(file.total, size1);
        assert_eq!(file.transferred, 0);
        assert!(file.pinned);
        assert!(file.in_progress);
    }

    // Add manager.queue_size_ + 20 items to pin.
    for i in 0..MAX_QUEUE_SIZE + 20 {
        let md = file_metadata(200 + i, 1000 + 10 * i);
        assert!(h
            .manager
            .add(&md, &FilePath::new(format!("/root/Path {i:02}"))));
    }
    assert_eq!(h.manager.files_to_pin.len(), (MAX_QUEUE_SIZE + 20) as usize);
    assert_eq!(
        h.manager.files_to_track.len(),
        (MAX_QUEUE_SIZE + 21) as usize
    );
    assert_eq!(h.manager.progress.syncing_files, 1);

    h.take_pending();
    h.manager.pin_some_files();
    h.pump();
    assert_eq!(h.manager.progress.stage, Stage::Syncing);
    assert_eq!(h.pending_set_pinned_total(), (MAX_QUEUE_SIZE - 1) as usize);
    assert_eq!(h.manager.files_to_pin.len(), 21);
    assert_eq!(
        h.manager.files_to_track.len(),
        (MAX_QUEUE_SIZE + 21) as usize
    );
    assert_eq!(h.manager.progress.syncing_files, MAX_QUEUE_SIZE as i32);

    // Remove 30 files from the set of files to track.
    let pinned_ids: Vec<Id> = h
        .manager
        .files_to_track
        .iter()
        .filter(|(_, file)| file.pinned)
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(pinned_ids.len(), MAX_QUEUE_SIZE as usize);
    for id in pinned_ids.into_iter().take(30) {
        h.manager.remove(id, &FilePath::new(""), 0);
    }

    assert_eq!(h.manager.files_to_pin.len(), 21);
    assert_eq!(
        h.manager.files_to_track.len(),
        (MAX_QUEUE_SIZE - 9) as usize
    );
    assert_eq!(
        h.manager.progress.syncing_files,
        (MAX_QUEUE_SIZE - 30) as i32
    );

    h.take_pending();
    h.manager.pin_some_files();
    h.pump();
    assert_eq!(h.manager.progress.stage, Stage::Syncing);
    assert_eq!(h.pending_set_pinned_total(), 21);
    assert!(h.manager.files_to_pin.is_empty());
    assert_eq!(
        h.manager.files_to_track.len(),
        (MAX_QUEUE_SIZE - 9) as usize
    );
    assert_eq!(
        h.manager.progress.syncing_files,
        (MAX_QUEUE_SIZE - 9) as i32
    );

    h.manager.files_to_track.clear();
    h.manager.progress.syncing_files = 0;
    assert!(!h.manager.progress.emptied_queue);
    h.manager.pin_some_files();
    assert_eq!(h.manager.progress.stage, Stage::Syncing);
    assert!(h.manager.files_to_pin.is_empty());
    assert!(h.manager.files_to_track.is_empty());
    assert!(h.manager.progress.emptied_queue);

    h.manager.progress.emptied_queue = false;
    h.advance(TimeDelta::from_secs(4));
    h.manager.pin_some_files();
    assert!(h.manager.progress.emptied_queue);

    h.manager.progress.emptied_queue = false;
    h.advance(TimeDelta::from_secs(400));
    h.manager.pin_some_files();
    assert!(h.manager.progress.emptied_queue);

    h.manager.progress.emptied_queue = false;
    h.advance(TimeDelta::from_secs(4000));
    h.manager.pin_some_files();
    assert!(h.manager.progress.emptied_queue);

    h.manager.stop();
}

// Tests PinningManager::CheckStalledFiles().
#[test]
fn check_stalled_files() {
    let mut h = Harness::new();
    h.manager.progress.stage = Stage::Syncing;
    h.manager.progress.free_space = 1 << 30; // 1 GB

    let id1 = Id(101);
    let path1 = FilePath::new("/root/Path 1");
    let size1: i64 = 6248964;

    let id2 = Id(102);
    let path2 = FilePath::new("/root/Path 2");
    let size2: i64 = 257835;

    assert!(h.manager.files_to_pin.is_empty());
    assert!(h.manager.files_to_track.is_empty());

    // Add an item.
    let md = FileMetadata {
        pinned: true,
        ..file_metadata(id1.0, size1)
    };
    assert!(h.manager.add(&md, &path1));
    let md = FileMetadata {
        ..file_metadata(id2.0, size2)
    };
    assert!(h.manager.add(&md, &path2));

    assert_eq!(h.manager.files_to_pin, BTreeSet::from([id2]));
    assert_eq!(h.manager.files_to_track.len(), 2);
    {
        let file = h.file(id1);
        assert_eq!(file.path, path1);
        assert_eq!(file.total, size1);
        assert_eq!(file.transferred, 0);
        assert!(file.pinned);
        assert!(file.in_progress);
    }

    h.take_pending();
    h.manager.check_stalled_files();
    h.pump();
    assert_eq!(h.manager.files_to_pin, BTreeSet::from([id2]));
    assert_eq!(h.manager.files_to_track.len(), 2);
    assert!(!h.file(id1).in_progress);

    h.advance(TimeDelta::from_secs(9));
    assert_eq!(h.pending_metadata(id1), 0);
    h.advance(TimeDelta::from_secs(1));
    assert_eq!(h.pending_metadata(id1), 1);
    assert!(!h.file(id1).in_progress);
    h.manager.files_to_track.get_mut(&id1).unwrap().in_progress = true;

    h.advance(TimeDelta::from_secs(19));
    assert!(!h.file(id1).in_progress);

    // The pending request from the check at 10 seconds is dropped, so the
    // count below only includes the requests made from now on.
    h.take_pending();
    h.advance(TimeDelta::from_secs(100));
    assert_eq!(h.pending_metadata(id1), 10);

    h.manager.stop();
}

// Tests PinningManager::NotifyProgress.
#[test]
fn notify_progress() {
    let mut h = Harness::new();
    let observer = Rc::new(RefCell::new(Recorder::default()));
    let observer2: Rc<RefCell<dyn Observer>> = Rc::new(RefCell::new(Recorder::default()));
    let observer_dyn: Rc<RefCell<dyn Observer>> = observer.clone();
    h.manager.add_observer(Rc::clone(&observer_dyn));
    h.manager.add_observer(Rc::clone(&observer2));

    h.manager.notify_progress();
    let calls = observer.borrow().calls.clone();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0], h.manager.progress);

    h.manager.remove_observer(&observer_dyn);
    assert!(!h.manager.has_observer(&observer_dyn));
    assert!(h.manager.has_observer(&observer2));
}

// The C++ test has an empty body. It is kept so that the list of tests matches.
#[test]
fn is_untracked_path() {}

// Tests that dropping the manager stops it, which tells the completion callback,
// as `~PinningManager` does through `Stop()`. This test is not in the C++ file.
#[test]
fn dropping_the_manager_stops_it() {
    let clock = TestClock::default();
    let completions = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&completions);
    let mut manager = PinningManager::new(
        FilePath::new("/mount/Profile"),
        FilePath::new("/mount"),
        MAX_QUEUE_SIZE,
        Rc::new(clock),
        Histograms::default(),
        Box::new(FakeSpeedometer),
    );
    manager.set_completion_callback(move |stage| sink.borrow_mut().push(stage));
    manager.progress.stage = Stage::Syncing;
    drop(manager);
    assert_eq!(*completions.borrow(), vec![Stage::Stopped]);
}
