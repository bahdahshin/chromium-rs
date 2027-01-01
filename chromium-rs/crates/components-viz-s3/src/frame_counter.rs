// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/viz/service/frame_sinks/frame_counter.{h,cc}`.
//!
//! The data of the mojom `FrameCountingData` and `FrameCountingPerSinkData` of
//! `frame_sinks_metrics_recorder.mojom` are not generated in `chromium-mojom`.
//! They are plain structs here, with the same fields and types.

use chromium_base::time::{TimeDelta, TimeTicks};
use components_viz_s2::frame_sink_id::FrameSinkId;
use std::collections::BTreeMap;

/// `kMaxFrameRecords`: the number of buckets that are expected in a session.
const MAX_FRAME_RECORDS: usize = 1800;

/// `mojom::FrameCountingPerSinkData`: the presented frames of one frame sink.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameCountingPerSinkData {
    pub is_root: bool,
    pub debug_label: String,
    /// The bucket index of the first entry of `presented_frames`.
    pub start_bucket: u16,
    /// The presented frames of each bucket, counted from `start_bucket`.
    pub presented_frames: Vec<u16>,
}

/// `mojom::FrameCountingData`: the data of all frame sinks, in the order of
/// their ids.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameCountingData {
    pub per_sink_data: Vec<FrameCountingPerSinkData>,
}

/// `viz::FrameCounter`: counts the presented frames of each frame sink in
/// buckets of time, from a start time.
#[derive(Debug)]
pub struct FrameCounter {
    /// When the frame counting started.
    start_time: TimeTicks,
    /// The size of one bucket.
    bucket_size: TimeDelta,
    frame_sink_data: BTreeMap<FrameSinkId, FrameCountingPerSinkData>,
}

impl FrameCounter {
    /// `FrameCounter(start_time, bucket_size)`.
    pub fn new(start_time: TimeTicks, bucket_size: TimeDelta) -> Self {
        Self {
            start_time,
            bucket_size,
            frame_sink_data: BTreeMap::new(),
        }
    }

    /// `AddFrameSink(frame_sink_id, is_root, debug_label)`. The frame sink must
    /// not have been added yet.
    ///
    /// # Panics
    ///
    /// Panics if the frame sink was added before, as the C++ `CHECK` does.
    pub fn add_frame_sink(&mut self, frame_sink_id: FrameSinkId, is_root: bool, debug_label: &str) {
        assert!(
            !self.frame_sink_data.contains_key(&frame_sink_id),
            "the frame sink was added before"
        );
        self.frame_sink_data.insert(
            frame_sink_id,
            FrameCountingPerSinkData {
                is_root,
                debug_label: debug_label.to_string(),
                start_bucket: 0,
                presented_frames: Vec::with_capacity(MAX_FRAME_RECORDS),
            },
        );
    }

    /// `AddPresentedFrame(frame_sink_id, present_timestamp)`.
    ///
    /// A frame before the start time is ignored. So is a frame of a frame sink
    /// that was not added, for which a debug assertion fails. A frame in a bucket
    /// before the first counted bucket is ignored too.
    pub fn add_presented_frame(
        &mut self,
        frame_sink_id: FrameSinkId,
        present_timestamp: TimeTicks,
    ) {
        let start_time = self.start_time;
        let bucket_secs = self.bucket_size.in_secs();
        let Some(per_sink_data) = self.frame_sink_data.get_mut(&frame_sink_id) else {
            debug_assert!(
                false,
                "a frame was presented by a frame sink that was not added"
            );
            return;
        };
        if start_time > present_timestamp {
            // The C++ logs a warning here.
            return;
        }
        // Integer seconds, as `InSeconds()` gives them.
        let Some(bucket_index) = (present_timestamp - start_time)
            .in_secs()
            .checked_div(bucket_secs)
            .and_then(|index| usize::try_from(index).ok())
        else {
            debug_assert!(false, "the bucket size must be at least one second");
            return;
        };
        debug_assert!(bucket_index < MAX_FRAME_RECORDS);

        if per_sink_data.presented_frames.is_empty() {
            assert!(
                bucket_index < usize::from(u16::MAX),
                "the first bucket does not fit in a uint16"
            );
            // The first bucket fits in a uint16, checked just above.
            per_sink_data.start_bucket = u16::try_from(bucket_index).unwrap_or(u16::MAX);
        }
        let Some(relative_index) =
            bucket_index.checked_sub(usize::from(per_sink_data.start_bucket))
        else {
            return;
        };
        if relative_index >= per_sink_data.presented_frames.len() {
            per_sink_data.presented_frames.resize(relative_index + 1, 0);
        }
        if let Some(count) = per_sink_data.presented_frames.get_mut(relative_index) {
            // Wraps, as the C++ uint16 increment does.
            *count = count.wrapping_add(1);
        }
    }

