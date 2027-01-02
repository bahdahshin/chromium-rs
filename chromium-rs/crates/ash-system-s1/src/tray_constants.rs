// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/tray/tray_constants.{h,cc}`.
//!
//! The geometry constants are functions, since [`Size`] and [`Insets`] have no
//! const constructors. The C++ `static_assert` of the `.cc` file is a test.

use chromium_base::time::TimeDelta;
use third_party_api::skia::Color;
use ui_gfx_s1::geometry::size::Size;
use ui_gfx_s1::geometry::Insets;
use ui_gfx_s2::color_palette::GOOGLE_GREY_700;

/// `kTrayTextFontSizeIncrease`.
pub const TRAY_TEXT_FONT_SIZE_INCREASE: i32 = 2;
/// `kTrayItemSize`.
pub const TRAY_ITEM_SIZE: i32 = 32;
/// `kTrayItemCornerRadius`.
pub const TRAY_ITEM_CORNER_RADIUS: f32 = (TRAY_ITEM_SIZE as f32) / 2.0;
/// `kTrayMenuWidth`.
pub const TRAY_MENU_WIDTH: i32 = 360;
/// `kWideTrayMenuWidth`.
pub const WIDE_TRAY_MENU_WIDTH: i32 = 400;
/// `kGlanceablesLeftRightMargin`.
pub const GLANCEABLES_LEFT_RIGHT_MARGIN: i32 = 16;
/// `kGlanceablesVerticalMargin`.
pub const GLANCEABLES_VERTICAL_MARGIN: i32 = 16;
/// `kSecondaryBubbleDuration`.
pub const SECONDARY_BUBBLE_DURATION: TimeDelta = TimeDelta::from_secs(3);
/// `kSecondaryBubbleWithSpokenFeedbackDuration`.
pub const SECONDARY_BUBBLE_WITH_SPOKEN_FEEDBACK_DURATION: TimeDelta = TimeDelta::from_secs(5);
/// `kTrayPopupPaddingHorizontal`.
pub const TRAY_POPUP_PADDING_HORIZONTAL: i32 = 18;
/// `kTrayPopupButtonEndMargin`.
pub const TRAY_POPUP_BUTTON_END_MARGIN: i32 = 10;
/// `kTrayPopupLabelHorizontalPadding`.
pub const TRAY_POPUP_LABEL_HORIZONTAL_PADDING: i32 = 4;
/// `kWideTrayPopupLabelHorizontalPadding`.
pub const WIDE_TRAY_POPUP_LABEL_HORIZONTAL_PADDING: i32 = 16;
/// `kTrayPopupLabelVerticalPadding`.
pub const TRAY_POPUP_LABEL_VERTICAL_PADDING: i32 = 8;
/// `kTrayPopupItemMinHeight`.
pub const TRAY_POPUP_ITEM_MIN_HEIGHT: i32 = 48;
/// `kWideTrayPopupItemMinStartWidth`.
pub const WIDE_TRAY_POPUP_ITEM_MIN_START_WIDTH: i32 = 48;
/// `kTrayPopupItemMinStartWidth`.
pub const TRAY_POPUP_ITEM_MIN_START_WIDTH: i32 = 20;
/// `kMenuIconSize`.
pub const MENU_ICON_SIZE: i32 = 20;
/// `kTrayPopupItemMinEndWidth`.
pub const TRAY_POPUP_ITEM_MIN_END_WIDTH: i32 = MENU_ICON_SIZE + 2 * TRAY_POPUP_BUTTON_END_MARGIN;
/// `kWideTrayPopupItemMinEndWidth`.
pub const WIDE_TRAY_POPUP_ITEM_MIN_END_WIDTH: i32 = 20;
/// `kTrayPopupLabelRightPadding`.
pub const TRAY_POPUP_LABEL_RIGHT_PADDING: i32 = 8;
/// `kTrayToggleButtonWidth`.
pub const TRAY_TOGGLE_BUTTON_WIDTH: i32 = 68;
/// `kTitleRowProgressBarHeight`.
pub const TITLE_ROW_PROGRESS_BAR_HEIGHT: i32 = 2;
/// `kMenuSeparatorWidth`.
pub const MENU_SEPARATOR_WIDTH: i32 = 1;
/// `kTrayIconSize`.
pub const TRAY_ICON_SIZE: i32 = 16;
/// `kUnifiedTrayNetworkIconPadding`.
pub const UNIFIED_TRAY_NETWORK_ICON_PADDING: i32 = 4;
/// `kMenuButtonSize`.
pub const MENU_BUTTON_SIZE: i32 = 48;
/// `kMenuSeparatorVerticalPadding`.
pub const MENU_SEPARATOR_VERTICAL_PADDING: i32 = 4;
/// `kMenuExtraMarginFromLeftEdge`.
pub const MENU_EXTRA_MARGIN_FROM_LEFT_EDGE: i32 = 4;
/// `kWideMenuExtraMarginFromLeftEdge`.
pub const WIDE_MENU_EXTRA_MARGIN_FROM_LEFT_EDGE: i32 = 24;
/// `kWideMenuExtraMarginsFromRightEdge`.
pub const WIDE_MENU_EXTRA_MARGINS_FROM_RIGHT_EDGE: i32 = 18;
/// `kMenuEdgeEffectivePadding`.
pub const MENU_EDGE_EFFECTIVE_PADDING: i32 =
    MENU_EXTRA_MARGIN_FROM_LEFT_EDGE + (MENU_BUTTON_SIZE - MENU_ICON_SIZE) / 2;
