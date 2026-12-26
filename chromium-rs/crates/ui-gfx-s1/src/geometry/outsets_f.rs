// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Floating point outsets: the space outside a rectangle's edges.

use std::ops::{Add, Sub};

use crate::geometry::insets_f::InsetsF;

insets_outsets_f_base!(
    /// The space outside each edge of a rectangle, with floating point values.
    OutsetsF
);

impl OutsetsF {
    /// Conversion from `OutsetsF` to `InsetsF` negates all components.
    pub fn to_insets(&self) -> InsetsF {
        let mut result = InsetsF::default();
        result
            .set_left(-self.left())
            .set_right(-self.right())
            .set_top(-self.top())
            .set_bottom(-self.bottom());
        result
    }
}

impl Add for OutsetsF {
    type Output = Self;

    fn add(mut self, rhs: Self) -> Self {
        self += rhs;
        self
    }
}

impl Sub for OutsetsF {
    type Output = Self;

    fn sub(mut self, rhs: Self) -> Self {
        self -= rhs;
        self
    }
}
