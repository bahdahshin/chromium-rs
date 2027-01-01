// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/user_education/user_education_types.{h,cc}`.
//!
//! `aura::Window` has no crate, and [`HelpBubbleMetadata`] only keeps its
//! address, so the window is a type parameter, used as a raw pointer as the
//! C++ `raw_ptr` is.

use ui_gfx_s2::geometry::rect::Rect;

/// `HelpBubbleKey`: `raw_ptr<const void>`. It identifies a help bubble by its
/// address and is never dereferenced.
pub type HelpBubbleKey = *const ();

/// `ash::HelpBubbleId`. The C++ `kMinValue` is `kTest`, which is 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelpBubbleId {
    Test = 0,
    WelcomeTourExploreApp = 1,
    WelcomeTourHomeButton = 2,
    WelcomeTourSearchBox = 3,
    WelcomeTourSettingsApp = 4,
    WelcomeTourShelf = 5,
    WelcomeTourStatusArea = 6,
    WelcomeTourFilesApp = 7,
}

/// `HelpBubbleId::kMinValue`.
pub const HELP_BUBBLE_ID_MIN_VALUE: i32 = HelpBubbleId::Test as i32;
/// `HelpBubbleId::kMaxValue`.
pub const HELP_BUBBLE_ID_MAX_VALUE: i32 = HelpBubbleId::WelcomeTourFilesApp as i32;

/// `ash::TimeBucket`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeBucket {
    OneMinute = 0,
    TenMinutes = 1,
    OneHour = 2,
    OneDay = 3,
    OneWeek = 4,
    TwoWeeks = 5,
    OverTwoWeeks = 6,
}

/// `TimeBucket::kMinValue`.
pub const TIME_BUCKET_MIN_VALUE: i32 = TimeBucket::OneMinute as i32;
/// `TimeBucket::kMaxValue`.
pub const TIME_BUCKET_MAX_VALUE: i32 = TimeBucket::OverTwoWeeks as i32;

/// `ash::TutorialId`. The C++ `kMinValue` is `kTest1`, which is 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TutorialId {
    Test1 = 0,
    Test2 = 1,
    WelcomeTour = 2,
}

/// `TutorialId::kMinValue`.
pub const TUTORIAL_ID_MIN_VALUE: i32 = TutorialId::Test1 as i32;
/// `TutorialId::kMaxValue`.
pub const TUTORIAL_ID_MAX_VALUE: i32 = TutorialId::WelcomeTour as i32;

/// `ash::HelpBubbleMetadata`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HelpBubbleMetadata<W: ?Sized> {
    /// Uniquely identifies a help bubble instance.
    pub key: HelpBubbleKey,
    /// The root window of the help bubble instance's anchor. Null when unset.
    pub anchor_root_window: Option<*const W>,
    /// The bounds of the anchor in screen coordinates.
    pub anchor_bounds_in_screen: Rect,
}

impl<W: ?Sized> HelpBubbleMetadata<W> {
    /// `HelpBubbleMetadata(key, anchor_root_window, anchor_bounds_in_screen)`.
    pub fn new(
        key: HelpBubbleKey,
        anchor_root_window: Option<*const W>,
        anchor_bounds_in_screen: Rect,
    ) -> Self {
        Self {
            key,
            anchor_root_window,
            anchor_bounds_in_screen,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_bubble_ids_are_numbered_in_order() {
        assert_eq!(0, HELP_BUBBLE_ID_MIN_VALUE);
        assert_eq!(7, HELP_BUBBLE_ID_MAX_VALUE);
        assert_eq!(1, HelpBubbleId::WelcomeTourExploreApp as i32);
        assert_eq!(6, HelpBubbleId::WelcomeTourStatusArea as i32);
    }

    #[test]
    fn time_buckets_are_numbered_in_order() {
        assert_eq!(0, TIME_BUCKET_MIN_VALUE);
        assert_eq!(6, TIME_BUCKET_MAX_VALUE);
        assert_eq!(4, TimeBucket::OneWeek as i32);
    }

    #[test]
    fn tutorial_ids_are_numbered_in_order() {
        assert_eq!(0, TUTORIAL_ID_MIN_VALUE);
        assert_eq!(2, TUTORIAL_ID_MAX_VALUE);
        assert_eq!(1, TutorialId::Test2 as i32);
    }

    #[test]
    fn metadata_keeps_its_fields() {
        let window = 7_u32;
        let bounds = Rect::new(3, 4);
        let key = std::ptr::from_ref(&window).cast::<()>();
        let metadata = HelpBubbleMetadata::new(key, Some(std::ptr::from_ref(&window)), bounds);
        assert_eq!(key, metadata.key);
        assert_eq!(
            Some(std::ptr::from_ref(&window)),
            metadata.anchor_root_window
        );
        assert_eq!(bounds, metadata.anchor_bounds_in_screen);

        let unset: HelpBubbleMetadata<u32> =
            HelpBubbleMetadata::new(std::ptr::null(), None, Rect::default());
        assert_eq!(None, unset.anchor_root_window);
    }
}
