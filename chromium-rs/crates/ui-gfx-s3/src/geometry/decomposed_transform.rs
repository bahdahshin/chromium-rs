// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/geometry/decomposed_transform.h` and `.cc`.
//!
//! Neither file is in a slice of its own, so they are ported here with the
//! `Matrix44` code that returns them.

use ui_gfx_s2::printf::format_g;

use crate::geometry::quaternion::Quaternion;

/// `%+lg`: the value with `%g`, and a sign in front of a positive value.
fn format_signed_g(value: f64) -> String {
    let text = format_g(value);
    if text.starts_with('-') {
        text
    } else {
        format!("+{text}")
    }
}

/// `gfx::DecomposedTransform`: a transform as translation, scale, skew,
/// perspective and rotation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DecomposedTransform {
    pub translate: [f64; 3],
    pub scale: [f64; 3],
    pub skew: [f64; 3],
    pub perspective: [f64; 4],
    pub quaternion: Quaternion,
}

impl Default for DecomposedTransform {
    fn default() -> Self {
        Self {
            translate: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            skew: [0.0, 0.0, 0.0],
            perspective: [0.0, 0.0, 0.0, 1.0],
            quaternion: Quaternion::default(),
        }
    }
}

impl DecomposedTransform {
    /// `ToString`: one line for each field, with `%+lg` numbers.
    pub fn to_string_cc(&self) -> String {
        let f = format_signed_g;
        format!(
            "translate: {} {} {}\nscale: {} {} {}\nskew: {} {} {}\nperspective: {} {} {} {}\nquaternion: {} {} {} {}\n",
            f(self.translate[0]),
            f(self.translate[1]),
            f(self.translate[2]),
            f(self.scale[0]),
            f(self.scale[1]),
            f(self.scale[2]),
            f(self.skew[0]),
            f(self.skew[1]),
            f(self.skew[2]),
            f(self.perspective[0]),
            f(self.perspective[1]),
            f(self.perspective[2]),
            f(self.perspective[3]),
            f(self.quaternion.x()),
            f(self.quaternion.y()),
            f(self.quaternion.z()),
            f(self.quaternion.w()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_the_identity() {
        let d = DecomposedTransform::default();
        assert_eq!(d.scale, [1.0, 1.0, 1.0]);
        assert_eq!(d.perspective, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(d.quaternion, Quaternion::default());
    }

    #[test]
    fn signed_numbers_have_a_sign() {
        assert_eq!(format_signed_g(1.5), "+1.5");
        assert_eq!(format_signed_g(-2.0), "-2");
    }
}
