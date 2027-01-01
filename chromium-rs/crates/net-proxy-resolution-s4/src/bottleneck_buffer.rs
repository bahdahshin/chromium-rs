// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/bottleneck_buffer.{h,cc}`.
//!
//! An intermediate per-socket buffer that models the one-way latency of a
//! link for one stream direction. Each pushed chunk becomes ready to pull
//! once its latency has elapsed on the clock of the [`TaskQueue`] that the
//! buffer was created with. Timers and callbacks are tasks of that queue.
//!
//! The C++ class uses the task runner of the current sequence. Here the
//! queue is given to [`BottleneckBuffer::new`]. The buffer is `!Send`, since
//! it is used on one queue only, as the C++ class requires.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use net_base_s2::net_error_list::{Error, ERR_MSG_TOO_BIG};

/// Whether the consumer treats the byte flow as a stream or as datagrams.
/// The same mode applies to both directions of a push or pull.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Byte stream (e.g. TCP). Message boundaries do not matter.
    /// `push` accepts as many bytes as fit. `pull` drains ready chunks
    /// across chunk boundaries until `dest` is full or none is ready.
    Stream,
    /// Datagram (e.g. UDP). A message is never split. `push` accepts the
    /// whole data or nothing. `pull` delivers exactly one chunk, or returns
    /// `ERR_MSG_TOO_BIG` and consumes nothing if the chunk does not fit.
    Datagram,
}

/// `BottleneckBuffer::BdpCapacity`: 2 times the bandwidth-delay product,
/// with the minimum of [`BottleneckBuffer::MIN_CAPACITY`]. Returns
/// [`BottleneckBuffer::DEFAULT_CAPACITY`] when the throughput is 0 or the
/// latency is not positive.
pub fn bdp_capacity(throughput_bytes_per_sec: u64, one_way_latency: TimeDelta) -> usize {
    if throughput_bytes_per_sec == 0 || one_way_latency <= TimeDelta::ZERO {
        return BottleneckBuffer::DEFAULT_CAPACITY;
    }
    // BDP = throughput x RTT, and RTT = 2 x one-way latency. The float to
    // integer `as` cast saturates, as `saturated_cast<size_t>` does.
    let bdp = throughput_bytes_per_sec as f64 * 2.0 * one_way_latency.in_secs_f64();
    let capacity = (2.0 * bdp) as usize;
    capacity.max(BottleneckBuffer::MIN_CAPACITY)
}

/// A chunk of buffered bytes, with the time it becomes ready.
struct Chunk {
    data: Vec<u8>,
    /// Offset into `data` for a partially consumed chunk.
    offset: usize,
    /// Earliest time this chunk can be pulled.
    time_available: TimeTicks,
}

impl Chunk {
    /// `Chunk(data, time_available)`.
    fn new(data: Vec<u8>, time_available: TimeTicks) -> Self {
        Self {
            data,
            offset: 0,
            time_available,
        }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.offset)
    }
}

struct State {
    /// The thread that the buffer was made on, which the checks compare with.
    owner: std::thread::ThreadId,
    queue: TaskQueue,
    self_weak: Weak<RefCell<State>>,
    one_way_latency: TimeDelta,
    capacity: usize,
    chunks: VecDeque<Chunk>,
    buffered_bytes: usize,
    /// The installed callbacks. Until `set_callbacks` runs, no signal is
    /// dispatched.
    data_ready_cb: Option<Rc<dyn Fn()>>,
    space_available_cb: Option<Rc<dyn Fn()>>,
    /// Incremented by `reset`, which invalidates posted dispatch tasks.
    callback_generation: u64,
    /// The pending drain timer, if any.
    drain_timer: Option<TaskId>,
}

impl State {
    fn now(&self) -> TimeTicks {
        self.queue.now_ticks()
    }

    fn has_ready_data(&self) -> bool {
        self.chunks
            .front()
            .is_some_and(|front| self.now() >= front.time_available)
    }

    fn is_full(&self) -> bool {
        self.buffered_bytes >= self.capacity
    }

    fn is_drain_timer_running(&self) -> bool {
        self.drain_timer.is_some_and(|id| self.queue.is_pending(id))
    }

    fn stop_drain_timer(&mut self) {
        if let Some(id) = self.drain_timer.take() {
            self.queue.cancel(id);
        }
    }

    /// `ScheduleDrainTimer`: does nothing if there is no data or the timer
    /// is running. Otherwise waits for the latency of the front chunk, or
    /// posts a zero-delay timer if that chunk is already ready.
    fn schedule_drain_timer(&mut self) {
        if self.chunks.is_empty() || self.is_drain_timer_running() {
            return;
        }
        let now = self.now();
        let wait = match self.chunks.front() {
            Some(front) if now < front.time_available => front.time_available - now,
            _ => TimeDelta::ZERO,
        };
        let weak = self.self_weak.clone();
        let id = self.queue.post_delayed(wait, move || {
            if let Some(state) = weak.upgrade() {
                on_drain_timer(&state);
            }
        });
        self.drain_timer = Some(id);
    }

    fn post_data_ready(&self) {
        let weak = self.self_weak.clone();
        let generation = self.callback_generation;
        self.queue.post(move || {
            if let Some(state) = weak.upgrade() {
                dispatch_data_ready(&state, generation);
            }
        });
    }

