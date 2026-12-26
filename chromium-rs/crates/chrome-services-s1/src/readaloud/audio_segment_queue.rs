// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/readaloud/audio_segment_queue.{h,cc}`.
//!
//! The C++ queue is shared between threads: a producer pushes, and the audio
//! thread pops, under a `base::Lock`. This port is single-threaded, as the
//! segments are `Rc` (see `chrome-installer-s1`). The `Cell` and `RefCell`
//! fields keep the C++ member names and their order of updates, and each
//! borrow ends before the next one starts.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chrome_installer_s1::chrome::services::readaloud::decoded_audio_segment::DecodedAudioSegment;
use chromium_base::time::TimeDelta;

/// `kDefaultQueueCapacity`.
const DEFAULT_QUEUE_CAPACITY: usize = 512;

/// A queue of decoded audio segments. The popped segments stay in the queue
/// until `reclaim_popped_slots` runs, so that the last reference is not dropped
/// by the consumer.
pub struct AudioSegmentQueue {
    /// `queue_`: popped and unpopped elements, in order.
    queue: RefCell<VecDeque<Rc<DecodedAudioSegment>>>,
    /// `active_segment_`: keeps the segment that is playing when the queue is
    /// cleared.
    active_segment: RefCell<Option<Rc<DecodedAudioSegment>>>,
    /// `popped_count_`: the number of elements at the front of `queue` that
    /// have been popped.
    popped_count: Cell<usize>,
    /// `buffered_duration_us_`: total duration of the segments not yet popped.
    buffered_duration_us: Cell<i64>,
}

impl Default for AudioSegmentQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioSegmentQueue {
    /// `AudioSegmentQueue()`: reserves room for `kDefaultQueueCapacity`.
    pub fn new() -> Self {
        Self {
            queue: RefCell::new(VecDeque::with_capacity(DEFAULT_QUEUE_CAPACITY)),
            active_segment: RefCell::new(None),
            popped_count: Cell::new(0),
            buffered_duration_us: Cell::new(0),
        }
    }

    /// `Push()`: returns `false` if `segment` is missing, has a duration of
    /// zero or less, has the maximum duration, or if the queue is full.
    #[must_use]
    pub fn push(&self, segment: Option<Rc<DecodedAudioSegment>>) -> bool {
        let Some(segment) = segment else {
            return false;
        };
        let duration = segment.duration();
        if duration <= TimeDelta::ZERO || duration == TimeDelta::MAX {
            return false;
        }
        let duration_us = duration.in_micros();
        self.reclaim_popped_slots();
        let mut queue = self.queue.borrow_mut();
        if queue.len() >= DEFAULT_QUEUE_CAPACITY {
            return false;
        }
        queue.push_back(segment);
        self.buffered_duration_us
            .set(self.buffered_duration_us.get().wrapping_add(duration_us));
        true
    }

    /// `Pop()`: the next segment that has not been popped, or `None`.
    #[must_use]
    pub fn pop(&self) -> Option<Rc<DecodedAudioSegment>> {
        let current_popped = self.popped_count.get();
        let segment = {
            let queue = self.queue.borrow();
            if current_popped >= queue.len() {
                return None;
            }
            queue.get(current_popped).cloned()
        };
        if let Some(segment) = &segment {
            self.buffered_duration_us.set(
                self.buffered_duration_us
                    .get()
                    .wrapping_sub(segment.duration().in_micros()),
            );
        }
        self.popped_count.set(current_popped.wrapping_add(1));
        segment
    }

    /// `size()`: the number of elements, popped or not.
    pub fn size(&self) -> usize {
        self.queue.borrow().len()
    }

    /// `GetBufferedDuration()`: the duration not yet popped, never negative.
    pub fn get_buffered_duration(&self) -> TimeDelta {
        TimeDelta::from_micros(self.buffered_duration_us.get().max(0))
    }