/// `kTrayPopupInkDropInset`.
pub const TRAY_POPUP_INK_DROP_INSET: i32 = 4;
/// `kTrayPopupInkDropCornerRadius`.
pub const TRAY_POPUP_INK_DROP_CORNER_RADIUS: i32 = 2;
/// `kAudioSliderIgnoreUpdateThreshold`.
pub const AUDIO_SLIDER_IGNORE_UPDATE_THRESHOLD: f32 = 0.01;
/// `kUnifiedMenuItemPadding`.
pub fn unified_menu_item_padding() -> Insets {
    Insets::tlbr(0, 16, 16, 16)
}
/// `kSliderChildrenViewSpacing`.
pub const SLIDER_CHILDREN_VIEW_SPACING: i32 = 8;
/// `kQsSliderIconSize`.
pub const QS_SLIDER_ICON_SIZE: i32 = 20;
/// `kRadioSliderIconPadding`.
pub fn radio_slider_icon_padding() -> Insets {
    Insets::vh(0, 2)
}
/// `kRadioSliderPadding`.
pub fn radio_slider_padding() -> Insets {
    Insets::tlbr(4, 4, 4, 24)
}
/// `kRadioSliderPreferredSize`.
pub fn radio_slider_preferred_size() -> Size {
    Size::new(0, 44)
}
/// `kRadioSliderViewPadding`.
pub fn radio_slider_view_padding() -> Insets {
    Insets::tlbr(0, 20, 0, 0)
}
/// `kMessageCenterCollapseThreshold`.
pub const MESSAGE_CENTER_COLLAPSE_THRESHOLD: i32 = 175;
/// `kStackedNotificationBarHeight`.
pub const STACKED_NOTIFICATION_BAR_HEIGHT: i32 = 32;
/// `kNotificationIconStackThreshold`.
pub const NOTIFICATION_ICON_STACK_THRESHOLD: i32 = 28;
/// `kUnifiedSliderViewSpacing`.
pub const UNIFIED_SLIDER_VIEW_SPACING: i32 = 12;
/// `kUnifiedMessageCenterBubbleSpacing`.
pub const UNIFIED_MESSAGE_CENTER_BUBBLE_SPACING: i32 = 8;
/// `kUnifiedNotificationCenterSpacing`.
pub const UNIFIED_NOTIFICATION_CENTER_SPACING: i32 = 16;
/// `kUnifiedTrayBatteryIconSize`.
pub const UNIFIED_TRAY_BATTERY_ICON_SIZE: i32 = 20;
/// `kUnifiedTrayIconSize`.
pub const UNIFIED_TRAY_ICON_SIZE: i32 = 18;
/// `kUnifiedTrayNonRoundedSideRadius`.
pub const UNIFIED_TRAY_NON_ROUNDED_SIDE_RADIUS: i32 = 4;
/// `kUnifiedTraySubIconSize`.
pub const UNIFIED_TRAY_SUB_ICON_SIZE: i32 = 15;
/// `kUnifiedTrayTextTopPadding`.
pub const UNIFIED_TRAY_TEXT_TOP_PADDING: i32 = 1;
/// `kUnifiedTrayTextRightPadding`.
pub const UNIFIED_TRAY_TEXT_RIGHT_PADDING: i32 = 1;
/// `kUnifiedTrayTimeLeftPadding`.
pub const UNIFIED_TRAY_TIME_LEFT_PADDING: i32 = 1;
/// `kUnifiedTraySpacingBetweenIcons`.
pub const UNIFIED_TRAY_SPACING_BETWEEN_ICONS: i32 = 6;
/// `kUnifiedTrayBatteryWidth`.
pub const UNIFIED_TRAY_BATTERY_WIDTH: i32 = 12;
/// `kUnifiedTrayContentPadding`.
pub const UNIFIED_TRAY_CONTENT_PADDING: i32 = 12;
/// `kUnifiedTopShortcutSpacing`.
pub const UNIFIED_TOP_SHORTCUT_SPACING: i32 = 16;
/// `kUnifiedNotificationHiddenLineHeight`.
pub const UNIFIED_NOTIFICATION_HIDDEN_LINE_HEIGHT: i32 = 20;
/// `kUnifiedTopShortcutContainerTopPadding`.
pub const UNIFIED_TOP_SHORTCUT_CONTAINER_TOP_PADDING: i32 = 12;
/// `kUnifiedNotificationMinimumHeight`.
pub const UNIFIED_NOTIFICATION_MINIMUM_HEIGHT: i32 = 40;
/// `kUnifiedBackButtonLeftPadding`.
pub const UNIFIED_BACK_BUTTON_LEFT_PADDING: i32 = 16;
/// `kUnifiedTopShortcutPadding`.
pub fn unified_top_shortcut_padding() -> Insets {
    Insets::vh(0, 16)
}
/// `kUnifiedNotificationHiddenPadding`.
pub fn unified_notification_hidden_padding() -> Insets {
    Insets::vh(6, 16)
}
/// `kUnifiedNotificationSeparatorThickness`.
pub const UNIFIED_NOTIFICATION_SEPARATOR_THICKNESS: i32 = 1;
/// `kTrayBackgroundFocusPadding`.
pub fn tray_background_focus_padding() -> Insets {
    Insets::new(1)
}
/// `kUnifiedSystemInfoBatteryIconPadding`.
pub fn unified_system_info_battery_icon_padding() -> Insets {
    Insets::tlbr(2, 2, 2, 6)
}
/// `kTrayTopShortcutButtonIconSize`.
pub const TRAY_TOP_SHORTCUT_BUTTON_ICON_SIZE: i32 = 20;
/// `kUnifiedManagedDeviceSpacing`.
pub const UNIFIED_MANAGED_DEVICE_SPACING: i32 = 8;
/// `kUnifiedSystemInfoHeight`.
pub const UNIFIED_SYSTEM_INFO_HEIGHT: i32 = 16;
/// `kUnifiedSystemInfoSpacing`.
pub const UNIFIED_SYSTEM_INFO_SPACING: i32 = 8;
/// `kUnifiedSystemInfoDateViewPadding`.
pub fn unified_system_info_date_view_padding() -> Insets {
    Insets::new(3)
}
/// `kStackedNotificationIconsContainerPadding`.
pub fn stacked_notification_icons_container_padding() -> Insets {
    Insets::tlbr(1, 14, 0, 8)
}
/// `kStackedNotificationBarMaxIcons`.
pub const STACKED_NOTIFICATION_BAR_MAX_ICONS: i32 = 3;
/// `kStackedNotificationBarIconSpacing`.
pub const STACKED_NOTIFICATION_BAR_ICON_SPACING: i32 = 6;
/// `kStackedNotificationIconSize`.
pub const STACKED_NOTIFICATION_ICON_SIZE: i32 = 18;
/// `kNotificationIconAnimationLowPosition`.
pub const NOTIFICATION_ICON_ANIMATION_LOW_POSITION: i32 = 7;
/// `kNotificationIconAnimationHighPosition`.
pub const NOTIFICATION_ICON_ANIMATION_HIGH_POSITION: i32 = -3;
/// `kNotificationIconAnimationScaleFactor`.
pub const NOTIFICATION_ICON_ANIMATION_SCALE_FACTOR: f64 = 0.77;
/// `kNotificationIconAnimationUpDurationMs`.
pub const NOTIFICATION_ICON_ANIMATION_UP_DURATION_MS: i32 = 50;
/// `kNotificationIconAnimationDownDurationMs`.
pub const NOTIFICATION_ICON_ANIMATION_DOWN_DURATION_MS: i32 = 17;
/// `kNotificationIconAnimationOutDurationMs`.
pub const NOTIFICATION_ICON_ANIMATION_OUT_DURATION_MS: i32 = 67;
/// `kNotificationCenterDragExpandThreshold`.
pub const NOTIFICATION_CENTER_DRAG_EXPAND_THRESHOLD: f64 = 0.8;
/// `kUnifiedFeaturePodSize`.
pub fn unified_feature_pod_size() -> Size {
    Size::new(112, 94)
}
/// `kUnifiedFeaturePodCollapsedSize`.
pub fn unified_feature_pod_collapsed_size() -> Size {
    Size::new(46, 46)
}
/// `kUnifiedFeaturePodHoverPadding`.
pub fn unified_feature_pod_hover_padding() -> Insets {
    Insets::new(2)
}
/// `kUnifiedFeaturePodLabelWidth`.
pub const UNIFIED_FEATURE_POD_LABEL_WIDTH: i32 = 85;
/// `kUnifiedFeaturePodSpacing`.
pub const UNIFIED_FEATURE_POD_SPACING: i32 = 6;
/// `kUnifiedFeaturePodHoverCornerRadius`.
pub const UNIFIED_FEATURE_POD_HOVER_CORNER_RADIUS: i32 = 4;
/// `kUnifiedFeaturePodVerticalPadding`.
pub const UNIFIED_FEATURE_POD_VERTICAL_PADDING: i32 = 24;
/// `kUnifiedFeaturePodTopPadding`.
pub const UNIFIED_FEATURE_POD_TOP_PADDING: i32 = 20;
/// `kUnifiedFeaturePodBottomPadding`.
pub const UNIFIED_FEATURE_POD_BOTTOM_PADDING: i32 = 0;
/// `kUnifiedFeaturePodHorizontalSidePadding`.
pub const UNIFIED_FEATURE_POD_HORIZONTAL_SIDE_PADDING: i32 = 12;
/// `kUnifiedFeaturePodHorizontalMiddlePadding`.
pub const UNIFIED_FEATURE_POD_HORIZONTAL_MIDDLE_PADDING: i32 = 0;
/// `kUnifiedFeaturePodCollapsedVerticalPadding`.
pub const UNIFIED_FEATURE_POD_COLLAPSED_VERTICAL_PADDING: i32 = 12;
/// `kUnifiedFeaturePodCollapsedHorizontalPadding`.
pub const UNIFIED_FEATURE_POD_COLLAPSED_HORIZONTAL_PADDING: i32 = 24;
/// `kUnifiedFeaturePodLabelLineHeight`.
pub const UNIFIED_FEATURE_POD_LABEL_LINE_HEIGHT: i32 = 16;
/// `kUnifiedFeaturePodLabelMaxLines`.
pub const UNIFIED_FEATURE_POD_LABEL_MAX_LINES: i32 = 2;
/// `kUnifiedFeaturePodSubLabelLineHeight`.
pub const UNIFIED_FEATURE_POD_SUB_LABEL_LINE_HEIGHT: i32 = 15;
/// `kUnifiedFeaturePodLabelFontSize`.
pub const UNIFIED_FEATURE_POD_LABEL_FONT_SIZE: i32 = 13;
/// `kUnifiedFeaturePodSubLabelFontSize`.
pub const UNIFIED_FEATURE_POD_SUB_LABEL_FONT_SIZE: i32 = 12;
/// `kUnifiedFeaturePodInterLabelPadding`.
pub const UNIFIED_FEATURE_POD_INTER_LABEL_PADDING: i32 = 2;
/// `kUnifiedFeaturePodArrowSpacing`.
pub const UNIFIED_FEATURE_POD_ARROW_SPACING: i32 = 4;
/// `kUnifiedFeaturePodMinimumHorizontalMargin`.
pub const UNIFIED_FEATURE_POD_MINIMUM_HORIZONTAL_MARGIN: i32 = 4;
/// `kUnifiedFeaturePodItemsInRow`.
pub const UNIFIED_FEATURE_POD_ITEMS_IN_ROW: i32 = 3;
/// `kUnifiedFeaturePodMaxRows`.
pub const UNIFIED_FEATURE_POD_MAX_ROWS: i32 = 3;
/// `kUnifiedFeaturePodMinRows`.
pub const UNIFIED_FEATURE_POD_MIN_ROWS: i32 = 1;
/// `kUnifiedFeaturePodMaxItemsInCollapsed`.
pub const UNIFIED_FEATURE_POD_MAX_ITEMS_IN_COLLAPSED: i32 = 5;
/// `kUnifiedFeaturePodsPageSpacing`.
pub const UNIFIED_FEATURE_PODS_PAGE_SPACING: i32 = 48;
/// `kFeatureTileMaxRows`.
pub const FEATURE_TILE_MAX_ROWS: i32 = 4;
/// `kFeatureTileMaxRowsWhenMediaViewIsShowing`.
pub const FEATURE_TILE_MAX_ROWS_WHEN_MEDIA_VIEW_IS_SHOWING: i32 = 3;
/// `kFeatureTileMinRows`.
pub const FEATURE_TILE_MIN_ROWS: i32 = 1;
/// `kPrimaryFeatureTileWidth`.
pub const PRIMARY_FEATURE_TILE_WIDTH: i32 = 180;
/// `kCompactFeatureTileWidth`.
pub const COMPACT_FEATURE_TILE_WIDTH: i32 = 86;
/// `kFeatureTileHeight`.
pub const FEATURE_TILE_HEIGHT: i32 = 64;
/// `kCollapseThreshold`.
pub const COLLAPSE_THRESHOLD: f64 = 0.3;
/// `kUnifiedUserChooserSeparatorSideMargin`.
pub const UNIFIED_USER_CHOOSER_SEPARATOR_SIDE_MARGIN: i32 = 64;
/// `kUnifiedUserChooserLargeSeparatorVerticalSpacing`.
pub const UNIFIED_USER_CHOOSER_LARGE_SEPARATOR_VERTICAL_SPACING: i32 = 8;
/// `kUnifiedUserChooserRowHeight`.
pub const UNIFIED_USER_CHOOSER_ROW_HEIGHT: i32 = 64;
/// `kUnifiedTopShortcutButtonDefaultSpacing`.
pub const UNIFIED_TOP_SHORTCUT_BUTTON_DEFAULT_SPACING: i32 = 16;
/// `kUnifiedTopShortcutButtonMinSpacing`.
pub const UNIFIED_TOP_SHORTCUT_BUTTON_MIN_SPACING: i32 = 4;
/// `kUnifiedDetailedViewTitleRowHeight`.
pub const UNIFIED_DETAILED_VIEW_TITLE_ROW_HEIGHT: i32 = 64;
/// `kTitleRightPadding`.
pub const TITLE_RIGHT_PADDING: i32 = 16;
/// `kTitleItemBetweenSpacing`.
pub const TITLE_ITEM_BETWEEN_SPACING: i32 = 8;
/// `kTitleRowProgressBarIndex`.
pub const TITLE_ROW_PROGRESS_BAR_INDEX: i32 = 1;
/// `kStatusAreaOverflowButtonSize`.
pub fn status_area_overflow_button_size() -> Size {
    Size::new(28, 32)
}
/// `kStatusAreaLeftPaddingForOverflow`.
pub const STATUS_AREA_LEFT_PADDING_FOR_OVERFLOW: i32 = 100;
/// `kStatusAreaForceCollapseAvailableWidth`.
pub const STATUS_AREA_FORCE_COLLAPSE_AVAILABLE_WIDTH: i32 = 200;
/// `kStatusAreaOverflowGradientSize`.
pub const STATUS_AREA_OVERFLOW_GRADIENT_SIZE: i32 = 24;
/// `kTrayBubbleInsetTabletModeCompensation`.
pub const TRAY_BUBBLE_INSET_TABLET_MODE_COMPENSATION: i32 = 8;
/// `kTrayBubbleInsetHotseatCompensation`.
pub const TRAY_BUBBLE_INSET_HOTSEAT_COMPENSATION: i32 = 16;
/// `kPrivacyScreenToastMinWidth`.
pub const PRIVACY_SCREEN_TOAST_MIN_WIDTH: i32 = 256;
/// `kPrivacyScreenToastMaxWidth`.
pub const PRIVACY_SCREEN_TOAST_MAX_WIDTH: i32 = 512;
/// `kPrivacyScreenToastHeight`.
pub const PRIVACY_SCREEN_TOAST_HEIGHT: i32 = 64;
/// `kPrivacyScreenToastMainLabelFontSize`.
pub const PRIVACY_SCREEN_TOAST_MAIN_LABEL_FONT_SIZE: i32 = 14;
/// `kPrivacyScreenToastSubLabelFontSize`.
pub const PRIVACY_SCREEN_TOAST_SUB_LABEL_FONT_SIZE: i32 = 13;
/// `kPrivacyScreenToastInsets`.
pub fn privacy_screen_toast_insets() -> Insets {
    Insets::vh(10, 16)
}
/// `kPrivacyScreenToastSpacing`.
pub const PRIVACY_SCREEN_TOAST_SPACING: i32 = 16;
/// `kMediaNotificationListViewBottomPadding`.
pub const MEDIA_NOTIFICATION_LIST_VIEW_BOTTOM_PADDING: i32 = 8;
/// `kIconColorInOobe`.
pub const ICON_COLOR_IN_OOBE: Color = GOOGLE_GREY_700;
/// `kAutozoomToastMinWidth`.
pub const AUTOZOOM_TOAST_MIN_WIDTH: i32 = 160;
/// `kAutozoomToastMaxWidth`.
pub const AUTOZOOM_TOAST_MAX_WIDTH: i32 = 400;
/// `kAutozoomToastMainLabelFontSize`.
pub const AUTOZOOM_TOAST_MAIN_LABEL_FONT_SIZE: i32 = 14;
/// `kAutozoomToastInsets`.
pub fn autozoom_toast_insets() -> Insets {
    Insets::vh(10, 16)
}
/// `kAutozoomToastSpacing`.
pub const AUTOZOOM_TOAST_SPACING: i32 = 16;

