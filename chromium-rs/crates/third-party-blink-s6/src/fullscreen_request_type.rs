// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/core/fullscreen/fullscreen_request_type.h`
//! and `fullscreen_request_type.cc`.
//!
//! The C++ `enum class` is used as a set of flags, so it is a struct over `i32`
//! with the values as constants.

use std::ops::{BitAnd, BitOr};

/// The flags of a fullscreen request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FullscreenRequestType(pub i32);

impl FullscreenRequestType {
    /// No bits set, equivalent to unprefixed with no other properties.
    pub const NULL: Self = Self(0);
    /// False for Element.requestFullscreen(), true for the webkit-prefixed
    /// variants and HTMLVideoElement.webkitEnterFullscreen().
    pub const PREFIXED: Self = Self(1);
    /// For WebRemoteFrameImpl to notify that a cross-process descendant frame
    /// has requested and is about to enter fullscreen.
    pub const FOR_CROSS_PROCESS_DESCENDANT: Self = Self(2);
    /// For WebXR DOM Overlay: the element and parent iframes use a transparent
    /// background.
    pub const FOR_XR_OVERLAY: Self = Self(4);
    /// For WebXR Immersive AR sessions with access to the camera: the status
    /// bar stays visible.
    pub const FOR_XR_AR_WITH_CAMERA: Self = Self(8);
    /// Convenience value for "no flags".
    pub const UNPREFIXED: Self = Self::NULL;
}

impl BitOr for FullscreenRequestType {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// `operator&` of the C++ header: true when the two sets share a flag.
impl BitAnd for FullscreenRequestType {
    type Output = bool;

    fn bitand(self, rhs: Self) -> bool {
        (self.0 & rhs.0) != 0
    }
}

/// `FullscreenRequestTypeToDebugString`.
pub fn fullscreen_request_type_to_debug_string(req: FullscreenRequestType) -> String {
    let mut result = String::from(if req & FullscreenRequestType::PREFIXED {
        "Prefixed"
    } else {
        "Unprefixed"
    });
    if req & FullscreenRequestType::FOR_CROSS_PROCESS_DESCENDANT {
        result.push_str("|ForCrossProcessDescendant");
    }
    if req & FullscreenRequestType::FOR_XR_OVERLAY {
        result.push_str("|ForXrOverlay");
    }
    if req & FullscreenRequestType::FOR_XR_AR_WITH_CAMERA {
        result.push_str("|ForXrArWithCamera");
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_string_lists_the_flags_in_order() {
        assert_eq!(
            fullscreen_request_type_to_debug_string(FullscreenRequestType::NULL),
            "Unprefixed"
        );
        assert_eq!(
            fullscreen_request_type_to_debug_string(FullscreenRequestType::PREFIXED),
            "Prefixed"
        );
        let all = FullscreenRequestType::PREFIXED
            | FullscreenRequestType::FOR_CROSS_PROCESS_DESCENDANT
            | FullscreenRequestType::FOR_XR_OVERLAY
            | FullscreenRequestType::FOR_XR_AR_WITH_CAMERA;
        assert_eq!(
            fullscreen_request_type_to_debug_string(all),
            "Prefixed|ForCrossProcessDescendant|ForXrOverlay|ForXrArWithCamera"
        );
        assert_eq!(
            fullscreen_request_type_to_debug_string(FullscreenRequestType::FOR_XR_OVERLAY),
            "Unprefixed|ForXrOverlay"
        );
    }

    #[test]
    fn and_is_true_when_a_flag_is_shared() {
        assert!(!(FullscreenRequestType::NULL & FullscreenRequestType::PREFIXED));
        assert!(FullscreenRequestType::UNPREFIXED == FullscreenRequestType::NULL);
        let both = FullscreenRequestType::PREFIXED | FullscreenRequestType::FOR_XR_OVERLAY;
        assert!(both & FullscreenRequestType::FOR_XR_OVERLAY);
        assert!(!(both & FullscreenRequestType::FOR_XR_AR_WITH_CAMERA));
    }
}
