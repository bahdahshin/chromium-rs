// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/page_load_metrics/renderer/page_timing_metadata_recorder.h` and
//! `.cc`.
//!
//! The recorder tags the past samples of the sampling profiler with page load
//! timings. The C++ calls `base::ApplyMetadataToPastSamples`, which is part of
//! the profiler and is in no crate. Here the caller supplies it as a
//! [`SampleMetadataApplier`]. The C++ test subclass that overrides the virtual
//! method becomes a fake of that trait.
//!
//! The C++ constructor calls `UpdateMetadata` before the subclass exists, so
//! the base function runs. Here that first call goes to the applier that was
//! passed in, which is the same function in production.
//!
//! `base::TimeTicks::Now()` is read from a process-wide monotonic clock
//! (`crate::monotonic_clock`), since `chromium-base` has no clock for it.

use std::sync::atomic::{AtomicU32, Ordering};

use chromium_base::time::{TimeDelta, TimeTicks};

use crate::monotonic_clock::time_ticks_now;

/// `base::SampleMetadataScope`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SampleMetadataScope {
    /// The metadata applies to all threads of the process.
    Process,
    /// The metadata applies to one thread.
    Thread,
}

/// The function that the C++ calls as `base::ApplyMetadataToPastSamples`.
pub trait SampleMetadataApplier {
    /// Tags the past samples that were taken between `period_start` and
    /// `period_end` with the name, key and value.
    fn apply_metadata_to_past_samples(
        &mut self,
        period_start: TimeTicks,
        period_end: TimeTicks,
        name: &str,
        key: i64,
        value: i64,
        scope: SampleMetadataScope,
    );
}

/// `IsTimeTicksRangeSensible`.
fn is_time_ticks_range_sensible(start: TimeTicks, end: TimeTicks) -> bool {
    start <= end && end <= time_ticks_now()
}

/// `g_next_instance_id`: one per process, starting at 1.
static NEXT_INSTANCE_ID: AtomicU32 = AtomicU32::new(1);

/// `PageTimingMetadataRecorder::MonotonicTiming`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MonotonicTiming {
    pub navigation_start: Option<TimeTicks>,
    pub first_contentful_paint: Option<TimeTicks>,

    pub first_input_timestamp: Option<TimeTicks>,
    pub first_input_delay: Option<TimeDelta>,
    /// Frame local largest contentful paint timestamp.
    pub frame_largest_contentful_paint: Option<TimeTicks>,
}

/// `PageTimingMetadataRecorder`. Records metadata corresponding to page load
/// metrics on sampling profiler stack samples.
pub struct PageTimingMetadataRecorder<A: SampleMetadataApplier> {
    applier: A,
    /// Uniquely identifies an instance of the recorder.
    instance_id: u32,
    /// Uniquely identifies an interaction in this instance. Wraps around at
    /// 32 bits, as the C++ `uint32_t` does.
    interaction_count: u32,
    timing: MonotonicTiming,
    is_main_frame: bool,
}

impl<A: SampleMetadataApplier> PageTimingMetadataRecorder<A> {
    /// `PageTimingMetadataRecorder::PageTimingMetadataRecorder`.
    pub fn new(initial_timing: &MonotonicTiming, is_main_frame: bool, applier: A) -> Self {
        let instance_id = NEXT_INSTANCE_ID.fetch_add(1, Ordering::Relaxed);
        let mut recorder = Self {
            applier,
            instance_id,
            interaction_count: 0,
            timing: MonotonicTiming::default(),
            is_main_frame,
        };
        recorder.update_metadata(initial_timing);
        recorder
    }

    /// `UpdateMetadata`. Updates the metadata on past samples based on the
    /// given timing.
    pub fn update_metadata(&mut self, timing: &MonotonicTiming) {
        self.update_first_contentful_paint_metadata(
            timing.navigation_start,
            timing.first_contentful_paint,
        );
        self.update_first_input_delay_metadata(
            timing.first_input_timestamp,
            timing.first_input_delay,
        );
        self.update_largest_contentful_paint_metadata(
            timing.navigation_start,
            timing.frame_largest_contentful_paint,
        );
        self.timing = *timing;
    }

