// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_pages/core/offline_page_archive_publisher.h`.
//!
//! The header has only declarations. The publisher is an interface: the Android
//! implementation is not in this crate. `PublishArchiveResult::Failure` is
//! defined in the Android `.cc` file named in `PORTED.tsv`, and it is ported as
//! [`PublishArchiveResult::failure`].

use std::path::PathBuf;
use std::rc::Weak;

use components_offline_pages_s1::offline_page_item::OfflinePageItem;
use components_offline_pages_s1::offline_page_types::SavePageResult;
use components_offline_pages_s1::refcounted_keyed_service::SequencedTaskRunner;

/// `kArchiveNotPublished`.
pub const ARCHIVE_NOT_PUBLISHED: i64 = 0;

/// `kArchivePublishedWithoutDownloadId`.
pub const ARCHIVE_PUBLISHED_WITHOUT_DOWNLOAD_ID: i64 = -1;

/// `PublishedArchiveId`: where a published archive is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishedArchiveId {
    /// Identifier returned by the Android DownloadManager when present, or
    /// [`ARCHIVE_PUBLISHED_WITHOUT_DOWNLOAD_ID`] otherwise. Set to
    /// [`ARCHIVE_NOT_PUBLISHED`] if publishing failed.
    pub download_id: i64,
    /// The published archive's path or content URI; empty if publishing failed.
    pub new_file_path: PathBuf,
}

impl Default for PublishedArchiveId {
    /// `PublishedArchiveId() = default`: not published, with no path.
    fn default() -> Self {
        Self::new(ARCHIVE_NOT_PUBLISHED, PathBuf::new())
    }
}

impl PublishedArchiveId {
    /// `PublishedArchiveId(download_id, new_file_path)`.
    pub fn new(download_id: i64, new_file_path: PathBuf) -> Self {
        Self {
            download_id,
            new_file_path,
        }
    }
}

/// `PublishArchiveResult`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishArchiveResult {
    pub move_result: SavePageResult,
    pub id: PublishedArchiveId,
}

impl PublishArchiveResult {
    /// `PublishArchiveResult::Failure(save_page_result)`: the id is not
    /// published and has no path.
    pub fn failure(save_page_result: SavePageResult) -> Self {
        Self {
            move_result: save_page_result,
            id: PublishedArchiveId::default(),
        }
    }
}

/// `OfflinePageArchivePublisher::PublishArchiveDoneCallback`.
pub type PublishArchiveDoneCallback = Box<dyn FnOnce(&OfflinePageItem, PublishArchiveResult)>;

/// `OfflinePageArchivePublisher`: publishes archives of offline pages to a place
/// where other apps can see them.
pub trait OfflinePageArchivePublisher {
    /// Publishes the page on a background thread, then calls
    /// `publish_done_callback` on the thread of the offline pages model.
    fn publish_archive(
        &self,
        offline_page: &OfflinePageItem,
        background_task_runner: &dyn SequencedTaskRunner,
        publish_done_callback: PublishArchiveDoneCallback,
    );

    /// Removes archives from downloads.
    fn unpublish_archives(&self, archive_ids: &[PublishedArchiveId]);

    /// `GetWeakPtr()`: a handle that does not keep the publisher alive.
    fn get_weak_ptr(&self) -> Weak<dyn OfflinePageArchivePublisher>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_id_is_not_published() {
        let id = PublishedArchiveId::default();
        assert_eq!(ARCHIVE_NOT_PUBLISHED, id.download_id);
        assert!(id.new_file_path.as_os_str().is_empty());
    }

    #[test]
    fn failure_keeps_the_save_result_and_an_unpublished_id() {
        let result = PublishArchiveResult::failure(SavePageResult::FileMoveFailed);
        assert_eq!(SavePageResult::FileMoveFailed, result.move_result);
        assert_eq!(PublishedArchiveId::default(), result.id);
        assert_eq!(ARCHIVE_NOT_PUBLISHED, result.id.download_id);
        assert!(result.id.new_file_path.as_os_str().is_empty());
    }

    #[test]
    fn constants_have_the_c_values() {
        assert_eq!(0, ARCHIVE_NOT_PUBLISHED);
        assert_eq!(-1, ARCHIVE_PUBLISHED_WITHOUT_DOWNLOAD_ID);
    }

    #[test]
    fn ids_compare_by_both_fields() {
        let a = PublishedArchiveId::new(7, PathBuf::from("/a"));
        assert_eq!(a, PublishedArchiveId::new(7, PathBuf::from("/a")));
        assert_ne!(a, PublishedArchiveId::new(8, PathBuf::from("/a")));
        assert_ne!(a, PublishedArchiveId::new(7, PathBuf::from("/b")));
    }
}
