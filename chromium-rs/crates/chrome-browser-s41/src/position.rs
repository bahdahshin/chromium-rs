// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/input_overlay/actions/position.{h,cc}`.
//!
//! Logging (`LOG(ERROR)`, `LOG(WARNING)`) is left out. A failed parse returns
//! `false` or `None`, as the C++ does, without the message.

use chrome_browser_s1::input_overlay_constants::PositionType;
use chromium_base::value::{Dict, List};
use ui_gfx_s1::geometry::point::Point;
use ui_gfx_s1::geometry::point_f::PointF;
use ui_gfx_s1::geometry::vector2d_f::Vector2dF;
use ui_gfx_s2::geometry::rect_f::RectF;

use crate::app_data_proto::PositionProto;

const ANCHOR: &str = "anchor";
const ANCHOR_TO_TARGET: &str = "anchor_to_target";
const MAX_X: &str = "max_x";
const MAX_Y: &str = "max_y";
const ASPECT_RATIO: &str = "aspect_ratio";
const X_ON_Y: &str = "x_on_y";
const Y_ON_X: &str = "y_on_x";

/// `FindList`.
fn find_list<'a>(value: &'a Dict, key: &str) -> Option<&'a List> {
    value.get(key)?.as_list()
}

/// `FindInt`: only an integer value.
fn find_int(value: &Dict, key: &str) -> Option<i32> {
    value.get(key)?.as_int()
}

/// `FindDouble`: a double, or an integer converted to double.
fn find_double(value: &Dict, key: &str) -> Option<f64> {
    value.get(key)?.as_double()
}

/// Parses a two-element array of normalized values. `None` if the key is
/// missing and not required, or if the array is not valid.
fn parse_two_elements_array(value: &Dict, key: &str) -> Option<PointF> {
    // A missing key is reported (LOG(ERROR)) only when it is required.
    let list = find_list(value, key)?;
    if list.len() != 2 {
        return None;
    }
    // The C++ calls `GetDouble()`, which requires a number. Anything else is
    // rejected here, so that the data is not used.
    let x = list.first()?.as_double()?;
    let y = list.last()?.as_double()?;
    if x.abs() > 1.0 || y.abs() > 1.0 {
        // LOG(ERROR) "Require normalized values".
        return None;
    }
    Some(PointF::new(x as f32, y as f32))
}

/// Parses a positive integer. A value that is not positive is rejected.
fn parse_int_value(value: &Dict, key: &str) -> Option<i32> {
    let val = find_int(value, key)?;
    if val <= 0 {
        // LOG(ERROR) "Value should be positive".
        return None;
    }
    Some(val)
}

/// The position of a point, from a dependent value and the anchor.
fn calculate_dependent(
    anchor: PointF,
    anchor_to_target: Vector2dF,
    height_dependent: bool,
    dependent: f32,
    content_bounds: &RectF,
) -> f32 {
    let mut res: f32;
    if height_dependent {
        let anchor_to_target_y = anchor_to_target.y().abs() * content_bounds.height();
        let sign = if anchor_to_target.x() < 0.0 {
            -1.0
        } else {
            1.0
        };
        res = anchor.x() * content_bounds.width() + sign * anchor_to_target_y * dependent;
        if res >= content_bounds.width() {
            res = content_bounds.width() - 1.0;
        }
    } else {
        let anchor_to_target_x = anchor_to_target.x().abs() * content_bounds.width();
        let sign = if anchor_to_target.y().is_sign_negative() {
            -1.0
        } else {
            1.0
        };
        res = anchor.y() * content_bounds.height() + sign * anchor_to_target_x * dependent;
        if res >= content_bounds.height() {
            res = content_bounds.height() - 1.0;
        }
    }
    // Make sure it is inside of the window bounds. `std::max(0.0f, res)`.
    if 0.0 < res {
        res
    } else {
        0.0
    }
}

