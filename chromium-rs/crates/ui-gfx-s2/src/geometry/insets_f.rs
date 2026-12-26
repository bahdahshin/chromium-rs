// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/geometry/insets_f.cc`.

use ui_gfx_s1::geometry::{InsetsF, OutsetsF};

/// `InsetsF::ToOutsets`, the only function of `insets_f.cc`.
pub trait InsetsFCc {
    /// Conversion from `InsetsF` to `OutsetsF` negates all components.
    fn to_outsets(&self) -> OutsetsF;
}

impl InsetsFCc for InsetsF {
    fn to_outsets(&self) -> OutsetsF {
        let mut result = OutsetsF::default();
        result
            .set_left(-self.left())
            .set_right(-self.right())
            .set_top(-self.top())
            .set_bottom(-self.bottom());
        result
    }
}
