// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/viz/public/cpp/compositing/frame_timing_details_mojom_traits.{h,cc}`.
//!
//! The C++ `StructTraits<viz::mojom::FrameTimingDetailsDataView,
//! viz::FrameTimingDetails>` converts between the mojom struct and
//! `viz::FrameTimingDetails`. `components/viz/common/frame_timing_details.h` is
//! not ported by any crate yet, so the struct is ported here, with the same
//! fields, as the C++ struct has them. The generated data view of the mojom
//! struct is not in `chromium-mojom`, so [`read`] takes its reads as the trait
//! [`FrameTimingDetailsDataView`].
//!
//! The getters return the C++ types. The typemaps of the C++ (`gfx::SwapTimings`
//! and the others) are done by the caller of the data view.

use chromium_base::time::TimeTicks;
use components_viz_s2::begin_frame_args::BeginFrameId;
use ui_gfx_s1::presentation_feedback::PresentationFeedback;
use ui_gfx_s3::swap_result::SwapTimings;

/// `viz::FrameTimingDetails`. The default has every time unset.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameTimingDetails {
    /// When viz received the frame from the client.
    pub received_compositor_frame_timestamp: TimeTicks,
    /// When a parent surface embedded the frame.
    pub embedded_frame_timestamp: TimeTicks,
    /// When the draw of the frame started.
    pub draw_start_timestamp: TimeTicks,
    /// `gfx::SwapTimings`.
    pub swap_timings: SwapTimings,
    /// `gfx::PresentationFeedback`.
    pub presentation_feedback: PresentationFeedback,
    /// The BeginFrame of the frame.
    pub frame_id: BeginFrameId,
    /// When the display tree started to update.
    pub start_update_display_tree: TimeTicks,
    /// When the draw started to prepare.
    pub start_prepare_to_draw: TimeTicks,
    /// When the layers started to draw.
    pub start_draw_layers: TimeTicks,
    /// When the compositor frame was submitted.
    pub submit_compositor_frame: TimeTicks,
}

/// The reads of `viz::mojom::FrameTimingDetailsDataView` that `Read` makes. Each
/// read returns false if its field is invalid.
pub trait FrameTimingDetailsDataView {
    /// `ReadReceivedCompositorFrameTimestamp`.
    fn read_received_compositor_frame_timestamp(&mut self, out: &mut TimeTicks) -> bool;

    /// `ReadEmbeddedFrameTimestamp`.
    fn read_embedded_frame_timestamp(&mut self, out: &mut TimeTicks) -> bool;

    /// `ReadDrawStartTimestamp`.
    fn read_draw_start_timestamp(&mut self, out: &mut TimeTicks) -> bool;

    /// `ReadSwapTimings`.
    fn read_swap_timings(&mut self, out: &mut SwapTimings) -> bool;

    /// `ReadPresentationFeedback`.
    fn read_presentation_feedback(&mut self, out: &mut PresentationFeedback) -> bool;

    /// `ReadFrameId`.
    fn read_frame_id(&mut self, out: &mut BeginFrameId) -> bool;

    /// `ReadStartUpdateDisplayTree`.
    fn read_start_update_display_tree(&mut self, out: &mut TimeTicks) -> bool;

    /// `ReadStartPrepareToDraw`.
    fn read_start_prepare_to_draw(&mut self, out: &mut TimeTicks) -> bool;

    /// `ReadStartDrawLayers`.
    fn read_start_draw_layers(&mut self, out: &mut TimeTicks) -> bool;

    /// `ReadSubmitCompositorFrame`.
    fn read_submit_compositor_frame(&mut self, out: &mut TimeTicks) -> bool;
}

/// `StructTraits<...>::received_compositor_frame_timestamp`.
pub fn received_compositor_frame_timestamp(details: &FrameTimingDetails) -> TimeTicks {
    details.received_compositor_frame_timestamp
}

/// `StructTraits<...>::embedded_frame_timestamp`.
pub fn embedded_frame_timestamp(details: &FrameTimingDetails) -> TimeTicks {
    details.embedded_frame_timestamp
}

/// `StructTraits<...>::draw_start_timestamp`.
pub fn draw_start_timestamp(details: &FrameTimingDetails) -> TimeTicks {
    details.draw_start_timestamp
}

/// `StructTraits<...>::swap_timings`.
pub fn swap_timings(details: &FrameTimingDetails) -> SwapTimings {
    details.swap_timings
}

