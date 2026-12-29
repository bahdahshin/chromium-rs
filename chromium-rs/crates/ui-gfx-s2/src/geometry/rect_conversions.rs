// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Conversions from `RectF` to `Rect`, `ui/gfx/geometry/rect_conversions.h`
//! and `rect_conversions.cc`.

use crate::geometry::rect::Rect;
use crate::geometry::rect_f::RectF;

/// `FloorIgnoringError`: rounds to the nearest integer when that is within
/// `error`, and rounds down otherwise.
fn floor_ignoring_error(f: f32, error: f32) -> i32 {
    let rounded = f.round() as i32;
    if ((rounded as f32) - f).abs() < error {
        rounded
    } else {
        f.floor() as i32
    }
}

/// `CeilIgnoringError`: rounds to the nearest integer when that is within
/// `error`, and rounds up otherwise.
fn ceil_ignoring_error(f: f32, error: f32) -> i32 {
    let rounded = f.round() as i32;
    if ((rounded as f32) - f).abs() < error {
        rounded
    } else {
        f.ceil() as i32
    }
}

/// The smallest integer rectangle that contains `r`.
pub fn to_enclosing_rect(r: &RectF) -> Rect {
    let left = r.x().floor() as i32;
    let right = if r.width() != 0.0 {
        r.right().ceil() as i32
    } else {
        left
    };
    let top = r.y().floor() as i32;
    let bottom = if r.height() != 0.0 {
        r.bottom().ceil() as i32
    } else {
        top
    };
    let mut result = Rect::default();
    result.set_by_bounds(left, top, right, bottom);
    result
}

/// [`to_enclosing_rect`], but an edge within `error` of an integer is taken
/// as that integer.
pub fn to_enclosing_rect_ignoring_error(r: &RectF, error: f32) -> Rect {
    let left = floor_ignoring_error(r.x(), error);
    let right = if r.width() != 0.0 {
        ceil_ignoring_error(r.right(), error)
    } else {
        left
    };
    let top = floor_ignoring_error(r.y(), error);
    let bottom = if r.height() != 0.0 {
        ceil_ignoring_error(r.bottom(), error)
    } else {
        top
    };
    let mut result = Rect::default();
    result.set_by_bounds(left, top, right, bottom);
    result
}

/// The largest integer rectangle inside `rect`.
pub fn to_enclosed_rect(rect: &RectF) -> Rect {
    let mut result = Rect::default();
    result.set_by_bounds(
        rect.x().ceil() as i32,
        rect.y().ceil() as i32,
        rect.right().floor() as i32,
        rect.bottom().floor() as i32,
    );
    result
}

/// [`to_enclosed_rect`], but an edge within `error` of an integer is taken
/// as that integer.
pub fn to_enclosed_rect_ignoring_error(r: &RectF, error: f32) -> Rect {
    let left = ceil_ignoring_error(r.x(), error);
    let right = if r.width() != 0.0 {
        floor_ignoring_error(r.right(), error)
    } else {
        left
    };
    let top = ceil_ignoring_error(r.y(), error);
    let bottom = if r.height() != 0.0 {
        floor_ignoring_error(r.bottom(), error)
    } else {
        top
    };
    let mut result = Rect::default();
    result.set_by_bounds(left, top, right, bottom);
    result
}

/// `rect` with each edge rounded to the nearest integer.
pub fn to_nearest_rect(rect: &RectF) -> Rect {
    let min_x = rect.x().round() as i32;
    let min_y = rect.y().round() as i32;
    let max_x = rect.right().round() as i32;
    let max_y = rect.bottom().round() as i32;
    let mut result = Rect::default();
    result.set_by_bounds(min_x, min_y, max_x, max_y);
    result
}

/// Whether each edge of `rect` is within `distance` of an integer.
pub fn is_nearest_rect_within_distance(rect: &RectF, distance: f32) -> bool {
    let float_min_x = rect.x();
    let float_min_y = rect.y();
    let float_max_x = rect.right();
    let float_max_y = rect.bottom();
    let min_x = float_min_x.round() as i32;
    let min_y = float_min_y.round() as i32;
    let max_x = float_max_x.round() as i32;
    let max_y = float_max_y.round() as i32;
    ((min_x as f32) - float_min_x).abs() < distance
        && ((min_y as f32) - float_min_y).abs() < distance
        && ((max_x as f32) - float_max_x).abs() < distance
        && ((max_y as f32) - float_max_y).abs() < distance
}

/// `rect` with each edge rounded to the nearest integer, halves away from
/// zero.
pub fn to_rounded_rect(rect: &RectF) -> Rect {
    let mut result = Rect::default();
    result.set_by_bounds(
        rect.x().round() as i32,
        rect.y().round() as i32,
        rect.right().round() as i32,
        rect.bottom().round() as i32,
    );
    result
}

/// `rect` with the origin and size rounded down.
pub fn to_floored_rect_deprecated(rect: &RectF) -> Rect {
    Rect::from_xywh(
        rect.x().floor() as i32,
        rect.y().floor() as i32,
        rect.width().floor() as i32,
        rect.height().floor() as i32,
    )
}
