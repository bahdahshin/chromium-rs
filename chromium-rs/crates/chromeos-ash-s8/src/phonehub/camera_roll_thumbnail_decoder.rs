// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/camera_roll_thumbnail_decoder.h`.
//!
//! `CameraRollItem` is not in any crate, so the decoder is generic over the item
//! type `Item`.

use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api::FetchCameraRollItemsResponse;

/// Result of a [`CameraRollThumbnailDecoder::batch_decode`] operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatchDecodeResult {
    /// All items in the batch have been completed.
    Completed = 0,
    /// The decode requests for this batch have been cancelled.
    Cancelled = 1,
}

impl BatchDecodeResult {
    /// `BatchDecodeResult::kMaxValue`.
    pub const MAX_VALUE: Self = Self::Cancelled;
}

/// Decodes camera roll item thumbnails received from a
/// `FetchCameraRollItemsResponse` in batches.
pub trait CameraRollThumbnailDecoder<Item> {
    /// Loads the thumbnails of a batch, either from the encoded bytes in
    /// `response`, or from the images in `current_items` when an item has not
    /// changed.
    ///
    /// The decoded items are passed to `callback` if the whole batch could be
    /// decoded. Otherwise an empty list is passed, with the result code.
    fn batch_decode(
        &self,
        response: &FetchCameraRollItemsResponse,
        current_items: &[Item],
        callback: Box<dyn FnOnce(BatchDecodeResult, Vec<Item>)>,
    );
}