    /// `AddInteractionDurationMetadata`. Adds interaction duration metadata to
    /// past samples for a user interaction with the given start and end time.
    pub fn add_interaction_duration_metadata(
        &mut self,
        interaction_start: TimeTicks,
        interaction_end: TimeTicks,
    ) {
        if !is_time_ticks_range_sensible(interaction_start, interaction_end) {
            return;
        }

        self.interaction_count = self.interaction_count.wrapping_add(1);
        let key = Self::create_interaction_duration_metadata_key(
            self.instance_id,
            self.interaction_count,
        );
        let value = (interaction_end - interaction_start).in_millis();
        self.applier.apply_metadata_to_past_samples(
            interaction_start,
            interaction_end,
            "Blink.Responsiveness.UserInteraction.MaxEventDuration",
            key,
            value,
            SampleMetadataScope::Process,
        );
    }

    /// `AddInteractionDurationAfterQueueingMetadata`. Adds interaction duration
    /// after queueing metadata to past samples for a user interaction with the
    /// given start, queued, commit finish and end time.
    pub fn add_interaction_duration_after_queueing_metadata(
        &mut self,
        interaction_start: TimeTicks,
        interaction_queued_main_thread: TimeTicks,
        interaction_commit_finish: TimeTicks,
        interaction_end: TimeTicks,
    ) {
        // Fall back to presentation time if the commit finish timestamp is not
        // available.
        let commit_finish_time_with_fallback = if interaction_commit_finish.is_null() {
            interaction_end
        } else {
            interaction_commit_finish
        };

        // Check that start < queued < commit < end.
        if !is_time_ticks_range_sensible(interaction_start, interaction_queued_main_thread)
            || !is_time_ticks_range_sensible(
                interaction_queued_main_thread,
                commit_finish_time_with_fallback,
            )
            || !is_time_ticks_range_sensible(commit_finish_time_with_fallback, interaction_end)
        {
            return;
        }

        let key = Self::create_interaction_duration_metadata_key(
            self.instance_id,
            self.interaction_count,
        );
        let value = (commit_finish_time_with_fallback - interaction_queued_main_thread).in_millis();
        self.applier.apply_metadata_to_past_samples(
            interaction_queued_main_thread,
            commit_finish_time_with_fallback,
            "Blink.Responsiveness.UserInteraction.MaxEventDurationFromQueuedToCommitFinish",
            key,
            value,
            SampleMetadataScope::Thread,
        );
    }

    /// `CreateInteractionDurationMetadataKey`. Packs the 32 bit instance id and
    /// interaction id into one 64 bit signed key.
    pub fn create_interaction_duration_metadata_key(instance_id: u32, interaction_id: u32) -> i64 {
        // Built as an unsigned value to avoid signed wraparound issues.
        let composite = (u64::from(instance_id) << 32) | u64::from(interaction_id);
        // The C++ casts the unsigned value to int64_t, which wraps the same way.
        composite as i64
    }

    /// `UpdateFirstInputDelayMetadata`.
    fn update_first_input_delay_metadata(
        &mut self,
        first_input_timestamp: Option<TimeTicks>,
        first_input_delay: Option<TimeDelta>,
    ) {
        // Applying metadata to past samples has non-trivial cost, so only do so
        // if the relevant values changed.
        let (Some(timestamp), Some(delay)) = (first_input_timestamp, first_input_delay) else {
            return;
        };
        let should_apply_metadata = self.timing.first_input_timestamp != first_input_timestamp
            || self.timing.first_input_delay != first_input_delay;

        // `!first_input_delay->is_negative()`.
        if should_apply_metadata && delay >= TimeDelta::ZERO {
            self.applier.apply_metadata_to_past_samples(
                timestamp,
                timestamp + delay,
                "PageLoad.InteractiveTiming.FirstInputDelay4",
                i64::from(self.instance_id),
                1,
                SampleMetadataScope::Process,
            );
        }
    }