    /// `Clear(PassKey<ReadAloudPlaybackController>)`. The C++ PassKey limits the
    /// callers at compile time. Here any caller can clear the queue.
    pub fn clear(&self) {
        self.clear_internal();
    }

    /// `ClearForTesting(PassKey<AudioSegmentQueueTest>)`.
    pub fn clear_for_testing(&self) {
        self.clear_internal();
    }

    /// `ReclaimPoppedSlots()`. It lags by one element, so the queue keeps the
    /// segment that the audio thread holds.
    fn reclaim_popped_slots(&self) {
        let count = self.popped_count.get();
        if count <= 1 {
            return;
        }
        let mut queue = self.queue.borrow_mut();
        let to_reclaim = (count - 1).min(queue.len());
        for _ in 0..to_reclaim {
            queue.pop_front();
        }
        self.popped_count
            .set(self.popped_count.get().wrapping_sub(to_reclaim));
    }

    /// `ClearInternal()`: empties the queue. The old elements are dropped after
    /// the borrows end.
    fn clear_internal(&self) {
        let popped = self.popped_count.get();
        let (old_active_segment, local_queue) = {
            let mut queue = self.queue.borrow_mut();
            let new_active = if popped > 0 && popped <= queue.len() {
                queue.get(popped - 1).cloned()
            } else {
                None
            };
            let old_active_segment = self.active_segment.replace(new_active);
            let local_queue = std::mem::take(&mut *queue);
            self.popped_count.set(0);
            self.buffered_duration_us.set(0);
            (old_active_segment, local_queue)
        };
        // The C++ locals are destroyed in reverse order of declaration: the
        // old active segment first, then the old queue.
        drop(old_active_segment);
        drop(local_queue);
    }
}

