// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash::FastInkPoints`: a collection of trajectory points for the low-latency
//! palette tools, with fade-out, gaps between strokes, undo and a linear
//! predictor for the points that come next.

use std::collections::VecDeque;

use chromium_base::time::{TimeDelta, TimeTicks};
use third_party_api::skia::{color_set_a, color_set_rgb, Color};
use ui_gfx_s1::geometry::point_f::{scale_point, PointF};
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;
use ui_gfx_s1::geometry::Size;
use ui_gfx_s2::geometry::rect::Rect;
use ui_gfx_s2::geometry::rect_conversions::to_enclosing_rect;
use ui_gfx_s2::geometry::rect_f::{bounding_rect, RectF};

/// `kDefaultPointColor` of fast_ink_points.cc: `SkColorSetRGB(0x42, 0x85, 0xF4)`.
const DEFAULT_POINT_COLOR: Color = color_set_rgb(0x42, 0x85, 0xF4);
/// `kDefaultOpacity` of fast_ink_points.cc.
const DEFAULT_OPACITY: u8 = 0xCC;
/// `kMaxPredictionScaleSpeed` of `FastInkPoints::Predict`, a `float`.
const MAX_PREDICTION_SCALE_SPEED: f32 = 1e-5;
/// `kMaxPointIntervalMs` of `FastInkPoints::Predict`.
const MAX_POINT_INTERVAL_MS: i64 = 10;
/// `kPredictionIntervalMs` of `FastInkPoints::Predict`.
const PREDICTION_INTERVAL_MS: i64 = 5;
/// Number of real points that the predictor reads.
const PREDICTION_HISTORY: usize = 4;
/// `Predict` stops after this many predicted points.
const PREDICTED_POINT_LIMIT: i32 = 3;

/// `FastInkPoints::FastInkPoint`: one point of a trajectory.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FastInkPoint {
    /// Location of the point.
    pub location: PointF,
    /// Time at which the point was added.
    pub time: TimeTicks,
    /// Colour of the point.
    pub color: Color,
    /// True when there is a gap after this point.
    pub gap_after: bool,
}

impl Default for FastInkPoint {
    /// The C++ default member values: origin, null time, the default colour
    /// and no gap.
    fn default() -> Self {
        Self {
            location: PointF::default(),
            time: TimeTicks::default(),
            color: FastInkPoints::DEFAULT_COLOR,
            gap_after: false,
        }
    }
}

/// `TimeDelta::is_zero()`, which `chromium_base::time::TimeDelta` does not have.
pub(crate) trait TimeDeltaIsZero {
    /// `base::TimeDelta::is_zero()`.
    fn is_zero(&self) -> bool;
}

impl TimeDeltaIsZero for TimeDelta {
    fn is_zero(&self) -> bool {
        *self == TimeDelta::ZERO
    }
}

/// `base::TimeDelta::ToDouble()`: infinite values map to the infinities.
fn time_delta_to_double(delta: TimeDelta) -> f64 {
    if delta.is_infinite() {
        if delta.in_micros() < 0 {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        }
    } else {
        delta.in_micros() as f64
    }
}

/// `TimeDelta / TimeDelta`, which is `ToDouble() / a.ToDouble()`.
pub(crate) fn time_delta_ratio(numerator: TimeDelta, denominator: TimeDelta) -> f64 {
    time_delta_to_double(numerator) / time_delta_to_double(denominator)
}

/// `TimeDelta * double`: the product of the tick count and the factor, cut
/// towards zero and limited to the range of the tick count.
pub(crate) fn time_delta_mul_f64(delta: TimeDelta, factor: f64) -> TimeDelta {
    TimeDelta::from_micros((delta.in_micros() as f64 * factor) as i64)
}

/// `ash::FastInkPoints`.
///
/// Methods that the C++ guards with a `DCHECK` on an empty collection return
/// the default point or an empty rectangle instead.
#[derive(Debug)]
pub struct FastInkPoints {
    /// Time after which a point fades out. Zero means no fade-out.
    life_duration: TimeDelta,
    /// The points, oldest first.
    points: VecDeque<FastInkPoint>,
    /// The latest time of the collection of points. This gets updated when new
    /// points are added or when `move_forward_to_time` is called.
    collection_latest_time: TimeTicks,
}

