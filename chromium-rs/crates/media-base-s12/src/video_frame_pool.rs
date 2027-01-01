// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/video_frame_pool.h`: a pool that reuses the memory of
//! video frames.
//!
//! When a frame that the pool handed out is dropped, the C++ pool takes its
//! memory back at once. In Rust the destruction observer of a `VideoFrame` must
//! be `Send`, and a `VideoFrame` is not, so the observer only records which
//! frame was released, and when. The pool takes the frames back in
//! [`VideoFramePool::create_frame`] and [`VideoFramePool::get_pool_size_for_testing`],
//! before it reads the pool, and in the order of the releases. The pool's
//! state is the same as with the C++ code at each of those calls.
//!
//! The tick clock is read when a frame is released, as in the C++ code. It
//! must be `Send` and `Sync`, because the observer reads it.

use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use chromium_base::time::{TimeDelta, TimeTicks};
use media_base_s4::video_types::VideoPixelFormat;
use media_base_s7::video_frame::VideoFrame;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s2::geometry::rect::Rect;

/// A frame that is not used for this long is dropped by the pool:
/// `kStaleFrameLimit`.
const STALE_FRAME_LIMIT: TimeDelta = TimeDelta::from_secs(10);

/// `base::TickClock`: the monotonic clock of the pool. It is read from the
/// thread that drops a frame, so it is `Send` and `Sync`.
pub trait TickClock: Send + Sync {
    /// The current time.
    fn now_ticks(&self) -> TimeTicks;
}

/// `base::DefaultTickClock`: the monotonic clock of the process.
#[derive(Debug, Clone, Copy, Default)]
pub struct DefaultTickClock;

impl TickClock for DefaultTickClock {
    fn now_ticks(&self) -> TimeTicks {
        static START: OnceLock<Instant> = OnceLock::new();
        let start = START.get_or_init(Instant::now);
        let elapsed = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
        TimeTicks::default() + TimeDelta::from_micros(elapsed)
    }
}

/// The releases of the frames, which the destruction observers write to and
/// the pool reads. It is shared by `Arc`, as the C++ `PoolImpl` is shared by
/// `scoped_refptr`.
struct ReleaseQueue {
    clock: Mutex<Arc<dyn TickClock>>,
    /// The ids of the released frames, and the time of each release.
    released: Mutex<VecDeque<(u64, TimeTicks)>>,
}

/// A frame in the free list, with the time it was last used.
struct FrameEntry {
    last_use_time: TimeTicks,
    frame: Rc<VideoFrame>,
}

/// `VideoFramePool::PoolImpl`: the free list and the frames in use.
struct PoolImpl {
    is_shutdown: bool,
    /// The free frames, in LRU order: the front is the least recently used.
    frames: VecDeque<FrameEntry>,
    /// The frames that are handed out, by id, until they are released.
    in_use: HashMap<u64, Rc<VideoFrame>>,
    next_id: u64,
}

/// `media::VideoFramePool`.
pub struct VideoFramePool {
    state: PoolImpl,
    queue: Arc<ReleaseQueue>,
}

impl Default for VideoFramePool {
    fn default() -> Self {
        Self::new()
    }
}

impl VideoFramePool {
    /// Constructs an empty pool, which reads the default tick clock.
    pub fn new() -> Self {
        Self {
            state: PoolImpl {
                is_shutdown: false,
                frames: VecDeque::new(),
                in_use: HashMap::new(),
                next_id: 0,
            },
            queue: Arc::new(ReleaseQueue {
                clock: Mutex::new(Arc::new(DefaultTickClock)),
                released: Mutex::new(VecDeque::new()),
            }),
        }
    }

    /// Returns a frame from the pool that matches the parameters, or creates a
    /// new one if there is none. The pool is drained if no frame matches. A new
    /// frame is zero initialized; a reused frame is not.
    ///
    /// Returns `None` if the frame cannot be created, for example because the
    /// arguments are not valid.
    pub fn create_frame(
        &mut self,
        format: VideoPixelFormat,
        coded_size: &Size,
        visible_rect: &Rect,
        natural_size: &Size,
        timestamp: TimeDelta,
    ) -> Option<Rc<VideoFrame>> {
        self.drain_releases();
        self.state.create_frame(
            &self.queue,
            format,
            coded_size,
            visible_rect,
            natural_size,
            timestamp,
        )
    }

    /// `VideoFramePool::GetPoolSizeForTesting`: the number of free frames.
    pub fn get_pool_size_for_testing(&mut self) -> usize {
        self.drain_releases();
        self.state.frames.len()
    }