impl Drop for AudioSegmentQueue {
    fn drop(&mut self) {
        self.clear_internal();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segment(duration: TimeDelta) -> Rc<DecodedAudioSegment> {
        Rc::new(DecodedAudioSegment::with_duration(duration))
    }

    #[test]
    fn push_and_pop_basic() {
        let queue = AudioSegmentQueue::new();
        assert_eq!(queue.size(), 0);
        assert_eq!(queue.get_buffered_duration(), TimeDelta::ZERO);

        // The C++ test uses 1.5 s and 0.5 s audio buffers. Only the durations
        // matter to the queue.
        let segment1 = segment(TimeDelta::from_millis(1500));
        let segment2 = segment(TimeDelta::from_millis(500));

        assert!(queue.push(Some(segment1.clone())));
        assert_eq!(queue.size(), 1);
        assert_eq!(queue.get_buffered_duration(), TimeDelta::from_millis(1500));

        assert!(queue.push(Some(segment2.clone())));
        assert_eq!(queue.size(), 2);
        assert_eq!(queue.get_buffered_duration(), TimeDelta::from_millis(2000));

        let popped1 = queue.pop().expect("first segment");
        assert!(Rc::ptr_eq(&segment1, &popped1));
        // Buffered duration drops immediately upon pop.
        assert_eq!(queue.get_buffered_duration(), TimeDelta::from_millis(500));

        let popped2 = queue.pop().expect("second segment");
        assert!(Rc::ptr_eq(&segment2, &popped2));
        assert_eq!(queue.get_buffered_duration(), TimeDelta::ZERO);

        // The deque still contains the popped slots until they are reclaimed.
        assert_eq!(queue.size(), 2);

        // Pushing a dummy reclaims popped1, since popped_count was 2. popped2
        // and the dummy remain.
        let dummy = segment(TimeDelta::from_millis(10));
        assert!(queue.push(Some(dummy)));
        assert_eq!(queue.size(), 2);
    }

    #[test]
    fn reject_invalid_segments() {
        let queue = AudioSegmentQueue::new();
        assert!(!queue.push(None));
        assert!(!queue.push(Some(segment(TimeDelta::ZERO))));
        assert!(!queue.push(Some(segment(TimeDelta::from_secs(-1)))));
        assert!(!queue.push(Some(segment(TimeDelta::MAX))));
        assert_eq!(queue.size(), 0);
        assert_eq!(queue.get_buffered_duration(), TimeDelta::ZERO);
    }

    #[test]
    fn buffered_duration_tracking_without_limit() {
        let queue = AudioSegmentQueue::new();
        assert!(queue.push(Some(segment(TimeDelta::from_secs(2)))));
        assert_eq!(queue.get_buffered_duration(), TimeDelta::from_secs(2));
        assert!(queue.pop().is_some());
        assert_eq!(queue.get_buffered_duration(), TimeDelta::ZERO);
    }

    #[test]
    fn clear_empties_queue_and_resets_duration() {
        let queue = AudioSegmentQueue::new();
        assert!(queue.push(Some(segment(TimeDelta::from_secs(2)))));
        assert!(queue.push(Some(segment(TimeDelta::from_secs(3)))));
        assert_eq!(queue.size(), 2);
        assert_eq!(queue.get_buffered_duration(), TimeDelta::from_secs(5));
        queue.clear_for_testing();
        assert_eq!(queue.size(), 0);
        assert_eq!(queue.get_buffered_duration(), TimeDelta::ZERO);
    }

    #[test]
    fn microsecond_precision_accumulation() {
        let queue = AudioSegmentQueue::new();
        assert!(queue.push(Some(segment(TimeDelta::from_micros(1500)))));
        assert!(queue.push(Some(segment(TimeDelta::from_micros(2500)))));
        assert!(queue.push(Some(segment(TimeDelta::from_micros(1000)))));
        assert_eq!(queue.get_buffered_duration(), TimeDelta::from_millis(5));
        assert!(queue.pop().is_some());
        assert_eq!(queue.get_buffered_duration(), TimeDelta::from_micros(3500));
    }

    #[test]
    fn deferred_pop_space_reclamation() {
        let queue = AudioSegmentQueue::new();
        for _ in 0..10 {
            assert!(queue.push(Some(segment(TimeDelta::from_millis(100)))));
        }
        assert_eq!(queue.size(), 10);
        for _ in 0..5 {
            assert!(queue.pop().is_some());
        }
        // Pops are deferred, so the size is still 10.
        assert_eq!(queue.size(), 10);
        assert!(queue.push(Some(segment(TimeDelta::from_millis(10)))));
        // 10 - 4 reclaimed + 1 dummy.
        assert_eq!(queue.size(), 7);
    }

    #[test]
    fn push_queue_overflow_handling() {
        const CAPACITY: usize = 512;
        let queue = AudioSegmentQueue::new();
        for _ in 0..CAPACITY {
            assert!(queue.push(Some(segment(TimeDelta::from_millis(10)))));
        }
        assert_eq!(queue.size(), CAPACITY);
        assert!(!queue.push(Some(segment(TimeDelta::from_millis(10)))));
        assert_eq!(queue.size(), CAPACITY);

        // Popping two elements lets the first one be reclaimed by the next push.
        assert!(queue.pop().is_some());
        assert!(queue.pop().is_some());
        assert_eq!(queue.size(), CAPACITY);
        assert!(queue.push(Some(segment(TimeDelta::from_millis(10)))));
        assert_eq!(queue.size(), CAPACITY);
    }

    #[test]
    fn segments_held_by_audio_thread_are_not_discarded() {
        // The C++ test calls the queue from the producer and the audio thread
        // in this order. The calls run here on one thread, in the same order.
        let queue = AudioSegmentQueue::new();
        let segment1 = segment(TimeDelta::from_millis(10));
        let segment2 = segment(TimeDelta::from_millis(10));
        let segment3 = segment(TimeDelta::from_millis(10));

        assert!(queue.push(Some(segment1.clone())));
        assert_eq!(queue.size(), 1);

        // The audio thread pops the first segment: popped_count is 1.
        assert!(queue.pop().is_some());
        assert_eq!(queue.size(), 1);

        // The lag of one element keeps the first segment in the queue.
        assert!(queue.push(Some(segment2.clone())));
        assert_eq!(queue.size(), 2);

        // The audio thread pops the second segment: popped_count is 2.
        assert!(queue.pop().is_some());
        assert_eq!(queue.size(), 2);

        // The push reclaims the first segment and keeps the second.
        assert!(queue.push(Some(segment3)));
        assert_eq!(queue.size(), 2);
    }

    #[test]
    fn deallocation_does_not_happen_in_audio_thread() {
        // The C++ test checks which thread destroys the segment. This port has
        // one thread, so it checks when the segment is destroyed instead: it
        // lives while the queue keeps it, and is destroyed by the push that
        // reclaims it.
        let queue = AudioSegmentQueue::new();
        let first = segment(TimeDelta::from_millis(10));
        let weak = Rc::downgrade(&first);
        assert!(queue.push(Some(first)));

        // The audio thread pops the segment and releases its reference.
        drop(queue.pop());
        assert!(weak.upgrade().is_some());

        // The popped slot is not reclaimed yet, so the segment is still alive.
        assert!(queue.push(Some(segment(TimeDelta::from_millis(10)))));
        assert!(weak.upgrade().is_some());

        // Pop the dummy segment: popped_count is 2.
        drop(queue.pop());

        // This push reclaims the first segment, and nothing else holds it.
        assert!(queue.push(Some(segment(TimeDelta::from_millis(10)))));
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn multi_threaded_producer_consumer_stress_test() {
        // The C++ test runs a producer and a consumer on two threads, with 500
        // items each. Here the same calls alternate on one thread.
        let queue = AudioSegmentQueue::new();
        for _ in 0..500 {
            assert!(queue.push(Some(segment(TimeDelta::from_millis(10)))));
            assert!(queue.pop().is_some());
        }
        assert_eq!(queue.get_buffered_duration(), TimeDelta::ZERO);

        // The lag-by-one keeps the very last popped item in the queue.
        assert!(queue.push(Some(segment(TimeDelta::from_millis(10)))));
        assert_eq!(queue.size(), 2);
        assert_eq!(queue.get_buffered_duration(), TimeDelta::from_millis(10));
    }

    #[test]
    fn clear_during_pop_does_not_corrupt_duration() {
        // The C++ test races Pop and ClearForTesting on two threads. Here both
        // orders of the two calls run on one thread, in each iteration.
        let queue = AudioSegmentQueue::new();
        for _ in 0..500 {
            // Pop first, then clear.
            assert!(queue.push(Some(segment(TimeDelta::from_millis(100)))));
            assert!(queue.push(Some(segment(TimeDelta::from_millis(200)))));
            drop(queue.pop());
            queue.clear_for_testing();
            assert_eq!(queue.get_buffered_duration(), TimeDelta::ZERO);
            assert_eq!(queue.size(), 0);
            assert!(queue.push(Some(segment(TimeDelta::from_millis(50)))));
            assert_eq!(queue.get_buffered_duration(), TimeDelta::from_millis(50));
            queue.clear_for_testing();

            // Clear first, then pop.
            assert!(queue.push(Some(segment(TimeDelta::from_millis(100)))));
            assert!(queue.push(Some(segment(TimeDelta::from_millis(200)))));
            queue.clear_for_testing();
            assert!(queue.pop().is_none());
            assert_eq!(queue.get_buffered_duration(), TimeDelta::ZERO);
            assert_eq!(queue.size(), 0);
            assert!(queue.push(Some(segment(TimeDelta::from_millis(50)))));
            assert_eq!(queue.get_buffered_duration(), TimeDelta::from_millis(50));
            queue.clear_for_testing();
        }
    }
}
