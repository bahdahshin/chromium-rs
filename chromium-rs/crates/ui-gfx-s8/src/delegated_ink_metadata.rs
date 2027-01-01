// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/delegated_ink_metadata.h` and `.cc`: the metadata of a delegated ink
//! trail, which the renderer sends to the compositor.

use chromium_base::time::TimeTicks;
use third_party_api::skia::Color as SkColor;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s2::geometry::point_f::PointFCc;
use ui_gfx_s2::geometry::rect_f::RectF;

/// `kMaximumNumberOfDelegatedInkPoints`.
pub const MAXIMUM_NUMBER_OF_DELEGATED_INK_POINTS: i32 = 128;

/// `gfx::DelegatedInkMetadata`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DelegatedInkMetadata {
    /// Location of the pointerevent relative to the root frame.
    point: PointF,
    /// Width of the trail, in physical pixels.
    diameter: f64,
    /// Color to draw the ink trail.
    color: SkColor,
    /// Timestamp from the pointerevent for the ink point.
    timestamp: TimeTicks,
    /// The rect to clip the ink trail to, defaults to the containing viewport.
    presentation_area: RectF,
    /// Frame time of the layer tree that this metadata is on.
    frame_time: TimeTicks,
    /// True if the left mouse button is up or if a stylus with hovering
    /// capabilities is hovering over the screen.
    is_hovering: bool,
    /// Id of the render pass that will have the delegated ink drawn on top of.
    /// Only used within the gpu process, not serialized over mojo.
    render_pass_id: u64,
}

impl DelegatedInkMetadata {
    /// The constructor without a frame time or render pass id. Both are zero.
    pub fn new(
        point: PointF,
        diameter: f64,
        color: SkColor,
        timestamp: TimeTicks,
        area: RectF,
        hovering: bool,
    ) -> Self {
        Self {
            point,
            diameter,
            color,
            timestamp,
            presentation_area: area,
            is_hovering: hovering,
            ..Self::default()
        }
    }

    /// The constructor with a frame time and a render pass id.
    #[allow(clippy::too_many_arguments)]
    pub fn with_frame_time(
        point: PointF,
        diameter: f64,
        color: SkColor,
        timestamp: TimeTicks,
        area: RectF,
        frame_time: TimeTicks,
        hovering: bool,
        render_pass_id: u64,
    ) -> Self {
        Self {
            point,
            diameter,
            color,
            timestamp,
            presentation_area: area,
            frame_time,
            is_hovering: hovering,
            render_pass_id,
        }
    }

    pub fn point(&self) -> &PointF {
        &self.point
    }

    pub fn diameter(&self) -> f64 {
        self.diameter
    }

    pub fn color(&self) -> SkColor {
        self.color
    }

    pub fn timestamp(&self) -> TimeTicks {
        self.timestamp
    }

    pub fn presentation_area(&self) -> &RectF {
        &self.presentation_area
    }

    pub fn frame_time(&self) -> TimeTicks {
        self.frame_time
    }

    pub fn render_pass_id(&self) -> u64 {
        self.render_pass_id
    }

    pub fn is_hovering(&self) -> bool {
        self.is_hovering
    }

    pub fn set_render_pass_id(&mut self, render_pass_id: u64) {
        self.render_pass_id = render_pass_id;
    }

    pub fn set_frame_time(&mut self, frame_time: TimeTicks) {
        self.frame_time = frame_time;
    }

    /// An id for tracing. The top bit is set, so that it does not match
    /// `DelegatedInkPoint::trace_id()`. The microseconds of the timestamp make
    /// it unique per metadata.
    pub fn trace_id(&self) -> u64 {
        // `as` keeps the bits of a negative value, as the C++ cast does.
        (self.timestamp.since_origin().in_micros() as u64) | (1u64 << 63)
    }

    /// `DelegatedInkMetadata::ToString`.
    pub fn to_string_cc(&self) -> String {
        format!(
            "point: {}, diameter: {:.6}, color: {}, timestamp: {}, presentation_area: {}, frame_time: {}, is_hovering: {}",
            self.point.to_string_cc(),
            self.diameter,
            self.color,
            self.timestamp.since_origin().in_micros(),
            self.presentation_area,
            self.frame_time.since_origin().in_micros(),
            i32::from(self.is_hovering),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    #[test]
    fn default_has_zero_fields() {
        let metadata = DelegatedInkMetadata::default();
        assert_eq!(0, metadata.render_pass_id());
        assert!(!metadata.is_hovering());
        assert_eq!(0.0, metadata.diameter());
    }

    #[test]
    fn two_constructors_agree_without_frame_time() {
        let timestamp = TimeTicks::from_origin(TimeDelta::from_micros(5_000));
        let area = RectF::from_xywh(1.0, 2.0, 3.0, 4.0);
        let a =
            DelegatedInkMetadata::new(PointF::new(1.0, 2.0), 3.0, 0xff00ff, timestamp, area, true);
        let b = DelegatedInkMetadata::with_frame_time(
            PointF::new(1.0, 2.0),
            3.0,
            0xff00ff,
            timestamp,
            area,
            TimeTicks::default(),
            true,
            0,
        );
        assert_eq!(a, b);
    }

    #[test]
    fn trace_id_sets_the_top_bit_and_uses_microseconds() {
        let metadata = DelegatedInkMetadata::new(
            PointF::default(),
            1.0,
            0,
            TimeTicks::from_origin(TimeDelta::from_micros(42)),
            RectF::default(),
            false,
        );
        assert_eq!((1u64 << 63) | 42, metadata.trace_id());
    }

    #[test]
    fn to_string_has_the_cc_fields() {
        let metadata = DelegatedInkMetadata::with_frame_time(
            PointF::new(10.0, 40.0),
            2.5,
            0x010203,
            TimeTicks::from_origin(TimeDelta::from_micros(7)),
            RectF::from_xywh(0.0, 0.0, 5.0, 6.0),
            TimeTicks::from_origin(TimeDelta::from_micros(9)),
            true,
            3,
        );
        assert_eq!(
            "point: 10,40, diameter: 2.500000, color: 66051, timestamp: 7, presentation_area: 0,0 5x6, frame_time: 9, is_hovering: 1",
            metadata.to_string_cc()
        );
    }
}