    fn post_space_available(&self) {
        let weak = self.self_weak.clone();
        let generation = self.callback_generation;
        self.queue.post(move || {
            if let Some(state) = weak.upgrade() {
                dispatch_space_available(&state, generation);
            }
        });
    }
}

/// `OnDrainTimer`: posts the data-ready signal if data is ready, and
/// re-arms the timer if the next chunk is not yet ready.
fn on_drain_timer(state: &Rc<RefCell<State>>) {
    let (ready, rearm) = {
        let st = state.borrow();
        let ready = st.has_ready_data();
        (ready, !st.chunks.is_empty() && !ready)
    };
    if ready {
        state.borrow().post_data_ready();
    }
    if rearm {
        state.borrow_mut().schedule_drain_timer();
    }
}

/// `DispatchDataReady`: runs the callback unless a `reset` came after the
/// task was posted. The callback runs without a borrow of the state.
fn dispatch_data_ready(state: &Rc<RefCell<State>>, generation: u64) {
    let callback = {
        let st = state.borrow();
        if generation != st.callback_generation {
            return;
        }
        st.data_ready_cb.clone()
    };
    if let Some(callback) = callback {
        callback();
    }
}

/// `DispatchSpaceAvailable`: as `dispatch_data_ready`, for the other signal.
fn dispatch_space_available(state: &Rc<RefCell<State>>, generation: u64) {
    let callback = {
        let st = state.borrow();
        if generation != st.callback_generation {
            return;
        }
        st.space_available_cb.clone()
    };
    if let Some(callback) = callback {
        callback();
    }
}

/// Converts a count to `int`. A count above `i32::MAX` is clamped, since
/// the count of a push or pull is never negative.
fn to_i32(count: usize) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}

/// `net::BottleneckBuffer`.
pub struct BottleneckBuffer {
    inner: Rc<RefCell<State>>,
}

impl BottleneckBuffer {
    /// Minimum buffer capacity.
    pub const MIN_CAPACITY: usize = 16 * 1024;
    /// Capacity when the bandwidth-delay product is not known.
    pub const DEFAULT_CAPACITY: usize = 2 * 1024 * 1024;

    /// `BottleneckBuffer(one_way_latency, capacity)`. `one_way_latency` must
    /// not be negative and `capacity` must be greater than zero. The timers
    /// and callbacks run on `queue`.
    ///
    /// # Panics
    ///
    /// Panics if `capacity` is 0 or `one_way_latency` is negative.
    pub fn new(queue: &TaskQueue, one_way_latency: TimeDelta, capacity: usize) -> Self {
        assert!(capacity > 0, "BottleneckBuffer capacity must be positive");
        assert!(
            one_way_latency >= TimeDelta::ZERO,
            "BottleneckBuffer latency must not be negative"
        );
        let inner = Rc::new_cyclic(|weak| {
            RefCell::new(State {
                owner: std::thread::current().id(),
                queue: queue.clone(),
                self_weak: weak.clone(),
                one_way_latency,
                capacity,
                chunks: VecDeque::new(),
                buffered_bytes: 0,
                data_ready_cb: None,
                space_available_cb: None,
                callback_generation: 0,
                drain_timer: None,
            })
        });
        Self { inner }
    }

    /// `BottleneckBuffer(one_way_latency)`, with [`Self::DEFAULT_CAPACITY`].
    pub fn with_default_capacity(queue: &TaskQueue, one_way_latency: TimeDelta) -> Self {
        Self::new(queue, one_way_latency, Self::DEFAULT_CAPACITY)
    }

    /// `CheckValidSequence`: the buffer is used on the thread that made it. The
    /// check stays on in release builds, as in the C++.
    ///
    /// # Panics
    ///
    /// Panics on another thread.
    fn check_valid_sequence(&self) {
        assert_eq!(
            self.inner.borrow().owner,
            std::thread::current().id(),
            "BottleneckBuffer used on another thread"
        );
    }

    /// `Push`. Returns the number of bytes accepted (0 or more), or a
    /// negative error. In datagram mode, `ERR_MSG_TOO_BIG` is returned when
    /// `data` is larger than the whole capacity. A datagram that does not fit
    /// right now is not accepted, and 0 is returned.
    pub fn push(&self, data: &[u8], mode: Mode) -> Error {
        self.check_valid_sequence();
        let mut st = self.inner.borrow_mut();
        if data.is_empty() {
            return 0;
        }
        let space = st.capacity.saturating_sub(st.buffered_bytes);
        if mode == Mode::Datagram {
            if data.len() > st.capacity {
                return ERR_MSG_TOO_BIG;
            }
            if data.len() > space {
                return 0;
            }
        }
        if space == 0 {
            return 0;
        }
        let to_copy = space.min(data.len());
        let now = st.now();
        let available_at = if st.one_way_latency > TimeDelta::ZERO {
            now + st.one_way_latency
        } else {
            now
        };
        let chunk_data = data.get(..to_copy).unwrap_or_default().to_vec();
        st.chunks.push_back(Chunk::new(chunk_data, available_at));
        st.buffered_bytes += to_copy;
        // Does nothing if the timer is already pending.
        st.schedule_drain_timer();
        to_i32(to_copy)
    }