impl FastInkPoints {
    /// `FastInkPoints::kDefaultColor`: `kDefaultPointColor` with alpha 0xCC.
    pub const DEFAULT_COLOR: Color = color_set_a(DEFAULT_POINT_COLOR, DEFAULT_OPACITY);

    /// `FastInkPoints(base::TimeDelta life_duration)`. Zero means no fade-out.
    pub fn new(life_duration: TimeDelta) -> Self {
        Self {
            life_duration,
            points: VecDeque::new(),
            collection_latest_time: TimeTicks::default(),
        }
    }

    /// `AddPoint(point, time)`: adds a point with the default colour.
    pub fn add_point(&mut self, point: PointF, time: TimeTicks) {
        self.add_point_with_color(point, time, Self::DEFAULT_COLOR);
    }

    /// `AddPoint(point, time, color)`.
    pub fn add_point_with_color(&mut self, point: PointF, time: TimeTicks, color: Color) {
        self.points.push_back(FastInkPoint {
            location: point,
            time,
            color,
            gap_after: false,
        });
    }

    /// `AddGap()`: marks the most recent point as the end of a stroke. Does
    /// nothing when there are no points.
    pub fn add_gap(&mut self) {
        // In real usage the gap also shows as a gap in the time stamps, and the
        // prediction rejects the points that are too old.
        if let Some(last) = self.points.back_mut() {
            last.gap_after = true;
        }
    }

    /// `MoveForwardToTime(latest_time)`: sets the latest time and removes the
    /// points that are older than the life duration.
    pub fn move_forward_to_time(&mut self, latest_time: TimeTicks) {
        debug_assert!(latest_time >= self.collection_latest_time);
        self.collection_latest_time = latest_time;

        if !self.points.is_empty() && !self.life_duration.is_zero() {
            // Remove the obsolete points. The times are sorted, so the first
            // point that is still alive is the first one after the expiration.
            let expiration = latest_time - self.life_duration;
            let first_alive = self
                .points
                .partition_point(|point| point.time <= expiration);
            self.points.drain(..first_alive);
        }
    }

    /// `UndoLastStroke()`: removes the points since the last gap, or all points
    /// when there is no gap. Returns the bounding rectangle of the removed
    /// points.
    pub fn undo_last_stroke(&mut self) -> Rect {
        let Some(newest) = self.points.back().copied() else {
            return Rect::default();
        };

        let mut min_point = newest.location;
        let mut max_point = min_point;
        // Skip the last gap to delete until the penultimate gap.
        if newest.gap_after {
            self.points.pop_back();
        }

        while let Some(&FastInkPoint {
            location,
            gap_after,
            ..
        }) = self.points.back()
        {
            if gap_after {
                break;
            }
            min_point.set_to_min(&location);
            max_point.set_to_max(&location);
            self.points.pop_back();
        }

        to_enclosing_rect(&bounding_rect(&min_point, &max_point))
    }

    /// `Clear()`: removes all points.
    pub fn clear(&mut self) {
        self.points.clear();
    }

    /// `GetBoundingBox()`: the bounding box with integer coordinates.
    pub fn get_bounding_box(&self) -> Rect {
        to_enclosing_rect(&self.get_bounding_box_f())
    }

    /// `GetBoundingBoxF()`: the bounding box with float coordinates.
    pub fn get_bounding_box_f(&self) -> RectF {
        if self.is_empty() {
            return RectF::default();
        }

        let mut min_point = self.get_oldest().location;
        let mut max_point = min_point;
        for point in &self.points {
            min_point.set_to_min(&point.location);
            max_point.set_to_max(&point.location);
        }
        bounding_rect(&min_point, &max_point)
    }

    /// `GetOldest()`: the first point. Returns the default point when empty.
    pub fn get_oldest(&self) -> FastInkPoint {
        self.points.front().copied().unwrap_or_default()
    }

    /// `GetNewest()`: the last point. Returns the default point when empty.
    pub fn get_newest(&self) -> FastInkPoint {
        self.points.back().copied().unwrap_or_default()
    }

    /// `IsEmpty()`.
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// `GetNumberOfPoints()`.
    pub fn get_number_of_points(&self) -> i32 {
        i32::try_from(self.points.len()).unwrap_or(i32::MAX)
    }

    /// `points()`: the collection, oldest first.
    pub fn points(&self) -> &VecDeque<FastInkPoint> {
        &self.points
    }