#[cfg(test)]
mod tests {
    use super::*;

    /// The `static_assert` of `tray_constants.cc`: the total width of the
    /// feature pods is the width of the tray menu.
    #[test]
    fn feature_pod_width_matches_tray_menu_width() {
        let total = UNIFIED_FEATURE_POD_HORIZONTAL_SIDE_PADDING * 2
            + UNIFIED_FEATURE_POD_HORIZONTAL_MIDDLE_PADDING
                * (UNIFIED_FEATURE_POD_ITEMS_IN_ROW - 1)
            + unified_feature_pod_size().width() * UNIFIED_FEATURE_POD_ITEMS_IN_ROW;
        assert_eq!(TRAY_MENU_WIDTH, total);
    }

    #[test]
    fn values_used_by_other_constants() {
        assert_eq!(MENU_EDGE_EFFECTIVE_PADDING, 4 + (48 - 20) / 2);
        assert_eq!(TRAY_POPUP_ITEM_MIN_END_WIDTH, 20 + 2 * 10);
        assert_eq!(TRAY_ITEM_CORNER_RADIUS, 16.0);
        assert_eq!(SECONDARY_BUBBLE_DURATION.in_secs(), 3);
        assert_eq!(ICON_COLOR_IN_OOBE, GOOGLE_GREY_700);
    }
}
