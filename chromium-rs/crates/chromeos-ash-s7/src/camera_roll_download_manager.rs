// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/camera_roll_download_manager.h`: the
//! interface that creates the payload files for a camera roll download, and tracks
//! the progress of the transfer. The implementation is not in this file.
//!
//! ## Differences from the C++
//! - `base::OnceCallback` becomes `Box<dyn FnOnce(..)>`.
//! - The C++ virtual destructor is the Rust `Drop` of the implementation, so it has
//!   no method here.

use chromium_mojom::chromeos::ash::services::secure_channel::public::mojom::secure_channel_types::{
    FileTransferUpdate, PayloadFiles,
};
use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api::CameraRollItemMetadata;

/// `CameraRollDownloadManager::CreatePayloadFilesResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreatePayloadFilesResult {
    Success,
    InvalidFileName,
    PayloadAlreadyExists,
    InsufficientDiskSpace,
    NotUniqueFilePath,
}

/// `CameraRollDownloadManager::CreatePayloadFilesCallback`.
pub type CreatePayloadFilesCallback =
    Box<dyn FnOnce(CreatePayloadFilesResult, Option<PayloadFiles>)>;

/// `ash::phonehub::CameraRollDownloadManager`.
pub trait CameraRollDownloadManager {
    /// `CreatePayloadFiles(payload_id, item_metadata, payload_files_callback)`.
    fn create_payload_files(
        &self,
        payload_id: i64,
        item_metadata: &CameraRollItemMetadata,
        payload_files_callback: CreatePayloadFilesCallback,
    );

    /// `UpdateDownloadProgress(update)`.
    fn update_download_progress(&self, update: FileTransferUpdate);

    /// `DeleteFile(payload_id)`.
    fn delete_file(&self, payload_id: i64);
}
