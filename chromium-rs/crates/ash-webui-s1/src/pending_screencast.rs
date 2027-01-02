// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/projector_app/pending_screencast.{h,cc}`.
//!
//! `ash::projector::mojom::PendingScreencast` of `projector_types.mojom` has no
//! crate yet, so [`PendingScreencast`] holds its fields. The C++ set
//! `PendingScreencastContainerSet` is a `std::set` with a comparator that is
//! not a strict weak ordering: for two containers with different folders, each
//! can be "less" than the other. [`PendingScreencastContainerSet`] keeps the
//! elements in a sorted `Vec`, and an insert finds the first element that is
//! not less than the new one, which decides whether it is a duplicate. With a
//! comparator that is not a strict weak ordering, the position that a red-black
//! tree chooses can depend on the shape of the tree. That shape is not
//! reproduced here, so the position of a new element can differ from the C++
//! in that case.

use std::path::{Path, PathBuf};

use chromium_base::time::Time;

/// `kPendingScreencastContainerDiffThresholdInBytes`: 600 KiB.
const PENDING_SCREENCAST_CONTAINER_DIFF_THRESHOLD_IN_BYTES: i64 = 600 * 1024;

/// `ash::projector::mojom::PendingScreencast`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PendingScreencast {
    /// The display name of the screencast. If `container_dir` is
    /// "/root/projector_data/abc", the name is "abc".
    pub name: String,
    /// `uint32 upload_progress`.
    pub upload_progress: u32,
    /// The media file created time, in milliseconds since the Unix epoch.
    pub created_time: f64,
    /// True after observing `kCantUploadStorageFull` for the first time.
    pub upload_failed: bool,
}

/// `ash::PendingScreencastContainer`: a pending screencast with its folder.
#[derive(Clone, Debug, Default)]
pub struct PendingScreencastContainer {
    /// The container path of the screencast, relative to the drive.
    container_dir: PathBuf,
    /// The total size of a screencast in bytes, including the media file and
    /// the metadata file under `container_dir`.
    total_size_in_bytes: i64,
    /// The bytes that have been transferred to drive.
    bytes_transferred: i64,
    pending_screencast: PendingScreencast,
}

impl PendingScreencastContainer {
    /// `PendingScreencastContainer()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `PendingScreencastContainer(container_dir)`.
    pub fn with_container_dir(container_dir: PathBuf) -> Self {
        Self {
            container_dir,
            ..Self::default()
        }
    }

    /// `PendingScreencastContainer(container_dir, name, total_size_in_bytes,
    /// bytes_transferred)`.
    pub fn with_name_and_sizes(
        container_dir: PathBuf,
        name: &str,
        total_size_in_bytes: i64,
        bytes_transferred: i64,
    ) -> Self {
        let mut container = Self {
            container_dir,
            total_size_in_bytes,
            bytes_transferred,
            pending_screencast: PendingScreencast::default(),
        };
        container.pending_screencast.name = name.to_owned();
        container.update_pending_screencast();
        container
    }

    /// `SetTotalSizeInBytes`.
    pub fn set_total_size_in_bytes(&mut self, size: i64) {
        self.total_size_in_bytes = size;
        self.update_pending_screencast();
    }

    /// `SetTotalBytesTransferred`.
    pub fn set_total_bytes_transferred(&mut self, size: i64) {
        self.bytes_transferred = size;
        self.update_pending_screencast();
    }

    /// `SetName`.
    pub fn set_name(&mut self, name: &str) {
        self.pending_screencast.name = name.to_owned();
    }

    /// `SetCreatedTime`: a null time is stored as 0.
    pub fn set_created_time(&mut self, created_time: Time) {
        self.pending_screencast.created_time = if created_time.is_null() {
            0.0
        } else {
            in_milliseconds_f_since_unix_epoch_ignoring_null(created_time)
        };
    }

    /// `set_container_dir`.
    pub fn set_container_dir(&mut self, container_dir: PathBuf) {
        self.container_dir = container_dir;
    }

    /// `set_upload_failed`.
    pub fn set_upload_failed(&mut self, upload_failed: bool) {
        self.pending_screencast.upload_failed = upload_failed;
    }

    /// `pending_screencast()`.
    pub fn pending_screencast(&self) -> &PendingScreencast {
        &self.pending_screencast
    }

    /// `total_size_in_bytes()`.
    pub fn total_size_in_bytes(&self) -> i64 {
        self.total_size_in_bytes
    }

    /// `bytes_transferred()`.
    pub fn bytes_transferred(&self) -> i64 {
        self.bytes_transferred
    }

    /// `container_dir()`.
    pub fn container_dir(&self) -> &Path {
        &self.container_dir
    }

    /// `UpdatePendingScreencast`: the progress, in percent, unless the total
    /// size is 0.
    fn update_pending_screencast(&mut self) {
        if self.total_size_in_bytes == 0 {
            return;
        }
        // The C++ multiplies in int64_t and stores the quotient in a uint32.
        let progress = self
            .bytes_transferred
            .wrapping_mul(100)
            .wrapping_div(self.total_size_in_bytes);
        self.pending_screencast.upload_progress = progress as u32;
    }
}

impl PartialEq for PendingScreencastContainer {
    /// `operator==`: when the bytes transferred differ by less than 600 KiB,
    /// the pending screencast is considered unchanged. This reduces how often
    /// the list of pending screencasts is updated.
    fn eq(&self, rhs: &Self) -> bool {
        self.container_dir == rhs.container_dir
            && self.pending_screencast.name == rhs.pending_screencast.name
            && self
                .bytes_transferred
                .wrapping_sub(rhs.bytes_transferred)
                .wrapping_abs()
                < PENDING_SCREENCAST_CONTAINER_DIFF_THRESHOLD_IN_BYTES
            && self.total_size_in_bytes == rhs.total_size_in_bytes
            && rhs.pending_screencast.upload_failed == self.pending_screencast.upload_failed
    }
}

