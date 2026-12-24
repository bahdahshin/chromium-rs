// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `PinningManager`: bulk pinning of the items in My Drive.
//!
//! The C++ class calls DriveFS, D-Bus and the task runner directly. This port
//! does not. Each call it would make goes into a list of `Command`s that the
//! host takes with `take_commands`. The host performs the command and reports
//! the answer with the matching `reply_*` method, or `fire_timer` for a timer.
//!
//! Each command carries the `epoch` that was current when it was queued. The
//! C++ code binds its callbacks to a weak pointer, and `Complete` invalidates
//! those. Here, `Complete` moves the epoch on, and a reply with an older epoch
//! is dropped in the same way.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};

use crate::file_error::{is_file_error_ok, FileError};
use crate::file_path::FilePath;
use crate::mojom::{
    CanPinStatus, DocsOfflineEnableStatus, DriveError, DriveErrorType, FileChange, FileChangeType,
    FileMetadata, ItemType, LookupStatus, ProgressEvent, QueryItem, QueryParameters, QuerySource,
};
use crate::pinning_types::{
    in_progress, is_paused, is_paused_or_in_progress, Id, Progress, Speedometer, Stage,
};

/// Waits between two attempts to list a directory that failed for lack of
/// connection.
const LIST_RETRY_DELAY: TimeDelta = TimeDelta::from_secs(5);
/// How often the syncing files are checked for stalls.
const STALLED_FILE_INTERVAL: TimeDelta = TimeDelta::from_secs(10);
/// Listing that takes longer than this is reported.
const LONG_LISTING: TimeDelta = TimeDelta::from_secs(30);

/// The size of a hosted document, which is not stored in bytes. The average
/// is used instead.
const AVERAGE_HOSTED_FILE_SIZE: i64 = 7800;

/// The histograms that the manager records. The names are the UMA names.
pub mod histogram {
    pub const TIME_SPENT_LISTING: &str = "FileBrowser.GoogleDrive.BulkPinning.TimeSpentListing";
    pub const LISTING_ERROR: &str = "FileBrowser.GoogleDrive.BulkPinning.Listing.Error";
    pub const SYNCING_ERROR: &str = "FileBrowser.GoogleDrive.BulkPinning.Syncing.Error";
    pub const TO_DOWNLOAD_MIB: &str = "FileBrowser.GoogleDrive.BulkPinning.ToDownloadMiB";
    pub const PINNING_ERROR: &str = "FileBrowser.GoogleDrive.BulkPinning.Pinning.Error";
    pub const PINNED_FILES: &str = "FileBrowser.GoogleDrive.BulkPinning.PinnedFiles";
    pub const ENABLE_DOCS_OFFLINE: &str = "FileBrowser.GoogleDrive.BulkPinning.EnableDocsOffline";
}

/// Which handler gets the free space that the host reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FreeSpaceReply {
    /// At the start of the setup process.
    Setup,
    /// During the periodic check.
    Check,
}

/// Why metadata was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetadataPurpose {
    /// A file was created.
    Created,
    /// A file was modified, or was found to be stalled.
    Modified,
}

/// A query, as the host knows it. The host keeps the search remote for it.
pub type QueryId = u64;

/// A timer that the host runs and gives back to `fire_timer`. The host
/// returns the same value it was given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Timer {
    /// Asks for the next page of a directory again, after a retryable error.
    RetryGetNextPage {
        query: QueryId,
        dir_id: Id,
        dir_path: FilePath,
    },
    /// Checks the syncing files for stalls.
    CheckStalledFiles,
}

/// Something the host must do for the manager.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Gets the free bytes on the drive at `path`. The host answers with
    /// `reply_free_space`, or passes `-1` if the space is unknown.
    GetFreeSpace {
        path: FilePath,
        reply: FreeSpaceReply,
        epoch: u64,
    },
    /// Reads the battery saver state. The host answers with
    /// `reply_battery_saver_state`.
    GetBatterySaverState { epoch: u64 },
    /// Starts a search query with `params`. The host keeps the remote under
    /// `query`, and closes it on `CloseQuery`.
    StartSearchQuery {
        query: QueryId,
        params: QueryParameters,
    },
    /// Asks for the next page of `query`. The host answers with
    /// `reply_next_page`.
    GetNextPage {
        query: QueryId,
        dir_id: Id,
        dir_path: FilePath,
        epoch: u64,
    },
    /// Drops the remote of `query`. Closing a query stops its requests.
    CloseQuery { query: QueryId },
    /// Pins the item `id`, found at `path`. The host answers with
    /// `reply_set_pinned`.
    SetPinned { id: Id, path: FilePath, epoch: u64 },
    /// Gets the metadata of `id`. The host answers with `reply_metadata`.
    GetMetadata {
        id: Id,
        path: FilePath,
        purpose: MetadataPurpose,
        epoch: u64,
    },
    /// Turns on Docs offline. The host answers with `reply_docs_offline_enabled`.
    SetDocsOfflineEnabled,
    /// Runs `timer` after `delay`. The host calls `fire_timer` with `epoch` and
    /// the timer, unless the host has been told the epoch is gone.
    PostDelayed {
        timer: Timer,
        delay: TimeDelta,
        epoch: u64,
    },
}

