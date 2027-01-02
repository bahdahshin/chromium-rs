// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/viz/public/cpp/compositing/frame_deadline_mojom_traits.{h,cc}`.
//!
//! The C++ `StructTraits<viz::mojom::FrameDeadlineDataView, viz::FrameDeadline>`
//! converts between the mojom struct and `viz::FrameDeadline`. The generated
//! data view of the mojom struct is not in `chromium-mojom`, so [`read`] takes
//! the reads of the data view as the trait [`FrameDeadlineDataView`].

use chromium_base::time::{TimeDelta, TimeTicks};
use components_viz_s3::frame_deadline::FrameDeadline;
use ui_webui_s1::DeserializationError;

/// The reads of `viz::mojom::FrameDeadlineDataView` that `Read` makes.
pub trait FrameDeadlineDataView {
    /// `ReadFrameStartTime`: false if the field is invalid.
    fn read_frame_start_time(&mut self, out: &mut TimeTicks) -> bool;

    /// `ReadFrameInterval`: false if the field is invalid.
    fn read_frame_interval(&mut self, out: &mut TimeDelta) -> bool;

    /// `deadline_in_frames()`.
    fn deadline_in_frames(&self) -> u32;

    /// `use_default_lower_bound_deadline()`.
    fn use_default_lower_bound_deadline(&self) -> bool;
}

/// `StructTraits<...>::frame_start_time`.
pub fn frame_start_time(input: &FrameDeadline) -> TimeTicks {
    input.frame_start_time()
}

/// `StructTraits<...>::deadline_in_frames`.
pub fn deadline_in_frames(input: &FrameDeadline) -> u32 {
    input.deadline_in_frames()
}

/// `StructTraits<...>::frame_interval`.
pub fn frame_interval(input: &FrameDeadline) -> TimeDelta {
    input.frame_interval()
}

/// `StructTraits<...>::use_default_lower_bound_deadline`.
pub fn use_default_lower_bound_deadline(input: &FrameDeadline) -> bool {
    input.use_default_lower_bound_deadline()
}

/// `StructTraits<...>::Read`. Reads the frame start time and the frame interval
/// first. If one of them is invalid, `out` is not changed and the error is
/// returned. Otherwise `out` is set to the new deadline.
pub fn read(
    data: &mut impl FrameDeadlineDataView,
    out: &mut FrameDeadline,
) -> Result<(), DeserializationError> {
    let mut frame_start_time = TimeTicks::default();
    let mut frame_interval = TimeDelta::default();
    if !data.read_frame_start_time(&mut frame_start_time)
        || !data.read_frame_interval(&mut frame_interval)
    {
        return Err(DeserializationError);
    }
    *out = FrameDeadline::new(
        frame_start_time,
        data.deadline_in_frames(),
        frame_interval,
        data.use_default_lower_bound_deadline(),
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A data view that holds the values of a message. A field is invalid when
    /// its `Option` is `None`.
    struct FakeDataView {
        frame_start_time: Option<TimeTicks>,
        frame_interval: Option<TimeDelta>,
        deadline_in_frames: u32,
        use_default_lower_bound_deadline: bool,
        reads: Vec<&'static str>,
    }

    impl FakeDataView {
        fn valid(frame_start_time: TimeTicks, frame_interval: TimeDelta) -> Self {
            Self {
                frame_start_time: Some(frame_start_time),
                frame_interval: Some(frame_interval),
                deadline_in_frames: 3,
                use_default_lower_bound_deadline: true,
                reads: Vec::new(),
            }
        }
    }

    impl FrameDeadlineDataView for FakeDataView {
        fn read_frame_start_time(&mut self, out: &mut TimeTicks) -> bool {
            self.reads.push("frame_start_time");
            match self.frame_start_time {
                Some(value) => {
                    *out = value;
                    true
                }
                None => false,
            }
        }

        fn read_frame_interval(&mut self, out: &mut TimeDelta) -> bool {
            self.reads.push("frame_interval");
            match self.frame_interval {
                Some(value) => {
                    *out = value;
                    true
                }
                None => false,
            }
        }

        fn deadline_in_frames(&self) -> u32 {
            self.deadline_in_frames
        }

        fn use_default_lower_bound_deadline(&self) -> bool {
            self.use_default_lower_bound_deadline
        }
    }

    fn ticks(micros: i64) -> TimeTicks {
        TimeTicks::default() + TimeDelta::from_micros(micros)
    }

    #[test]
    fn getters_return_the_fields() {
        let deadline = FrameDeadline::new(ticks(500), 7, TimeDelta::from_micros(16_000), false);
        assert_eq!(frame_start_time(&deadline), ticks(500));
        assert_eq!(deadline_in_frames(&deadline), 7);
        assert_eq!(frame_interval(&deadline), TimeDelta::from_micros(16_000));
        assert!(!use_default_lower_bound_deadline(&deadline));
    }

    #[test]
    fn read_sets_the_deadline() {
        let mut data = FakeDataView::valid(ticks(1_000), TimeDelta::from_micros(8_000));
        let mut out = FrameDeadline::make_zero();
        assert_eq!(read(&mut data, &mut out), Ok(()));
        assert_eq!(out.frame_start_time(), ticks(1_000));
        assert_eq!(out.deadline_in_frames(), 3);
        assert_eq!(out.frame_interval(), TimeDelta::from_micros(8_000));
        assert!(out.use_default_lower_bound_deadline());
        assert_eq!(data.reads, vec!["frame_start_time", "frame_interval"]);
    }

    #[test]
    fn read_fails_on_an_invalid_frame_start_time_and_keeps_out() {
        let mut data = FakeDataView::valid(ticks(1_000), TimeDelta::from_micros(8_000));
        data.frame_start_time = None;
        let mut out = FrameDeadline::new(ticks(42), 9, TimeDelta::from_micros(1), false);
        assert_eq!(read(&mut data, &mut out), Err(DeserializationError));
        assert_eq!(out.frame_start_time(), ticks(42));
        assert_eq!(out.deadline_in_frames(), 9);
        // The C++ `||` does not read the interval after the start time failed.
        assert_eq!(data.reads, vec!["frame_start_time"]);
    }

    #[test]
    fn read_fails_on_an_invalid_frame_interval() {
        let mut data = FakeDataView::valid(ticks(1_000), TimeDelta::from_micros(8_000));
        data.frame_interval = None;
        let mut out = FrameDeadline::make_zero();
        assert_eq!(read(&mut data, &mut out), Err(DeserializationError));
        assert_eq!(out, FrameDeadline::make_zero());
        assert_eq!(data.reads, vec!["frame_start_time", "frame_interval"]);
    }

    #[test]
    fn read_then_getters_round_trip() {
        let original = FrameDeadline::new(ticks(77), 2, TimeDelta::from_micros(33), true);
        let mut data = FakeDataView {
            frame_start_time: Some(frame_start_time(&original)),
            frame_interval: Some(frame_interval(&original)),
            deadline_in_frames: deadline_in_frames(&original),
            use_default_lower_bound_deadline: use_default_lower_bound_deadline(&original),
            reads: Vec::new(),
        };
        let mut out = FrameDeadline::make_zero();
        assert_eq!(read(&mut data, &mut out), Ok(()));
        assert_eq!(out, original);
    }
}
