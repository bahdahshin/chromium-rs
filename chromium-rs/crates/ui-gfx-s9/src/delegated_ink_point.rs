// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/delegated_ink_point.h` and `.cc`: one point of a delegated ink
//! trail, as the input event gave it.
//!
//! The `TRACE_EVENT_INSTANT` of `MatchesDelegatedInkMetadata` is tracing and is
//! left out. The `friend` of the mojo traits is not needed here: the mojom
//! conversion of this type is not in this slice.

use chromium_base::time::TimeTicks;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s2::geometry::point_f::PointFCc;
use ui_gfx_s8::delegated_ink_metadata::DelegatedInkMetadata;

/// `gfx::DelegatedInkPoint`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DelegatedInkPoint {
    // Location of the input event relative to the root window in device
    // pixels. Scale is device scale factor at time of input.
    point: PointF,
    // Timestamp from the input event.
    timestamp: TimeTicks,
    // Timestamp from the first time the point is painted.
    paint_timestamp: Option<TimeTicks>,
    // Pointer ID from the input event. Used to store all DelegatedInkPoints
    // from the same source together in viz so that they are all candidates for
    // a single delegated ink trail and DelegatedInkPoints from other sources
    // are not.
    pointer_id: i32,
}

impl DelegatedInkPoint {
    /// `DelegatedInkPoint(pt, timestamp, pointer_id)`. The pointer ID defaults to
    /// `i32::MIN`, as in the C++.
    pub fn new(pt: PointF, timestamp: TimeTicks, pointer_id: i32) -> Self {
        Self {
            point: pt,
            timestamp,
            paint_timestamp: None,
            pointer_id,
        }
    }

    /// `DelegatedInkPoint(pt, timestamp)` with the default pointer ID.
    pub fn with_default_pointer_id(pt: PointF, timestamp: TimeTicks) -> Self {
        Self::new(pt, timestamp, i32::MIN)
    }

    /// `point()`.
    pub fn point(&self) -> &PointF {
        &self.point
    }

    /// `timestamp()`.
    pub fn timestamp(&self) -> TimeTicks {
        self.timestamp
    }

    /// `paint_timestamp()`: unset until [`set_paint_timestamp`](Self::set_paint_timestamp).
    pub fn paint_timestamp(&self) -> Option<TimeTicks> {
        self.paint_timestamp
    }

    /// `set_paint_timestamp(ts)`.
    pub fn set_paint_timestamp(&mut self, ts: TimeTicks) {
        self.paint_timestamp = Some(ts);
    }

    /// `pointer_id()`.
    pub fn pointer_id(&self) -> i32 {
        self.pointer_id
    }

    /// `trace_id()`: the microseconds of the timestamp, with the top bit
    /// cleared so that it does not match `DelegatedInkMetadata::trace_id()`.
    pub fn trace_id(&self) -> u64 {
        (self.timestamp.since_origin().in_micros() as u64) & 0x7fff_ffff_ffff_ffff
    }

    /// `ToString`: `point: <point>, timestamp: <micros>, pointer_id: <id>`.
    pub fn to_string_cc(&self) -> String {
        format!(
            "point: {}, timestamp: {}, pointer_id: {}",
            self.point.to_string_cc(),
            self.timestamp.since_origin().in_micros(),
            self.pointer_id
        )
    }

    /// `MatchesDelegatedInkMetadata`: true if the metadata has the same
    /// timestamp and a point within √2 of this one. `None` never matches.
    pub fn matches_delegated_ink_metadata(&self, metadata: Option<&DelegatedInkMetadata>) -> bool {
        // The maximum difference allowed when comparing a DelegatedInkPoint
        // `point_` to the `point_` on a DelegatedInkMetadata. Some precision
        // loss can occur when moving between coordinate spaces in the browser
        // and renderer, particularly when the device scale factor is not a
        // whole number. The allowed difference is the square root of 2, which
        // is derived from the maximum allowed difference of 1px in each
        // direction.
        const EPSILON: f32 = 1.4143;
        let Some(metadata) = metadata else {
            return false;
        };
        self.timestamp == metadata.timestamp()
            && self.point.is_within_distance(metadata.point(), EPSILON)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui_gfx_s2::geometry::rect_f::RectF;

    fn ticks(micros: i64) -> TimeTicks {
        TimeTicks::from_origin(chromium_base::time::TimeDelta::from_micros(micros))
    }

    #[test]
    fn to_string_and_trace_id_follow_the_timestamp() {
        let mut point = DelegatedInkPoint::new(PointF::new(1.5, 2.0), ticks(1234), 7);
        assert_eq!(
            point.to_string_cc(),
            "point: 1.5,2, timestamp: 1234, pointer_id: 7"
        );
        assert_eq!(point.trace_id(), 1234);
        assert_eq!(point.paint_timestamp(), None);
        point.set_paint_timestamp(ticks(2000));
        assert_eq!(point.paint_timestamp(), Some(ticks(2000)));
        assert_eq!(point.pointer_id(), 7);
    }

    #[test]
    fn default_pointer_id_is_the_minimum_int() {
        let point = DelegatedInkPoint::with_default_pointer_id(PointF::new(0.0, 0.0), ticks(0));
        assert_eq!(point.pointer_id(), i32::MIN);
    }

    #[test]
    fn matches_metadata_with_the_same_timestamp_and_a_point_within_root_two() {
        let point = DelegatedInkPoint::new(PointF::new(10.0, 10.0), ticks(500), 1);
        let area = RectF::default();
        let near =
            DelegatedInkMetadata::new(PointF::new(11.0, 10.0), 2.0, 0, ticks(500), area, false);
        assert!(point.matches_delegated_ink_metadata(Some(&near)));
        let far =
            DelegatedInkMetadata::new(PointF::new(12.0, 10.0), 2.0, 0, ticks(500), area, false);
        assert!(!point.matches_delegated_ink_metadata(Some(&far)));
        let other_time =
            DelegatedInkMetadata::new(PointF::new(10.0, 10.0), 2.0, 0, ticks(501), area, false);
        assert!(!point.matches_delegated_ink_metadata(Some(&other_time)));
        assert!(!point.matches_delegated_ink_metadata(None));
    }
}