/// Progress of a file being synced or to be synced.
#[derive(Clone, Debug, PartialEq, Eq)]
struct File {
    /// Path inside the Drive folder.
    path: FilePath,
    /// Bytes transferred so far.
    transferred: i64,
    /// Total expected bytes for this file.
    total: i64,
    /// Whether this file is already pinned.
    pinned: bool,
    /// Whether events for this file have arrived.
    in_progress: bool,
}

/// Observer of the progress of bulk pinning.
pub trait Observer {
    /// Called when the setup progresses.
    fn on_progress(&mut self, progress: &Progress);
}

/// Number of bytes that a file takes on disk, rounded up to 4 KiB blocks.
fn round_to_block_size(size: i64) -> i64 {
    let block_size: i64 = 4 << 10;
    let mask = block_size - 1;
    size.wrapping_add(mask) & !mask
}

/// The size that counts for a file. Hosted documents count as the average size.
fn get_size(metadata: &FileMetadata) -> i64 {
    match metadata.item_type {
        ItemType::Hosted => AVERAGE_HOSTED_FILE_SIZE,
        _ => metadata.size,
    }
}

/// `CanPin`: whether the item is worth pinning.
fn can_pin(metadata: &FileMetadata) -> bool {
    if metadata.shortcut_details.is_some() {
        return false;
    }
    // Directories cannot be pinned.
    if metadata.item_type == ItemType::Directory {
        return false;
    }
    // Hosted docs are heuristically cached via the Docs offline extension.
    // Ignore explicitly pinning them and prefer caching.
    if metadata.item_type == ItemType::Hosted {
        return false;
    }
    if metadata.can_pin != CanPinStatus::Ok {
        return false;
    }
    if metadata.pinned && metadata.available_offline {
        return false;
    }
    if metadata.trashed {
        return false;
    }
    true
}

/// Manages bulk pinning of items via DriveFS. It:
///  - batches pin actions, so that too many events are not sent at once;
///  - keeps the disk space from running out while files are pinned;
///  - keeps newly created files pinned;
///  - rebuilds the progress of bulk pinned items after a restart.
pub struct PinningManager {
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    speedometer: Box<dyn Speedometer>,

    profile_path: FilePath,
    mount_path: FilePath,
    /// Maximum number of items that can be pinned but not cached yet at the
    /// same time.
    queue_size: i64,

    /// Whether the device is connected to a suitable network.
    is_online: bool,
    /// Whether the device is not in battery saver mode.
    is_battery_ok: bool,
    /// Whether this is the first full sync after the size estimation.
    is_first_sync: bool,
    /// Stop at the `PinSomeFiles` stage, for tests.
    should_pin_files_for_testing: bool,
    /// Whether the connection to the free-space daemon is up. Reported by the
    /// host, since this port has no D-Bus.
    spaced_connected: bool,
    /// Whether space events are being watched.
    monitoring_space: bool,

    completion_callback: Option<Box<dyn FnOnce(Stage)>>,
    progress: Progress,
    observers: Vec<Rc<RefCell<dyn Observer>>>,

    /// When the current stage started.
    timer: TimeTicks,
    /// When progress was last reported, for rate limiting.
    progress_timer: TimeTicks,

    /// Items listed in the kListingFiles stage, mapped to the directory that
    /// first listed them.
    listed_items: BTreeMap<Id, Id>,
    /// Items to pin that are not pinned yet.
    files_to_pin: BTreeSet<Id>,
    /// Every item that is not completely cached yet.
    files_to_track: BTreeMap<Id, File>,

    last_long_listing_files_warning_time: Time,

    /// Moved on by `complete`. Replies and timers with an older epoch are
    /// dropped.
    epoch: u64,
    next_query: QueryId,
    /// Queries the host still holds, which `complete` closes.
    live_queries: BTreeSet<QueryId>,
    commands: Vec<Command>,
}

/// `~PinningManager`: stops the manager, so that the completion callback is
/// told about the stop.
impl Drop for PinningManager {
    fn drop(&mut self) {
        self.stop();
    }
}

impl PinningManager {
    pub fn new(
        profile_path: FilePath,
        mount_path: FilePath,
        queue_size: i64,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
        speedometer: Box<dyn Speedometer>,
    ) -> Self {
        let now = clock.now_ticks();
        let mut manager = Self {
            clock,
            histograms,
            speedometer,
            profile_path,
            mount_path,
            queue_size,
            is_online: true,
            is_battery_ok: true,
            is_first_sync: false,
            should_pin_files_for_testing: true,
            spaced_connected: false,
            monitoring_space: false,
            completion_callback: None,
            progress: Progress::default(),
            observers: Vec::new(),
            timer: now,
            progress_timer: now,
            listed_items: BTreeMap::new(),
            files_to_pin: BTreeSet::new(),
            files_to_track: BTreeMap::new(),
            last_long_listing_files_warning_time: Time::default(),
            epoch: 0,
            next_query: 1,
            live_queries: BTreeSet::new(),
            commands: Vec::new(),
        };
        // The battery saver state is read once, when the manager is created.
        manager
            .commands
            .push(Command::GetBatterySaverState { epoch: 0 });
        manager
    }

