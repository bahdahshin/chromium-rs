// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/capture/video/chromeos/capture_metadata_dispatcher.h`.
//!
//! The interface that sets the capture metadata of the camera and that sends
//! the result metadata to its observers. Implementations are elsewhere.

use std::rc::Rc;

use chromium_mojom::media::capture::video::chromeos::mojom::camera_metadata::{
    CameraMetadata, EntryType,
};
use chromium_mojom::media::capture::video::chromeos::mojom::camera_metadata_tags::CameraMetadataTag;

/// Receives the result metadata of each frame.
pub trait ResultMetadataObserver {
    /// Called with the metadata of the frame `frame_number`.
    fn on_result_metadata_available(&self, frame_number: u32, metadata: &CameraMetadata);
}

/// Sets the capture metadata and dispatches the result metadata.
pub trait CaptureMetadataDispatcher {
    /// Adds an observer of the result metadata.
    fn add_result_metadata_observer(&mut self, observer: Rc<dyn ResultMetadataObserver>);

    /// Removes an observer that was added. Observers are compared by identity.
    fn remove_result_metadata_observer(&mut self, observer: &Rc<dyn ResultMetadataObserver>);

    /// Sets the metadata `tag` for the next capture.
    fn set_capture_metadata(
        &mut self,
        tag: CameraMetadataTag,
        entry_type: EntryType,
        count: usize,
        value: Vec<u8>,
    );

    /// Sets the metadata `tag` for every capture until it is unset.
    fn set_repeating_capture_metadata(
        &mut self,
        tag: CameraMetadataTag,
        entry_type: EntryType,
        count: usize,
        value: Vec<u8>,
    );

    /// Stops setting the repeating metadata `tag`.
    fn unset_repeating_capture_metadata(&mut self, tag: CameraMetadataTag);
}
