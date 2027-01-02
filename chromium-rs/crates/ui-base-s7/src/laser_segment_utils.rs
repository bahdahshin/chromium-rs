// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash` laser segment utilities: angles and projections that the laser
//! pointer uses to draw a segment of the trail.
//!
//! The C++ functions that write to output pointers return their results in a
//! tuple here.

use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;
use ui_gfx_s4::geometry::transform::Transform;

/// `ash::QuadraticEquation` of laser_segment_utils.cc.
///
/// Solves `x = (-b (+|-) sqrt(b^2 - 4ac)) / 2a`. `use_plus` chooses the sign.
/// `a` must not be zero. Complex roots give NaN.
fn quadratic_equation(use_plus: bool, a: f32, b: f32, c: f32) -> f32 {
    debug_assert_ne!(0.0_f32, a);
    let sign = if use_plus { 1.0_f32 } else { -1.0_f32 };
    (-b + (b * b - 4.0_f32 * a * c).sqrt() * sign) / (2.0_f32 * a)
}

/// `ash::AngleOfPointInNewCoordinates(origin, direction, point)`: the angle in
/// radians between `direction` and `point - origin`, in the coordinate system
/// that has `origin` as origin and `direction` as x-axis.
pub fn angle_of_point_in_new_coordinates(
    origin: PointF,
    direction: Vector2dF,
    point: PointF,
) -> f32 {
    // `base::RadToDeg` of a double.
    let angle_degrees =
        f64::from(direction.y()).atan2(f64::from(direction.x())) * (180.0 / std::f64::consts::PI);
    let mut transform = Transform::default();
    transform.rotate(-angle_degrees);
    transform.translate(-origin.x(), -origin.y());
    let point_to_transform = transform.map_point(point);
    f64::from(point_to_transform.y()).atan2(f64::from(point_to_transform.x())) as f32
}

/// `ash::ComputeNormalLineVariables(start_point, end_point, ...)`.
///
/// Returns `(normal_slope, start_y_intercept, end_y_intercept)`. All three are
/// NaN when the line segment is parallel to the x-axis, as the normal lines are
/// then undefined.
pub fn compute_normal_line_variables(start_point: PointF, end_point: PointF) -> (f32, f32, f32) {
    let rise = end_point.y() - start_point.y();
    let run = end_point.x() - start_point.x();

    // If the rise of the line between the two points is close to zero, the
    // normal of the line is undefined.
    if rise.abs() < 0.0001_f32 {
        return (f32::NAN, f32::NAN, f32::NAN);
    }

    let normal_slope = -(run / rise);
    let start_y_intercept = start_point.y() - normal_slope * start_point.x();
    let end_y_intercept = end_point.y() - normal_slope * end_point.x();
    (normal_slope, start_y_intercept, end_y_intercept)
}