    /// Takes the commands that the host must perform, in the order they were
    /// queued.
    pub fn take_commands(&mut self) -> Vec<Command> {
        std::mem::take(&mut self.commands)
    }

    /// Records whether the free-space daemon is connected.
    pub fn set_spaced_connected(&mut self, connected: bool) {
        self.spaced_connected = connected;
    }

    /// Sets the completion callback, run once the initial pinning has
    /// completed or stopped.
    pub fn set_completion_callback(&mut self, callback: impl FnOnce(Stage) + 'static) {
        self.completion_callback = Some(Box::new(callback));
    }

    /// Sets the flag that decides whether files are really pinned.
    pub fn set_should_pin(&mut self) {
        self.progress.should_pin = true;
    }

    /// For tests: do not pin files after listing them.
    pub fn set_should_pin_files_for_testing(&mut self, should_pin_files: bool) {
        self.should_pin_files_for_testing = should_pin_files;
    }

    /// The current progress.
    pub fn get_progress(&self) -> Progress {
        self.progress.clone()
    }

    pub fn add_observer(&mut self, observer: Rc<RefCell<dyn Observer>>) {
        self.observers.push(observer);
    }

    pub fn remove_observer(&mut self, observer: &Rc<RefCell<dyn Observer>>) {
        self.observers.retain(|o| !Rc::ptr_eq(o, observer));
    }

    pub fn has_observer(&self, observer: &Rc<RefCell<dyn Observer>>) -> bool {
        self.observers.iter().any(|o| Rc::ptr_eq(o, observer))
    }

    /// Starts the manager. It lists the unpinned items, pins them, and then
    /// keeps new files pinned. Does nothing if it is already started.
    pub fn start(&mut self) {
        if in_progress(self.progress.stage) {
            return;
        }

        let should_pin = self.progress.should_pin;
        self.progress = Progress {
            should_pin,
            ..Progress::default()
        };
        self.listed_items.clear();
        self.files_to_pin.clear();
        self.files_to_track.clear();

        if !self.is_online {
            self.complete(Stage::PausedOffline);
            return;
        }
        if !self.is_battery_ok {
            self.complete(Stage::PausedBatterySaver);
            return;
        }

        self.timer = self.clock.now_ticks();
        self.progress.stage = Stage::GettingFreeSpace;
        self.notify_progress();

        let path = self.profile_path.append_ascii("GCache");
        self.push(Command::GetFreeSpace {
            path,
            reply: FreeSpaceReply::Setup,
            epoch: self.epoch,
        });
    }

    /// Stops the manager. Does nothing if it is already stopped.
    pub fn stop(&mut self) {
        if self.progress.stage != Stage::Stopped && !self.progress.is_error() {
            self.complete(Stage::Stopped);
        }
    }

    /// Lists the files and works out the space needed and the free space. This
    /// does not pin anything. Returns false if the manager is in a stage where
    /// it cannot start.
    #[must_use]
    pub fn calculate_required_space(&mut self) -> bool {
        if is_paused_or_in_progress(self.progress.stage) && self.progress.should_pin {
            return false;
        }
        self.progress.should_pin = false;
        self.start();
        true
    }

    /// Sets whether the device is online. Pauses or resumes the manager.
    pub fn set_online(&mut self, online: bool) {
        self.is_online = online;

        if !self.is_online && in_progress(self.progress.stage) {
            self.complete(Stage::PausedOffline);
            return;
        }
        if self.is_online && is_paused(self.progress.stage) {
            self.start();
        }
    }

    /// Asks for the free space again.
    pub fn check_free_space(&mut self) {
        let path = self.profile_path.append_ascii("GCache");
        self.push(Command::GetFreeSpace {
            path,
            reply: FreeSpaceReply::Check,
            epoch: self.epoch,
        });
    }

    /// Whether the item `id` is tracked and not pinned yet.
    pub fn is_tracked_and_unpinned(&self, id: Id) -> bool {
        self.files_to_track
            .get(&id)
            .is_some_and(|file| !file.pinned)
    }

    /// Notifies that the item `id` at `path` was deleted.
    pub fn notify_delete(&mut self, id: Id, path: &FilePath) {
        if !self.remove(id, path, 0) {
            return;
        }
        self.progress.failed_files += 1;
        self.histograms.record(histogram::PINNED_FILES, 0);
        self.pin_some_files();
    }

