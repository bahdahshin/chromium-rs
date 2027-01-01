// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::rc::Rc;
use std::sync::{Arc, Mutex};

use chromium_base::time::{TimeDelta, TimeTicks};
use media_base_s4::video_types::VideoPixelFormat;
use media_base_s7::video_frame::VideoFrame;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

use super::*;

/// A tick clock that only moves when the test advances it. The test keeps a
/// clone of the handle, so it can advance the time that the pool reads.
struct TestTickClock(Arc<Mutex<TimeTicks>>);

impl TickClock for TestTickClock {
    fn now_ticks(&self) -> TimeTicks {
        match self.0.lock() {
            Ok(now) => *now,
            Err(poisoned) => *poisoned.into_inner(),
        }
    }
}

/// `VideoFramePoolTest`: a pool with a test clock. The clock starts at 1234
/// seconds, so that no time is empty.
struct Fixture {
    clock: Arc<Mutex<TimeTicks>>,
    pool: VideoFramePool,
}

impl Fixture {
    fn new() -> Self {
        let clock = Arc::new(Mutex::new(
            TimeTicks::default() + TimeDelta::from_secs(1234),
        ));
        let mut pool = VideoFramePool::new();
        pool.set_tick_clock_for_testing(Arc::new(TestTickClock(Arc::clone(&clock))));
        Self { clock, pool }
    }

    fn advance(&self, delta: TimeDelta) {
        if let Ok(mut now) = self.clock.lock() {
            *now = *now + delta;
        }
    }

    fn create_frame(
        &mut self,
        format: VideoPixelFormat,
        coded_size: Size,
        timestamp_ms: i64,
    ) -> Rc<VideoFrame> {
        let visible_rect = Rect::from_size(coded_size);
        let natural_size = coded_size;
        let frame = self
            .pool
            .create_frame(
                format,
                &coded_size,
                &visible_rect,
                &natural_size,
                TimeDelta::from_millis(timestamp_ms),
            )
            .expect("the frame is created");
        assert_eq!(format, frame.format());
        assert_eq!(TimeDelta::from_millis(timestamp_ms), frame.timestamp());
        if format == VideoPixelFormat::Argb {
            assert_eq!(coded_size, *frame.coded_size());
        } else {
            let adjusted = Size::new(
                coded_size.width().wrapping_add(1) & !1,
                coded_size.height().wrapping_add(1) & !1,
            );
            assert_eq!(adjusted, *frame.coded_size());
        }
        assert_eq!(visible_rect, *frame.visible_rect());
        assert_eq!(natural_size, *frame.natural_size());
        frame
    }

    fn check_pool_size(&mut self, size: usize) {
        assert_eq!(size, self.pool.get_pool_size_for_testing());
    }
}

/// The parameters of `VideoFramePoolTest`: `Combine(formats, sizes)`.
fn parameters() -> Vec<(VideoPixelFormat, Size)> {
    let formats = [
        VideoPixelFormat::I420,
        VideoPixelFormat::Nv12,
        VideoPixelFormat::Argb,
    ];
    let sizes = [
        Size::new(320, 240),
        Size::new(321, 240),
        Size::new(320, 241),
        Size::new(321, 241),
    ];
    formats
        .iter()
        .flat_map(|&format| sizes.iter().map(move |&size| (format, size)))
        .collect()
}

#[test]
fn frame_initialized_and_zeroed() {
    for (format, size) in parameters() {
        let mut fixture = Fixture::new();
        let frame = fixture.create_frame(format, size, 10);
        // The frame is initialized with zeros.
        for plane in 0..VideoFrame::num_planes(frame.format()) {
            assert_eq!(
                frame.data(plane).and_then(|data| data.first().copied()),
                Some(0),
                "{format:?} {size:?} plane {plane}"
            );
        }
    }
}

#[test]
fn frame_reuse() {
    for (format, size) in parameters() {
        let mut fixture = Fixture::new();
        let frame = fixture.create_frame(format, size, 10);
        let old_y_data = frame.data(0).map(<[u8]>::as_ptr);
        // Dropping the frame returns it to the pool.
        drop(frame);
        // The next frame from the pool uses the same memory.
        let new_frame = fixture.create_frame(format, size, 20);
        assert_eq!(old_y_data, new_frame.data(0).map(<[u8]>::as_ptr));
    }
}

#[test]
fn simple_format_change() {
    let mut fixture = Fixture::new();
    let frame_a = fixture.create_frame(VideoPixelFormat::I420, Size::new(320, 240), 10);
    let frame_b = fixture.create_frame(VideoPixelFormat::I420, Size::new(320, 240), 10);
    // Dropping the frames returns them to the pool.
    drop(frame_a);
    drop(frame_b);
    // Both frames are in the pool.
    fixture.check_pool_size(2);
    // A frame with another format drains the pool.
    let _new_frame = fixture.create_frame(VideoPixelFormat::I420A, Size::new(320, 240), 10);
    fixture.check_pool_size(0);
}

#[test]
fn frame_valid_after_pool_destruction() {
    let mut fixture = Fixture::new();
    let frame = fixture.create_frame(VideoPixelFormat::I420, Size::new(320, 240), 10);

    // Destroy the pool.
    drop(fixture);

    // The frame keeps its memory after the pool is gone. The C++ test writes
    // to the Y plane here; writes through a wrapping frame are not supported
    // by media-base-s7 (`writable_span` panics), so this reads the plane
    // instead. The frame was zero initialized.
    let y = frame.data(0).expect("the Y plane has data");
    assert!(!y.is_empty());
    assert!(y.iter().all(|&byte| byte == 0));
}

#[test]
fn stale_frames_are_expired() {
    let mut fixture = Fixture::new();
    let mut frame_1 = Some(fixture.create_frame(VideoPixelFormat::I420, Size::new(320, 240), 10));
    let mut frame_2 = Some(fixture.create_frame(VideoPixelFormat::I420, Size::new(320, 240), 10));
    assert!(frame_1.as_ref().map(Rc::as_ptr) != frame_2.as_ref().map(Rc::as_ptr));
    fixture.check_pool_size(0);

    // Drop a frame and check that its resources are still available for reuse.
    frame_1 = None;
    fixture.check_pool_size(1);

    // Advance the clock far enough to hit the stale timer. Only frame_1 has its
    // resources released.
    fixture.advance(TimeDelta::from_minutes(1));
    frame_2 = None;
    fixture.check_pool_size(1);
    drop((frame_1, frame_2));
}