/// Parses a positive fraction into `output`. The output is set even when the
/// value is not positive, as in the C++. Returns `false` in that case.
pub fn parse_positive_fraction(value: &Dict, key: &str, output: &mut Option<f32>) -> bool {
    *output = find_double(value, key).map(|v| v as f32);
    if let Some(v) = *output {
        if v <= 0.0 {
            // LOG(ERROR) "Require positive value".
            return false;
        }
    }
    true
}

/// The rectangle of the window: the target must be inside of it.
fn window_contains(point: PointF) -> bool {
    RectF::new(1.0, 1.0).contains(&point)
}

/// `arc::input_overlay::Position`.
#[derive(Clone, Copy, Debug)]
pub struct Position {
    position_type: PositionType,
    /// Default anchor is (0, 0). The anchor is the point that the UI position is
    /// relative to.
    anchor: PointF,
    /// The vector from the anchor to the target UI position. It may be negative
    /// if the direction is different from the original x and y.
    anchor_to_target: Vector2dF,
    max_x: Option<i32>,
    max_y: Option<i32>,
    /// For height-dependent position: the length in the direction X to the
    /// anchor depends on the direction Y to the anchor.
    x_on_y: Option<f32>,
    /// For width-dependent position: the length in the direction Y to the
    /// anchor depends on the direction X to the anchor.
    y_on_x: Option<f32>,
    /// For aspect-ratio-dependent position. If the window aspect ratio is at
    /// least `aspect_ratio`, the position is height-dependent, else
    /// width-dependent.
    aspect_ratio: Option<f32>,
}

impl PartialEq for Position {
    /// `operator==`: compares the type, the anchor, the vector and the dependent
    /// values. The maximum values are not compared, as in the C++.
    fn eq(&self, other: &Self) -> bool {
        self.position_type == other.position_type
            && self.anchor == other.anchor
            && self.anchor_to_target == other.anchor_to_target
            && self.x_on_y == other.x_on_y
            && self.y_on_x == other.y_on_x
            && self.aspect_ratio == other.aspect_ratio
    }
}

impl Position {
    pub fn new(position_type: PositionType) -> Self {
        Self {
            position_type,
            anchor: PointF::new(0.0, 0.0),
            anchor_to_target: Vector2dF::new(0.0, 0.0),
            max_x: None,
            max_y: None,
            x_on_y: None,
            y_on_x: None,
            aspect_ratio: None,
        }
    }

    /// `ConvertFromProto`. `None` if the proto does not have two values, or if
    /// the target is outside of the window.
    pub fn convert_from_proto(proto: &PositionProto) -> Option<Box<Position>> {
        let [x, y] = proto.anchor_to_target.as_slice() else {
            return None;
        };
        // The anchor point is the origin (0, 0), so `anchor_to_target` is also the
        // target position. The target is inside of the window, as in the JSON.
        let target = PointF::new(*x, *y);
        if !window_contains(target) {
            return None;
        }
        let mut position = Box::new(Position::new(PositionType::Default));
        position.set_anchor_to_target(Vector2dF::new(target.x(), target.y()));
        Some(position)
    }

    /// `ParseFromJson`.
    pub fn parse_from_json(&mut self, value: &Dict) -> bool {
        match self.position_type {
            PositionType::Default => self.parse_default_from_json(value),
            PositionType::Dependent => self.parse_dependent_from_json(value),
        }
    }

    /// Returns the position coords in `content_bounds`. `content_bounds` is bounds
    /// excluding caption if the caption shows.
    pub fn calculate_position(&self, content_bounds: &RectF) -> PointF {
        match self.position_type {
            PositionType::Default => self.calculate_default_position(content_bounds),
            PositionType::Dependent => self.calculate_dependent_position(content_bounds),
        }
    }

    /// Normalizes `point` inside of `content_bounds`. `point` is relative
    /// position inside of `content_bounds`.
    pub fn normalize(&mut self, point: Point, content_bounds: &RectF) {
        self.position_type = PositionType::Default;
        self.anchor.set_point(0.0, 0.0);
        self.anchor_to_target = Vector2dF::new(
            (f64::from(point.x()) / f64::from(content_bounds.width())) as f32,
            (f64::from(point.y()) / f64::from(content_bounds.height())) as f32,
        );
        self.x_on_y = None;
        self.y_on_x = None;
        self.aspect_ratio = None;
    }