    /// Reports that the device has gone unmounted.
    pub fn on_unmounted(&mut self) {}

    /// Reports changes to files in DriveFS.
    pub fn on_files_changed(&mut self, changes: &[FileChange]) {
        for change in changes {
            match change.change_type {
                FileChangeType::Create => self.on_file_created(change),
                FileChangeType::Delete => self.on_file_deleted(change),
                FileChangeType::Modify => self.on_file_modified(change),
            }
        }
    }

    /// Reports a DriveFS error.
    pub fn on_error(&mut self, error: &DriveError) {
        if error.error_type == DriveErrorType::PinningFailedDiskFull
            && in_progress(self.progress.stage)
        {
            self.complete(Stage::NotEnoughSpace);
        }
    }

    /// Reports the progress of an item being synced.
    pub fn on_item_progress(&mut self, event: &ProgressEvent) {
        if !in_progress(self.progress.stage) {
            return;
        }

        let source = match &event.file_path {
            Some(path) => path.clone(),
            None => FilePath::new(event.path.clone()),
        };
        let mut relative_path = FilePath::new("/");
        if !self
            .mount_path
            .append_relative_path(&source, &mut relative_path)
        {
            // The path is not inside the Drive mount.
            return;
        }
        let id = Id(event.stable_id);

        if event.progress < 100 {
            self.update_percent(id, &relative_path, i64::from(event.progress));
        } else if event.progress == 100 {
            if !self.remove(id, &relative_path, -1) {
                // The item is not tracked.
                return;
            }
            self.progress.pinned_files += 1;
            self.histograms.record(histogram::PINNED_FILES, 1);
        } else {
            // Any other value is an invalid event. It stops the item being tracked.
            self.remove(id, &relative_path, -1);
        }

        self.pin_some_files();
    }

    /// Reports that the free space is low, as a disk-space event does.
    pub fn on_low_disk_space(&mut self, free_bytes: i64) {
        self.on_free_space_retrieved2(free_bytes);
    }

    /// Reports a change of free space, as the free-space daemon does.
    pub fn on_space_update(&mut self, free_bytes: i64) {
        self.on_free_space_retrieved2(free_bytes);
    }

    /// Reports a change of battery saver mode.
    pub fn on_battery_saver_mode_changed(&mut self, enabled: bool) {
        self.is_battery_ok = !enabled;

        if !self.is_battery_ok && in_progress(self.progress.stage) {
            self.complete(Stage::PausedBatterySaver);
            return;
        }
        if self.is_battery_ok && is_paused(self.progress.stage) {
            self.start();
        }
    }

    /// Answers `Command::GetBatterySaverState`. `None` means the state is not
    /// known.
    pub fn reply_battery_saver_state(&mut self, epoch: u64, enabled: Option<bool>) {
        if self.is_stale(epoch) {
            return;
        }
        if let Some(enabled) = enabled {
            self.on_battery_saver_mode_changed(enabled);
        }
    }

    /// Answers `Command::GetFreeSpace`. A negative value means the space is
    /// unknown.
    pub fn reply_free_space(&mut self, epoch: u64, reply: FreeSpaceReply, free_space: i64) {
        if self.is_stale(epoch) {
            return;
        }
        match reply {
            FreeSpaceReply::Setup => self.on_free_space_retrieved1(free_space),
            FreeSpaceReply::Check => self.on_free_space_retrieved2(free_space),
        }
    }

    /// Answers `Command::GetNextPage`. A reply with items and an error that is
    /// not OK is treated as an error, as the search query does.
    pub fn reply_next_page(
        &mut self,
        epoch: u64,
        query: QueryId,
        dir_id: Id,
        dir_path: FilePath,
        error: FileError,
        items: Vec<QueryItem>,
    ) {
        if self.is_stale(epoch) {
            // The query was closed by `complete`.
            return;
        }
        self.on_search_result(query, dir_id, dir_path, error, items);
    }

    /// Answers `Command::SetPinned`.
    pub fn reply_set_pinned(&mut self, epoch: u64, id: Id, path: &FilePath, error: FileError) {
        if self.is_stale(epoch) {
            return;
        }
        self.histograms
            .record(histogram::PINNING_ERROR, 1 - i64::from(error as i32));

        if error != FileError::Ok {
            if self.remove(id, path, 0) {
                self.progress.failed_files += 1;
                self.histograms.record(histogram::PINNED_FILES, 0);
                self.pin_some_files();
            }
            return;
        }

        // The file was pinned. The bytes are still downloading, which
        // `on_item_progress` reports.
        let Some(file) = self.files_to_track.get_mut(&id) else {
            // The item is not tracked any more.
            return;
        };
        if !file.pinned {
            // Pinning was not recorded before the answer came back. Record it
            // now, and stop waiting for it to be pinned.
            file.pinned = true;
            self.files_to_pin.remove(&id);
        }
    }