    /// `VideoFramePool::SetTickClockForTesting`: the clock that stamps the
    /// releases of the frames.
    pub fn set_tick_clock_for_testing(&mut self, tick_clock: Arc<dyn TickClock>) {
        if let Ok(mut clock) = self.queue.clock.lock() {
            *clock = tick_clock;
        }
    }

    /// Takes back the frames that were released since the last call, in the
    /// order of the releases.
    fn drain_releases(&mut self) {
        let released = match self.queue.released.lock() {
            Ok(mut guard) => std::mem::take(&mut *guard),
            Err(_) => VecDeque::new(),
        };
        for (id, now) in released {
            let Some(frame) = self.state.in_use.remove(&id) else {
                continue;
            };
            self.state.frame_released(frame, now);
        }
    }
}

impl Drop for VideoFramePool {
    /// `VideoFramePool::~VideoFramePool`: shuts the pool down. Frames that are
    /// released later are not put back in the pool.
    fn drop(&mut self) {
        self.state.shutdown();
    }
}

impl PoolImpl {
    /// `PoolImpl::CreateFrame`.
    fn create_frame(
        &mut self,
        queue: &Arc<ReleaseQueue>,
        format: VideoPixelFormat,
        coded_size: &Size,
        visible_rect: &Rect,
        natural_size: &Size,
        timestamp: TimeDelta,
    ) -> Option<Rc<VideoFrame>> {
        debug_assert!(!self.is_shutdown);
        let mut frame: Option<Rc<VideoFrame>> = None;
        while let Some(entry) = self.frames.pop_back() {
            let mut pool_frame = entry.frame;
            if pool_frame.is_same_allocation(format, coded_size, visible_rect, natural_size) {
                // The frame is only in the pool, so it can be changed.
                if let Some(unique) = Rc::get_mut(&mut pool_frame) {
                    unique.set_timestamp(timestamp);
                    unique.clear_metadata();
                    frame = Some(pool_frame);
                    break;
                }
            }
        }
        let frame = match frame {
            Some(frame) => frame,
            None => VideoFrame::create_zero_initialized_frame(
                format,
                coded_size,
                visible_rect,
                natural_size,
                timestamp,
            )?,
        };

        // The frame handed out is a wrapper: its release is seen by the
        // observer, which records the id of the frame in the queue.
        let pixel_format = frame.format();
        let wrapped_visible = *frame.visible_rect();
        let wrapped_natural = *frame.natural_size();
        let wrapped = VideoFrame::wrap_video_frame(
            Rc::clone(&frame),
            pixel_format,
            &wrapped_visible,
            &wrapped_natural,
        )?;

        let id = self.next_id;
        self.next_id += 1;
        self.in_use.insert(id, frame);
        let observer = ReleaseObserver {
            queue: Arc::clone(queue),
            id,
        };
        wrapped.add_destruction_observer(Box::new(move || observer.record()));
        Some(wrapped)
    }

    /// `PoolImpl::FrameReleased`: puts `frame` back in the free list at `now`,
    /// and drops the stale frames at the front.
    fn frame_released(&mut self, frame: Rc<VideoFrame>, now: TimeTicks) {
        if self.is_shutdown {
            return;
        }
        self.frames.push_back(FrameEntry {
            last_use_time: now,
            frame,
        });
        // The last frame is never stale, since it was just added.
        let mut stale_index = 0;
        while self
            .frames
            .get(stale_index)
            .is_some_and(|entry| now - entry.last_use_time > STALE_FRAME_LIMIT)
        {
            stale_index += 1;
        }
        if stale_index > 0 {
            self.frames.drain(..stale_index);
        }
    }

    /// `PoolImpl::Shutdown`: releases the free frames. Frames that come back
    /// are not put in the pool.
    fn shutdown(&mut self) {
        self.is_shutdown = true;
        self.frames.clear();
        self.in_use.clear();
    }
}

/// The destruction observer of one frame.
struct ReleaseObserver {
    queue: Arc<ReleaseQueue>,
    id: u64,
}

impl ReleaseObserver {
    /// Records that frame `id` was released, at the time of the clock.
    fn record(self) {
        let now = match self.queue.clock.lock() {
            Ok(clock) => clock.now_ticks(),
            Err(_) => return,
        };
        if let Ok(mut released) = self.queue.released.lock() {
            released.push_back((self.id, now));
        }
    }
}

#[cfg(test)]
#[path = "video_frame_pool_tests.rs"]
mod tests;