/// `ash::ComputeProjectedPoints(point, line_slope, line_y_intercept,
/// projection_distance, ...)`.
///
/// Returns `(first_projection, second_projection)`, the two points on the line
/// that are `projection_distance` away from `point`. A NaN slope means a
/// vertical line, and the projections are then straight above and below
/// `point`.
pub fn compute_projected_points(
    point: PointF,
    line_slope: f32,
    line_y_intercept: f32,
    projection_distance: f32,
) -> (PointF, PointF) {
    // If the slope is NaN, the y-intercept is NaN too. The projections are then
    // straight up and down from `point`.
    if line_slope.is_nan() {
        debug_assert!(line_y_intercept.is_nan());
        let rounded = f64::from(projection_distance.round());
        let first_projection = PointF::new(point.x(), (f64::from(point.y()) + rounded) as f32);
        let second_projection = PointF::new(point.x(), (f64::from(point.y()) - rounded) as f32);
        return (first_projection, second_projection);
    }

    // `point` must be on the line that `line_slope` and `line_y_intercept`
    // define.
    debug_assert!((point.y() - (line_slope * point.x() + line_y_intercept)).abs() <= 2.0_f32);

    // Let (x, y) be `point` and d the distance. The two (dx, dy) that we want
    // satisfy dx^2 + dy^2 = d^2 and y + dy = m(x + dx) + b. Substituting
    // dy = m dx + K with K = mx + b - y gives (m^2 + 1) dx^2 + 2Km dx + (K^2 - d^2)
    // = 0, which is solved with the quadratic equation. dy follows from dx.
    let constant = line_y_intercept + line_slope * point.x() - point.y();
    let a = 1.0_f32 + line_slope * line_slope;
    let b = 2.0_f32 * line_slope * constant;
    let c = constant * constant - projection_distance * projection_distance;

    let p1_delta_x = quadratic_equation(true, a, b, c);
    let p1_delta_y = line_slope * (point.x() + p1_delta_x) + line_y_intercept - point.y();
    let p2_delta_x = quadratic_equation(false, a, b, c);
    let p2_delta_y = line_slope * (point.x() + p2_delta_x) + line_y_intercept - point.y();

    let first_projection = PointF::new(
        (f64::from(point.x()) + f64::from(p1_delta_x.round())) as f32,
        (f64::from(point.y()) + f64::from(p1_delta_y.round())) as f32,
    );
    let second_projection = PointF::new(
        (f64::from(point.x()) + f64::from(p2_delta_x.round())) as f32,
        (f64::from(point.y()) + f64::from(p2_delta_y.round())) as f32,
    );
    (first_projection, second_projection)
}

