// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/feed/core/v2/feed_stream_surface.h` and `.cc`.
//!
//! The C++ `StreamType` (`components/feed/core/v2/public/stream_type.h`) is in
//! no crate of the tree, so the surface takes it as a type parameter.

use std::sync::atomic::{AtomicU64, Ordering};

/// `feed::SurfaceId`. The C++ value comes from `SurfaceId::Generator`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SurfaceId(u64);

impl SurfaceId {
    /// The value of the ID, unique for the process.
    pub fn value(&self) -> u64 {
        self.0
    }
}

/// `static SurfaceId::Generator id_generator` of `FeedStreamSurface`'s
/// constructor. IDs are not reused until the process ends.
static ID_GENERATOR: AtomicU64 = AtomicU64::new(1);

/// `feed::FeedStreamSurface`.
#[derive(Debug)]
pub struct FeedStreamSurface<T> {
    stream_type: T,
    surface_id: SurfaceId,
}

impl<T> FeedStreamSurface<T> {
    /// `FeedStreamSurface::FeedStreamSurface(StreamType)`.
    pub fn new(stream_type: T) -> Self {
        Self {
            stream_type,
            surface_id: SurfaceId(ID_GENERATOR.fetch_add(1, Ordering::Relaxed)),
        }
    }

    /// `FeedStreamSurface::GetSurfaceId`.
    pub fn get_surface_id(&self) -> SurfaceId {
        self.surface_id
    }

    /// `FeedStreamSurface::GetStreamType`: the `StreamType` this surface requests.
    pub fn get_stream_type(&self) -> &T {
        &self.stream_type
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_ids_are_unique_and_keep_the_stream_type() {
        let a = FeedStreamSurface::new("for you");
        let b = FeedStreamSurface::new("following");
        assert_ne!(a.get_surface_id(), b.get_surface_id());
        assert_eq!(*a.get_stream_type(), "for you");
        assert_eq!(*b.get_stream_type(), "following");
        assert_eq!(a.get_surface_id(), a.get_surface_id());
    }
}
