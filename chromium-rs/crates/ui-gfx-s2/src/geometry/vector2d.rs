// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/geometry/vector2d.cc`. `Vector2d` is in `ui-gfx-s1`, so its
//! functions are a trait here. Each method calls the `ui-gfx-s1` method of the
//! same behaviour, or does the work where `ui-gfx-s1` has none.

use ui_gfx_s1::geometry::Vector2d;

/// The functions of `vector2d.cc` on `Vector2d`.
pub trait Vector2dCc {
    fn is_zero(&self) -> bool;
    fn add_vector(&mut self, other: &Vector2d);
    fn subtract_vector(&mut self, other: &Vector2d);
    fn length_squared(&self) -> i64;
    fn length(&self) -> f32;
    /// `"[x y]"`.
    fn to_string_cc(&self) -> String;
}

impl Vector2dCc for Vector2d {
    fn is_zero(&self) -> bool {
        Vector2d::is_zero(self)
    }

    fn add_vector(&mut self, other: &Vector2d) {
        Vector2d::add_vector(self, other);
    }

    fn subtract_vector(&mut self, other: &Vector2d) {
        Vector2d::subtract_vector(self, other);
    }

    fn length_squared(&self) -> i64 {
        Vector2d::length_squared(self)
    }

    fn length(&self) -> f32 {
        Vector2d::length(self)
    }

    fn to_string_cc(&self) -> String {
        format!("[{} {}]", self.x(), self.y())
    }
}
