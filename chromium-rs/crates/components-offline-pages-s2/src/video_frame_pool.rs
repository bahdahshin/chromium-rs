// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/viz/service/frame_sinks/video_capture/video_frame_pool.h` and `.cc`.
//!
//! [`VideoFramePool`] is the interface. The pool's own logic is the capacity and
//! the utilization, which are the default methods of the trait.

use std::rc::Rc;

use chromium_mojom::media::capture::mojom::video_capture_buffer::VideoBufferHandle;
use media_base_s4::video_types::VideoPixelFormat;
use media_base_s7::video_frame::VideoFrame;
use ui_gfx_s1::geometry::size::Size;

/// `viz::VideoFramePool`. The pool holds at most `capacity` frames, but they can
/// be of any byte size.
pub trait VideoFramePool {
    /// `capacity()`: the maximum number of pooled VideoFrames. Implementations
    /// store the value that [`checked_capacity`] returns.
    fn capacity(&self) -> usize;

    /// `ReserveVideoFrame(format, size)`: reserves a buffer from the pool and
    /// creates a VideoFrame backed by it. When the last reference to the frame
    /// goes away, the reservation is released. Returns `None` if the pool is fully
    /// utilized or if the frame could not be created for another reason.
    fn reserve_video_frame(
        &mut self,
        format: VideoPixelFormat,
        size: Size,
    ) -> Option<Rc<VideoFrame>>;

    /// `CloneHandleForDelivery(frame)`: a handle to the backing of `frame`. The
    /// caller must keep the frame alive until the downstream consumers are done.
    fn clone_handle_for_delivery(&self, frame: &VideoFrame) -> VideoBufferHandle;

    /// `GetNumberOfReservedFrames()`: the number of frames that the caller of
    /// `reserve_video_frame` still owns.
    fn get_number_of_reserved_frames(&self) -> usize;

    /// `InvalidateBuffers()`.
    fn invalidate_buffers(&mut self);

    /// `GetUtilization()`: the reserved frames divided by the capacity.
    fn get_utilization(&self) -> f32 {
        self.get_number_of_reserved_frames() as f32 / self.capacity() as f32
    }
}

/// The capacity that `VideoFramePool(int capacity)` stores: `max(0, capacity)`.
///
/// # Panics
///
/// Panics if the result is zero, as `CHECK_GT(capacity_, 0u)` does.
pub fn checked_capacity(capacity: i32) -> usize {
    let capacity = usize::try_from(capacity.max(0)).unwrap_or(0);
    assert!(capacity > 0, "VideoFramePool needs a capacity above zero");
    capacity
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pool with no frame storage, for the tests of the default methods.
    struct FakePool {
        capacity: usize,
        reserved: usize,
    }

    impl VideoFramePool for FakePool {
        fn capacity(&self) -> usize {
            self.capacity
        }

        fn reserve_video_frame(
            &mut self,
            _format: VideoPixelFormat,
            _size: Size,
        ) -> Option<Rc<VideoFrame>> {
            None
        }

        fn clone_handle_for_delivery(&self, _frame: &VideoFrame) -> VideoBufferHandle {
            panic!("the fake pool has no frames")
        }

        fn get_number_of_reserved_frames(&self) -> usize {
            self.reserved
        }

        fn invalidate_buffers(&mut self) {
            self.reserved = 0;
        }
    }

    #[test]
    fn capacity_is_clamped_at_zero_and_must_be_positive() {
        assert_eq!(3, checked_capacity(3));
        assert_eq!(1, checked_capacity(1));
    }

    #[test]
    #[should_panic]
    fn zero_capacity_is_a_check_failure() {
        checked_capacity(0);
    }

    #[test]
    #[should_panic]
    fn negative_capacity_is_a_check_failure() {
        checked_capacity(-4);
    }

    #[test]
    fn utilization_is_reserved_over_capacity() {
        let mut pool = FakePool {
            capacity: 4,
            reserved: 1,
        };
        assert!((pool.get_utilization() - 0.25).abs() < f32::EPSILON);
        pool.reserved = 4;
        assert!((pool.get_utilization() - 1.0).abs() < f32::EPSILON);
        pool.invalidate_buffers();
        assert_eq!(0.0, pool.get_utilization());
        assert!(pool
            .reserve_video_frame(VideoPixelFormat::Unknown, Size::default())
            .is_none());
    }
}
