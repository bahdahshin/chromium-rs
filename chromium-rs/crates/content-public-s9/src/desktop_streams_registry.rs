// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/desktop_streams_registry.h`.
//!
//! The registry is an interface: its implementation is in `content/browser`,
//! which is in no slice. The `DesktopMediaID` that the registry keeps is a
//! value of the media picker, defined in another slice. It is passed through
//! this module as an opaque type that the implementation defines.

use url_s3::origin::Origin;

/// `content::DesktopStreamRegistryType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopStreamRegistryType {
    /// `kRegistryStreamTypeDesktop`.
    Desktop,
    /// `kRegistryStreamTypeTab`.
    Tab,
}

/// `content::DesktopStreamsRegistry`.
pub trait DesktopStreamsRegistry {
    /// Returns the id of a new stream of `source` for the given render process
    /// and, when `restrict_to_render_frame_id` is set, for that frame only.
    fn register_stream<M>(
        &mut self,
        render_process_id: i32,
        restrict_to_render_frame_id: Option<i32>,
        origin: &Origin,
        source: &M,
        stream_type: DesktopStreamRegistryType,
    ) -> String;

    /// Returns the media that the stream `id` stands for.
    fn request_media_for_stream_id<M>(
        &mut self,
        id: &str,
        render_process_id: i32,
        render_frame_id: i32,
        origin: &Origin,
        stream_type: DesktopStreamRegistryType,
    ) -> M;
}
