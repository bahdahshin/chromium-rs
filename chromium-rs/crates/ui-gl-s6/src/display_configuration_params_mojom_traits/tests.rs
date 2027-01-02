// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of the read of `DisplayConfigurationParams`. The C++ file has no unit
//! test of its own.

use ui_gfx_s1::geometry::size::Size;

use super::*;

struct FakeParams {
    origin: Option<Point>,
    // `Some(true)` is a message with a mode, `Some(false)` one without.
    mode: Option<bool>,
}

impl DisplayConfigurationParamsDataView for FakeParams {
    fn read_origin(&self) -> Option<Point> {
        self.origin
    }

    fn read_mode(&self) -> Option<Option<DisplayMode>> {
        self.mode.map(|has_mode| {
            has_mode.then(|| {
                DisplayMode::new_without_vsync_rate_min(Size::new(1920, 1080), false, 60.0)
            })
        })
    }

    fn id(&self) -> i64 {
        42
    }

    fn enable_vrr(&self) -> bool {
        true
    }
}

#[test]
fn read_without_a_mode_keeps_the_other_fields() {
    let data = FakeParams {
        origin: Some(Point::new(10, 20)),
        mode: Some(false),
    };
    let params = read_display_configuration_params(&data).expect("valid params");
    assert_eq!(params.id, 42);
    assert_eq!(params.origin, Point::new(10, 20));
    assert!(params.mode.is_none());
    assert!(params.enable_vrr);
}

#[test]
fn read_with_a_mode_keeps_the_mode() {
    let data = FakeParams {
        origin: Some(Point::new(0, 0)),
        mode: Some(true),
    };
    let params = read_display_configuration_params(&data).expect("valid params");
    let mode = params.mode.expect("the mode is kept");
    assert_eq!(mode.size(), Size::new(1920, 1080));
}

#[test]
fn invalid_origin_or_mode_rejects_the_message() {
    let no_origin = FakeParams {
        origin: None,
        mode: Some(false),
    };
    assert!(read_display_configuration_params(&no_origin).is_none());

    let no_mode = FakeParams {
        origin: Some(Point::new(0, 0)),
        mode: None,
    };
    assert!(read_display_configuration_params(&no_mode).is_none());
}

#[test]
fn getters_return_the_fields_for_the_message() {
    let params = DisplayConfigurationParams {
        id: 7,
        origin: Point::new(1, 2),
        mode: None,
        enable_vrr: true,
    };
    assert_eq!(id(&params), 7);
    assert_eq!(origin(&params), Point::new(1, 2));
    assert!(mode(&params).is_none());
    assert!(enable_vrr(&params));
}
