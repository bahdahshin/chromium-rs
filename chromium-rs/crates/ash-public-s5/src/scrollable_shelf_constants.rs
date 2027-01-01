// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/shelf/scrollable_shelf_constants.h`: the layout and histogram constants
//! of the scrollable shelf.

use chromium_base::time::TimeDelta;

pub const ARROW_BUTTON_END_PADDING: i32 = 6;
pub const DISTANCE_TO_ARROW_BUTTON: i32 = 2;
pub const ARROW_BUTTON_SIZE: i32 = 20;
pub const ARROW_BUTTON_GROUP_WIDTH: i32 =
    ARROW_BUTTON_SIZE + ARROW_BUTTON_END_PADDING + DISTANCE_TO_ARROW_BUTTON;
pub const GESTURE_FLING_VELOCITY_THRESHOLD: i32 = 1000;
pub const ARROW_BUTTON_TAP_AREA_HORIZONTAL: i32 = 32;
pub const GRADIENT_ZONE_LENGTH: i32 = 26;
pub const SHELF_PAGE_FLIP_DELAY: TimeDelta = TimeDelta::from_millis(500);
pub const END_PADDING: i32 = 4;
pub const SCROLL_OFFSET_THRESHOLD: i32 = 20;

pub const ANIMATION_SMOOTHNESS_HISTOGRAM: &str = "Apps.ScrollableShelf.AnimationSmoothness";
pub const ANIMATION_SMOOTHNESS_TABLET_LAUNCHER_VISIBLE_HISTOGRAM: &str =
    "Apps.ScrollableShelf.AnimationSmoothness.TabletMode.LauncherVisible";
pub const ANIMATION_SMOOTHNESS_TABLET_LAUNCHER_HIDDEN_HISTOGRAM: &str =
    "Apps.ScrollableShelf.AnimationSmoothness.TabletMode.LauncherHidden";
pub const ANIMATION_SMOOTHNESS_CLAMSHELL_LAUNCHER_VISIBLE_HISTOGRAM: &str =
    "Apps.ScrollableShelf.AnimationSmoothness.ClamshellMode.LauncherVisible";
pub const ANIMATION_SMOOTHNESS_CLAMSHELL_LAUNCHER_HIDDEN_HISTOGRAM: &str =
    "Apps.ScrollableShelf.AnimationSmoothness.ClamshellMode.LauncherHidden";
pub const SCROLL_DRAGGING_TABLET_LAUNCHER_VISIBLE_HISTOGRAM: &str =
    "Apps.ScrollableShelf.Drag.PresentationTime.TabletMode.LauncherVisible";
pub const SCROLL_DRAGGING_TABLET_LAUNCHER_VISIBLE_MAX_LATENCY_HISTOGRAM: &str =
    "Apps.ScrollableShelf.Drag.PresentationTime.MaxLatency.TabletMode.LauncherVisible";
pub const SCROLL_DRAGGING_TABLET_LAUNCHER_HIDDEN_HISTOGRAM: &str =
    "Apps.ScrollableShelf.Drag.PresentationTime.TabletMode.LauncherHidden";
pub const SCROLL_DRAGGING_TABLET_LAUNCHER_HIDDEN_MAX_LATENCY_HISTOGRAM: &str =
    "Apps.ScrollableShelf.Drag.PresentationTime.MaxLatency.TabletMode.LauncherHidden";
pub const SCROLL_DRAGGING_CLAMSHELL_LAUNCHER_VISIBLE_HISTOGRAM: &str =
    "Apps.ScrollableShelf.Drag.PresentationTime.ClamshellMode.LauncherVisible";
pub const SCROLL_DRAGGING_CLAMSHELL_LAUNCHER_VISIBLE_MAX_LATENCY_HISTOGRAM: &str =
    "Apps.ScrollableShelf.Drag.PresentationTime.MaxLatency.ClamshellMode.LauncherVisible";
pub const SCROLL_DRAGGING_CLAMSHELL_LAUNCHER_HIDDEN_HISTOGRAM: &str =
    "Apps.ScrollableShelf.Drag.PresentationTime.ClamshellMode.LauncherHidden";
pub const SCROLL_DRAGGING_CLAMSHELL_LAUNCHER_HIDDEN_MAX_LATENCY_HISTOGRAM: &str =
    "Apps.ScrollableShelf.Drag.PresentationTime.MaxLatency.ClamshellMode.LauncherHidden";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_group_width_and_flip_delay() {
        assert_eq!(ARROW_BUTTON_GROUP_WIDTH, 28);
        assert_eq!(SHELF_PAGE_FLIP_DELAY, TimeDelta::from_millis(500));
    }

    #[test]
    fn histogram_names_are_joined_in_the_same_way() {
        assert_eq!(
            SCROLL_DRAGGING_TABLET_LAUNCHER_VISIBLE_MAX_LATENCY_HISTOGRAM,
            "Apps.ScrollableShelf.Drag.PresentationTime.MaxLatency.TabletMode.LauncherVisible"
        );
    }
}
