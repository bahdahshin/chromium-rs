// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/accessibility/a11y_feature_type.h`.

/// `ash::A11yFeatureType`. The values are the C++ enumerators in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum A11yFeatureType {
    AlwaysShowScrollbar = 0,
    Autoclick,
    BounceKeys,
    CaretHighlight,
    ColorCorrection,
    CursorColor,
    CursorHighlight,
    Dictation,
    DisableTouchpad,
    DockedMagnifier,
    FaceGaze,
    FlashNotifications,
    FloatingMenu,
    FocusHighlight,
    FullscreenMagnifier,
    HighContrast,
    HoverText,
    LargeCursor,
    LiveCaption,
    MonoAudio,
    MouseKeys,
    ReducedAnimations,
    SelectToSpeak,
    SlowKeys,
    SpokenFeedback,
    StickyKeys,
    SwitchAccess,
    VirtualKeyboard,
    /// The number of features. Not a feature.
    FeatureCount,
    /// A special "none" value meaning a feature has no conflicts with other
    /// features.
    NoConflictingFeature,
}

/// `ash::kA11yFeatureTypeCount`.
pub const A11Y_FEATURE_TYPE_COUNT: usize = A11yFeatureType::FeatureCount as usize;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_follow_the_cpp_enumerators() {
        assert_eq!(A11yFeatureType::AlwaysShowScrollbar as usize, 0);
        assert_eq!(A11yFeatureType::VirtualKeyboard as usize, 27);
        assert_eq!(A11Y_FEATURE_TYPE_COUNT, 28);
        assert_eq!(A11yFeatureType::NoConflictingFeature as usize, 29);
    }
}
