// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/video_conference/bubble/bubble_view_ids.h`.

/// IDs used for the main views that comprise the video conference bubble view.
/// These IDs are only guaranteed to be unique inside the bubble view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BubbleViewId {
    /// Main outermost bubble view. Starts from 1 because 0 is the default view ID.
    MainBubbleView = 1,
    /// The "return to app" UI, a child of `MainBubbleView`.
    ReturnToApp = 2,
    /// Container view for all "set-value" VC effects.
    SetValueEffectsView = 3,
    /// Container view for a single "set-value" VC effect.
    SingleSetValueEffectView = 4,
    /// Container view for all "toggle" VC effects.
    ToggleEffectsView = 5,
    /// Button for toggling an individual "toggle" VC effect.
    ToggleEffectsButton = 6,
    /// Icon which is a child of an individual "toggle" VC effect.
    ToggleEffectIcon = 7,
    /// Label which is a child of an individual "toggle" VC effect.
    ToggleEffectLabel = 8,
    /// The view with a warning icon and label, for Linux apps.
    LinuxAppWarningView = 9,
    /// The view with a warning icon and a custom label for each DLC which had an
    /// error installing.
    DlcDownloadsInErrorView = 10,
    /// The label in the generic warning view.
    WarningViewLabel = 11,
    /// The VC bubble displayed when all the running media apps are Linux apps.
    LinuxAppBubbleView = 12,
    /// The view that contains elements for setting camera background.
    SetCameraBackgroundView = 13,
    /// Background blur off button.
    BackgroundBlurOffButton = 14,
    /// Background blur light button.
    BackgroundBlurLightButton = 15,
    /// Background blur full button.
    BackgroundBlurFullButton = 16,
    /// Background blur image button.
    BackgroundBlurImageButton = 17,
    /// The first recently used background image.
    BackgroundImage0 = 18,
    /// The second recently used background image.
    BackgroundImage1 = 19,
    /// The third recently used background image.
    BackgroundImage2 = 20,
    /// The fourth recently used background image.
    BackgroundImage3 = 21,
    /// The create with AI button.
    CreateWithAiButton = 22,
}

/// The first ID that no view uses yet.
pub const NEXT_AVAILABLE_ID: i32 = BubbleViewId::CreateWithAiButton as i32 + 1;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_sequential_from_one() {
        assert_eq!(BubbleViewId::MainBubbleView as i32, 1);
        assert_eq!(BubbleViewId::BackgroundImage3 as i32, 21);
        assert_eq!(NEXT_AVAILABLE_ID, 23);
    }
}
