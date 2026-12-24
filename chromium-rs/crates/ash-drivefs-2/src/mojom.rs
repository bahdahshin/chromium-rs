// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The DriveFS mojom types that the ported code reads or writes.
//!
//! Only the fields the ported code uses are here. The rest of the mojom
//! structs are left out, since the ports of other files do not need them.

use crate::file_path::FilePath;

/// `mojom::QueryParameters::QuerySource`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum QuerySource {
    LocalOnly = 0,
    #[default]
    CloudOnly = 1,
    LocalAndCloud = 2,
}

/// `mojom::QueryParameters`, with the mojom defaults.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryParameters {
    pub page_size: i32,
    pub query_source: QuerySource,
    pub title: Option<String>,
    pub text_content: Option<String>,
    pub shared_with_me: bool,
    pub my_drive_results_only: bool,
    pub parent_stable_id: i64,
}

impl Default for QueryParameters {
    fn default() -> Self {
        Self {
            page_size: 100,
            query_source: QuerySource::default(),
            title: None,
            text_content: None,
            shared_with_me: false,
            my_drive_results_only: false,
            parent_stable_id: 0,
        }
    }
}

/// `mojom::FileMetadata::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemType {
    File,
    Hosted,
    Directory,
}

/// `mojom::FileMetadata::CanPinStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CanPinStatus {
    #[default]
    Ok,
    Disabled,
}

/// `mojom::ShortcutDetails::LookupStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LookupStatus {
    #[default]
    Unknown,
    Ok,
    NotFound,
    PermissionDenied,
}

/// `mojom::ShortcutDetails`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutDetails {
    pub target_stable_id: i64,
    pub target_lookup_status: LookupStatus,
}

/// `mojom::FileMetadata`, with the fields the ported code reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMetadata {
    pub item_type: ItemType,
    pub size: i64,
    pub available_offline: bool,
    pub pinned: bool,
    pub trashed: bool,
    pub stable_id: i64,
    pub can_pin: CanPinStatus,
    pub shortcut_details: Option<ShortcutDetails>,
}

/// `mojom::QueryItem`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueryItem {
    pub metadata: FileMetadata,
    pub path: FilePath,
}

/// `mojom::ProgressEvent`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgressEvent {
    pub stable_id: i64,
    pub path: String,
    pub progress: u8,
    pub file_path: Option<FilePath>,
}

/// `mojom::FileChange::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileChangeType {
    Create,
    Delete,
    Modify,
}

/// `mojom::FileChange`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileChange {
    pub path: FilePath,
    pub change_type: FileChangeType,
    pub stable_id: i64,
}

/// `mojom::DriveError::Type`, the values the ported code checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveErrorType {
    CantUploadStorageFull,
    PinningFailedDiskFull,
    CantUploadStorageFullOrganization,
    CantUploadSharedDriveStorageFull,
}

/// `mojom::DriveError`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriveError {
    pub error_type: DriveErrorType,
    pub path: FilePath,
    pub stable_id: i64,
}

/// `mojom::DocsOfflineEnableStatus`. The values are the mojom ordinals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DocsOfflineEnableStatus {
    Unknown = 0,
    Success = 1,
    AlreadyEnabled = 2,
    UnknownError = 3,
    DisableUnsupported = 4,
    OfflineEligible = 5,
    OfflineIneligibleUnknown = 6,
    OfflineIneligibleOtherUser = 7,
    OfflineIneligibleDbInInvalidState = 8,
    OfflineIneligiblePolicyDisallow = 9,
    OfflineIneligibleNoExtension = 10,
    OfflineIneligibleInsufficientDiskSpace = 11,
    NativeMessageHostError = 12,
    NativeMessageClientError = 13,
    SystemError = 14,
}