    /// `Pull`. Copies ready data into `dest` and returns the number of bytes
    /// copied (0 or more), or a negative error. In datagram mode,
    /// `ERR_MSG_TOO_BIG` is returned when the ready front chunk is larger
    /// than `dest`, and nothing is consumed.
    pub fn pull(&self, dest: &mut [u8], mode: Mode) -> Error {
        self.check_valid_sequence();
        let mut guard = self.inner.borrow_mut();
        let st = &mut *guard;
        if st.chunks.is_empty() || dest.is_empty() {
            return 0;
        }
        let now = st.now();
        if mode == Mode::Datagram {
            if let Some(front) = st.chunks.front() {
                if now >= front.time_available && front.remaining() > dest.len() {
                    return ERR_MSG_TOO_BIG;
                }
            }
        }
        let was_full = st.is_full();
        let dest_size = dest.len();
        let mut total_pulled = 0usize;
        while total_pulled < dest_size {
            let Some(front) = st.chunks.front_mut() else {
                break;
            };
            if now < front.time_available {
                break;
            }
            let want = dest_size - total_pulled;
            let can_copy = want.min(front.remaining());
            let src_start = front.offset;
            if let (Some(out), Some(src)) = (
                dest.get_mut(total_pulled..total_pulled + can_copy),
                front.data.get(src_start..src_start + can_copy),
            ) {
                out.copy_from_slice(src);
            }
            front.offset += can_copy;
            total_pulled += can_copy;
            st.buffered_bytes = st.buffered_bytes.saturating_sub(can_copy);
            if front.remaining() == 0 {
                st.chunks.pop_front();
            }
            if mode == Mode::Datagram {
                break;
            }
        }
        if was_full && !st.is_full() {
            st.post_space_available();
        }
        // Re-arms for any remaining chunks. Does nothing if the buffer is
        // empty or the timer is pending.
        st.schedule_drain_timer();
        to_i32(total_pulled)
    }

    /// `buffered_bytes()`: bytes held, including chunks that are not ready.
    pub fn buffered_bytes(&self) -> usize {
        self.inner.borrow().buffered_bytes
    }

    /// `empty()`: true if no data is held.
    pub fn is_empty(&self) -> bool {
        self.inner.borrow().buffered_bytes == 0
    }

    /// `full()`: true if no more data can be accepted.
    pub fn is_full(&self) -> bool {
        self.inner.borrow().is_full()
    }

    /// `free_space()`: the bytes that can still be accepted.
    pub fn free_space(&self) -> usize {
        let st = self.inner.borrow();
        st.capacity.saturating_sub(st.buffered_bytes)
    }

    /// `capacity()`.
    pub fn capacity(&self) -> usize {
        self.inner.borrow().capacity
    }

    /// `has_ready_data()`: true if the front chunk has waited its latency.
    pub fn has_ready_data(&self) -> bool {
        self.inner.borrow().has_ready_data()
    }

    /// `GetReadyBytesAtFront(max_bytes)`: how many bytes of the front chunk
    /// can be pulled now, at most `max_bytes`. 0 if the chunk is not ready.
    pub fn get_ready_bytes_at_front(&self, max_bytes: usize) -> usize {
        let st = self.inner.borrow();
        if st.chunks.is_empty() || max_bytes == 0 {
            return 0;
        }
        match st.chunks.front() {
            Some(front) if st.now() >= front.time_available => max_bytes.min(front.remaining()),
            _ => 0,
        }
    }

    /// `SetCallbacks`. Replaces both callbacks. Each signal runs in a posted
    /// task, never inside a method of this buffer. If data is already ready,
    /// `data_ready` is posted at once. `space_available` is not posted at
    /// registration. Pass `|| {}` to ignore a signal.
    pub fn set_callbacks(
        &self,
        data_ready: impl Fn() + 'static,
        space_available: impl Fn() + 'static,
    ) {
        self.check_valid_sequence();
        let mut st = self.inner.borrow_mut();
        st.data_ready_cb = Some(Rc::new(data_ready));
        st.space_available_cb = Some(Rc::new(space_available));
        if st.has_ready_data() {
            st.post_data_ready();
        }
    }

    /// `Reset()`: discards the data and stops the drain timer. Callbacks
    /// stay installed, and a posted signal that has not run is dropped.
    /// `space_available` does not run for the data that is discarded.
    pub fn reset(&self) {
        self.check_valid_sequence();
        let mut st = self.inner.borrow_mut();
        st.chunks.clear();
        st.buffered_bytes = 0;
        st.stop_drain_timer();
        st.callback_generation += 1;
    }
}