    /// Answers `Command::GetMetadata`. `None` metadata with an OK error is
    /// treated as an error.
    pub fn reply_metadata(
        &mut self,
        epoch: u64,
        id: Id,
        path: &FilePath,
        purpose: MetadataPurpose,
        error: FileError,
        metadata: Option<FileMetadata>,
    ) {
        if self.is_stale(epoch) {
            return;
        }
        match purpose {
            MetadataPurpose::Created => {
                self.on_metadata_for_created_file(id, path, error, metadata)
            }
            MetadataPurpose::Modified => {
                self.on_metadata_for_modified_file(id, path, error, metadata)
            }
        }
    }

    /// Answers `Command::SetDocsOfflineEnabled`.
    pub fn reply_docs_offline_enabled(
        &mut self,
        _error: FileError,
        status: DocsOfflineEnableStatus,
    ) {
        self.histograms
            .record(histogram::ENABLE_DOCS_OFFLINE, status as i64);
    }

    /// Runs a timer that the host was asked to post.
    pub fn fire_timer(&mut self, epoch: u64, timer: Timer) {
        if self.is_stale(epoch) {
            return;
        }
        match timer {
            Timer::RetryGetNextPage {
                query,
                dir_id,
                dir_path,
            } => self.get_next_page(dir_id, dir_path, query),
            Timer::CheckStalledFiles => self.check_stalled_files(),
        }
    }

    fn is_stale(&self, epoch: u64) -> bool {
        epoch != self.epoch
    }

    fn push(&mut self, command: Command) {
        self.commands.push(command);
    }

    /// Adds an item to the items to track, if it is worth pinning. Returns
    /// whether it was added. Items that are not worth pinning are counted as
    /// skipped.
    fn add(&mut self, metadata: &FileMetadata, path: &FilePath) -> bool {
        let id = Id(metadata.stable_id);

        if !can_pin(metadata) {
            self.progress.skipped_items += 1;
            return false;
        }

        let size = get_size(metadata);

        if self.files_to_track.is_empty() && self.progress.emptied_queue {
            self.progress.files_to_pin = 0;
            self.progress.bytes_to_pin = 0;
            self.progress.pinned_files = 0;
            self.progress.pinned_bytes = 0;
            self.progress.remaining_time = TimeDelta::ZERO;
            self.speedometer.set_total_bytes(0);
        }

        if self.files_to_track.contains_key(&id) {
            // A conflicting entry already exists.
            return false;
        }
        self.files_to_track.insert(
            id,
            File {
                path: path.clone(),
                transferred: 0,
                total: size,
                pinned: metadata.pinned,
                in_progress: true,
            },
        );

        self.progress.files_to_pin += 1;
        self.progress.bytes_to_pin = self.progress.bytes_to_pin.wrapping_add(size);

        if metadata.pinned {
            self.progress.syncing_files += 1;
        } else {
            self.files_to_pin.insert(id);
        }

        if metadata.available_offline {
            if let Some(file) = self.files_to_track.get_mut(&id) {
                file.transferred = size;
            }
            self.progress.pinned_bytes = self.progress.pinned_bytes.wrapping_add(size);
        } else {
            self.progress.required_space = self
                .progress
                .required_space
                .wrapping_add(round_to_block_size(size));
        }

        true
    }

    /// Stops tracking the item `id`. `transferred` of -1 means the whole file
    /// was transferred. Returns whether the item was tracked.
    fn remove(&mut self, id: Id, path: &FilePath, transferred: i64) -> bool {
        let Some(file) = self.files_to_track.get(&id) else {
            return false;
        };
        let pinned = file.pinned;
        let total = file.total;

        if transferred < 0 {
            self.update_entry(id, path, total, -1);
        } else {
            self.update_entry(id, path, transferred, transferred);
        }

        if pinned {
            self.progress.syncing_files -= 1;
        } else {
            self.files_to_pin.remove(&id);
        }
        self.files_to_track.remove(&id);
        true
    }

    /// Updates the item `id` with a percentage of its total. Returns whether
    /// anything was updated.
    fn update_percent(&mut self, id: Id, path: &FilePath, progress_percent: i64) -> bool {
        let Some(file) = self.files_to_track.get(&id) else {
            return false;
        };
        let total = file.total;
        let transferred = total.wrapping_mul(progress_percent) / 100;
        self.update_entry(id, path, transferred, total)
    }

    /// Updates the tracked item `id`. A negative `transferred` or `total` is
    /// ignored. Returns whether anything changed.
    fn update_entry(&mut self, id: Id, path: &FilePath, transferred: i64, total: i64) -> bool {
        let Some(file) = self.files_to_track.get_mut(&id) else {
            return false;
        };
        let mut modified = false;

        if *path != file.path {
            file.path = path.clone();
            modified = true;
        }

        if transferred != file.transferred && transferred >= 0 {
            self.progress.pinned_bytes = self
                .progress
                .pinned_bytes
                .wrapping_add(transferred.wrapping_sub(file.transferred));
            self.progress.required_space = self.progress.required_space.wrapping_sub(
                round_to_block_size(transferred)
                    .wrapping_sub(round_to_block_size(file.transferred)),
            );
            file.transferred = transferred;
            modified = true;
        }

        if total != file.total && total >= 0 {
            self.progress.bytes_to_pin = self
                .progress
                .bytes_to_pin
                .wrapping_add(total.wrapping_sub(file.total));
            self.progress.required_space = self.progress.required_space.wrapping_add(
                round_to_block_size(total).wrapping_sub(round_to_block_size(file.total)),
            );
            file.total = total;
            modified = true;
        }

        if modified {
            file.in_progress = true;
        }
        modified
    }