    /// `ConvertToProto`.
    pub fn convert_to_proto(&self) -> Box<PositionProto> {
        let mut proto = Box::new(PositionProto::default());
        proto.add_anchor_to_target(self.anchor_to_target.x());
        proto.add_anchor_to_target(self.anchor_to_target.y());
        proto
    }

    pub fn position_type(&self) -> PositionType {
        self.position_type
    }

    pub fn anchor(&self) -> PointF {
        self.anchor
    }

    pub fn anchor_to_target(&self) -> Vector2dF {
        self.anchor_to_target
    }

    pub fn set_anchor_to_target(&mut self, points_vector: Vector2dF) {
        self.anchor_to_target = points_vector;
    }

    pub fn x_on_y(&self) -> Option<f32> {
        self.x_on_y
    }

    pub fn y_on_x(&self) -> Option<f32> {
        self.y_on_x
    }

    pub fn aspect_ratio(&self) -> Option<f32> {
        self.aspect_ratio
    }

    /// Parses the default position. The JSON value format is:
    /// `{"type": "position", "anchor": [0, 0], "anchor_to_target": [0.18, 0.25],
    /// "max_x": 50, "max_y": 50}`, where the anchor, `max_x` and `max_y` are
    /// optional.
    fn parse_default_from_json(&mut self, value: &Dict) -> bool {
        // Parse anchor point if existing, or the anchor point is (0, 0).
        if let Some(anchor) = parse_two_elements_array(value, ANCHOR) {
            self.anchor.set_x(anchor.x());
            self.anchor.set_y(anchor.y());
        }

        // Parse the vector which starts from anchor point to the target position.
        let Some(anchor_to_target) = parse_two_elements_array(value, ANCHOR_TO_TARGET) else {
            return false;
        };
        self.anchor_to_target = Vector2dF::new(anchor_to_target.x(), anchor_to_target.y());

        let mut target = self.anchor;
        target += self.anchor_to_target;
        if !window_contains(target) {
            return false;
        }

        self.max_x = parse_int_value(value, MAX_X);
        self.max_y = parse_int_value(value, MAX_Y);
        true
    }

    /// Parses a dependent position: the default fields, then the aspect ratio
    /// and one or both of the dependent values.
    fn parse_dependent_from_json(&mut self, value: &Dict) -> bool {
        if !self.parse_default_from_json(value) {
            return false;
        }
        if !parse_positive_fraction(value, ASPECT_RATIO, &mut self.aspect_ratio) {
            return false;
        }
        if !parse_positive_fraction(value, X_ON_Y, &mut self.x_on_y) {
            return false;
        }
        if !parse_positive_fraction(value, Y_ON_X, &mut self.y_on_x) {
            return false;
        }
        if self.aspect_ratio.is_some() && (self.x_on_y.is_none() || self.y_on_x.is_none()) {
            // Require both x_on_y and y_on_x if aspect_ratio is set.
            return false;
        }
        if self.aspect_ratio.is_none()
            && ((self.x_on_y.is_some() && self.y_on_x.is_some())
                || (self.x_on_y.is_none() && self.y_on_x.is_none()))
        {
            // Require only one of x_on_y or y_on_x if aspect_ratio is not set.
            return false;
        }
        if self.aspect_ratio.is_none() {
            self.aspect_ratio = if self.x_on_y.is_some() {
                Some(0.0)
            } else {
                Some(f32::MAX)
            };
        }
        true
    }