/// `ash::IsFirstPointSmallerAngle(start_point, end_point, first_point,
/// second_point)`: whether the angle of `first_point` is smaller than the angle
/// of `second_point`, measured from the midpoint of the segment with the
/// segment as x-axis.
pub fn is_first_point_smaller_angle(
    start_point: PointF,
    end_point: PointF,
    first_point: PointF,
    second_point: PointF,
) -> bool {
    let new_origin = PointF::new(
        start_point.x() + (end_point.x() - start_point.x()) / 2.0_f32,
        start_point.y() + (end_point.y() - start_point.y()) / 2.0_f32,
    );
    let direction = end_point - start_point;

    // The angles of the projections, relative to the new origin and direction.
    let end_first_projection_angle =
        angle_of_point_in_new_coordinates(new_origin, direction, first_point);
    let end_second_projection_angle =
        angle_of_point_in_new_coordinates(new_origin, direction, second_point);

    // The smaller angle comes first.
    end_first_projection_angle < end_second_projection_angle
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `kEpsilon` of the unit test.
    const EPSILON: f32 = 0.0001;

    /// `base::DegToRad` of a float.
    fn deg_to_rad(deg: f32) -> f32 {
        deg * (std::f32::consts::PI / 180.0)
    }

    /// `EXPECT_NEAR(expected, actual, EPSILON)`.
    fn expect_near(expected: f32, actual: f32) {
        assert!(
            (expected - actual).abs() <= EPSILON,
            "expected {expected}, got {actual}"
        );
    }

    fn check_angle_of_point_in_new_coordinates(
        origin: PointF,
        direction: Vector2dF,
        point: PointF,
        expected_angle_degree: f32,
    ) {
        let result = angle_of_point_in_new_coordinates(origin, direction, point);
        expect_near(deg_to_rad(expected_angle_degree), result);
    }

    fn check_normal_line_variables(
        start_point: PointF,
        end_point: PointF,
        expected_slope: f32,
        expected_start_intercept: f32,
        expected_end_intercept: f32,
    ) {
        let (slope, start_intercept, end_intercept) =
            compute_normal_line_variables(start_point, end_point);
        expect_near(expected_slope, slope);
        expect_near(expected_start_intercept, start_intercept);
        expect_near(expected_end_intercept, end_intercept);
    }

    fn check_undefined_normal_line(start_point: PointF, end_point: PointF) {
        let (slope, start_intercept, end_intercept) =
            compute_normal_line_variables(start_point, end_point);
        assert!(slope.is_nan());
        assert!(start_intercept.is_nan());
        assert!(end_intercept.is_nan());
    }

    fn check_projected_points(
        start_point: PointF,
        slope: f32,
        y_intercept: f32,
        distance: f32,
        mut expected_projections: Vec<PointF>,
    ) {
        // There can only be two projections.
        assert_eq!(2, expected_projections.len());

        let (first, second) = compute_projected_points(start_point, slope, y_intercept, distance);
        let mut calculated_projections = [first, second];

        // Sort the points, so that the projections need not be in the same order.
        let by_position =
            |a: &PointF, b: &PointF| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal);
        calculated_projections.sort_by(by_position);
        expected_projections.sort_by(by_position);

        assert_eq!(expected_projections[0], calculated_projections[0]);
        assert_eq!(expected_projections[1], calculated_projections[1]);
    }

    /// The smaller angle is the second point: the first point gives `false`,
    /// and the other way round gives `true`.
    fn check_first_point_smaller(
        start_point: PointF,
        end_point: PointF,
        larger_angle_point: PointF,
        smaller_angle_point: PointF,
    ) {
        assert!(!is_first_point_smaller_angle(
            start_point,
            end_point,
            larger_angle_point,
            smaller_angle_point
        ));
        assert!(is_first_point_smaller_angle(
            start_point,
            end_point,
            smaller_angle_point,
            larger_angle_point
        ));
    }

    #[test]
    fn angle_of_point_in_new_coordinates_test() {
        {
            // Angles remain the same if the origin is at (0, 0) and the direction
            // remains (1, 0).
            let origin = PointF::new(0.0, 0.0);
            let direction = Vector2dF::new(1.0, 0.0);
            // The function's range is (-180.0, 180.0).
            let mut angle = -179.0_f32;
            while angle < 180.0 {
                let rad = deg_to_rad(angle);
                let new_point =
                    PointF::new(f64::from(rad).cos() as f32, f64::from(rad).sin() as f32);
                check_angle_of_point_in_new_coordinates(origin, direction, new_point, angle);
                angle += 10.0;
            }
        }
        {
            // Angles are shifted by 45 degrees if the origin is at (0, 0) and the
            // direction is (1, 1).
            let origin = PointF::new(0.0, 0.0);
            let direction = Vector2dF::new(1.0, 1.0);
            let mut angle = -179.0_f32;
            while angle < 180.0 {
                let rad = deg_to_rad(angle + 45.0);
                let new_point =
                    PointF::new(f64::from(rad).cos() as f32, f64::from(rad).sin() as f32);
                check_angle_of_point_in_new_coordinates(origin, direction, new_point, angle);
                angle += 10.0;
            }
        }
        {
            // Angles remain the same if the points are translated by (1, 1), the
            // origin is at (1, 1) and the direction remains (1, 0).
            let origin = PointF::new(1.0, 1.0);
            let direction = Vector2dF::new(1.0, 0.0);
            let mut angle = -179.0_f32;
            while angle < 180.0 {
                let rad = deg_to_rad(angle);
                let new_point = PointF::new(
                    f64::from(rad).cos() as f32 + origin.x(),
                    f64::from(rad).sin() as f32 + origin.y(),
                );
                check_angle_of_point_in_new_coordinates(origin, direction, new_point, angle);
                angle += 10.0;
            }
        }
        {
            // Angles are shifted by 45 degrees if the points are translated by
            // (1, 1), the origin is at (1, 1) and the direction is (1, 1).
            let origin = PointF::new(1.0, 1.0);
            let direction = Vector2dF::new(1.0, 1.0);
            let mut angle = -179.0_f32;
            while angle < 180.0 {
                let rad = deg_to_rad(angle + 45.0);
                let new_point = PointF::new(
                    f64::from(rad).cos() as f32 + origin.x(),
                    f64::from(rad).sin() as f32 + origin.y(),
                );
                check_angle_of_point_in_new_coordinates(origin, direction, new_point, angle);
                angle += 10.0;
            }
        }
    }

    #[test]
    fn compute_normal_line_variables_test() {
        {
            // The line y = x has the normal line y = -x + b. At (0, 0), b is
            // y + x = 0. At (1, 1), b is y + x = 2.
            let start = PointF::new(0.0, 0.0);
            let end = PointF::new(1.0, 1.0);
            check_normal_line_variables(start, end, -1.0, 0.0, 2.0);
        }
        {
            // The line y = -x has the normal line y = x + b. At (0, 0), b is
            // y - x = 0. At (1, -1), b is y - x = -2.
            let start = PointF::new(0.0, 0.0);
            let end = PointF::new(1.0, -1.0);
            check_normal_line_variables(start, end, 1.0, 0.0, -2.0);
        }
        {
            // The line x = 5 has a horizontal normal line, with the intercepts
            // at the previous y point.
            let start = PointF::new(5.0, 0.0);
            let end = PointF::new(5.0, 5.0);
            check_normal_line_variables(start, end, 0.0, 0.0, 5.0);
        }
        {
            // A line parallel to the x-axis is undefined. The line values do not
            // matter.
            let start = PointF::new(0.0, 5.0);
            let end = PointF::new(5.0, 5.0);
            check_undefined_normal_line(start, end);
        }
    }

    #[test]
    fn compute_projected_points_test() {
        {
            // Projecting along y = x from (0, 0) by the distance sqrt(2) gives
            // (1, 1) and (-1, -1).
            let start = PointF::new(0.0, 0.0);
            let slope = 1.0_f32;
            let y_intercept = 0.0_f32;
            let distance = 2.0_f32.sqrt();
            let expected = vec![PointF::new(1.0, 1.0), PointF::new(-1.0, -1.0)];
            check_projected_points(start, slope, y_intercept, distance, expected);
        }
        {
            // Projecting along y = -2x + 2 from (2, -2) by the distance 2 sqrt(5)
            // gives (0, 2) and (4, -6).
            let start = PointF::new(2.0, -2.0);
            let slope = -2.0_f32;
            let y_intercept = 2.0_f32;
            let distance = 2.0_f32 * 5.0_f32.sqrt();
            let expected = vec![PointF::new(0.0, 2.0), PointF::new(4.0, -6.0)];
            check_projected_points(start, slope, y_intercept, distance, expected);
        }
        {
            // Projecting along y = 5 from (5, 5) by the distance 2 gives (7, 5)
            // and (3, 5).
            let start = PointF::new(5.0, 5.0);
            let slope = 0.0_f32;
            let y_intercept = 5.0_f32;
            let distance = 2.0_f32;
            let expected = vec![PointF::new(7.0, 5.0), PointF::new(3.0, 5.0)];
            check_projected_points(start, slope, y_intercept, distance, expected);
        }
    }

    #[test]
    fn is_first_point_smaller_angle_test() {
        {
            // The direction is unchanged.
            let start_point = PointF::new(0.0, 0.0);
            let end_point = PointF::new(1.0, 0.0);
            let positive_angle = PointF::new(1.0, 1.0);
            let negative_angle = PointF::new(-1.0, -1.0);
            check_first_point_smaller(start_point, end_point, positive_angle, negative_angle);
        }
        {
            // The direction is 90 degrees.
            let start_point = PointF::new(0.0, 0.0);
            let end_point = PointF::new(0.0, 1.0);
            let positive_angle = PointF::new(-1.0, 0.0);
            let negative_angle = PointF::new(1.0, 0.0);
            check_first_point_smaller(start_point, end_point, positive_angle, negative_angle);
        }
        {
            // The direction is 45 degrees.
            let start_point = PointF::new(0.0, 0.0);
            let end_point = PointF::new(1.0, 1.0);
            let positive_angle = PointF::new(0.0, 1.0);
            let negative_angle = PointF::new(1.0, 0.0);
            check_first_point_smaller(start_point, end_point, positive_angle, negative_angle);
        }
        {
            // The direction is -135 degrees.
            let start_point = PointF::new(0.0, 0.0);
            let end_point = PointF::new(-1.0, -1.0);
            let positive_angle = PointF::new(0.0, -1.0);
            let negative_angle = PointF::new(-1.0, 0.0);
            check_first_point_smaller(start_point, end_point, positive_angle, negative_angle);
        }
    }
}