    /// Invoked on the free space at the start of the setup process.
    fn on_free_space_retrieved1(&mut self, free_space: i64) {
        if free_space < 0 {
            self.complete(Stage::CannotGetFreeSpace);
            return;
        }

        self.progress.free_space = free_space;
        self.timer = self.clock.now_ticks();
        self.progress.stage = Stage::ListingFiles;
        self.notify_progress();

        self.list_items(Id::NONE, FilePath::new("/root"));
    }

    /// Invoked on the free space during the periodic check, and on space events.
    fn on_free_space_retrieved2(&mut self, free_space: i64) {
        if free_space < 0 {
            self.complete(Stage::CannotGetFreeSpace);
            return;
        }

        self.progress.free_space = free_space;

        if self.progress.has_enough_free_space() {
            if self.progress.stage == Stage::NotEnoughSpace {
                // Transition from NotEnoughSpace to Success.
                self.complete(Stage::Success);
            } else {
                self.notify_progress();
            }
        } else if self.progress.stage != Stage::NotEnoughSpace {
            self.complete(Stage::NotEnoughSpace);
        }
    }

    /// Starts listing the items in the directory `dir_id`.
    fn list_items(&mut self, dir_id: Id, dir_path: FilePath) {
        let query = self.next_query;
        self.next_query += 1;

        let params = QueryParameters {
            page_size: 1000,
            my_drive_results_only: true,
            parent_stable_id: dir_id.0,
            query_source: QuerySource::LocalAndCloud,
            ..QueryParameters::default()
        };
        self.push(Command::StartSearchQuery { query, params });
        self.live_queries.insert(query);

        self.progress.total_queries += 1;
        self.progress.active_queries += 1;

        if self.progress.max_active_queries < self.progress.active_queries {
            self.progress.max_active_queries = self.progress.active_queries;
        }

        self.get_next_page(dir_id, dir_path, query);
    }

    fn get_next_page(&mut self, dir_id: Id, dir_path: FilePath, query: QueryId) {
        self.push(Command::GetNextPage {
            query,
            dir_id,
            dir_path,
            epoch: self.epoch,
        });
    }

    /// Handles one page of a listing. Once the directory is done, and no other
    /// query is active, the pinning starts.
    fn on_search_result(
        &mut self,
        query: QueryId,
        dir_id: Id,
        dir_path: FilePath,
        error: FileError,
        items: Vec<QueryItem>,
    ) {
        if !is_file_error_ok(error) {
            match error {
                FileError::NoConnection | FileError::ServiceUnavailable => {
                    // Retry the same page later.
                    let epoch = self.epoch;
                    self.push(Command::PostDelayed {
                        timer: Timer::RetryGetNextPage {
                            query,
                            dir_id,
                            dir_path,
                        },
                        delay: LIST_RETRY_DELAY,
                        epoch,
                    });
                }
                _ => self.complete(Stage::CannotListFiles),
            }
            return;
        }

        self.progress.time_spent_listing_items = self.clock.now_ticks() - self.timer;

        // Remember when the long-listing warning was last due, so it is not
        // repeated too often.
        let now = self.clock.now();
        if self.progress.time_spent_listing_items > LONG_LISTING
            && now - LONG_LISTING > self.last_long_listing_files_warning_time
        {
            self.last_long_listing_files_warning_time = now;
        }

        if items.is_empty() && error != FileError::OkWithMoreResults {
            // This directory is done, so the query is dropped.
            self.close_query(query);

            self.progress.active_queries -= 1;
            if self.progress.active_queries != 0 {
                return;
            }

            self.histograms.record(
                histogram::TIME_SPENT_LISTING,
                self.progress.time_spent_listing_items.in_millis(),
            );
            self.listed_items.clear();
            self.start_pinning();
            return;
        }

        self.progress.listed_items = self.progress.listed_items.wrapping_add(items.len() as i32);
        // The C++ code follows a shortcut by changing the item it was given,
        // so the items are kept mutable here.
        let mut items = items;
        for item in &mut items {
            self.handle_query_item(dir_id, item);
        }

        self.notify_progress();
        self.get_next_page(dir_id, dir_path, query);
    }

