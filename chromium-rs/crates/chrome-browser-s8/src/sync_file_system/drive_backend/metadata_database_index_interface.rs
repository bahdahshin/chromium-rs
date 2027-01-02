// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/sync_file_system/drive_backend/metadata_database_index_interface.h`.
//!
//! The header has no `.cc` in this slice. `FileMetadata` and `FileTracker`
//! are messages of `metadata_database.proto`, which no crate has, so the
//! interface takes them as associated types.

use super::tracker_id_set::TrackerIDSet;

/// `ParentIDAndTitle`. The order compares the parent ID first and then the
/// title, as `std::tie` does in the C++ `operator<`.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParentIDAndTitle {
    pub parent_id: i64,
    pub title: String,
}

impl ParentIDAndTitle {
    /// `ParentIDAndTitle(int64_t, const std::string&)`.
    pub fn new(parent_id: i64, title: &str) -> Self {
        Self {
            parent_id,
            title: title.to_string(),
        }
    }
}

/// `MetadataDatabaseIndexInterface`: the indexes of `MetadataDatabase`.
pub trait MetadataDatabaseIndexInterface {
    /// `FileMetadata`, the message for one remote file.
    type FileMetadata;
    /// `FileTracker`, the message for one tracked local file.
    type FileTracker;

    /// `RemoveUnreachableItems()`.
    fn remove_unreachable_items(&mut self);

    /// `GetFileMetadata(file_id, metadata)`. Returns the metadata that
    /// `file_id` identifies, or `None` when there is none. The C++ copies the
    /// metadata into the out parameter and returns `true`.
    fn get_file_metadata(&self, file_id: &str) -> Option<Self::FileMetadata>;

    /// `GetFileTracker(tracker_id, tracker)`. Returns the tracker that
    /// `tracker_id` identifies, or `None` when there is none.
    fn get_file_tracker(&self, tracker_id: i64) -> Option<Self::FileTracker>;

    /// `StoreFileMetadata(std::unique_ptr<FileMetadata>)`. It overwrites the
    /// metadata of the same file ID.
    fn store_file_metadata(&mut self, metadata: Self::FileMetadata);

    /// `StoreFileTracker(std::unique_ptr<FileTracker>)`. It overwrites the
    /// tracker of the same tracker ID.
    fn store_file_tracker(&mut self, tracker: Self::FileTracker);

    /// `RemoveFileMetadata(file_id)`.
    fn remove_file_metadata(&mut self, file_id: &str);

    /// `RemoveFileTracker(tracker_id)`.
    fn remove_file_tracker(&mut self, tracker_id: i64);

    /// `GetFileTrackerIDsByFileID(file_id)`: the trackers that have `file_id`
    /// as their own.
    fn get_file_tracker_ids_by_file_id(&self, file_id: &str) -> TrackerIDSet;

    /// `GetAppRootTracker(app_id)`: 0 when not found.
    fn get_app_root_tracker(&self, app_id: &str) -> i64;

    /// `GetFileTrackerIDsByParentAndTitle(parent_tracker_id, title)`.
    fn get_file_tracker_ids_by_parent_and_title(
        &self,
        parent_tracker_id: i64,
        title: &str,
    ) -> TrackerIDSet;

    /// `GetFileTrackerIDsByParent(parent_tracker_id)`.
    fn get_file_tracker_ids_by_parent(&self, parent_tracker_id: i64) -> Vec<i64>;

    /// `PickMultiTrackerFileID()`: the file ID of a file that has multiple
    /// trackers.
    fn pick_multi_tracker_file_id(&self) -> String;

    /// `PickMultiBackingFilePath()`: a parent and title that has multiple
    /// files at the path.
    fn pick_multi_backing_file_path(&self) -> ParentIDAndTitle;

    /// `PickDirtyTracker()`: a dirty tracker that is not demoted, or 0.
    fn pick_dirty_tracker(&self) -> i64;

    /// `DemoteDirtyTracker(tracker_id)`.
    fn demote_dirty_tracker(&mut self, tracker_id: i64);

    /// `HasDemotedDirtyTracker()`.
    fn has_demoted_dirty_tracker(&self) -> bool;

    /// `PromoteDemotedDirtyTracker(tracker_id)`.
    fn promote_demoted_dirty_tracker(&mut self, tracker_id: i64);

    /// `PromoteDemotedDirtyTrackers()`. Returns `true` if any tracker was
    /// promoted.
    fn promote_demoted_dirty_trackers(&mut self) -> bool;

    /// `CountDirtyTracker()`.
    fn count_dirty_tracker(&self) -> usize;

    /// `CountFileMetadata()`.
    fn count_file_metadata(&self) -> usize;

    /// `CountFileTracker()`.
    fn count_file_tracker(&self) -> usize;

    /// `SetSyncRootRevalidated()`. It is `const` in C++, so the implementation
    /// keeps its state in a cell.
    fn set_sync_root_revalidated(&self);

    /// `SetSyncRootTrackerID(sync_root_id)`.
    fn set_sync_root_tracker_id(&self, sync_root_id: i64);

    /// `SetLargestChangeID(largest_change_id)`.
    fn set_largest_change_id(&self, largest_change_id: i64);

    /// `SetNextTrackerID(next_tracker_id)`.
    fn set_next_tracker_id(&self, next_tracker_id: i64);

    /// `IsSyncRootRevalidated()`.
    fn is_sync_root_revalidated(&self) -> bool;

    /// `GetSyncRootTrackerID()`.
    fn get_sync_root_tracker_id(&self) -> i64;

    /// `GetLargestChangeID()`.
    fn get_largest_change_id(&self) -> i64;

    /// `GetNextTrackerID()`.
    fn get_next_tracker_id(&self) -> i64;

    /// `GetRegisteredAppIDs()`.
    fn get_registered_app_ids(&self) -> Vec<String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_id_and_title_orders_by_parent_then_title() {
        let a = ParentIDAndTitle::new(1, "b");
        let b = ParentIDAndTitle::new(2, "a");
        let c = ParentIDAndTitle::new(1, "c");
        assert!(a < b);
        assert!(a < c);
        assert!(c < b);
        assert_eq!(a, ParentIDAndTitle::new(1, "b"));
        assert_ne!(a, c);
    }

    #[test]
    fn default_parent_id_and_title_is_zero_with_empty_title() {
        let value = ParentIDAndTitle::default();
        assert_eq!(value.parent_id, 0);
        assert!(value.title.is_empty());
    }
}