    fn calculate_default_position(&self, content_bounds: &RectF) -> PointF {
        let mut res = self.anchor;
        res += self.anchor_to_target;
        res.scale_xy(content_bounds.width(), content_bounds.height());
        // `std::min((int)res.x(), *max_x_)`: the value is truncated to an integer.
        if let Some(max_x) = self.max_x {
            res.set_x((res.x() as i32).min(max_x) as f32);
        }
        if let Some(max_y) = self.max_y {
            res.set_y((res.y() as i32).min(max_y) as f32);
        }
        res
    }

    /// The dependent values are set when the position is parsed. A value that
    /// is missing for the branch taken leaves the default position here.
    fn calculate_dependent_position(&self, content_bounds: &RectF) -> PointF {
        let mut res = self.calculate_default_position(content_bounds);
        let Some(aspect_ratio) = self.aspect_ratio else {
            return res;
        };
        let cur_aspect_ratio = content_bounds.width() / content_bounds.height();
        if cur_aspect_ratio >= aspect_ratio {
            let Some(x_on_y) = self.x_on_y else {
                return res;
            };
            let x = calculate_dependent(
                self.anchor,
                self.anchor_to_target,
                true,
                x_on_y,
                content_bounds,
            );
            res.set_x(x);
        } else {
            let Some(y_on_x) = self.y_on_x else {
                return res;
            };
            let y = calculate_dependent(
                self.anchor,
                self.anchor_to_target,
                false,
                y_on_x,
                content_bounds,
            );
            res.set_y(y);
        }
        res
    }
}

#[cfg(test)]
mod tests {
    use chrome_browser_s1::input_overlay_constants::PositionType;
    use chromium_base::value::{JsonOptions, Value};
    use ui_gfx_s1::geometry::point::Point;
    use ui_gfx_s1::geometry::point_f::PointF;
    use ui_gfx_s1::geometry::vector2d_f::Vector2dF;
    use ui_gfx_s2::geometry::rect_f::RectF;

    use super::*;
    use crate::app_data_proto::PositionProto;

    const EPSILON: f32 = 1e-3;

