// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/client/common/frame_consumer_wrapper.h` and `.cc`.
//!
//! `FrameConsumerWrapper` is a `VideoRenderer` for the client, which hands
//! frames to a `FrameConsumer`. The trait `VideoRenderer` of `remoting-protocol-s2`
//! returns a `&mut` for `get_video_stub()` and `get_frame_stats_consumer()`,
//! and the C++ returns `nullptr` there. A trait method cannot return null, so
//! this type has the methods as inherent functions that return `Option`, and
//! does not implement the trait. See the crate documentation.

use std::cell::RefCell;
use std::rc::Weak;

use remoting_protocol_s1::frame_consumer::FrameConsumer;
use remoting_protocol_s2::frame_stats::FrameStatsConsumer;

/// `FrameConsumerWrapper`: gives a `FrameConsumer` to the video renderer
/// interface. The consumer is borrowed, so it must outlive the wrapper, as in
/// the C++ where the wrapper holds a raw pointer.
pub struct FrameConsumerWrapper<'a, C: FrameConsumer> {
    consumer: &'a mut C,
}

impl<'a, C: FrameConsumer> FrameConsumerWrapper<'a, C> {
    /// `FrameConsumerWrapper(consumer)`. A reference cannot be null, so the
    /// C++ `CHECK(consumer_)` is always true here.
    pub fn new(consumer: &'a mut C) -> Self {
        Self { consumer }
    }

    /// `VideoRenderer::Initialize()`. It is not called for WebRTC, so the C++
    /// hits `NOTREACHED()`.
    ///
    /// # Panics
    ///
    /// Always, as `NOTREACHED()` does.
    pub fn initialize<Ctx: ?Sized>(
        &mut self,
        _client_context: &Ctx,
        _stats_consumer: Weak<RefCell<dyn FrameStatsConsumer>>,
    ) -> bool {
        panic!("FrameConsumerWrapper::Initialize() is not called for WebRTC");
    }

    /// `VideoRenderer::GetVideoStub()`: always `nullptr` in C++. `V` is the
    /// `VideoStub` type, which is not ported.
    pub fn get_video_stub<V>(&mut self) -> Option<&mut V> {
        None
    }

    /// `VideoRenderer::GetFrameConsumer()`.
    pub fn get_frame_consumer(&mut self) -> &mut C {
        self.consumer
    }

    /// `VideoRenderer::GetFrameStatsConsumer()`: always `nullptr` in C++.
    pub fn get_frame_stats_consumer(&mut self) -> Option<&mut dyn FrameStatsConsumer> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use remoting_protocol_s1::frame_consumer::PixelFormat;
    use remoting_protocol_s2::frame_stats::FrameStats;
    use std::rc::Rc;

    /// A consumer that counts the frames it is asked to draw.
    #[derive(Default)]
    struct CountingConsumer {
        allocated: usize,
    }

    impl FrameConsumer for CountingConsumer {
        type Frame = (i32, i32);

        fn allocate_frame(&mut self, size: (i32, i32)) -> (i32, i32) {
            self.allocated += 1;
            size
        }

        fn draw_frame(&mut self, _frame: (i32, i32), done: Box<dyn FnOnce()>) {
            done();
        }

        fn get_pixel_format(&mut self) -> PixelFormat {
            PixelFormat::Rgba
        }
    }

    #[test]
    fn get_frame_consumer_returns_the_consumer() {
        let mut consumer = CountingConsumer::default();
        let mut wrapper = FrameConsumerWrapper::new(&mut consumer);
        let frame_consumer = wrapper.get_frame_consumer();
        let frame = frame_consumer.allocate_frame((2, 3));
        assert_eq!(frame, (2, 3));
        assert_eq!(frame_consumer.get_pixel_format(), PixelFormat::Rgba);
        assert_eq!(consumer.allocated, 1);
    }

    #[test]
    fn get_video_stub_is_null() {
        let mut consumer = CountingConsumer::default();
        let mut wrapper = FrameConsumerWrapper::new(&mut consumer);
        assert!(wrapper.get_video_stub::<()>().is_none());
    }

    #[test]
    fn get_frame_stats_consumer_is_null() {
        let mut consumer = CountingConsumer::default();
        let mut wrapper = FrameConsumerWrapper::new(&mut consumer);
        assert!(wrapper.get_frame_stats_consumer().is_none());
    }

    /// A stats consumer that counts the frames.
    #[derive(Default)]
    struct StatsConsumer {
        frames: usize,
    }

    impl FrameStatsConsumer for StatsConsumer {
        fn on_video_frame_stats(&mut self, _stats: &FrameStats) {
            self.frames += 1;
        }
    }

    #[test]
    #[should_panic(expected = "not called for WebRTC")]
    fn initialize_is_not_reached() {
        let mut consumer = CountingConsumer::default();
        let mut wrapper = FrameConsumerWrapper::new(&mut consumer);
        let stats_consumer: Rc<RefCell<dyn FrameStatsConsumer>> =
            Rc::new(RefCell::new(StatsConsumer::default()));
        wrapper.initialize(&(), Rc::downgrade(&stats_consumer));
    }
}
