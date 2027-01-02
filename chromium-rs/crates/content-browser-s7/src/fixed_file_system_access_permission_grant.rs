// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/file_system_access/fixed_file_system_access_permission_grant.{h,cc}`.

use chromium_base::observers::ObserverList;
use chromium_mojom::third_party::blink::public::mojom::permissions::permission_status::PermissionStatus;
use content_public_s1::global_routing_id::GlobalRenderFrameHostId;
use content_public_s7::file_system_access_permission_context::PathInfo;
use content_public_s7::file_system_access_permission_grant::{
    FileSystemAccessPermissionGrant, FileSystemAccessPermissionGrantObserver,
    PermissionRequestOutcome, UserActivationState,
};
use net_base_s6::file_path::FilePath;

/// `FixedFileSystemAccessPermissionGrant`: a grant with a fixed status, used
/// for example for sandboxed file systems, which cannot change, and in tests.
/// `request_permission` immediately reports that the request was aborted and
/// leaves the status unchanged.
pub struct FixedFileSystemAccessPermissionGrant {
    status: PermissionStatus,
    path_info: PathInfo,
    observers: ObserverList<dyn FileSystemAccessPermissionGrantObserver>,
}

impl FixedFileSystemAccessPermissionGrant {
    /// `FixedFileSystemAccessPermissionGrant(status, path_info)`.
    pub fn new(status: PermissionStatus, path_info: PathInfo) -> Self {
        Self {
            status,
            path_info,
            observers: ObserverList::default(),
        }
    }
}

impl FileSystemAccessPermissionGrant for FixedFileSystemAccessPermissionGrant {
    fn observers(&self) -> &ObserverList<dyn FileSystemAccessPermissionGrantObserver> {
        &self.observers
    }

    /// `GetStatus`.
    fn get_status(&self) -> PermissionStatus {
        self.status
    }

    /// `GetPath`.
    fn get_path(&self) -> FilePath {
        self.path_info.path.clone()
    }

    /// `GetDisplayName`. The trait returns a `String`, so the bytes of the
    /// display name are converted with U+FFFD for invalid UTF-8.
    fn get_display_name(&self) -> String {
        String::from_utf8_lossy(&self.path_info.display_name).into_owned()
    }

    /// `RequestPermission`: the callback runs right away with
    /// `kRequestAborted`.
    fn request_permission(
        &self,
        _frame_id: GlobalRenderFrameHostId,
        _user_activation_state: UserActivationState,
        callback: Box<dyn FnOnce(PermissionRequestOutcome)>,
    ) {
        callback(PermissionRequestOutcome::RequestAborted);
    }
}