    /// `UpdateFirstContentfulPaintMetadata`.
    fn update_first_contentful_paint_metadata(
        &mut self,
        navigation_start: Option<TimeTicks>,
        first_contentful_paint: Option<TimeTicks>,
    ) {
        // Applying metadata to past samples has non-trivial cost, so only do so
        // if the relevant values changed.
        let (Some(start), Some(paint)) = (navigation_start, first_contentful_paint) else {
            return;
        };
        let should_apply_metadata = self.timing.navigation_start != navigation_start
            || self.timing.first_contentful_paint != first_contentful_paint;
        if should_apply_metadata && is_time_ticks_range_sensible(start, paint) {
            self.applier.apply_metadata_to_past_samples(
                start,
                paint,
                "PageLoad.PaintTiming.NavigationToFirstContentfulPaint",
                i64::from(self.instance_id),
                1,
                SampleMetadataScope::Process,
            );
        }
    }

    /// `UpdateLargestContentfulPaintMetadata`.
    fn update_largest_contentful_paint_metadata(
        &mut self,
        navigation_start: Option<TimeTicks>,
        largest_contentful_paint: Option<TimeTicks>,
    ) {
        // The local LCP can be updated several times during a page load. For a
        // given name and key, applying the metadata on a new LCP range removes
        // the tag on old overlapping ranges.
        let (Some(start), Some(lcp)) = (navigation_start, largest_contentful_paint) else {
            return;
        };
        let should_apply_local_lcp_metadata = self.timing.frame_largest_contentful_paint
            != largest_contentful_paint
            || self.timing.navigation_start != navigation_start;

        if should_apply_local_lcp_metadata && is_time_ticks_range_sensible(start, lcp) {
            let name = if self.is_main_frame {
                "PageLoad.PaintTiming.NavigationToLargestContentfulPaint2.MainFrame"
            } else {
                "PageLoad.PaintTiming.NavigationToLargestContentfulPaint2.SubFrame"
            };
            self.applier.apply_metadata_to_past_samples(
                start,
                lcp,
                name,
                i64::from(self.instance_id),
                (lcp - start).in_millis(),
                SampleMetadataScope::Process,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Clone, Debug, PartialEq)]
    struct MetadataTaggingRequest {
        period_start: TimeTicks,
        period_end: TimeTicks,
        name: String,
        key: i64,
        value: i64,
    }

    /// Records every request. The clones share the list, so a test can read
    /// the requests while the recorder owns the applier.
    #[derive(Clone, Default)]
    struct TestApplier {
        requests: Rc<RefCell<Vec<MetadataTaggingRequest>>>,
    }

    impl SampleMetadataApplier for TestApplier {
        fn apply_metadata_to_past_samples(
            &mut self,
            period_start: TimeTicks,
            period_end: TimeTicks,
            name: &str,
            key: i64,
            value: i64,
            _scope: SampleMetadataScope,
        ) {
            self.requests.borrow_mut().push(MetadataTaggingRequest {
                period_start,
                period_end,
                name: name.to_string(),
                key,
                value,
            });
        }
    }

    fn new_recorder(
        timing: &MonotonicTiming,
        is_main_frame: bool,
    ) -> (
        PageTimingMetadataRecorder<TestApplier>,
        Rc<RefCell<Vec<MetadataTaggingRequest>>>,
    ) {
        let applier = TestApplier::default();
        let requests = Rc::clone(&applier.requests);
        (
            PageTimingMetadataRecorder::new(timing, is_main_frame, applier),
            requests,
        )
    }

    fn ms(n: i64) -> TimeDelta {
        TimeDelta::from_millis(n)
    }

    #[test]
    fn first_contentful_paint_update() {
        let mut timing = MonotonicTiming::default();
        // The constructor's call applies nothing, since the timing is empty.
        let (mut recorder, requests) = new_recorder(&timing, false);

        timing.navigation_start = Some(time_ticks_now() - ms(500));
        timing.first_contentful_paint = Some(timing.navigation_start.unwrap() + ms(10));
        recorder.update_metadata(&timing);
        assert_eq!(1, requests.borrow().len());
        assert_eq!(
            timing.navigation_start.unwrap(),
            requests.borrow()[0].period_start
        );
        assert_eq!(
            timing.first_contentful_paint.unwrap(),
            requests.borrow()[0].period_end
        );
        assert_eq!(
            "PageLoad.PaintTiming.NavigationToFirstContentfulPaint",
            requests.borrow()[0].name
        );

        // Updating the first contentful paint sends another request.
        timing.first_contentful_paint = Some(timing.navigation_start.unwrap() + ms(20));
        recorder.update_metadata(&timing);
        assert_eq!(2, requests.borrow().len());
        assert_eq!(
            timing.navigation_start.unwrap(),
            requests.borrow()[1].period_start
        );
        assert_eq!(
            timing.first_contentful_paint.unwrap(),
            requests.borrow()[1].period_end
        );
        assert_eq!(
            "PageLoad.PaintTiming.NavigationToFirstContentfulPaint",
            requests.borrow()[1].name
        );

        // If nothing is modified, no request is sent.
        recorder.update_metadata(&timing);
        assert_eq!(2, requests.borrow().len());
    }

    #[test]
    fn first_contentful_paint_invalid_duration() {
        let mut timing = MonotonicTiming::default();
        let (mut recorder, requests) = new_recorder(&timing, false);

        timing.navigation_start = Some(time_ticks_now() - ms(500));
        // Rejects a period end in the future.
        timing.first_contentful_paint = Some(time_ticks_now() + TimeDelta::from_hours(1));
        recorder.update_metadata(&timing);
        assert_eq!(0, requests.borrow().len());

        // Rejects a period end before the period start.
        timing.first_contentful_paint =
            Some(timing.navigation_start.unwrap() - TimeDelta::from_hours(1));
        recorder.update_metadata(&timing);
        assert_eq!(0, requests.borrow().len());

        // Accepts a period end equal to the period start.
        timing.first_contentful_paint = timing.navigation_start;
        recorder.update_metadata(&timing);
        assert_eq!(1, requests.borrow().len());
    }

    #[test]
    fn first_input_delay_update() {
        let mut timing = MonotonicTiming::default();
        let (mut recorder, requests) = new_recorder(&timing, false);

        timing.first_input_delay = Some(ms(10));
        timing.first_input_timestamp = Some(time_ticks_now());
        recorder.update_metadata(&timing);
        assert_eq!(1, requests.borrow().len());
        let timestamp = timing.first_input_timestamp.unwrap();
        let delay = timing.first_input_delay.unwrap();
        assert_eq!(timestamp, requests.borrow()[0].period_start);
        assert_eq!(timestamp + delay, requests.borrow()[0].period_end);
        assert_eq!(
            "PageLoad.InteractiveTiming.FirstInputDelay4",
            requests.borrow()[0].name
        );

        // Updating the first input delay sends another request.
        timing.first_input_delay = Some(ms(11));
        recorder.update_metadata(&timing);
        assert_eq!(2, requests.borrow().len());
        let delay = timing.first_input_delay.unwrap();
        assert_eq!(timestamp, requests.borrow()[1].period_start);
        assert_eq!(timestamp + delay, requests.borrow()[1].period_end);
        assert_eq!(
            "PageLoad.InteractiveTiming.FirstInputDelay4",
            requests.borrow()[1].name
        );

        // If nothing is modified, no request is sent.
        recorder.update_metadata(&timing);
        assert_eq!(2, requests.borrow().len());
    }

    #[test]
    fn first_input_delay_invalid_duration() {
        let mut timing = MonotonicTiming::default();
        let (mut recorder, requests) = new_recorder(&timing, false);

        timing.first_input_timestamp = Some(time_ticks_now());
        timing.first_input_delay = Some(TimeDelta::from_hours(-1));
        recorder.update_metadata(&timing);
        assert_eq!(0, requests.borrow().len());

        // Accepts a period end equal to the period start.
        timing.first_input_delay = Some(ms(0));
        recorder.update_metadata(&timing);
        assert_eq!(1, requests.borrow().len());
    }

    #[test]
    fn main_frame_largest_contentful_paint_update() {
        let mut timing = MonotonicTiming::default();
        let (mut recorder, requests) = new_recorder(&timing, true);

        timing.navigation_start = Some(time_ticks_now() - ms(500));
        timing.frame_largest_contentful_paint = Some(timing.navigation_start.unwrap() + ms(10));
        recorder.update_metadata(&timing);
        assert_eq!(1, requests.borrow().len());
        assert_eq!(
            timing.navigation_start.unwrap(),
            requests.borrow()[0].period_start
        );
        assert_eq!(
            timing.frame_largest_contentful_paint.unwrap(),
            requests.borrow()[0].period_end
        );
        assert_eq!(
            "PageLoad.PaintTiming.NavigationToLargestContentfulPaint2.MainFrame",
            requests.borrow()[0].name
        );
        assert_eq!(10, requests.borrow()[0].value);

        // Updating the largest contentful paint sends another request.
        timing.frame_largest_contentful_paint = Some(timing.navigation_start.unwrap() + ms(20));
        recorder.update_metadata(&timing);
        assert_eq!(2, requests.borrow().len());
        assert_eq!(
            timing.navigation_start.unwrap(),
            requests.borrow()[1].period_start
        );
        assert_eq!(
            timing.frame_largest_contentful_paint.unwrap(),
            requests.borrow()[1].period_end
        );
        assert_eq!(
            "PageLoad.PaintTiming.NavigationToLargestContentfulPaint2.MainFrame",
            requests.borrow()[1].name
        );
        assert_eq!(20, requests.borrow()[1].value);

        // If nothing is modified, no request is sent.
        recorder.update_metadata(&timing);
        assert_eq!(2, requests.borrow().len());
    }

    #[test]
    fn sub_frame_largest_contentful_paint_update() {
        let mut timing = MonotonicTiming::default();
        let (mut recorder, requests) = new_recorder(&timing, false);

        timing.navigation_start = Some(time_ticks_now() - ms(500));
        timing.frame_largest_contentful_paint = Some(timing.navigation_start.unwrap() + ms(10));
        recorder.update_metadata(&timing);
        assert_eq!(1, requests.borrow().len());
        assert_eq!(
            timing.navigation_start.unwrap(),
            requests.borrow()[0].period_start
        );
        assert_eq!(
            timing.frame_largest_contentful_paint.unwrap(),
            requests.borrow()[0].period_end
        );
        assert_eq!(
            "PageLoad.PaintTiming.NavigationToLargestContentfulPaint2.SubFrame",
            requests.borrow()[0].name
        );
        assert_eq!(10, requests.borrow()[0].value);

        // Updating the largest contentful paint sends another request.
        timing.frame_largest_contentful_paint = Some(timing.navigation_start.unwrap() + ms(20));
        recorder.update_metadata(&timing);
        assert_eq!(2, requests.borrow().len());
        assert_eq!(
            timing.navigation_start.unwrap(),
            requests.borrow()[1].period_start
        );
        assert_eq!(
            timing.frame_largest_contentful_paint.unwrap(),
            requests.borrow()[1].period_end
        );
        assert_eq!(
            "PageLoad.PaintTiming.NavigationToLargestContentfulPaint2.SubFrame",
            requests.borrow()[1].name
        );
        assert_eq!(20, requests.borrow()[1].value);

        // If nothing is modified, no request is sent.
        recorder.update_metadata(&timing);
        assert_eq!(2, requests.borrow().len());
    }

    #[test]
    fn frame_largest_contentful_paint_invalid_duration() {
        let mut timing = MonotonicTiming::default();
        let (mut recorder, requests) = new_recorder(&timing, false);

        timing.navigation_start = Some(time_ticks_now());
        // Rejects a negative TimeDelta.
        timing.frame_largest_contentful_paint =
            Some(timing.navigation_start.unwrap() - TimeDelta::from_hours(1));
        recorder.update_metadata(&timing);
        assert_eq!(0, requests.borrow().len());

        // Accepts a zero TimeDelta.
        timing.frame_largest_contentful_paint = timing.navigation_start;
        recorder.update_metadata(&timing);
        assert_eq!(1, requests.borrow().len());
    }

    fn extract_instance_id_from_key(key: i64) -> u32 {
        ((key as u64) >> 32) as u32
    }

    fn extract_interaction_id_from_key(key: i64) -> u32 {
        ((key as u64) & 0xffff_ffff) as u32
    }

    #[test]
    fn interaction_duration_multiple_interactions() {
        let timing = MonotonicTiming::default();
        let (mut recorder, requests) = new_recorder(&timing, false);

        let time_origin = time_ticks_now();

        let interaction1_start = time_origin - ms(500);
        let interaction1_end = time_origin - ms(300);
        recorder.add_interaction_duration_metadata(interaction1_start, interaction1_end);

        assert_eq!(1, requests.borrow().len());
        assert_eq!(interaction1_start, requests.borrow()[0].period_start);
        assert_eq!(interaction1_end, requests.borrow()[0].period_end);

        let interaction2_start = time_origin - ms(200);
        let interaction2_end = time_origin - ms(100);
        recorder.add_interaction_duration_metadata(interaction2_start, interaction2_end);

        assert_eq!(2, requests.borrow().len());
        assert_eq!(interaction2_start, requests.borrow()[1].period_start);
        assert_eq!(interaction2_end, requests.borrow()[1].period_end);

        let key1 = requests.borrow()[0].key;
        let key2 = requests.borrow()[1].key;
        assert_eq!(
            extract_instance_id_from_key(key1),
            extract_instance_id_from_key(key2)
        );
        assert_eq!(1, extract_interaction_id_from_key(key1));
        assert_eq!(2, extract_interaction_id_from_key(key2));
    }

    #[test]
    fn interaction_duration_multiple_recorders() {
        let time_origin = time_ticks_now();

        let interaction1_start = time_origin - ms(500);
        let interaction1_end = time_origin - ms(300);

        let interaction2_start = time_origin - ms(200);
        let interaction2_end = time_origin - ms(100);

        let timing = MonotonicTiming::default();
        let (mut recorder1, requests1) = new_recorder(&timing, false);
        let (mut recorder2, requests2) = new_recorder(&timing, false);

        recorder1.add_interaction_duration_metadata(interaction1_start, interaction1_end);
        recorder2.add_interaction_duration_metadata(interaction2_start, interaction2_end);

        assert_eq!(1, requests1.borrow().len());
        assert_eq!(1, requests2.borrow().len());

        let key1 = requests1.borrow()[0].key;
        let key2 = requests2.borrow()[0].key;
        assert_ne!(
            extract_instance_id_from_key(key1),
            extract_instance_id_from_key(key2)
        );
        assert_eq!(1, extract_interaction_id_from_key(key1));
        assert_eq!(1, extract_interaction_id_from_key(key2));
    }

    #[test]
    fn interaction_duration_invalid_duration() {
        let timing = MonotonicTiming::default();
        let (mut recorder, requests) = new_recorder(&timing, false);

        let time_origin = time_ticks_now();

        // The end time cannot be later than TimeTicks::Now().
        let interaction1_start = time_origin - ms(500);
        let interaction1_end = time_origin + TimeDelta::from_hours(500);
        recorder.add_interaction_duration_metadata(interaction1_start, interaction1_end);
        assert_eq!(0, requests.borrow().len());

        // The end time cannot be earlier than the start time.
        let interaction2_start = time_origin - ms(500);
        let interaction2_end = time_origin - ms(501);
        recorder.add_interaction_duration_metadata(interaction2_start, interaction2_end);
        assert_eq!(0, requests.borrow().len());
    }

    #[test]
    fn interaction_duration_metadata_key_signedness_test() {
        {
            // If instance_id has the high bit set, interaction_id remains intact.
            let instance_id = 0xffff_ffff;
            let interaction_id = 1;
            let key =
                PageTimingMetadataRecorder::<TestApplier>::create_interaction_duration_metadata_key(
                    instance_id,
                    interaction_id,
                );
            assert_eq!(instance_id, extract_instance_id_from_key(key));
            assert_eq!(interaction_id, extract_interaction_id_from_key(key));
        }

        {
            // If interaction_id has the high bit set, instance_id remains intact.
            let instance_id = 1;
            let interaction_id = 0xffff_ffff;
            let key =
                PageTimingMetadataRecorder::<TestApplier>::create_interaction_duration_metadata_key(
                    instance_id,
                    interaction_id,
                );
            assert_eq!(instance_id, extract_instance_id_from_key(key));
            assert_eq!(interaction_id, extract_interaction_id_from_key(key));
        }
    }

    #[test]
    fn interaction_duration_queued_duration_succeed() {
        let timing = MonotonicTiming::default();
        let (mut recorder, requests) = new_recorder(&timing, false);

        let time_origin = time_ticks_now() - TimeDelta::from_secs(1);

        let interaction1_start = time_origin;
        let interaction1_queued = time_origin + ms(200);
        let interaction1_commit_finished = time_origin + ms(300);
        let interaction1_end = time_origin + ms(500);
        recorder.add_interaction_duration_after_queueing_metadata(
            interaction1_start,
            interaction1_queued,
            interaction1_commit_finished,
            interaction1_end,
        );

        assert_eq!(1, requests.borrow().len());
        assert_eq!(interaction1_queued, requests.borrow()[0].period_start);
        assert_eq!(
            interaction1_commit_finished,
            requests.borrow()[0].period_end
        );
    }

    #[test]
    fn interaction_duration_queued_invalid_duration_rejected() {
        let timing = MonotonicTiming::default();
        let (mut recorder, requests) = new_recorder(&timing, false);

        let interaction_start = time_ticks_now() - TimeDelta::from_secs(1);
        let interaction_end = interaction_start + ms(500);

        // A queued timestamp earlier than the start is invalid.
        let mut interaction_queued = interaction_start - ms(100);
        let mut interaction_commit_finished = interaction_start + ms(200);
        recorder.add_interaction_duration_after_queueing_metadata(
            interaction_start,
            interaction_queued,
            interaction_commit_finished,
            interaction_end,
        );
        assert_eq!(0, requests.borrow().len());

        // A commit finish timestamp before the queued one is invalid.
        interaction_queued = interaction_start + ms(200);
        interaction_commit_finished = interaction_start + ms(100);
        recorder.add_interaction_duration_after_queueing_metadata(
            interaction_start,
            interaction_queued,
            interaction_commit_finished,
            interaction_end,
        );
        assert_eq!(0, requests.borrow().len());

        // A commit finish timestamp after the end is invalid.
        interaction_queued = interaction_start + ms(100);
        interaction_commit_finished = interaction_start + ms(600);
        recorder.add_interaction_duration_after_queueing_metadata(
            interaction_start,
            interaction_queued,
            interaction_commit_finished,
            interaction_end,
        );
        assert_eq!(0, requests.borrow().len());
    }

    #[test]
    fn interaction_duration_queued_empty_commit_finish_time_fallback_to_presentation() {
        let timing = MonotonicTiming::default();
        let (mut recorder, requests) = new_recorder(&timing, false);

        let time_origin = time_ticks_now() - TimeDelta::from_secs(1);

        let interaction1_start = time_origin;
        let interaction1_queued = time_origin + ms(200);
        let interaction1_commit_finished = TimeTicks::default();
        let interaction1_end = time_origin + ms(500);
        recorder.add_interaction_duration_after_queueing_metadata(
            interaction1_start,
            interaction1_queued,
            interaction1_commit_finished,
            interaction1_end,
        );

        assert_eq!(1, requests.borrow().len());
        assert_eq!(interaction1_queued, requests.borrow()[0].period_start);
        assert_eq!(interaction1_end, requests.borrow()[0].period_end);
    }
}
