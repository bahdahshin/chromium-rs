// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/media_resource.h` and `media_resource.cc`.
//!
//! The C++ `MediaResource` is an interface. Here it is a trait, and the stream
//! type is an associated type, so that the demuxer streams of the embedder are
//! used directly.

use media_base_s3::demuxer_stream::{DemuxerStream, DemuxerStreamType};

/// The C++ `MediaResource`.
pub trait MediaResource {
    /// The demuxer stream type that this resource hands out.
    type Stream: DemuxerStream;

    /// Returns a collection of available `DemuxerStream` objects.
    ///
    /// Once a stream is returned it stays valid for as long as the resource is
    /// alive. A later call may return fewer streams: in MSE, script can remove
    /// a `SourceBuffer` at any time.
    fn get_all_streams(&mut self) -> Vec<&mut Self::Stream>;

    /// `MediaResource::GetFirstStream`: the first stream of the given `ty`, or
    /// `None` if there is no stream of that type.
    fn get_first_stream(&mut self, ty: DemuxerStreamType) -> Option<&mut Self::Stream> {
        self.get_all_streams()
            .into_iter()
            .find(|stream| stream.stream_type() == ty)
    }
}
