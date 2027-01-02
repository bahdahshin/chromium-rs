// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/login/ui/lock_contents_view_constants.h`. The C++ constants are
//! in an anonymous namespace; they are public here so that the lock screen
//! layout code of other crates can use them, with no behaviour change.

/// `kNonEmptyHeightDp`.
pub const NON_EMPTY_HEIGHT_DP: i32 = 30;
/// `kLowDensityDistanceBetweenUsersInLandscapeDp`.
pub const LOW_DENSITY_DISTANCE_BETWEEN_USERS_IN_LANDSCAPE_DP: i32 = 118;
/// `kLowDensityDistanceBetweenUsersInPortraitDp`.
pub const LOW_DENSITY_DISTANCE_BETWEEN_USERS_IN_PORTRAIT_DP: i32 = 32;
/// `kMediaControlsSpacingThreshold`.
pub const MEDIA_CONTROLS_SPACING_THRESHOLD: i32 = 1280;
/// `kMediaControlsSmallSpaceFactor`.
pub const MEDIA_CONTROLS_SMALL_SPACE_FACTOR: i32 = 3;
/// `kMediaControlsLargeSpaceFactor`.
pub const MEDIA_CONTROLS_LARGE_SPACE_FACTOR: i32 = 5;
/// `kMediumDensityMarginLeftOfAuthUserLandscapeDp`.
pub const MEDIUM_DENSITY_MARGIN_LEFT_OF_AUTH_USER_LANDSCAPE_DP: i32 = 98;
/// `kMediumDensityMarginLeftOfAuthUserPortraitDp`.
pub const MEDIUM_DENSITY_MARGIN_LEFT_OF_AUTH_USER_PORTRAIT_DP: i32 = 0;
/// `kMediumDensityDistanceBetweenAuthUserAndUsersLandscapeDp`.
pub const MEDIUM_DENSITY_DISTANCE_BETWEEN_AUTH_USER_AND_USERS_LANDSCAPE_DP: i32 = 220;
/// `kMediumDensityDistanceBetweenAuthUserAndUsersPortraitDp`.
pub const MEDIUM_DENSITY_DISTANCE_BETWEEN_AUTH_USER_AND_USERS_PORTRAIT_DP: i32 = 84;
/// `kBottomStatusIndicatorBottomMarginDp`.
pub const BOTTOM_STATUS_INDICATOR_BOTTOM_MARGIN_DP: i32 = 16;
/// `kBottomStatusIndicatorChildSpacingDp`.
pub const BOTTOM_STATUS_INDICATOR_CHILD_SPACING_DP: i32 = 8;
/// `kBubbleBetweenChildSpacingDp`.
pub const BUBBLE_BETWEEN_CHILD_SPACING_DP: i32 = 16;
/// `kBubbleBorderRadius`.
pub const BUBBLE_BORDER_RADIUS: i32 = 8;
/// `kUserAddingScreenIndicatorWidth`.
pub const USER_ADDING_SCREEN_INDICATOR_WIDTH: i32 = 512;
/// `kDistanceFromTopOfBigUserViewToUserIconDp`.
pub const DISTANCE_FROM_TOP_OF_BIG_USER_VIEW_TO_USER_ICON_DP: i32 = 24;
/// `kDistanceFromBottomOfIndicatorToUserIconDp`: 96 - 24.
pub const DISTANCE_FROM_BOTTOM_OF_INDICATOR_TO_USER_ICON_DP: i32 =
    96 - DISTANCE_FROM_TOP_OF_BIG_USER_VIEW_TO_USER_ICON_DP;
/// `kMinDistanceFromTopOfScreenToIndicatorDp`.
pub const MIN_DISTANCE_FROM_TOP_OF_SCREEN_TO_INDICATOR_DP: i32 = 8;
/// `kBubblePaddingDp`.
pub const BUBBLE_PADDING_DP: i32 = 16;
/// `kInfoIconSizeDp`.
pub const INFO_ICON_SIZE_DP: i32 = 20;
/// `kHorizontalPaddingLoginTooltipViewDp`.
pub const HORIZONTAL_PADDING_LOGIN_TOOLTIP_VIEW_DP: i32 = 8;
/// `kVerticalPaddingLoginTooltipViewDp`.
pub const VERTICAL_PADDING_LOGIN_TOOLTIP_VIEW_DP: i32 = 8;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_from_bottom_of_indicator_is_96_minus_24() {
        assert_eq!(DISTANCE_FROM_BOTTOM_OF_INDICATOR_TO_USER_ICON_DP, 72);
    }
}
