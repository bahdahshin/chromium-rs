// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Converts pixel coordinates to fractional coordinates. Ports
//! `remoting/protocol/coordinate_conversion.{h,cc}`.
//!
//! The C++ takes `webrtc::ScreenId`, `webrtc::DesktopSize` and
//! `webrtc::DesktopVector`. webrtc is not ported, so the screen id is an `i64`,
//! the size is `(width, height)` and the coordinate is `(x, y)`, all `i32` as in
//! webrtc.

use chromium_proto::remoting::proto::coordinates::FractionalCoordinate;

/// `CalculateFractionalCoordinate`: a value in `[0, 1]`, where 0 is the first
/// pixel and 1 is the last. A screen of size one or less gives 0.
fn calculate_fractional_coordinate(val: i32, size: i32) -> f32 {
    if size <= 1 {
        return 0.0;
    }
    // Clamp to prevent bogus values, in case the coordinates are out-of-sync with
    // the display config.
    (val as f32 / (size - 1) as f32).clamp(0.0, 1.0)
}

/// `ToFractionalCoordinate`. `screen_size` is `(width, height)` and
/// `coordinate` is `(x, y)`.
pub fn to_fractional_coordinate(
    screen_id: i64,
    screen_size: (i32, i32),
    coordinate: (i32, i32),
) -> FractionalCoordinate {
    FractionalCoordinate {
        screen_id: Some(screen_id),
        x: Some(calculate_fractional_coordinate(coordinate.0, screen_size.0)),
        y: Some(calculate_fractional_coordinate(coordinate.1, screen_size.1)),
        ..FractionalCoordinate::default()
    }
}
