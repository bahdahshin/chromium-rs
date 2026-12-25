// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/geometry/insets_outsets_base.cc`, the `ToString` of the template
//! that `Insets` and `Outsets` share.

use ui_gfx_s1::geometry::{Insets, Outsets};

use crate::printf::format_g;

/// `InsetsOutsetsBase<T>::ToString`, for `Insets` and `Outsets`.
pub trait InsetsOutsetsBaseCc {
    /// `"x:left,right y:top,bottom"`.
    ///
    /// The C++ passes `int` fields to `%g`, which reads a `double`. That is
    /// undefined. This port formats each value as `%g` of its integer value.
    fn to_string_cc(&self) -> String;
}

impl InsetsOutsetsBaseCc for Insets {
    fn to_string_cc(&self) -> String {
        format!(
            "x:{},{} y:{},{}",
            format_g(f64::from(self.left())),
            format_g(f64::from(self.right())),
            format_g(f64::from(self.top())),
            format_g(f64::from(self.bottom())),
        )
    }
}

impl InsetsOutsetsBaseCc for Outsets {
    fn to_string_cc(&self) -> String {
        format!(
            "x:{},{} y:{},{}",
            format_g(f64::from(self.left())),
            format_g(f64::from(self.right())),
            format_g(f64::from(self.top())),
            format_g(f64::from(self.bottom())),
        )
    }
}