impl Drop for BottleneckBuffer {
    fn drop(&mut self) {
        // Stops the drain timer, as the drain timer member does in C++.
        self.inner.borrow_mut().stop_drain_timer();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    const ONE_WAY_LATENCY: TimeDelta = TimeDelta::from_millis(100);

    fn make_bytes(n: usize, fill: u8) -> Vec<u8> {
        vec![fill; n]
    }

    fn counter() -> Rc<Cell<i32>> {
        Rc::new(Cell::new(0))
    }

    fn noop() {}

    // --- BdpCapacity ---

    #[test]
    fn bdp_capacity_falls_back_for_unlimited() {
        // 0 means no throughput information.
        assert_eq!(
            bdp_capacity(0, ONE_WAY_LATENCY),
            BottleneckBuffer::DEFAULT_CAPACITY
        );
        // Zero latency also falls back.
        assert_eq!(
            bdp_capacity(1000, TimeDelta::ZERO),
            BottleneckBuffer::DEFAULT_CAPACITY
        );
    }

    #[test]
    fn bdp_capacity_scales_with_bandwidth_delay_product() {
        // 100 KB/s x 200 ms RTT = 20 KB BDP; doubled to 40 KB.
        let cap = bdp_capacity(100 * 1024, ONE_WAY_LATENCY);
        assert_eq!(cap, 40 * 1024);
    }

    #[test]
    fn bdp_capacity_clamps_to_min_capacity() {
        // A tiny BDP is clamped to the minimum capacity.
        let cap = bdp_capacity(10, TimeDelta::from_millis(1));
        assert_eq!(cap, BottleneckBuffer::MIN_CAPACITY);
    }

    // --- Push / Pull ---

    #[test]
    fn push_accepts_bytes_up_to_capacity() {
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::new(&queue, ONE_WAY_LATENCY, 1024);
        buf.set_callbacks(noop, noop);
        let bytes = make_bytes(2000, b'x');
        // Partial: capped at capacity.
        assert_eq!(buf.push(&bytes, Mode::Stream), 1024);
        assert!(buf.is_full());
        assert_eq!(buf.free_space(), 0);
    }

    #[test]
    fn push_all_or_nothing_accepts_whole_or_nothing() {
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::new(&queue, ONE_WAY_LATENCY, 100);
        buf.set_callbacks(noop, noop);
        // Fits entirely: accepted whole.
        assert_eq!(buf.push(&make_bytes(60, b'x'), Mode::Datagram), 60);
        assert_eq!(buf.buffered_bytes(), 60);
        // 50 more does not fit in the remaining 40 bytes: rejected entirely.
        assert_eq!(buf.push(&make_bytes(50, b'x'), Mode::Datagram), 0);
        assert_eq!(buf.buffered_bytes(), 60);
        // The stream mode takes a partial 40 bytes.
        assert_eq!(buf.push(&make_bytes(50, b'x'), Mode::Stream), 40);
        assert!(buf.is_full());
    }

    #[test]
    fn push_all_or_nothing_too_big_for_capacity_returns_error() {
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::new(&queue, ONE_WAY_LATENCY, 100);
        buf.set_callbacks(noop, noop);
        // Larger than the whole buffer: an error, not backpressure.
        assert_eq!(
            buf.push(&make_bytes(101, b'x'), Mode::Datagram),
            ERR_MSG_TOO_BIG
        );
        assert!(buf.is_empty());
    }

    #[test]
    fn empty_push_returns_zero() {
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::with_default_capacity(&queue, ONE_WAY_LATENCY);
        buf.set_callbacks(noop, noop);
        assert_eq!(buf.push(&[], Mode::Stream), 0);
        assert!(buf.is_empty());
        assert_eq!(buf.buffered_bytes(), 0);
        assert_eq!(buf.free_space(), buf.capacity());
        assert!(!buf.has_ready_data());
    }

    #[test]
    fn pull_returns_zero_when_nothing_to_copy() {
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::with_default_capacity(&queue, ONE_WAY_LATENCY);
        buf.set_callbacks(noop, noop);
        // Empty buffer: nothing is copied.
        let mut dest = vec![0u8; 100];
        assert_eq!(buf.pull(&mut dest, Mode::Stream), 0);
        assert_eq!(dest[0], 0);
        // Empty dest with ready data: a no-op, and the data is left.
        buf.push(&make_bytes(50, b'x'), Mode::Stream);
        queue.fast_forward_by(ONE_WAY_LATENCY);
        assert!(buf.has_ready_data());
        let mut empty_dest: Vec<u8> = Vec::new();
        assert_eq!(buf.pull(&mut empty_dest, Mode::Stream), 0);
        assert_eq!(buf.buffered_bytes(), 50);
    }

    #[test]
    fn pull_waits_for_latency() {
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::with_default_capacity(&queue, ONE_WAY_LATENCY);
        buf.set_callbacks(noop, noop);
        assert_eq!(buf.push(&make_bytes(100, b'Z'), Mode::Stream), 100);
        let mut dest = vec![0u8; 200];
        assert!(!buf.has_ready_data());
        assert_eq!(buf.pull(&mut dest, Mode::Stream), 0);
        // A pull before the latency must not write to dest.
        assert_eq!(dest[0], 0);
        queue.fast_forward_by(ONE_WAY_LATENCY);
        assert!(buf.has_ready_data());
        assert_eq!(buf.pull(&mut dest, Mode::Stream), 100);
        assert!(buf.is_empty());
        // The pulled prefix matches what was pushed, and the rest of dest is
        // untouched.
        for (i, byte) in dest.iter().take(100).enumerate() {
            assert_eq!(*byte, b'Z', "mismatch at index {i}");
        }
        assert_eq!(dest[100], 0);
    }

    #[test]
    fn pull_across_chunks_concatenates_ready_chunks() {
        // Three chunks pushed at the same instant all become ready together.
        // Mode::Stream drains all three into the same dest, in push order.
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::with_default_capacity(&queue, ONE_WAY_LATENCY);
        buf.set_callbacks(noop, noop);
        assert_eq!(buf.push(&make_bytes(50, b'A'), Mode::Stream), 50);
        assert_eq!(buf.push(&make_bytes(50, b'B'), Mode::Stream), 50);
        assert_eq!(buf.push(&make_bytes(50, b'C'), Mode::Stream), 50);
        queue.fast_forward_by(ONE_WAY_LATENCY);
        let mut dest = vec![0u8; 200];
        assert_eq!(buf.pull(&mut dest, Mode::Stream), 150);
        for (i, byte) in dest.iter().take(50).enumerate() {
            assert_eq!(*byte, b'A', "A chunk mismatch at index {i}");
        }
        for (i, byte) in dest.iter().enumerate().take(100).skip(50) {
            assert_eq!(*byte, b'B', "B chunk mismatch at index {i}");
        }
        for (i, byte) in dest.iter().enumerate().take(150).skip(100) {
            assert_eq!(*byte, b'C', "C chunk mismatch at index {i}");
        }
        // Past the concatenated bytes: untouched.
        assert_eq!(dest[150], 0);
        assert!(buf.is_empty());
    }

    #[test]
    fn pull_across_chunks_stops_at_not_ready_boundary() {
        // dest has room for both chunks, but only chunk A is ready. Pull
        // returns just A and leaves B in place.
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::with_default_capacity(&queue, ONE_WAY_LATENCY);
        buf.set_callbacks(noop, noop);
        buf.push(&make_bytes(50, b'A'), Mode::Stream);
        queue.fast_forward_by(ONE_WAY_LATENCY); // A becomes ready.
        buf.push(&make_bytes(50, b'B'), Mode::Stream); // B waits one latency.
        let mut dest = vec![0u8; 200];
        assert_eq!(buf.pull(&mut dest, Mode::Stream), 50);
        for (i, byte) in dest.iter().take(50).enumerate() {
            assert_eq!(*byte, b'A', "A chunk mismatch at index {i}");
        }
        assert_eq!(dest[50], 0);
        assert!(!buf.is_empty());
        assert_eq!(buf.buffered_bytes(), 50);
        // After B's latency elapses, a later pull picks it up.
        dest.fill(0);
        queue.fast_forward_by(ONE_WAY_LATENCY);
        assert_eq!(buf.pull(&mut dest, Mode::Stream), 50);
        for (i, byte) in dest.iter().take(50).enumerate() {
            assert_eq!(*byte, b'B', "B chunk mismatch at index {i}");
        }
        assert!(buf.is_empty());
    }

    #[test]
    fn pull_many_chunks_across_deque_growth() {
        // Pushes more chunks than the initial capacity of the deque, so the
        // deque reallocates while chunks are buffered.
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::with_default_capacity(&queue, ONE_WAY_LATENCY);
        buf.set_callbacks(noop, noop);
        const NUM_CHUNKS: usize = 6;
        for i in 0..NUM_CHUNKS {
            let fill = b'A' + i as u8;
            assert_eq!(buf.push(&make_bytes(10, fill), Mode::Stream), 10);
        }
        queue.fast_forward_by(ONE_WAY_LATENCY);
        let mut dest = vec![0u8; NUM_CHUNKS * 10];
        assert_eq!(buf.pull(&mut dest, Mode::Stream), (NUM_CHUNKS * 10) as i32);
        // Each chunk's bytes survived the growth, in push order.
        for i in 0..NUM_CHUNKS {
            for j in 0..10 {
                assert_eq!(dest[i * 10 + j], b'A' + i as u8, "chunk {i} byte {j}");
            }
        }
        assert!(buf.is_empty());
    }

    #[test]
    fn pull_single_chunk_stops_at_chunk_boundary() {
        // Two pushes, two chunks. Mode::Datagram returns only the first chunk
        // even though dest has room for both.
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::with_default_capacity(&queue, ONE_WAY_LATENCY);
        buf.set_callbacks(noop, noop);
        assert_eq!(buf.push(&make_bytes(50, b'A'), Mode::Stream), 50);
        assert_eq!(buf.push(&make_bytes(50, b'B'), Mode::Stream), 50);
        queue.fast_forward_by(ONE_WAY_LATENCY);
        let mut dest = vec![0u8; 200];
        assert_eq!(buf.pull(&mut dest, Mode::Datagram), 50);
        for (i, byte) in dest.iter().take(50).enumerate() {
            assert_eq!(*byte, b'A', "first chunk mismatch at index {i}");
        }
        // Bytes past the first chunk were not touched.
        assert_eq!(dest[50], 0);
        // The second chunk is still buffered.
        assert!(!buf.is_empty());
        assert_eq!(buf.buffered_bytes(), 50);
        dest.fill(0);
        assert_eq!(buf.pull(&mut dest, Mode::Datagram), 50);
        for (i, byte) in dest.iter().take(50).enumerate() {
            assert_eq!(*byte, b'B', "second chunk mismatch at index {i}");
        }
        assert!(buf.is_empty());
    }

    #[test]
    fn pull_single_chunk_errors_when_dest_too_small() {
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::with_default_capacity(&queue, ONE_WAY_LATENCY);
        buf.set_callbacks(noop, noop);
        buf.push(&make_bytes(50, b'D'), Mode::Stream);
        queue.fast_forward_by(ONE_WAY_LATENCY);
        assert!(buf.has_ready_data());
        // dest cannot hold the whole 50-byte datagram. Mode::Datagram refuses
        // to split it and consumes nothing.
        let mut small = vec![0u8; 30];
        assert_eq!(buf.pull(&mut small, Mode::Datagram), ERR_MSG_TOO_BIG);
        assert_eq!(buf.buffered_bytes(), 50);
        // Nothing copied.
        assert_eq!(small[0], 0);
        // A big enough dest pulls the whole datagram.
        let mut big = vec![0u8; 50];
        assert_eq!(buf.pull(&mut big, Mode::Datagram), 50);
        for (i, byte) in big.iter().enumerate() {
            assert_eq!(*byte, b'D', "index {i}");
        }
        assert!(buf.is_empty());
    }

    #[test]
    fn get_ready_bytes_at_front_reflects_latency() {
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::with_default_capacity(&queue, ONE_WAY_LATENCY);
        buf.set_callbacks(noop, noop);
        buf.push(&make_bytes(100, b'x'), Mode::Stream);
        assert_eq!(buf.get_ready_bytes_at_front(1000), 0);
        queue.fast_forward_by(ONE_WAY_LATENCY);
        assert_eq!(buf.get_ready_bytes_at_front(1000), 100);
        // Capped at max_bytes.
        assert_eq!(buf.get_ready_bytes_at_front(40), 40);
    }

    // Pushes two chunks at different times. Each becomes ready one latency
    // after its own push.
    #[test]
    fn distinct_ready_at_deadlines_per_chunk() {
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::with_default_capacity(&queue, ONE_WAY_LATENCY);
        buf.set_callbacks(noop, noop);
        buf.push(&make_bytes(50, b'A'), Mode::Stream);
        queue.fast_forward_by(TimeDelta::from_millis(50)); // t = 50 ms
        buf.push(&make_bytes(50, b'B'), Mode::Stream); // B arrives 50 ms after A.
                                                       // At t = 100 ms only A is ready.
        queue.fast_forward_by(TimeDelta::from_millis(50));
        let mut dest = vec![0u8; 200];
        assert_eq!(buf.pull(&mut dest, Mode::Datagram), 50);
        for (i, byte) in dest.iter().take(50).enumerate() {
            assert_eq!(*byte, b'A', "A chunk mismatch at index {i}");
        }
        assert_eq!(dest[50], 0);
        // B is ready at t = 150 ms, so it is not ready at t = 100 ms.
        dest.fill(0);
        assert_eq!(buf.pull(&mut dest, Mode::Datagram), 0);
        assert_eq!(dest[0], 0);
        // At t = 150 ms, B becomes ready.
        queue.fast_forward_by(TimeDelta::from_millis(50));
        assert_eq!(buf.pull(&mut dest, Mode::Datagram), 50);
        for (i, byte) in dest.iter().take(50).enumerate() {
            assert_eq!(*byte, b'B', "B chunk mismatch at index {i}");
        }
        assert!(buf.is_empty());
    }

    // --- Callbacks ---

    #[test]
    fn data_ready_callback_fires_after_latency() {
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::with_default_capacity(&queue, ONE_WAY_LATENCY);
        let calls = counter();
        let c = calls.clone();
        buf.set_callbacks(move || c.set(c.get() + 1), noop);
        buf.push(&make_bytes(50, b'x'), Mode::Stream);
        assert_eq!(calls.get(), 0);
        queue.fast_forward_by(ONE_WAY_LATENCY);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn zero_latency_data_ready_callback_fires_after_task_hop() {
        // With zero latency, the data is ready at once. data_ready must still
        // run in a posted task, not synchronously from push().
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::with_default_capacity(&queue, TimeDelta::ZERO);
        let calls = counter();
        let c = calls.clone();
        buf.set_callbacks(move || c.set(c.get() + 1), noop);
        buf.push(&make_bytes(50, b'x'), Mode::Stream);
        assert_eq!(calls.get(), 0); // Posted, not run inline.
                                    // Runs the zero-delay drain timer and its posted dispatch.
        queue.fast_forward_by(TimeDelta::ZERO);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn rebind_callback_fires_if_data_already_ready() {
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::with_default_capacity(&queue, ONE_WAY_LATENCY);
        buf.set_callbacks(noop, noop);
        buf.push(&make_bytes(50, b'x'), Mode::Stream);
        queue.fast_forward_by(ONE_WAY_LATENCY);
        assert!(buf.has_ready_data());
        // Installing a new callback when data is already ready posts the
        // signal at once.
        let calls = counter();
        let c = calls.clone();
        buf.set_callbacks(move || c.set(c.get() + 1), noop);
        assert_eq!(calls.get(), 0); // Posted, not run inline.
        queue.fast_forward_by(TimeDelta::ZERO);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn late_bound_callback_does_not_fire_space_available_for_empty_buffer() {
        // A fresh empty buffer is not full, so space_available must not fire.
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::new(&queue, ONE_WAY_LATENCY, 100);
        let calls = counter();
        let c = calls.clone();
        buf.set_callbacks(noop, move || c.set(c.get() + 1));
        queue.fast_forward_by(TimeDelta::ZERO);
        assert_eq!(calls.get(), 0);
    }

    #[test]
    fn space_available_callback_fires_when_draining() {
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::new(&queue, ONE_WAY_LATENCY, 100);
        let calls = counter();
        let c = calls.clone();
        buf.set_callbacks(noop, move || c.set(c.get() + 1));
        // Fills the capacity.
        buf.push(&make_bytes(100, b'x'), Mode::Stream);
        assert!(buf.is_full());
        queue.fast_forward_by(ONE_WAY_LATENCY);
        let mut dest = vec![0u8; 50];
        assert_eq!(buf.pull(&mut dest, Mode::Stream), 50);
        // Posted, not run inline.
        assert!(!buf.is_full());
        queue.fast_forward_by(TimeDelta::ZERO);
        assert_eq!(calls.get(), 1);
    }

    // --- Reset() and future callbacks ---

    #[test]
    fn reset_invalidates_posted_space_available() {
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::new(&queue, ONE_WAY_LATENCY, 100);
        let calls = counter();
        let c = calls.clone();
        buf.set_callbacks(noop, move || c.set(c.get() + 1));
        // Fill to capacity, wait out the latency, then pull. The pull posts
        // the space-available dispatch.
        buf.push(&make_bytes(100, b'x'), Mode::Stream);
        queue.fast_forward_by(ONE_WAY_LATENCY);
        let mut dest = vec![0u8; 50];
        assert_eq!(buf.pull(&mut dest, Mode::Stream), 50);
        assert!(!buf.is_full());
        assert_eq!(calls.get(), 0);
        // Reset before the dispatch fires.
        buf.reset();
        queue.fast_forward_by(TimeDelta::ZERO);
        assert_eq!(calls.get(), 0);
    }

    #[test]
    fn reset_invalidates_posted_data_ready() {
        // Mirrors reset_invalidates_posted_space_available for the data-ready
        // path. A dispatch posted before reset() must be dropped.
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::with_default_capacity(&queue, ONE_WAY_LATENCY);
        buf.set_callbacks(noop, noop);
        buf.push(&make_bytes(50, b'x'), Mode::Stream);
        queue.fast_forward_by(ONE_WAY_LATENCY);
        assert!(buf.has_ready_data());
        // Installing posts the dispatch at once, since data is ready.
        let calls = counter();
        let c = calls.clone();
        buf.set_callbacks(move || c.set(c.get() + 1), noop);
        assert_eq!(calls.get(), 0); // Posted, not run inline.
                                    // Reset before the dispatch runs. The posted task is dropped.
        buf.reset();
        queue.fast_forward_by(TimeDelta::ZERO);
        assert_eq!(calls.get(), 0);
    }

    #[test]
    fn reset_allows_future_callbacks() {
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::with_default_capacity(&queue, ONE_WAY_LATENCY);
        let data_calls = counter();
        let space_calls = counter();
        let d = data_calls.clone();
        let s = space_calls.clone();
        buf.set_callbacks(move || d.set(d.get() + 1), move || s.set(s.get() + 1));
        buf.push(&make_bytes(50, b'x'), Mode::Stream);
        queue.fast_forward_by(ONE_WAY_LATENCY);
        assert_eq!(data_calls.get(), 1);
        buf.reset();
        // After reset, a new push still triggers data_ready in the new
        // generation.
        buf.push(&make_bytes(50, b'x'), Mode::Stream);
        queue.fast_forward_by(ONE_WAY_LATENCY);
        assert_eq!(data_calls.get(), 2);
    }

    // --- Destruction during callbacks ---

    #[test]
    fn destroy_from_data_ready_callback_does_not_crash() {
        let queue = TaskQueue::default();
        // The callback destroys the buffer, through a weak handle to a slot.
        let slot: Rc<RefCell<Option<BottleneckBuffer>>> = Rc::new(RefCell::new(None));
        let weak_slot = Rc::downgrade(&slot);
        let calls = counter();
        let c = calls.clone();
        let buffer = BottleneckBuffer::with_default_capacity(&queue, ONE_WAY_LATENCY);
        buffer.set_callbacks(
            move || {
                c.set(c.get() + 1);
                if let Some(slot) = weak_slot.upgrade() {
                    let taken = slot.borrow_mut().take();
                    drop(taken);
                }
            },
            noop,
        );
        *slot.borrow_mut() = Some(buffer);
        if let Some(buffer) = slot.borrow().as_ref() {
            buffer.push(&make_bytes(50, b'x'), Mode::Stream);
        }
        queue.fast_forward_by(ONE_WAY_LATENCY);
        assert_eq!(calls.get(), 1);
        assert!(slot.borrow().is_none());
    }

    #[test]
    fn destroy_from_space_available_callback_does_not_crash() {
        let queue = TaskQueue::default();
        let slot: Rc<RefCell<Option<BottleneckBuffer>>> = Rc::new(RefCell::new(None));
        let weak_slot = Rc::downgrade(&slot);
        let calls = counter();
        let c = calls.clone();
        let buffer = BottleneckBuffer::new(&queue, ONE_WAY_LATENCY, 100);
        buffer.set_callbacks(noop, move || {
            c.set(c.get() + 1);
            if let Some(slot) = weak_slot.upgrade() {
                let taken = slot.borrow_mut().take();
                drop(taken);
            }
        });
        *slot.borrow_mut() = Some(buffer);
        if let Some(buffer) = slot.borrow().as_ref() {
            buffer.push(&make_bytes(100, b'x'), Mode::Stream);
        }
        queue.fast_forward_by(ONE_WAY_LATENCY);
        let mut dest = vec![0u8; 100];
        {
            let guard = slot.borrow();
            let Some(buffer) = guard.as_ref() else {
                panic!("buffer must still exist");
            };
            assert_eq!(buffer.pull(&mut dest, Mode::Stream), 100);
        }
        assert!(slot.borrow().is_some());
        // Posted, not run inline.
        assert_eq!(calls.get(), 0);
        queue.fast_forward_by(TimeDelta::ZERO);
        assert_eq!(calls.get(), 1);
        assert!(slot.borrow().is_none());
    }

    // --- Re-entrant push from data_ready ---

    #[test]
    fn push_from_data_ready_callback_does_not_crash() {
        // The data-ready callback pushes again into the same buffer. push()
        // runs no consumer callback synchronously. A push while ready data is
        // still buffered re-fires the callback.
        let queue = TaskQueue::default();
        let slot: Rc<RefCell<Option<BottleneckBuffer>>> = Rc::new(RefCell::new(None));
        let weak_slot = Rc::downgrade(&slot);
        let calls = counter();
        let nested_push_done = Rc::new(Cell::new(false));
        let c = calls.clone();
        let done = nested_push_done.clone();
        let buffer = BottleneckBuffer::with_default_capacity(&queue, ONE_WAY_LATENCY);
        buffer.set_callbacks(
            move || {
                c.set(c.get() + 1);
                if !done.get() {
                    done.set(true);
                    if let Some(slot) = weak_slot.upgrade() {
                        if let Some(buffer) = slot.borrow().as_ref() {
                            buffer.push(&make_bytes(50, b'Q'), Mode::Stream);
                        }
                    }
                }
            },
            noop,
        );
        *slot.borrow_mut() = Some(buffer);
        if let Some(buffer) = slot.borrow().as_ref() {
            buffer.push(&make_bytes(50, b'P'), Mode::Stream);
        }
        // The first chunk crosses its latency, so the callback fires. The
        // nested push schedules a zero-delay drain that finds the first chunk
        // still ready, so the callback fires a second time.
        queue.fast_forward_by(ONE_WAY_LATENCY);
        assert_eq!(calls.get(), 2);
        assert!(nested_push_done.get());
        let guard = slot.borrow();
        let Some(buffer) = guard.as_ref() else {
            panic!("buffer must still exist");
        };
        // P and Q are both buffered.
        assert_eq!(buffer.buffered_bytes(), 100);
        drop(guard);
        // The callback is not fired again for chunk Q: rearming for later
        // chunks is the job of pull().
        queue.fast_forward_by(ONE_WAY_LATENCY);
        assert_eq!(calls.get(), 2);
        let guard = slot.borrow();
        let Some(buffer) = guard.as_ref() else {
            panic!("buffer must still exist");
        };
        assert_eq!(buffer.buffered_bytes(), 100);
    }

    // --- Getters ---

    #[test]
    fn buffered_bytes_and_capacity_getters() {
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::new(&queue, ONE_WAY_LATENCY, 512);
        buf.set_callbacks(noop, noop);
        assert_eq!(buf.capacity(), 512);
        assert_eq!(buf.buffered_bytes(), 0);
        buf.push(&make_bytes(100, b'x'), Mode::Stream);
        assert_eq!(buf.buffered_bytes(), 100);
        assert_eq!(buf.free_space(), 412);
    }

    #[test]
    fn get_ready_bytes_at_front_rejects_zero_max() {
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::with_default_capacity(&queue, ONE_WAY_LATENCY);
        buf.set_callbacks(noop, noop);
        buf.push(&make_bytes(50, b'x'), Mode::Stream);
        queue.fast_forward_by(ONE_WAY_LATENCY);
        assert_eq!(buf.get_ready_bytes_at_front(0), 0);
        // A max larger than the ready bytes returns all of them.
        assert_eq!(buf.get_ready_bytes_at_front(usize::MAX), 50);
    }

    // --- Reset ---

    #[test]
    fn reset_clears_state() {
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::with_default_capacity(&queue, ONE_WAY_LATENCY);
        buf.set_callbacks(noop, noop);
        buf.push(&make_bytes(100, b'x'), Mode::Stream);
        queue.fast_forward_by(ONE_WAY_LATENCY);
        assert!(buf.has_ready_data());
        buf.reset();
        assert!(buf.is_empty());
        assert_eq!(buf.buffered_bytes(), 0);
        assert!(!buf.has_ready_data());
    }

    // --- Death tests: the CHECKs of the constructor ---

    #[test]
    #[should_panic]
    fn zero_capacity_checks() {
        let queue = TaskQueue::default();
        let _ = BottleneckBuffer::new(&queue, ONE_WAY_LATENCY, 0);
    }

    #[test]
    #[should_panic]
    fn negative_latency_checks() {
        let queue = TaskQueue::default();
        let _ = BottleneckBuffer::with_default_capacity(&queue, TimeDelta::from_millis(-1));
    }

    #[test]
    fn drop_stops_drain_timer() {
        // Dropping the buffer cancels its pending drain timer and its posted
        // signals. Nothing runs afterwards.
        let queue = TaskQueue::default();
        let buf = BottleneckBuffer::with_default_capacity(&queue, ONE_WAY_LATENCY);
        let calls = counter();
        let c = calls.clone();
        buf.set_callbacks(move || c.set(c.get() + 1), noop);
        buf.push(&make_bytes(50, b'x'), Mode::Stream);
        drop(buf);
        queue.fast_forward_by(TimeDelta::from_millis(200));
        assert_eq!(calls.get(), 0);
    }
}