    /// Handles one item from a listing.
    /// Handles one item of a listing. A shortcut to a file is followed by
    /// changing `item` in place, as the C++ code does, so the caller sees the
    /// target's ID and no shortcut details.
    fn handle_query_item(&mut self, dir_id: Id, item: &mut QueryItem) {
        let mut id = Id(item.metadata.stable_id);

        // Shortcut to a directory, which is not pinned.
        if let Some(shortcut) = item.metadata.shortcut_details.clone() {
            self.progress.listed_shortcuts += 1;

            if item.metadata.item_type == ItemType::Directory {
                self.progress.skipped_items += 1;
                return;
            }

            // Shortcut to an item that cannot be reached.
            if shortcut.target_lookup_status != LookupStatus::Ok {
                self.progress.skipped_items += 1;
                self.progress.broken_shortcuts += 1;
                return;
            }

            // Shortcut to an item in the trash.
            if item.metadata.trashed {
                self.progress.skipped_items += 1;
                self.progress.broken_shortcuts += 1;
                return;
            }

            // The target is reachable and is not a directory, so follow it.
            item.metadata.stable_id = shortcut.target_stable_id;
            id = Id(item.metadata.stable_id);
            item.metadata.shortcut_details = None;
        }

        // Deduplicate items.
        if self.listed_items.contains_key(&id) {
            self.progress.skipped_items += 1;
            return;
        }
        self.listed_items.insert(id, dir_id);

        match item.metadata.item_type {
            ItemType::File => {
                self.progress.listed_files += 1;
                self.add(&item.metadata, &item.path);
            }
            ItemType::Hosted => {
                self.progress.listed_docs += 1;
                self.add(&item.metadata, &item.path);
            }
            ItemType::Directory => {
                self.progress.listed_dirs += 1;
                self.list_items(id, item.path.clone());
            }
        }
    }

    /// Ends the current stage, and moves to `stage`. Stops every request that
    /// is still pending.
    fn complete(&mut self, stage: Stage) {
        match stage {
            Stage::Success | Stage::PausedOffline | Stage::PausedBatterySaver | Stage::Stopped => {}
            _ => match self.progress.stage {
                Stage::ListingFiles => self
                    .histograms
                    .record(histogram::LISTING_ERROR, stage as i64),
                Stage::Syncing => self
                    .histograms
                    .record(histogram::SYNCING_ERROR, stage as i64),
                _ => {}
            },
        }

        self.progress.stage = stage;

        if stage == Stage::NotEnoughSpace {
            self.start_monitoring_space();
        } else {
            self.stop_monitoring_space();
        }

        // Replies and timers that are still pending are now stale.
        self.epoch += 1;
        let queries: Vec<QueryId> = std::mem::take(&mut self.live_queries).into_iter().collect();
        for query in queries {
            self.push(Command::CloseQuery { query });
        }

        self.listed_items.clear();
        self.files_to_pin.clear();
        self.files_to_track.clear();
        self.progress.syncing_files = 0;
        self.progress.active_queries = 0;
        self.notify_progress();

        if let Some(callback) = self.completion_callback.take() {
            callback(stage);
        }
    }

    fn close_query(&mut self, query: QueryId) {
        if self.live_queries.remove(&query) {
            self.push(Command::CloseQuery { query });
        }
    }

    /// Starts pinning the listed files, if there is room for them.
    fn start_pinning(&mut self) {
        if !self.progress.has_enough_free_space() {
            self.complete(Stage::NotEnoughSpace);
            return;
        }

        if !self.progress.should_pin {
            self.is_first_sync = true;
            self.complete(Stage::Success);
            return;
        }

        if self.is_first_sync {
            self.histograms
                .record(histogram::TO_DOWNLOAD_MIB, self.progress.bytes_to_pin >> 20);
            self.is_first_sync = false;
        }

        self.timer = self.clock.now_ticks();
        self.progress.stage = Stage::Syncing;
        self.notify_progress();

        self.enable_docs_offline();

        let epoch = self.epoch;
        self.push(Command::PostDelayed {
            timer: Timer::CheckStalledFiles,
            delay: STALLED_FILE_INTERVAL,
            epoch,
        });

        self.check_free_space();
        self.start_monitoring_space();
        self.pin_some_files();
    }

    /// Starts watching the free space. Returns false if the daemon is not
    /// connected.
    fn start_monitoring_space(&mut self) -> bool {
        if self.monitoring_space {
            return true;
        }
        if !self.spaced_connected {
            return false;
        }
        self.monitoring_space = true;
        true
    }

    fn stop_monitoring_space(&mut self) {
        self.monitoring_space = false;
    }

    fn enable_docs_offline(&mut self) {
        self.push(Command::SetDocsOfflineEnabled);
    }

