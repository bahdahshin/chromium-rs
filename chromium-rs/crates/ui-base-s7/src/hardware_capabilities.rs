// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::HardwareCapabilities`: what the display hardware can overlay.

use std::collections::BTreeSet;
use std::rc::Rc;

use components_viz_s1::shared_image_format::SharedImageFormat;

/// `ui::HardwareCapabilities`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HardwareCapabilities {
    /// Whether this is a valid response from the HardwareDisplayPlaneManager.
    pub is_valid: bool,
    /// Number of planes available to the current CRTC(s). This is the count of
    /// non-CURSOR planes.
    pub num_overlay_capable_planes: i32,
    /// Whether the CURSOR plane can be displayed independently of the other
    /// planes.
    pub has_independent_cursor_plane: bool,
    /// Supported shared image formats for overlaying. `base::flat_set` is a
    /// sorted set, so this is a `BTreeSet`.
    pub supported_shared_image_formats: BTreeSet<SharedImageFormat>,
}

impl Default for HardwareCapabilities {
    fn default() -> Self {
        Self {
            is_valid: false,
            num_overlay_capable_planes: 0,
            has_independent_cursor_plane: true,
            supported_shared_image_formats: BTreeSet::new(),
        }
    }
}

/// `ui::HardwareCapabilitiesCallback`: `base::RepeatingCallback<void(HardwareCapabilities)>`.
pub type HardwareCapabilitiesCallback = Rc<dyn Fn(HardwareCapabilities)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_values() {
        let caps = HardwareCapabilities::default();
        assert!(!caps.is_valid);
        assert_eq!(caps.num_overlay_capable_planes, 0);
        assert!(caps.has_independent_cursor_plane);
        assert!(caps.supported_shared_image_formats.is_empty());
    }

    #[test]
    fn copies_are_equal() {
        let caps = HardwareCapabilities {
            is_valid: true,
            ..HardwareCapabilities::default()
        };
        assert_eq!(caps.clone(), caps);
    }
}