/// `StructTraits<...>::presentation_feedback`.
pub fn presentation_feedback(details: &FrameTimingDetails) -> PresentationFeedback {
    details.presentation_feedback
}

/// `StructTraits<...>::frame_id`.
pub fn frame_id(details: &FrameTimingDetails) -> BeginFrameId {
    details.frame_id
}

/// `StructTraits<...>::start_update_display_tree`.
pub fn start_update_display_tree(details: &FrameTimingDetails) -> TimeTicks {
    details.start_update_display_tree
}

/// `StructTraits<...>::start_prepare_to_draw`.
pub fn start_prepare_to_draw(details: &FrameTimingDetails) -> TimeTicks {
    details.start_prepare_to_draw
}

/// `StructTraits<...>::start_draw_layers`.
pub fn start_draw_layers(details: &FrameTimingDetails) -> TimeTicks {
    details.start_draw_layers
}

/// `StructTraits<...>::submit_compositor_frame`.
pub fn submit_compositor_frame(details: &FrameTimingDetails) -> TimeTicks {
    details.submit_compositor_frame
}

/// `StructTraits<...>::Read`. The reads are made in the order of the C++, and
/// the first one that fails ends them. Like the C++, the fields that were read
/// before that are already written to `out`.
pub fn read(data: &mut impl FrameTimingDetailsDataView, out: &mut FrameTimingDetails) -> bool {
    data.read_received_compositor_frame_timestamp(&mut out.received_compositor_frame_timestamp)
        && data.read_embedded_frame_timestamp(&mut out.embedded_frame_timestamp)
        && data.read_draw_start_timestamp(&mut out.draw_start_timestamp)
        && data.read_swap_timings(&mut out.swap_timings)
        && data.read_presentation_feedback(&mut out.presentation_feedback)
        && data.read_frame_id(&mut out.frame_id)
        && data.read_start_update_display_tree(&mut out.start_update_display_tree)
        && data.read_start_prepare_to_draw(&mut out.start_prepare_to_draw)
        && data.read_start_draw_layers(&mut out.start_draw_layers)
        && data.read_submit_compositor_frame(&mut out.submit_compositor_frame)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    /// A data view that takes the value of each field from `values`, in the
    /// order of the reads. A read of the field at index `fail_at` returns false.
    struct FakeDataView {
        fail_at: Option<usize>,
        calls: Vec<usize>,
        frame_id: BeginFrameId,
        swap_timings: SwapTimings,
        presentation_feedback: PresentationFeedback,
        timestamp: TimeTicks,
    }

    impl FakeDataView {
        fn new(fail_at: Option<usize>) -> Self {
            Self {
                fail_at,
                calls: Vec::new(),
                frame_id: BeginFrameId::new(5, 9),
                swap_timings: SwapTimings {
                    swap_start: TimeTicks::default() + TimeDelta::from_micros(11),
                    ..SwapTimings::default()
                },
                presentation_feedback: PresentationFeedback {
                    timestamp: TimeTicks::default() + TimeDelta::from_micros(13),
                    ..PresentationFeedback::default()
                },
                timestamp: TimeTicks::default() + TimeDelta::from_micros(7),
            }
        }

        /// Records the read of field `index`, and returns false if it fails.
        fn step(&mut self, index: usize) -> bool {
            self.calls.push(index);
            self.fail_at != Some(index)
        }
    }

    impl FrameTimingDetailsDataView for FakeDataView {
        fn read_received_compositor_frame_timestamp(&mut self, out: &mut TimeTicks) -> bool {
            let ok = self.step(0);
            *out = self.timestamp;
            ok
        }

        fn read_embedded_frame_timestamp(&mut self, out: &mut TimeTicks) -> bool {
            let ok = self.step(1);
            *out = self.timestamp;
            ok
        }

        fn read_draw_start_timestamp(&mut self, out: &mut TimeTicks) -> bool {
            let ok = self.step(2);
            *out = self.timestamp;
            ok
        }

        fn read_swap_timings(&mut self, out: &mut SwapTimings) -> bool {
            let ok = self.step(3);
            *out = self.swap_timings;
            ok
        }

        fn read_presentation_feedback(&mut self, out: &mut PresentationFeedback) -> bool {
            let ok = self.step(4);
            *out = self.presentation_feedback;
            ok
        }

        fn read_frame_id(&mut self, out: &mut BeginFrameId) -> bool {
            let ok = self.step(5);
            *out = self.frame_id;
            ok
        }

        fn read_start_update_display_tree(&mut self, out: &mut TimeTicks) -> bool {
            let ok = self.step(6);
            *out = self.timestamp;
            ok
        }

        fn read_start_prepare_to_draw(&mut self, out: &mut TimeTicks) -> bool {
            let ok = self.step(7);
            *out = self.timestamp;
            ok
        }

        fn read_start_draw_layers(&mut self, out: &mut TimeTicks) -> bool {
            let ok = self.step(8);
            *out = self.timestamp;
            ok
        }

        fn read_submit_compositor_frame(&mut self, out: &mut TimeTicks) -> bool {
            let ok = self.step(9);
            *out = self.timestamp;
            ok
        }
    }

    #[test]
    fn getters_return_the_fields() {
        let details = FrameTimingDetails {
            received_compositor_frame_timestamp: TimeTicks::default() + TimeDelta::from_micros(1),
            embedded_frame_timestamp: TimeTicks::default() + TimeDelta::from_micros(2),
            draw_start_timestamp: TimeTicks::default() + TimeDelta::from_micros(3),
            swap_timings: SwapTimings {
                gpu_task_ready: TimeTicks::default() + TimeDelta::from_micros(4),
                ..SwapTimings::default()
            },
            presentation_feedback: PresentationFeedback {
                flags: 6,
                ..PresentationFeedback::default()
            },
            frame_id: BeginFrameId::new(8, 10),
            start_update_display_tree: TimeTicks::default() + TimeDelta::from_micros(11),
            start_prepare_to_draw: TimeTicks::default() + TimeDelta::from_micros(12),
            start_draw_layers: TimeTicks::default() + TimeDelta::from_micros(13),
            submit_compositor_frame: TimeTicks::default() + TimeDelta::from_micros(14),
        };
        assert_eq!(
            received_compositor_frame_timestamp(&details),
            details.received_compositor_frame_timestamp
        );
        assert_eq!(
            embedded_frame_timestamp(&details),
            details.embedded_frame_timestamp
        );
        assert_eq!(draw_start_timestamp(&details), details.draw_start_timestamp);
        assert_eq!(swap_timings(&details), details.swap_timings);
        assert_eq!(
            presentation_feedback(&details),
            details.presentation_feedback
        );
        assert_eq!(frame_id(&details), BeginFrameId::new(8, 10));
        assert_eq!(
            start_update_display_tree(&details),
            details.start_update_display_tree
        );
        assert_eq!(
            start_prepare_to_draw(&details),
            details.start_prepare_to_draw
        );
        assert_eq!(start_draw_layers(&details), details.start_draw_layers);
        assert_eq!(
            submit_compositor_frame(&details),
            details.submit_compositor_frame
        );
    }

    #[test]
    fn read_reads_every_field_in_order() {
        let mut data = FakeDataView::new(None);
        let mut out = FrameTimingDetails::default();
        assert!(read(&mut data, &mut out));
        assert_eq!(data.calls, (0..10).collect::<Vec<_>>());
        assert_eq!(out.received_compositor_frame_timestamp, data.timestamp);
        assert_eq!(out.swap_timings, data.swap_timings);
        assert_eq!(out.presentation_feedback, data.presentation_feedback);
        assert_eq!(out.frame_id, BeginFrameId::new(5, 9));
        assert_eq!(out.submit_compositor_frame, data.timestamp);
    }

    #[test]
    fn read_stops_at_the_first_invalid_field() {
        let mut data = FakeDataView::new(Some(3));
        let mut out = FrameTimingDetails::default();
        assert!(!read(&mut data, &mut out));
        // Reads 0 to 3 were made, and no read after the failing one.
        assert_eq!(data.calls, vec![0, 1, 2, 3]);
        // The fields before the failing read are already set, as in C++.
        assert_eq!(out.received_compositor_frame_timestamp, data.timestamp);
        assert_eq!(out.draw_start_timestamp, data.timestamp);
        assert_eq!(out.frame_id, BeginFrameId::default());
        assert_eq!(out.submit_compositor_frame, TimeTicks::default());
    }

    #[test]
    fn read_fails_on_the_last_field() {
        let mut data = FakeDataView::new(Some(9));
        let mut out = FrameTimingDetails::default();
        assert!(!read(&mut data, &mut out));
        assert_eq!(data.calls, (0..10).collect::<Vec<_>>());
    }
}