    /// Pins as many files as the queue allows, and reports the progress.
    fn pin_some_files(&mut self) {
        if self.progress.stage != Stage::Syncing {
            self.notify_progress();
            return;
        }

        if !self.should_pin_files_for_testing {
            self.notify_progress();
            return;
        }

        while i64::from(self.progress.syncing_files) < self.queue_size {
            let Some(id) = self.files_to_pin.pop_first() else {
                break;
            };
            let Some(file) = self.files_to_track.get_mut(&id) else {
                // The entry was removed, so there is nothing to pin.
                continue;
            };
            file.pinned = true;
            let path = file.path.clone();
            let epoch = self.epoch;
            self.push(Command::SetPinned { id, path, epoch });
            self.progress.syncing_files += 1;
        }

        if !self.progress.emptied_queue {
            self.progress.time_spent_pinning_files = self.clock.now_ticks() - self.timer;
        }

        let mut notify = false;
        if self.clock.now_ticks() - self.progress_timer >= TimeDelta::from_secs(1) {
            notify = true;
            self.progress_timer = self.clock.now_ticks();
        }

        if self.files_to_track.is_empty() && !self.progress.emptied_queue {
            notify = true;
            self.progress.emptied_queue = true;
        }

        if notify {
            self.notify_progress();
        }
    }

    /// Sends the progress to every observer.
    fn notify_progress(&mut self) {
        if self.progress.pinned_bytes > 0 {
            self.speedometer.set_total_bytes(self.progress.bytes_to_pin);
            if self.speedometer.update(self.progress.pinned_bytes) {
                self.progress.remaining_time = self.speedometer.remaining_time();
            }
        }

        let observers = self.observers.clone();
        for observer in observers {
            observer.borrow_mut().on_progress(&self.progress);
        }
    }

    fn on_file_created(&mut self, change: &FileChange) {
        if !in_progress(self.progress.stage) {
            return;
        }

        let id = Id(change.stable_id);
        let path = change.path.clone();

        if id == Id::NONE {
            // A spurious event, which DriveFS sometimes sends.
            return;
        }

        if !FilePath::new("/root").is_parent(&path) {
            // Not in My Drive.
            return;
        }

        if self.files_to_track.contains_key(&id) {
            return;
        }

        let epoch = self.epoch;
        self.push(Command::GetMetadata {
            id,
            path,
            purpose: MetadataPurpose::Created,
            epoch,
        });
    }

    fn on_file_deleted(&mut self, change: &FileChange) {
        self.notify_delete(Id(change.stable_id), &change.path);
    }

    fn on_file_modified(&mut self, change: &FileChange) {
        let id = Id(change.stable_id);
        let path = change.path.clone();

        if !self.files_to_track.contains_key(&id) {
            return;
        }

        self.update_entry(id, &path, -1, -1);

        let epoch = self.epoch;
        self.push(Command::GetMetadata {
            id,
            path,
            purpose: MetadataPurpose::Modified,
            epoch,
        });
    }

    fn on_metadata_for_created_file(
        &mut self,
        id: Id,
        path: &FilePath,
        error: FileError,
        metadata: Option<FileMetadata>,
    ) {
        let metadata = match (error, metadata) {
            (FileError::Ok, Some(metadata)) => metadata,
            _ => {
                self.notify_delete(id, path);
                return;
            }
        };

        if self.add(&metadata, path) {
            self.pin_some_files();
        }
    }

    fn on_metadata_for_modified_file(
        &mut self,
        id: Id,
        path: &FilePath,
        error: FileError,
        metadata: Option<FileMetadata>,
    ) {
        let metadata = match (error, metadata) {
            (FileError::Ok, Some(metadata)) => metadata,
            _ => {
                self.notify_delete(id, path);
                return;
            }
        };

        let Some(file) = self.files_to_track.get(&id) else {
            // Not tracked any more.
            return;
        };
        let file_pinned = file.pinned;

        if !metadata.pinned {
            if !file_pinned {
                // Still waiting to be pinned.
                return;
            }

            // The item was pinned, and is now unexpectedly unpinned.
            self.remove(id, path, 0);
            self.progress.failed_files += 1;
            self.histograms.record(histogram::PINNED_FILES, 0);
            self.pin_some_files();
            return;
        }

        if metadata.available_offline {
            self.remove(id, path, get_size(&metadata));
            self.progress.pinned_files += 1;
            self.histograms.record(histogram::PINNED_FILES, 1);
            self.pin_some_files();
        }
    }

    /// Checks the syncing files that have not made progress for a while.
    fn check_stalled_files(&mut self) {
        let mut to_check = Vec::new();
        for (id, file) in self.files_to_track.iter_mut() {
            if !file.pinned {
                continue;
            }
            if file.in_progress {
                file.in_progress = false;
                continue;
            }
            to_check.push((*id, file.path.clone()));
        }

        let epoch = self.epoch;
        for (id, path) in to_check {
            self.push(Command::GetMetadata {
                id,
                path,
                purpose: MetadataPurpose::Modified,
                epoch,
            });
        }

        self.push(Command::PostDelayed {
            timer: Timer::CheckStalledFiles,
            delay: STALLED_FILE_INTERVAL,
            epoch,
        });
    }
}

#[cfg(test)]
mod tests;
