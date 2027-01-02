// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `display::DisplayConfigurationParams`: the parameters of one display in a
//! configuration request.

use ui_display_s1::display_mode::DisplayMode;
use ui_gfx_s1::geometry::point::Point;

/// The parameters of one display.
#[derive(Debug, Default)]
pub struct DisplayConfigurationParams {
    pub id: i64,
    pub origin: Point,
    /// `None` when no mode is set.
    pub mode: Option<Box<DisplayMode>>,
    pub enable_vrr: bool,
}

impl DisplayConfigurationParams {
    /// Makes the parameters for display `id`. A copy of `mode` is kept, if
    /// there is one.
    pub fn new(id: i64, origin: Point, mode: Option<&DisplayMode>, enable_vrr: bool) -> Self {
        Self {
            id,
            origin,
            mode: mode.map(DisplayMode::clone_mode),
            enable_vrr,
        }
    }
}

impl Clone for DisplayConfigurationParams {
    /// The copy constructor: the mode is cloned, and the fields are taken over
    /// by `new`, as in the C++.
    fn clone(&self) -> Self {
        Self::new(self.id, self.origin, self.mode.as_deref(), self.enable_vrr)
    }
}

impl PartialEq for DisplayConfigurationParams {
    /// Two parameter sets are equal when the ids, origins, VRR flags and modes
    /// are equal. Two missing modes are equal.
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.origin == other.origin
            && self.mode == other.mode
            && self.enable_vrr == other.enable_vrr
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_no_mode_and_zero_id() {
        let params = DisplayConfigurationParams::default();
        assert_eq!(params.id, 0);
        assert_eq!(params.origin, Point::new(0, 0));
        assert!(params.mode.is_none());
        assert!(!params.enable_vrr);
    }

    #[test]
    fn equality_compares_every_field() {
        let a = DisplayConfigurationParams::new(7, Point::new(1, 2), None, false);
        let b = a.clone();
        assert!(a == b);
        let c = DisplayConfigurationParams::new(7, Point::new(1, 2), None, true);
        assert!(a != c);
        let d = DisplayConfigurationParams::new(8, Point::new(1, 2), None, false);
        assert!(a != d);
        let e = DisplayConfigurationParams::new(7, Point::new(3, 2), None, false);
        assert!(a != e);
    }
}