/// `PendingScreencastContainerSetComparator::operator()`: orders by the folder,
/// then by the bytes transferred.
pub fn pending_screencast_container_set_less(
    a: &PendingScreencastContainer,
    b: &PendingScreencastContainer,
) -> bool {
    a.container_dir().as_os_str() < b.container_dir().as_os_str()
        || a.bytes_transferred() < b.bytes_transferred()
}

/// `PendingScreencastContainerSet`: a `std::set` with the comparator above.
#[derive(Clone, Debug, Default)]
pub struct PendingScreencastContainerSet {
    /// Sorted by the comparator, without equivalent elements.
    items: Vec<PendingScreencastContainer>,
}

impl PendingScreencastContainerSet {
    /// `insert`: returns false, and keeps the set as it is, if an equivalent
    /// element is already there.
    pub fn insert(&mut self, item: PendingScreencastContainer) -> bool {
        let position = self
            .items
            .iter()
            .position(|existing| !pending_screencast_container_set_less(existing, &item))
            .unwrap_or(self.items.len());
        let equivalent = self
            .items
            .get(position)
            .is_some_and(|existing| !pending_screencast_container_set_less(&item, existing));
        if equivalent {
            return false;
        }
        self.items.insert(position, item);
        true
    }

    /// `size()`.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// `empty()`.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The elements in order.
    pub fn iter(&self) -> impl Iterator<Item = &PendingScreencastContainer> {
        self.items.iter()
    }
}

/// `InMillisecondsFSinceUnixEpochIgnoringNull`: milliseconds since the Unix
/// epoch, as a double.
fn in_milliseconds_f_since_unix_epoch_ignoring_null(time: Time) -> f64 {
    let delta = time - Time::UNIX_EPOCH;
    delta.in_micros() as f64 / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    fn container(dir: &str, transferred: i64) -> PendingScreencastContainer {
        PendingScreencastContainer::with_name_and_sizes(
            PathBuf::from(dir),
            "name",
            1000,
            transferred,
        )
    }

    #[test]
    fn upload_progress_is_a_percentage() {
        let pending = PendingScreencastContainer::with_name_and_sizes(
            PathBuf::from("/root/projector_data/abc"),
            "abc",
            200,
            50,
        );
        assert_eq!(25, pending.pending_screencast().upload_progress);
        assert_eq!("abc", pending.pending_screencast().name);
        assert_eq!(
            Path::new("/root/projector_data/abc"),
            pending.container_dir()
        );
    }

    #[test]
    fn zero_total_size_keeps_progress() {
        let mut pending = PendingScreencastContainer::with_container_dir(PathBuf::from("dir"));
        pending.set_total_bytes_transferred(50);
        assert_eq!(0, pending.pending_screencast().upload_progress);
        assert_eq!(50, pending.bytes_transferred());
    }

    #[test]
    fn setters_update_progress_and_fields() {
        let mut pending = PendingScreencastContainer::new();
        pending.set_total_size_in_bytes(400);
        pending.set_total_bytes_transferred(100);
        assert_eq!(25, pending.pending_screencast().upload_progress);
        assert_eq!(400, pending.total_size_in_bytes());
        pending.set_name("video");
        pending.set_upload_failed(true);
        pending.set_container_dir(PathBuf::from("other"));
        assert_eq!("video", pending.pending_screencast().name);
        assert!(pending.pending_screencast().upload_failed);
        assert_eq!(Path::new("other"), pending.container_dir());
    }

    #[test]
    fn created_time_is_milliseconds_since_the_epoch() {
        let mut pending = PendingScreencastContainer::new();
        pending.set_created_time(Time::UNIX_EPOCH + TimeDelta::from_millis(1234));
        assert_eq!(1234.0, pending.pending_screencast().created_time);
        pending.set_created_time(Time::default());
        assert_eq!(0.0, pending.pending_screencast().created_time);
    }

    #[test]
    fn small_changes_of_bytes_transferred_are_equal() {
        let a = container("dir", 100);
        let b = container("dir", 100 + 600 * 1024 - 1);
        assert!(a == b);
        let c = container("dir", 100 + 600 * 1024);
        assert!(a != c);
    }

    #[test]
    fn different_name_or_failure_is_not_equal() {
        let a = container("dir", 100);
        let mut renamed = a.clone();
        renamed.set_name("other");
        assert!(a != renamed);
        let mut failed = a.clone();
        failed.set_upload_failed(true);
        assert!(a != failed);
    }

    #[test]
    fn set_orders_by_bytes_and_rejects_equivalent() {
        let mut set = PendingScreencastContainerSet::default();
        assert!(set.insert(container("a", 5)));
        assert!(set.insert(container("a", 2)));
        // Equivalent to the element with 2 bytes: neither is less than the other.
        assert!(!set.insert(container("a", 2)));
        let order: Vec<i64> = set.iter().map(|c| c.bytes_transferred()).collect();
        assert_eq!(vec![2, 5], order);
        assert_eq!(2, set.len());
        assert!(!set.is_empty());
    }

    #[test]
    fn comparator_is_a_less_than_b_on_folder_or_bytes() {
        assert!(pending_screencast_container_set_less(
            &container("a", 9),
            &container("b", 0)
        ));
        assert!(pending_screencast_container_set_less(
            &container("a", 1),
            &container("a", 2)
        ));
        assert!(!pending_screencast_container_set_less(
            &container("a", 2),
            &container("a", 2)
        ));
    }
}
