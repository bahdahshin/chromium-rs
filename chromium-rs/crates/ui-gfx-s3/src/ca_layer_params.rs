// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/gfx/ca_layer_params.h` and `.cc`.
//!
//! The C++ struct has fields that exist only on Apple systems: a fence port,
//! and an IOSurface port. They are left out, so this struct has the fields that
//! Linux and ChromeOS compile: `ca_context_id`, `pixel_size` and `scale_factor`.
//! The copy constructor is deleted in C++, so this type is not `Clone`. Use
//! [`CALayerParams::clone_without_fence`] to copy it.

use ui_gfx_s1::geometry::Size;

/// `gfx::CALayerParams`: the parameters needed to add a composited frame to a
/// CALayer. It is used only on macOS.
#[derive(Debug, PartialEq)]
pub struct CALayerParams {
    /// The id that can create a `CALayerHost` in the browser process, which
    /// displays a CALayerTree rooted in the GPU process. It is non-zero when
    /// remote CoreAnimation is used.
    pub ca_context_id: u32,
    /// The geometry of the frame.
    pub pixel_size: Size,
    pub scale_factor: f32,
}

impl Default for CALayerParams {
    fn default() -> Self {
        Self {
            ca_context_id: 0,
            pixel_size: Size::default(),
            scale_factor: 1.0,
        }
    }
}

impl CALayerParams {
    /// Returns a copy of `self`. The C++ clone does not keep the fence port,
    /// and this type has none.
    pub fn clone_without_fence(&self) -> Self {
        Self {
            ca_context_id: self.ca_context_id,
            pixel_size: self.pixel_size,
            scale_factor: self.scale_factor,
        }
    }

    /// Helper to short-circuit code that handles `CALayerParams` on non-macOS
    /// platforms. Here a zero `ca_context_id` is the only empty case.
    pub fn is_empty(&self) -> bool {
        self.ca_context_id == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_empty_with_unit_scale() {
        let params = CALayerParams::default();
        assert_eq!(params.ca_context_id, 0);
        assert_eq!(params.pixel_size, Size::new(0, 0));
        assert_eq!(params.scale_factor, 1.0);
        assert!(params.is_empty());
    }

    #[test]
    fn a_context_id_makes_it_non_empty() {
        let params = CALayerParams {
            ca_context_id: 7,
            ..CALayerParams::default()
        };
        assert!(!params.is_empty());
    }

    #[test]
    fn clone_without_fence_copies_the_fields() {
        let params = CALayerParams {
            ca_context_id: 3,
            pixel_size: Size::new(640, 480),
            scale_factor: 2.0,
        };
        let copy = params.clone_without_fence();
        assert_eq!(copy, params);
    }

    #[test]
    fn equality_compares_every_field() {
        let base = CALayerParams {
            ca_context_id: 1,
            pixel_size: Size::new(10, 20),
            scale_factor: 1.5,
        };
        assert_eq!(base, base.clone_without_fence());
        let other_id = CALayerParams {
            ca_context_id: 2,
            ..base.clone_without_fence()
        };
        assert_ne!(base, other_id);
        let other_scale = CALayerParams {
            scale_factor: 2.0,
            ..base.clone_without_fence()
        };
        assert_ne!(base, other_scale);
        let other_size = CALayerParams {
            pixel_size: Size::new(10, 21),
            ..base.clone_without_fence()
        };
        assert_ne!(base, other_size);
    }
}