    /// `GetFadeoutFactor(index)`: 0.0 for a point that was just added, 1.0 for
    /// a point that is about to expire. The life duration must not be zero.
    /// An index outside the collection gives the factor of a point that was
    /// added at the latest time.
    pub fn get_fadeout_factor(&self, index: usize) -> f32 {
        debug_assert!(!self.life_duration.is_zero());
        debug_assert!(index < self.points.len());
        let point_time = self
            .points
            .get(index)
            .map_or(self.collection_latest_time, |point| point.time);
        let age = self.collection_latest_time - point_time;
        let ratio = time_delta_ratio(age, self.life_duration);
        // `std::min(ratio, 1.0)`.
        let factor = if 1.0 < ratio { 1.0 } else { ratio };
        factor as f32
    }

    /// `Predict(real_points, current_time, prediction_duration, screen_size)`:
    /// replaces the points with predicted points that extend `real_points`
    /// up to `current_time + prediction_duration`, at most three of them.
    pub fn predict(
        &mut self,
        real_points: &FastInkPoints,
        current_time: TimeTicks,
        prediction_duration: TimeDelta,
        screen_size: Size,
    ) {
        self.clear();

        if real_points.is_empty() || prediction_duration.is_zero() {
            return;
        }

        let scale_x = 1.0_f32 / screen_size.width() as f32;
        let scale_y = 1.0_f32 / screen_size.height() as f32;

        // Create a new set of predicted points based on the last four points
        // added. Enough predicted points are added to fill the time between the
        // new point and the expected presentation time.
        let prediction_interval = TimeDelta::from_millis(PREDICTION_INTERVAL_MS);
        let max_point_interval = TimeDelta::from_millis(MAX_POINT_INTERVAL_MS);
        let newest_real_point = real_points.get_newest();
        let mut last_point_time = newest_real_point.time;

        // Use the last four points for prediction.
        let mut position = [PointF::default(); PREDICTION_HISTORY];
        let mut valid_positions = 0_usize;
        for point in real_points.points.iter().rev() {
            // Stop when the interval between the points is too large to give an
            // accurate history for the prediction.
            if (last_point_time - point.time) > max_point_interval {
                break;
            }

            last_point_time = point.time;
            position[valid_positions] = scale_point(point.location, scale_x, scale_y);
            valid_positions += 1;

            // Stop when no more positions are needed.
            if valid_positions == PREDICTION_HISTORY {
                break;
            }
        }

        if valid_positions < 2 {
            // Not enough reliable data.
            return;
        }

        // The prediction assumes a constant delta between the points, which
        // matches the prediction point interval.
        let mut velocity = [Vector2dF::default(); 3];
        for i in 0..valid_positions - 1 {
            velocity[i] = position[i] - position[i + 1];
        }
        // velocity[0] is always valid, since valid_positions >= 2.

        let mut acceleration = [Vector2dF::default(); 2];
        for i in 0..valid_positions - 2 {
            acceleration[i] = velocity[i] - velocity[i + 1];
        }
        // acceleration[0] is always valid (zero if valid_positions < 3).

        let mut jerk = Vector2dF::default();
        if valid_positions > 3 {
            jerk = acceleration[0] - acceleration[1];
        }
        // jerk is always valid (zero if valid_positions < 4).

        // Adjust the maximum prediction time by the speed, as the prediction is
        // not good at lower speeds. The squared length is a float in C++.
        let v0 = velocity[0];
        let speed = f64::from(v0.x() * v0.x() + v0.y() * v0.y());
        let max_prediction_time = current_time
            + time_delta_mul_f64(
                prediction_duration,
                speed / f64::from(MAX_PREDICTION_SCALE_SPEED),
            )
            .min(prediction_duration);

        // Add predicted points until the max prediction time is reached.
        let mut location = position[0];
        let mut time = newest_real_point.time + prediction_interval;
        while time < max_prediction_time {
            // The velocity is calculated from the same interval as the
            // prediction interval, so there is no need to multiply by it.
            velocity[0] += acceleration[0];
            acceleration[0] += jerk;
            location += velocity[0];

            self.add_point_with_color(
                scale_point(location, 1.0 / scale_x, 1.0 / scale_y),
                time,
                newest_real_point.color,
            );

            // Always stop at three predicted points: a four point history does
            // not predict more points accurately.
            if self.get_number_of_points() == PREDICTED_POINT_LIMIT {
                break;
            }
            time = time + prediction_interval;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lifetime of the points in the fixture, `kTestPointsLifetimeSeconds`.
    const TEST_POINTS_LIFETIME_SECONDS: i64 = 5;
    /// `kMaxPredictionError` of the prediction test.
    const MAX_PREDICTION_ERROR: f32 = 1e-4;

    /// gtest's `FLOAT_EQ`: the values are within four units in the last place.
    fn float_eq(expected: f32, actual: f32) -> bool {
        if expected.is_nan() || actual.is_nan() {
            return false;
        }
        fn biased(bits: u32) -> u32 {
            const SIGN_MASK: u32 = 0x8000_0000;
            if bits & SIGN_MASK == 0 {
                SIGN_MASK | bits
            } else {
                (!bits).wrapping_add(1)
            }
        }
        let a = biased(expected.to_bits());
        let b = biased(actual.to_bits());
        a.abs_diff(b) <= 4
    }

    struct Fixture {
        points: FastInkPoints,
        predicted: FastInkPoints,
        event_time: TimeTicks,
        screen_size: Size,
        prediction_duration: TimeDelta,
    }

    impl Fixture {
        fn new() -> Self {
            let life = TimeDelta::from_secs(TEST_POINTS_LIFETIME_SECONDS);
            Self {
                points: FastInkPoints::new(life),
                predicted: FastInkPoints::new(life),
                event_time: TimeTicks::default(),
                screen_size: Size::new(1000, 1000),
                prediction_duration: TimeDelta::ZERO,
            }
        }

        fn add_point(&mut self, point: PointF, interval: TimeDelta) {
            self.event_time = self.event_time + interval;
            self.points.add_point(point, self.event_time);
            self.predicted.predict(
                &self.points,
                self.event_time,
                self.prediction_duration,
                self.screen_size,
            );
            let presentation_time = self.event_time + self.prediction_duration;
            self.points.move_forward_to_time(presentation_time);
            self.predicted.move_forward_to_time(presentation_time);
        }

        fn add_stroke(
            &mut self,
            points: i32,
            interval: TimeDelta,
            position: PointF,
            velocity: Vector2dF,
            acceleration: Vector2dF,
        ) {
            self.points.clear();
            let mut p = position;
            let mut v = velocity;
            for _ in 0..points {
                self.add_point(p, interval);
                p += v;
                v += acceleration;
            }
        }

        /// `Diff(dst, src)`: the difference of each pair of neighbours.
        fn diff(src: &[Vector2dF]) -> Vec<Vector2dF> {
            src.windows(2).map(|pair| pair[1] - pair[0]).collect()
        }

        /// `ComputeDeltas(velocity, acceleration)` over the real and the
        /// predicted points.
        fn compute_deltas(&self) -> (Vec<Vector2dF>, Vec<Vector2dF>) {
            let position: Vec<Vector2dF> = self
                .points
                .points()
                .iter()
                .chain(self.predicted.points().iter())
                .map(|p| p.location.offset_from_origin())
                .collect();
            let velocity = Self::diff(&position);
            let acceleration = Self::diff(&velocity);
            (velocity, acceleration)
        }
    }

    #[test]
    fn fast_ink_points_internal_collection() {
        let mut points = FastInkPoints::new(TimeDelta::from_secs(TEST_POINTS_LIFETIME_SECONDS));
        assert!(points.is_empty());
        assert_eq!(Rect::default(), points.get_bounding_box());

        let left = PointF::new(1.0, 1.0);
        let bottom = PointF::new(1.0, 9.0);
        let top_right = PointF::new(30.0, 0.0);
        let last = PointF::new(2.0, 2.0);
        points.add_point(left, TimeTicks::default());
        assert_eq!(Rect::from_xywh(1, 1, 0, 0), points.get_bounding_box());

        // Should be the new bottom of the bounding box.
        points.add_point(bottom, TimeTicks::default());
        assert_eq!(Rect::from_xywh(1, 1, 0, 8), points.get_bounding_box());

        // Should be the new top and right of the bounding box.
        points.add_point(top_right, TimeTicks::default());
        assert_eq!(3, points.get_number_of_points());
        assert!(!points.is_empty());
        assert_eq!(Rect::from_xywh(1, 0, 29, 9), points.get_bounding_box());

        // Should not expand the bounding box.
        points.add_point(last, TimeTicks::default());
        assert_eq!(Rect::from_xywh(1, 0, 29, 9), points.get_bounding_box());

        // Points should be sorted in the order they are added.
        assert_eq!(left, points.get_oldest().location);
        assert_eq!(last, points.get_newest().location);

        // Add a new point which will expand the bounding box.
        let new_left_bottom = PointF::new(0.0, 40.0);
        points.add_point(new_left_bottom, TimeTicks::default());
        assert_eq!(5, points.get_number_of_points());
        assert_eq!(Rect::from_xywh(0, 0, 30, 40), points.get_bounding_box());

        // Verify clearing works.
        points.clear();
        assert!(points.is_empty());
    }

    #[test]
    fn fast_ink_points_internal_collection_deletion() {
        let mut f = Fixture::new();
        assert!(f.prediction_duration.is_zero());

        // When a point older than kTestPointsLifetimeSeconds (5 sec) is added,
        // it gets removed. The age of the point is a number between 0.0 and
        // 1.0, with 0.0 specifying a newly added point and 1.0 specifying the
        // age of a point added kTestPointsLifetimeSeconds ago.
        f.add_point(PointF::default(), TimeDelta::from_secs(1));
        assert_eq!(1, f.points.get_number_of_points());
        assert!(float_eq(0.0, f.points.get_fadeout_factor(0)));

        // When time moves forward by one second, the age of the last point,
        // added one second ago, is 1 / kTestPointsLifetimeSeconds.
        f.add_point(PointF::default(), TimeDelta::from_secs(1));
        assert_eq!(2, f.points.get_number_of_points());
        assert!(float_eq(0.2, f.points.get_fadeout_factor(0)));
        assert!(float_eq(0.0, f.points.get_fadeout_factor(1)));

        // Adding a point 10 seconds later clears all other points, since they
        // are older than 5 seconds.
        f.add_point(PointF::default(), TimeDelta::from_secs(10));
        assert_eq!(1, f.points.get_number_of_points());

        // Adding 3 points one second apart each adds 3 points to the collection,
        // since all 4 points are younger than 5 seconds. All 4 points are added
        // 1 second apart so their age is 0.2 apart.
        f.add_point(PointF::default(), TimeDelta::from_secs(1));
        f.add_point(PointF::default(), TimeDelta::from_secs(1));
        f.add_point(PointF::default(), TimeDelta::from_secs(1));
        assert_eq!(4, f.points.get_number_of_points());
        assert!(float_eq(0.6, f.points.get_fadeout_factor(0)));
        assert!(float_eq(0.4, f.points.get_fadeout_factor(1)));
        assert!(float_eq(0.2, f.points.get_fadeout_factor(2)));
        assert!(float_eq(0.0, f.points.get_fadeout_factor(3)));

        // Adding 1 point three seconds later removes 2 points which are older
        // than 5 seconds.
        f.add_point(PointF::default(), TimeDelta::from_secs(3));
        assert_eq!(3, f.points.get_number_of_points());
    }

    #[test]
    fn fast_ink_points_prediction() {
        let mut f = Fixture::new();
        f.prediction_duration = TimeDelta::from_millis(18);
        let trace_interval = TimeDelta::from_millis(5);
        let expected_prediction_depth = 3;

        let zero = Vector2dF::default();
        let position = PointF::new(0.0, 0.0);

        // 0 points, no prediction.
        f.add_stroke(0, trace_interval, position, zero, zero);
        assert_eq!(0, f.predicted.get_number_of_points());

        // 1 point, no prediction.
        f.add_stroke(1, trace_interval, position, zero, zero);
        assert_eq!(0, f.predicted.get_number_of_points());

        // Fixed position, no prediction.
        for points in 2..=4 {
            f.add_stroke(points, trace_interval, position, zero, zero);
            assert_eq!(0, f.predicted.get_number_of_points());
        }

        // Constant velocity: the predicted trajectory maintains it.
        let velocity = Vector2dF::new(10.0, 5.0);
        for points in 2..=4 {
            f.add_stroke(points, trace_interval, position, velocity, zero);
            assert_eq!(
                expected_prediction_depth,
                f.predicted.get_number_of_points()
            );
            let (computed_velocity, _) = f.compute_deltas();
            for v in computed_velocity {
                assert!(MAX_PREDICTION_ERROR > (velocity - v).length());
            }
        }

        // Constant acceleration: the predicted trajectory maintains it.
        let acceleration = Vector2dF::new(4.0, 2.0);
        for points in 3..=4 {
            f.add_stroke(points, trace_interval, position, velocity, acceleration);
            assert_eq!(
                expected_prediction_depth,
                f.predicted.get_number_of_points()
            );
            let (_, computed_acceleration) = f.compute_deltas();
            for a in computed_acceleration {
                assert!(MAX_PREDICTION_ERROR > (acceleration - a).length());
            }
        }

        // Not testing with non-zero jerk, as the current prediction
        // implementation is not maintaining constant jerk on purpose.
    }

    #[test]
    fn add_gap() {
        let mut points = FastInkPoints::new(TimeDelta::from_secs(TEST_POINTS_LIFETIME_SECONDS));
        points.add_point(PointF::new(0.0, 0.0), TimeTicks::default());
        points.add_point(PointF::new(1.0, 1.0), TimeTicks::default());
        points.add_gap();
        points.add_point(PointF::new(2.0, 2.0), TimeTicks::default());
        points.add_point(PointF::new(3.0, 3.0), TimeTicks::default());
        points.add_point(PointF::new(4.0, 4.0), TimeTicks::default());
        points.add_gap();
        points.add_point(PointF::new(5.0, 5.0), TimeTicks::default());

        let all: Vec<FastInkPoint> = points.points().iter().copied().collect();
        assert!(!all[0].gap_after);
        assert!(all[1].gap_after);
        assert!(!all[2].gap_after);
        assert!(!all[3].gap_after);
        assert!(all[4].gap_after);
        assert!(!all[5].gap_after);
    }

    #[test]
    fn undo_last_stroke() {
        let mut points = FastInkPoints::new(TimeDelta::from_secs(TEST_POINTS_LIFETIME_SECONDS));

        // Calling undo with no points does nothing.
        let mut bounding_box = points.undo_last_stroke();
        assert_eq!(bounding_box, Rect::default());

        points.add_point(PointF::new(0.0, 0.0), TimeTicks::default());
        points.add_point(PointF::new(1.0, 1.0), TimeTicks::default());
        points.add_gap();

        // Calling undo clears all points, as there is only one stroke.
        bounding_box = points.undo_last_stroke();
        assert!(points.is_empty());
        assert_eq!(bounding_box, Rect::from_xywh(0, 0, 1, 1));

        points.add_point(PointF::new(0.0, 0.0), TimeTicks::default());
        points.add_point(PointF::new(1.0, 1.0), TimeTicks::default());
        points.add_gap();
        points.add_point(PointF::new(2.0, 2.0), TimeTicks::default());
        points.add_point(PointF::new(3.0, 3.0), TimeTicks::default());
        points.add_point(PointF::new(4.0, 4.0), TimeTicks::default());
        points.add_gap();

        // Calling undo clears the second stroke only.
        bounding_box = points.undo_last_stroke();
        assert_eq!(points.get_number_of_points(), 2);
        assert!(points.get_newest().gap_after);
        assert_eq!(bounding_box, Rect::from_xywh(2, 2, 2, 2));

        points.add_point(PointF::new(0.0, 0.0), TimeTicks::default());
        points.add_point(PointF::new(1.0, 1.0), TimeTicks::default());
        points.add_gap();
        points.add_point(PointF::new(2.0, 2.0), TimeTicks::default());
        points.add_point(PointF::new(3.0, 3.0), TimeTicks::default());
        points.add_point(PointF::new(4.0, 4.0), TimeTicks::default());
        points.add_gap();
        points.add_point(PointF::new(5.0, 5.0), TimeTicks::default());

        // Calling undo twice clears the third and second strokes.
        bounding_box = points.undo_last_stroke();
        assert_eq!(bounding_box, Rect::from_xywh(5, 5, 0, 0));
        bounding_box = points.undo_last_stroke();
        assert_eq!(bounding_box, Rect::from_xywh(2, 2, 2, 2));
        assert_eq!(points.get_number_of_points(), 4);
        assert!(points.get_newest().gap_after);
    }
}
