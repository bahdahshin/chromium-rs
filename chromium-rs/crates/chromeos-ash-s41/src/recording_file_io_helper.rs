// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/recording/recording_file_io_helper.h` and `.cc`.
//!
//! `recording::mojom::RecordingStatus` and `mojom::DriveFsQuotaDelegate` are
//! from `recording_service.mojom`, which is not in `chromium-mojom`. The status
//! is the type parameter `S`, with the two values that this file uses as
//! associated constants of [`RecordingStatusCodes`]. The quota delegate is the
//! trait [`DriveFsQuotaDelegate`].
//!
//! `base::ByteSize` is an `i64` count of bytes here. `SysInfo::AmountOfFreeDiskSpace`
//! is the trait [`FreeDiskSpace`].
//!
//! The delegate is held as a `Weak`, where the C++ keeps a raw pointer that must
//! outlive the helper. The state is shared with the callbacks through an `Rc`,
//! so a callback does nothing once the helper is dropped, as with a `WeakPtr`.

use std::cell::RefCell;
use std::fmt::Debug;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

/// `base::MiB(512)`: the free space below which recording ends.
const LOW_DISK_SPACE_THRESHOLD: i64 = 512 * 1024 * 1024;

/// `base::MiB(10)`: the data written between two checks of the free space.
const MIN_DATA_BETWEEN_DISK_SPACE_CHECKS: i64 = 10 * 1024 * 1024;

/// The values of `recording::mojom::RecordingStatus` that this file uses.
pub trait RecordingStatusCodes: Copy + Debug + 'static {
    /// `kLowDiskSpace`.
    const LOW_DISK_SPACE: Self;
    /// `kLowDriveFsQuota`.
    const LOW_DRIVE_FS_QUOTA: Self;
}

/// `mojom::DriveFsQuotaDelegate`, as far as this file uses it.
pub trait DriveFsQuotaDelegate {
    /// `GetDriveFsFreeSpaceBytes`: calls `callback` with the free bytes.
    fn get_drive_fs_free_space_bytes(&self, callback: Box<dyn FnOnce(i64)>);
}

/// `base::SysInfo::AmountOfFreeDiskSpace`.
pub trait FreeDiskSpace {
    /// The free bytes of the file system of `path`, or `None` if unknown.
    fn amount_of_free_disk_space(&self, path: &Path) -> Option<i64>;
}

/// `RecordingFileIoHelper::Delegate`.
pub trait RecordingFileIoDelegate<S> {
    /// `NotifyFailure`.
    fn notify_failure(&self, status: S);
}

/// The state of a helper, shared with its callbacks.
struct Inner<S> {
    output_file_path: PathBuf,
    drive_fs_quota_delegate_remote: Option<Rc<dyn DriveFsQuotaDelegate>>,
    free_disk_space: Rc<dyn FreeDiskSpace>,
    delegate: Weak<dyn RecordingFileIoDelegate<S>>,
    data_since_last_disk_space_check: i64,
    waiting_for_drive_fs_delegate: bool,
}

/// `recording::RecordingFileIoHelper`.
pub struct RecordingFileIoHelper<S> {
    inner: Rc<RefCell<Inner<S>>>,
}

impl<S: RecordingStatusCodes> RecordingFileIoHelper<S> {
    /// The constructor. `drive_fs_quota_delegate` is `Some` if the output file is
    /// on DriveFS, that is, if the pending remote is bound.
    pub fn new(
        output_file_path: PathBuf,
        drive_fs_quota_delegate: Option<Rc<dyn DriveFsQuotaDelegate>>,
        free_disk_space: Rc<dyn FreeDiskSpace>,
        delegate: Weak<dyn RecordingFileIoDelegate<S>>,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                output_file_path,
                drive_fs_quota_delegate_remote: drive_fs_quota_delegate,
                free_disk_space,
                delegate,
                // Starts at the threshold, so the first write checks the space.
                data_since_last_disk_space_check: MIN_DATA_BETWEEN_DISK_SPACE_CHECKS,
                waiting_for_drive_fs_delegate: false,
            })),
        }
    }

    /// `delegate()`.
    pub fn delegate(&self) -> Weak<dyn RecordingFileIoDelegate<S>> {
        self.inner.borrow().delegate.clone()
    }

    /// `OnBytesWritten`.
    pub fn on_bytes_written(&self, num_bytes: i64) {
        self.inner.borrow_mut().data_since_last_disk_space_check += num_bytes;
        Self::maybe_check_remaining_space(&self.inner);
    }

    /// `IsDriveFsFile`.
    fn is_drive_fs_file(inner: &Inner<S>) -> bool {
        inner.drive_fs_quota_delegate_remote.is_some()
    }

    /// `MaybeCheckRemainingSpace`.
    fn maybe_check_remaining_space(inner_rc: &Rc<RefCell<Inner<S>>>) {
        // The borrows end before any callback runs.
        let local_free_space = {
            let inner = inner_rc.borrow();
            if inner.data_since_last_disk_space_check < MIN_DATA_BETWEEN_DISK_SPACE_CHECKS {
                return;
            }
            if Self::is_drive_fs_file(&inner) {
                None
            } else {
                Some(
                    inner
                        .free_disk_space
                        .amount_of_free_disk_space(&inner.output_file_path)
                        .unwrap_or(-1),
                )
            }
        };
        if let Some(free_space) = local_free_space {
            Self::on_got_remaining_free_space(inner_rc, S::LOW_DISK_SPACE, free_space);
            return;
        }
        let quota = {
            let mut inner = inner_rc.borrow_mut();
            if inner.waiting_for_drive_fs_delegate {
                return;
            }
            inner.waiting_for_drive_fs_delegate = true;
            inner.drive_fs_quota_delegate_remote.clone()
        };
        let Some(quota) = quota else {
            return;
        };
        let weak = Rc::downgrade(inner_rc);
        quota.get_drive_fs_free_space_bytes(Box::new(move |free_bytes| {
            if let Some(inner) = weak.upgrade() {
                Self::on_got_remaining_free_space(&inner, S::LOW_DRIVE_FS_QUOTA, free_bytes);
            }
        }));
    }

    /// `OnGotRemainingFreeSpace`.
    fn on_got_remaining_free_space(
        inner_rc: &Rc<RefCell<Inner<S>>>,
        status: S,
        remaining_free_space_bytes: i64,
    ) {
        let delegate = {
            let mut inner = inner_rc.borrow_mut();
            inner.waiting_for_drive_fs_delegate = false;
            inner.data_since_last_disk_space_check = 0;
            if remaining_free_space_bytes < 0 {
                return;
            }
            if remaining_free_space_bytes >= LOW_DISK_SPACE_THRESHOLD {
                return;
            }
            inner.delegate.clone()
        };
        // The C++ logs here: "Ending recording due to <status>, and remaining
        // free space of <bytes>". That log is not ported.
        if let Some(delegate) = delegate.upgrade() {
            delegate.notify_failure(status);
        }
    }
}
