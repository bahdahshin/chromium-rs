// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Integer outsets: the space outside a rectangle's edges.

use std::ops::{Add, Sub};

use crate::geometry::insets::Insets;

insets_outsets_base!(
    /// The space outside each edge of a rectangle, with integer values.
    Outsets
);

impl Outsets {
    /// Conversion from `Outsets` to `Insets` negates all components.
    pub fn to_insets(&self) -> Insets {
        let mut result = Insets::default();
        result
            .set_left_right(self.left().wrapping_neg(), self.right().wrapping_neg())
            .set_top_bottom(self.top().wrapping_neg(), self.bottom().wrapping_neg());
        result
    }
}

impl Add for Outsets {
    type Output = Self;

    fn add(mut self, rhs: Self) -> Self {
        self += rhs;
        self
    }
}

impl Sub for Outsets {
    type Output = Self;

    fn sub(mut self, rhs: Self) -> Self {
        self -= rhs;
        self
    }
}