    const VALID_JSON: &str = r#"{"anchor": [
      0,
      0
    ],
    "anchor_to_target": [
      0.5,
      0.5
    ]
    }"#;

    const VALID_JSON_NO_ANCHOR_POINT: &str = r#"{"anchor_to_target": [
      0.1796875,
      0.25
    ]
    }"#;

    const INVALID_JSON_WRONG_ANCHOR_POINT: &str = r#"{"anchor": [
      1.0,
      2
    ],
    "anchor_to_target": [
      -0.1796875,
      -0.25
    ]
    }"#;

    const INVALID_JSON_INCOMPLETE_ANCHOR_POINT: &str = r#"{"anchor": [
      1.0
    ],
    "anchor_to_target": [
      -0.1796875,
      -0.25
    ]
    }"#;

    const INVALID_JSON_TOO_MUCH_VECTOR_TO_TARGET: &str = r#"{"anchor": [
      1.0,
      1.0
    ],
    "anchor_to_target": [
      -0.1796875,
      -2,
      3
    ]
    }"#;

    const INVALID_JSON_WRONG_VECTOR_TO_TARGET: &str = r#"{"anchor": [
      1.0,
      1.0
    ],
    "anchor_to_target": [
      -0.1796875,
      -2
    ]
    }"#;

    const INVALID_JSON_OUT_SIDE_WINDOW: &str = r#"{"anchor": [
      1.0,
      0.0
    ],
    "anchor_to_target": [
      -0.1796875,
      -0.5
    ]
    }"#;

    const JSON_CALCULATE_TARGET_UPPER_LEFT: &str = r#"{"anchor": [
      1.0,
      1.0
    ],
    "anchor_to_target": [
      -0.8,
      -0.8
    ]
    }"#;

    const VALID_JSON_ASPECT_RATIO: &str = r#"{
    "anchor_to_target": [
      0.5,
      0.5
    ],
    "aspect_ratio": 1.5,
    "x_on_y": 0.8,
    "y_on_x": 0.6
    }"#;

    const INVALID_JSON_ASPECT_RATIO_NO_X_ON_Y: &str = r#"{
    "anchor_to_target": [
      0.5,
      0.5
    ],
    "aspect_ratio": 1.5,
    "y_on_x": 0.6
    }"#;

    const INVALID_JSON_BOTH_DEPENDENT: &str = r#"{
    "anchor_to_target": [
      0.5,
      0.5
    ],
    "x_on_y": 1.5,
    "y_on_x": 0.6
    }"#;

    const VALID_JSON_HEIGHT_DEPENDENT: &str = r#"{
    "anchor_to_target": [
      0.5,
      0.5
    ],
    "x_on_y": 0.8
    }"#;

    const VALID_JSON_WIDTH_DEPENDENT: &str = r#"{
    "anchor_to_target": [
      0.5,
      0.5
    ],
    "y_on_x": 0.8
    }"#;

    const INVALID_X_ON_Y_JSON: &str = r#"{
    "anchor_to_target": [
      0.5,
      0.5
    ],
    "x_on_y": -1.8
    }"#;

    const VALID_JSON_HEIGHT_DEP_ANCHOR_BR: &str = r#"{
    "anchor": [
      1,
      1
    ],
    "anchor_to_target": [
      -0.5,
      -0.5
    ],
    "x_on_y": 0.8
    }"#;

    const VALID_JSON_HEIGHT_DEP_ANCHOR_BL: &str = r#"{
    "anchor": [
      0,
      1
    ],
    "anchor_to_target": [
      0.5,
      -0.5
    ],
    "x_on_y": 0.8
    }"#;

    const VALID_JSON_HEIGHT_DEP_ANCHOR_TR: &str = r#"{
    "anchor": [
      1,
      0
    ],
    "anchor_to_target": [
      -0.5,
      0.5
    ],
    "x_on_y": 0.8
    }"#;

    const VALID_JSON_WIDTH_DEP_ANCHOR_BR: &str = r#"{
    "anchor": [
      1,
      1
    ],
    "anchor_to_target": [
      -0.5,
      -0.5
    ],
    "y_on_x": 0.8
    }"#;

    const VALID_JSON_WIDTH_DEP_ANCHOR_BL: &str = r#"{
    "anchor": [
      0,
      1
    ],
    "anchor_to_target": [
      0.5,
      -0.5
    ],
    "y_on_x": 0.8
    }"#;

    const VALID_JSON_WIDTH_DEP_ANCHOR_TR: &str = r#"{
    "anchor": [
      1,
      0
    ],
    "anchor_to_target": [
      -0.5,
      0.5
    ],
    "y_on_x": 0.8
    }"#;

    /// `JSONReader::ReadAndReturnValueWithError` with the Chromium extensions,
    /// then the dictionary of the value.
    fn parse_dict(text: &str) -> Dict {
        let value = Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS);
        assert!(value.as_ref().is_some_and(|v| v.as_dict().is_some()));
        match value {
            Some(Value::Dict(dict)) => dict,
            _ => Dict::new(),
        }
    }

    fn assert_near(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < EPSILON,
            "{actual} != {expected}"
        );
    }

    #[test]
    fn test_parse_json() {
        // For default position
        // Parse valid Json.
        let mut pos = Position::new(PositionType::Default);
        assert!(pos.parse_from_json(&parse_dict(VALID_JSON)));
        assert_eq!(pos.anchor(), PointF::new(0.0, 0.0));
        assert_eq!(pos.anchor_to_target(), Vector2dF::new(0.5, 0.5));

        // Parse valid Json without anchor point.
        let mut pos = Position::new(PositionType::Default);
        assert!(pos.parse_from_json(&parse_dict(VALID_JSON_NO_ANCHOR_POINT)));
        assert_eq!(pos.anchor(), PointF::new(0.0, 0.0));
        assert_eq!(pos.anchor_to_target(), Vector2dF::new(0.1796875, 0.25));

        // Parse invalid Json with wrong anchor point.
        let mut pos = Position::new(PositionType::Default);
        assert!(!pos.parse_from_json(&parse_dict(INVALID_JSON_WRONG_ANCHOR_POINT)));

        // Parse invalid Json with incomplete anchor point.
        let mut pos = Position::new(PositionType::Default);
        assert!(!pos.parse_from_json(&parse_dict(INVALID_JSON_INCOMPLETE_ANCHOR_POINT)));

        // Parse invalid Json with too much values for vector to target.
        let mut pos = Position::new(PositionType::Default);
        assert!(!pos.parse_from_json(&parse_dict(INVALID_JSON_TOO_MUCH_VECTOR_TO_TARGET)));

        // Parse invalid Json with wrong vector to target.
        let mut pos = Position::new(PositionType::Default);
        assert!(!pos.parse_from_json(&parse_dict(INVALID_JSON_WRONG_VECTOR_TO_TARGET)));

        // Parse invalid Json with target position outside of the window.
        let mut pos = Position::new(PositionType::Default);
        assert!(!pos.parse_from_json(&parse_dict(INVALID_JSON_OUT_SIDE_WINDOW)));

        // Parse valid Json for aspect ratio dependent position.
        let mut pos = Position::new(PositionType::Dependent);
        assert!(pos.parse_from_json(&parse_dict(VALID_JSON_ASPECT_RATIO)));
        assert_near(pos.aspect_ratio().unwrap_or(f32::NAN), 1.5);
        assert_near(pos.x_on_y().unwrap_or(f32::NAN), 0.8);
        assert_near(pos.y_on_x().unwrap_or(f32::NAN), 0.6);

        // Parse invalid Json for aspect ration dependent position - missing x_on_y.
        let mut pos = Position::new(PositionType::Dependent);
        assert!(!pos.parse_from_json(&parse_dict(INVALID_JSON_ASPECT_RATIO_NO_X_ON_Y)));

        // Parse valid Json for height dependent position.
        let mut pos = Position::new(PositionType::Dependent);
        assert!(pos.parse_from_json(&parse_dict(VALID_JSON_HEIGHT_DEPENDENT)));
        assert_near(pos.x_on_y().unwrap_or(f32::NAN), 0.8);

        // Parse invalid Json for non-aspect-ratio-dependent position - present both
        // x_on_y and y_on_x.
        let mut pos = Position::new(PositionType::Dependent);
        assert!(!pos.parse_from_json(&parse_dict(INVALID_JSON_BOTH_DEPENDENT)));

        // Parse Json with invalid x_on_y value.
        let mut pos = Position::new(PositionType::Dependent);
        assert!(!pos.parse_from_json(&parse_dict(INVALID_X_ON_Y_JSON)));
    }

    #[test]
    fn test_calculate_default_position() {
        // Calculate the target position in the center.
        let mut pos = Position::new(PositionType::Default);
        assert!(pos.parse_from_json(&parse_dict(VALID_JSON)));
        let mut bounds = RectF::new(200.0, 400.0);
        let target = pos.calculate_position(&bounds);
        assert_eq!(target, PointF::new(100.0, 200.0));

        // Calculate the target position with anchor point at the bottom-right corner.
        let mut pos = Position::new(PositionType::Default);
        assert!(pos.parse_from_json(&parse_dict(JSON_CALCULATE_TARGET_UPPER_LEFT)));
        let target = pos.calculate_position(&bounds);
        assert_near(target.x(), 40.0);
        assert_near(target.y(), 80.0);

        bounds.set_width(300.0);
        bounds.set_height(400.0);
        let target = pos.calculate_position(&bounds);
        assert_near(target.x(), 60.0);
        assert_near(target.y(), 80.0);
    }

    #[test]
    fn test_calculate_position_height_dependent() {
        // Parse the position with the default anchor.
        let mut pos = Position::new(PositionType::Dependent);
        assert!(pos.parse_from_json(&parse_dict(VALID_JSON_HEIGHT_DEPENDENT)));
        let mut bounds = RectF::new(200.0, 400.0);
        let target = pos.calculate_position(&bounds);
        assert_near(target.x(), 160.0);
        assert_near(target.y(), 200.0);

        // Give a height which may calculate the x value outside of the window bounds.
        // The result x should be inside of the window bounds.
        bounds.set_height(600.0);
        let target = pos.calculate_position(&bounds);
        assert_near(target.x(), 199.0);
        assert_near(target.y(), 300.0);

        // Parse the position with anchor on the bottom-right corner.
        let mut pos = Position::new(PositionType::Dependent);
        assert!(pos.parse_from_json(&parse_dict(VALID_JSON_HEIGHT_DEP_ANCHOR_BR)));
        bounds.set_height(400.0);
        let target = pos.calculate_position(&bounds);
        assert_near(target.x(), 40.0);
        assert_near(target.y(), 200.0);

        bounds.set_height(600.0);
        let target = pos.calculate_position(&bounds);
        assert_near(target.x(), 0.0);
        assert_near(target.y(), 300.0);

        // Parse the position with anchor on the bottom-left corner.
        let mut pos = Position::new(PositionType::Dependent);
        assert!(pos.parse_from_json(&parse_dict(VALID_JSON_HEIGHT_DEP_ANCHOR_BL)));
        bounds.set_height(400.0);
        let target = pos.calculate_position(&bounds);
        assert_near(target.x(), 160.0);
        assert_near(target.y(), 200.0);

        // Parse the position with anchor on the top-right corner.
        let mut pos = Position::new(PositionType::Dependent);
        assert!(pos.parse_from_json(&parse_dict(VALID_JSON_HEIGHT_DEP_ANCHOR_TR)));
        bounds.set_height(400.0);
        let target = pos.calculate_position(&bounds);
        assert_near(target.x(), 40.0);
        assert_near(target.y(), 200.0);
    }

    #[test]
    fn test_calculate_position_width_dependent() {
        // Parse the position with the default anchor.
        let mut pos = Position::new(PositionType::Dependent);
        assert!(pos.parse_from_json(&parse_dict(VALID_JSON_WIDTH_DEPENDENT)));
        let mut bounds = RectF::new(200.0, 400.0);
        let target = pos.calculate_position(&bounds);
        assert_near(target.x(), 100.0);
        assert_near(target.y(), 80.0);

        // Give a width which may calculate the y value outside of the window bounds.
        // The result y should be inside of the window bounds.
        bounds.set_width(1200.0);
        let target = pos.calculate_position(&bounds);
        assert_near(target.x(), 600.0);
        assert_near(target.y(), 399.0);

        // Parse the position with anchor on the bottom-right corner.
        let mut pos = Position::new(PositionType::Dependent);
        assert!(pos.parse_from_json(&parse_dict(VALID_JSON_WIDTH_DEP_ANCHOR_BR)));
        bounds.set_width(200.0);
        let target = pos.calculate_position(&bounds);
        assert_near(target.x(), 100.0);
        assert_near(target.y(), 320.0);

        bounds.set_width(1200.0);
        let target = pos.calculate_position(&bounds);
        assert_near(target.x(), 600.0);
        assert_near(target.y(), 0.0);

        // Parse the position with anchor on the bottom-left corner.
        let mut pos = Position::new(PositionType::Dependent);
        assert!(pos.parse_from_json(&parse_dict(VALID_JSON_WIDTH_DEP_ANCHOR_BL)));
        bounds.set_width(200.0);
        let target = pos.calculate_position(&bounds);
        assert_near(target.x(), 100.0);
        assert_near(target.y(), 320.0);

        // Parse the position with anchor on the top-right corner.
        let mut pos = Position::new(PositionType::Dependent);
        assert!(pos.parse_from_json(&parse_dict(VALID_JSON_WIDTH_DEP_ANCHOR_TR)));
        bounds.set_width(200.0);
        let target = pos.calculate_position(&bounds);
        assert_near(target.x(), 100.0);
        assert_near(target.y(), 80.0);
    }

    #[test]
    fn test_calculate_position_aspect_ratio_dependent() {
        let mut pos = Position::new(PositionType::Dependent);
        assert!(pos.parse_from_json(&parse_dict(VALID_JSON_ASPECT_RATIO)));
        let mut bounds = RectF::new(200.0, 400.0);
        let target = pos.calculate_position(&bounds);
        assert_near(target.x(), 100.0);
        assert_near(target.y(), 60.0);

        bounds.set_width(800.0);
        let target = pos.calculate_position(&bounds);
        assert_near(target.x(), 160.0);
        assert_near(target.y(), 200.0);
    }

    #[test]
    fn test_position_equality() {
        let mut pos1 = Position::new(PositionType::Default);
        let mut pos2 = Position::new(PositionType::Default);
        assert_eq!(pos1, pos2);

        let mut pos3 = Position::new(PositionType::Dependent);
        assert_ne!(pos1, pos3);

        pos2.normalize(Point::new(10, 20), &RectF::new(100.0, 150.0));
        assert_ne!(pos1, pos2);

        pos1.normalize(Point::new(10, 20), &RectF::new(100.0, 150.0));
        assert_eq!(pos1, pos2);

        pos3.normalize(Point::new(10, 20), &RectF::new(100.0, 150.0));
        assert_eq!(pos1, pos3);
    }

    #[test]
    fn test_proto_conversion() {
        let mut pos = Position::new(PositionType::Default);
        assert!(pos.parse_from_json(&parse_dict(VALID_JSON)));

        let proto = pos.convert_to_proto();
        assert!(!proto.anchor_to_target.is_empty());
        assert_eq!(proto.anchor_to_target.len(), 2);
        assert_eq!(proto.anchor_to_target.first().copied(), Some(0.5));
        assert_eq!(proto.anchor_to_target.get(1).copied(), Some(0.5));

        let deserialized = Position::convert_from_proto(&proto);
        let Some(deserialized) = deserialized else {
            panic!("the proto of a valid position must convert");
        };
        assert_eq!(deserialized.anchor_to_target(), Vector2dF::new(0.5, 0.5));
    }

    #[test]
    fn test_convert_from_invalid_proto() {
        // Require two elements for anchor_to_target.
        let empty_proto = PositionProto::default();
        assert!(Position::convert_from_proto(&empty_proto).is_none());

        let mut one_element_proto = PositionProto::default();
        one_element_proto.add_anchor_to_target(0.5);
        assert!(Position::convert_from_proto(&one_element_proto).is_none());

        let mut three_elements_proto = PositionProto::default();
        three_elements_proto.add_anchor_to_target(0.5);
        three_elements_proto.add_anchor_to_target(0.5);
        three_elements_proto.add_anchor_to_target(0.5);
        assert!(Position::convert_from_proto(&three_elements_proto).is_none());

        // Require the target position inside of the window, the same as the JSON
        // parsing.
        let negative_proto = PositionProto {
            anchor_to_target: vec![-0.4, 0.5],
        };
        assert!(Position::convert_from_proto(&negative_proto).is_none());

        let too_large_proto = PositionProto {
            anchor_to_target: vec![0.5, 3.7],
        };
        assert!(Position::convert_from_proto(&too_large_proto).is_none());

        let right_bottom_corner_proto = PositionProto {
            anchor_to_target: vec![1.0, 1.0],
        };
        assert!(Position::convert_from_proto(&right_bottom_corner_proto).is_none());

        let nan_proto = PositionProto {
            anchor_to_target: vec![f32::NAN, 0.5],
        };
        assert!(Position::convert_from_proto(&nan_proto).is_none());

        let origin_proto = PositionProto {
            anchor_to_target: vec![0.0, 0.0],
        };
        let Some(position) = Position::convert_from_proto(&origin_proto) else {
            panic!("the origin is inside of the window");
        };
        assert_eq!(position.anchor_to_target(), Vector2dF::new(0.0, 0.0));
    }
}