    /// `TakeData()`: returns the counted frames of all frame sinks, in the order of
    /// their ids, and forgets them.
    pub fn take_data(&mut self) -> FrameCountingData {
        let per_sink_data = std::mem::take(&mut self.frame_sink_data)
            .into_values()
            .collect();
        FrameCountingData { per_sink_data }
    }

    /// `SetFrameSinkDebugLabel(frame_sink_id, debug_label)`. A label set before
    /// the frame sink is added is ignored: `add_frame_sink` sets the label.
    pub fn set_frame_sink_debug_label(&mut self, frame_sink_id: FrameSinkId, debug_label: &str) {
        if let Some(per_sink_data) = self.frame_sink_data.get_mut(&frame_sink_id) {
            per_sink_data.debug_label = debug_label.to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sink(n: u32) -> FrameSinkId {
        FrameSinkId::new(1, n)
    }

    /// A counter that starts at 100 seconds and has one-second buckets.
    fn counter() -> FrameCounter {
        FrameCounter::new(
            TimeTicks::from_origin(TimeDelta::from_secs(100)),
            TimeDelta::from_secs(1),
        )
    }

    fn at(seconds_after_start: f64) -> TimeTicks {
        TimeTicks::from_origin(TimeDelta::from_secs(100))
            + TimeDelta::from_micros((seconds_after_start * 1_000_000.0) as i64)
    }

    #[test]
    fn frames_are_counted_per_bucket_from_the_first_bucket() {
        let mut c = counter();
        c.add_frame_sink(sink(1), true, "root");
        c.add_presented_frame(sink(1), at(0.5));
        c.add_presented_frame(sink(1), at(0.9));
        c.add_presented_frame(sink(1), at(2.5));
        let data = c.take_data();
        assert_eq!(
            data.per_sink_data,
            [FrameCountingPerSinkData {
                is_root: true,
                debug_label: "root".to_string(),
                start_bucket: 0,
                presented_frames: vec![2, 0, 1],
            }]
        );
    }

    #[test]
    fn start_bucket_is_the_bucket_of_the_first_frame() {
        let mut c = counter();
        c.add_frame_sink(sink(1), false, "");
        c.add_presented_frame(sink(1), at(3.2));
        c.add_presented_frame(sink(1), at(3.7));
        let data = c.take_data();
        assert_eq!(data.per_sink_data[0].start_bucket, 3);
        assert_eq!(data.per_sink_data[0].presented_frames, [2]);
    }

    #[test]
    fn frame_before_the_start_time_is_ignored() {
        let mut c = counter();
        c.add_frame_sink(sink(1), false, "");
        c.add_presented_frame(sink(1), at(-1.0));
        assert!(c.take_data().per_sink_data[0].presented_frames.is_empty());
    }

    #[test]
    fn frame_before_the_first_counted_bucket_is_ignored() {
        let mut c = counter();
        c.add_frame_sink(sink(1), false, "");
        c.add_presented_frame(sink(1), at(5.0));
        c.add_presented_frame(sink(1), at(2.0));
        let data = c.take_data();
        assert_eq!(data.per_sink_data[0].start_bucket, 5);
        assert_eq!(data.per_sink_data[0].presented_frames, [1]);
    }

    #[test]
    fn take_data_is_ordered_by_id_and_clears_the_counter() {
        let mut c = counter();
        c.add_frame_sink(sink(9), false, "nine");
        c.add_frame_sink(sink(2), true, "two");
        let data = c.take_data();
        let labels: Vec<&str> = data
            .per_sink_data
            .iter()
            .map(|d| d.debug_label.as_str())
            .collect();
        assert_eq!(labels, ["two", "nine"]);
        assert!(c.take_data().per_sink_data.is_empty());
    }

    #[test]
    fn debug_label_set_before_adding_is_ignored() {
        let mut c = counter();
        c.set_frame_sink_debug_label(sink(1), "early");
        c.add_frame_sink(sink(1), false, "first");
        c.set_frame_sink_debug_label(sink(1), "later");
        assert_eq!(c.take_data().per_sink_data[0].debug_label, "later");
    }

    #[test]
    #[should_panic(expected = "added before")]
    fn adding_a_frame_sink_twice_panics() {
        let mut c = counter();
        c.add_frame_sink(sink(1), false, "");
        c.add_frame_sink(sink(1), false, "");
    }
}
