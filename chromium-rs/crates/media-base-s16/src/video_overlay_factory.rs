// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gfx/video_overlay_factory.h` and `.cc`.
//!
//! `VideoOverlayFactory` creates the frames that stand for a video overlay
//! plane. Each factory has its own plane ID.
//!
//! The C++ `base::UnguessableToken::Create()` uses the process random source.
//! Here the caller passes the random source to [`VideoOverlayFactory::new`].

use chromium_base::token::{Random, UnguessableToken};
use media_base_s7::video_frame::VideoFrame;
use std::rc::Rc;
use ui_gfx_s1::geometry::size::Size;

/// `media::VideoOverlayFactory`.
pub struct VideoOverlayFactory {
    // `overlay_plane_id_` identifies the instances of VideoOverlayFactory.
    overlay_plane_id: UnguessableToken,
}

impl VideoOverlayFactory {
    /// `VideoOverlayFactory::VideoOverlayFactory()`: creates a factory with a
    /// new plane ID, drawn from `random`.
    pub fn new(random: &dyn Random) -> Self {
        Self {
            overlay_plane_id: UnguessableToken::create(random),
        }
    }

    /// `VideoOverlayFactory::CreateFrame`.
    ///
    /// An empty `size` gives a black 1x1 frame, since a zero dimension would
    /// trip a DCHECK later in the overlay path. Returns `None` when the frame
    /// cannot be created.
    pub fn create_frame(&self, size: &Size) -> Option<Rc<VideoFrame>> {
        // Frame size empty => video has one dimension = 0.
        if size.is_empty() {
            return VideoFrame::create_black_frame(&Size::new(1, 1));
        }

        let frame = VideoFrame::create_video_hole_frame(
            &self.overlay_plane_id,
            size,
            chromium_base::time::TimeDelta::default(),
        );
        debug_assert!(frame.is_some());
        frame
    }

    /// `VideoOverlayFactory::overlay_plane_id`.
    pub fn overlay_plane_id(&self) -> UnguessableToken {
        self.overlay_plane_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::token::TestRandom;
    use std::cell::Cell;

    #[test]
    fn plane_ids_are_distinct_per_factory() {
        let random = TestRandom(Cell::new(1));
        let first = VideoOverlayFactory::new(&random);
        let second = VideoOverlayFactory::new(&random);
        assert_ne!(first.overlay_plane_id(), second.overlay_plane_id());
    }

    #[test]
    fn empty_size_gives_black_frame() {
        let factory = VideoOverlayFactory::new(&TestRandom(Cell::new(1)));
        let frame = factory.create_frame(&Size::new(0, 0)).expect("black frame");
        // The coded size is rounded up to the I420 alignment, as in C++. The
        // visible rect keeps the 1x1 size.
        assert_eq!(frame.visible_rect().size(), &Size::new(1, 1));
    }

    #[test]
    fn non_empty_size_gives_overlay_frame() {
        let factory = VideoOverlayFactory::new(&TestRandom(Cell::new(1)));
        let size = Size::new(64, 48);
        let frame = factory.create_frame(&size).expect("overlay frame");
        assert_eq!(*frame.natural_size(), size);
    }
}
