// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/ash_element_identifiers.h` and `.cc`.
//!
//! The identifiers are the same values as in C++: each one is a new, unique
//! [`ElementIdentifier`] whose name is the C++ name. The names are in the order of
//! the C++ file.

use ui_base_s3::element_identifier::ElementIdentifier;

ui_base_s3::unique_identifier_value!(pub ElementIdentifier, APP_LIST_BUBBLE_VIEW_ELEMENT_ID, "kAppListBubbleViewElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, ASSISTANT_DIALOG_PLATE_ELEMENT_ID, "kAssistantDialogPlateElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, BLUETOOTH_DETAILED_VIEW_PAIR_NEW_DEVICE_ELEMENT_ID, "kBluetoothDetailedViewPairNewDeviceElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, BLUETOOTH_DETAILED_VIEW_TOGGLE_ELEMENT_ID, "kBluetoothDetailedViewToggleElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, BLUETOOTH_FEATURE_TILE_TOGGLE_ELEMENT_ID, "kBluetoothFeatureTileToggleElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, BLUETOOTH_FEATURE_TILE_DRILL_IN_ARROW_ELEMENT_ID, "kBluetoothFeatureTileDrillInArrowElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, CALENDAR_VIEW_ELEMENT_ID, "kCalendarViewElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, CELLULAR_MANAGED_SIM_LOCK_NOTIFICATION_ELEMENT_ID, "kCellularManagedSimLockNotificationElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, CELLULAR_HOTSPOT_AUTO_DISABLE_NOTIFICATION_ELEMENT_ID, "kCellularHotspotAutoDisableNotificationElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, CELLULAR_HOTSPOT_INTERNAL_ERROR_NOTIFICATION_ELEMENT_ID, "kCellularHotspotInternalErrorNotificationElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, CELLULAR_HOTSPOT_WIFI_ENABLED_NOTIFICATION_ELEMENT_ID, "kCellularHotspotWifiEnabledNotificationElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, CELLULAR_HOTSPOT_PROHIBITED_BY_POLICY_NOTIFICATION_ELEMENT_ID, "kCellularHotspotProhibitedByPolicyNotificationElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, EMOJI_PICKER_ELEMENT_ID, "kEmojiPickerElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, ENTERPRISE_MANAGED_VIEW, "kEnterpriseManagedView");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, EXPLORE_APP_ELEMENT_ID, "kExploreAppElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, FACE_GAZE_BUBBLE_ELEMENT_ID, "kFaceGazeBubbleElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, FILES_APP_ELEMENT_ID, "kFilesAppElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, HOLDING_SPACE_TRAY_ELEMENT_ID, "kHoldingSpaceTrayElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, HOME_BUTTON_ELEMENT_ID, "kHomeButtonElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, HOTSPOT_DETAILED_VIEW_TOGGLE_ELEMENT_ID, "kHotspotDetailedViewToggleElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, HOTSPOT_FEATURE_TILE_DRILL_IN_ARROW_ELEMENT_ID, "kHotspotFeatureTileDrillInArrowElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, LOGIN_USER_VIEW_ELEMENT_ID, "kLoginUserViewElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, NETWORK_ADD_ESIM_ELEMENT_ID, "kNetworkAddEsimElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, NETWORK_DETAILED_VIEW_CONFIGURE_NETWORK_BUTTON_ELEMENT_ID, "kNetworkDetailedViewConfigureNetworkButtonElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, NETWORK_DETAILED_VIEW_MOBILE_DATA_TOGGLE_ELEMENT_ID, "kNetworkDetailedViewMobileDataToggleElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, NETWORK_DETAILED_VIEW_WIFI_NETWORK_LIST_ELEMENT_ID, "kNetworkDetailedViewWifiNetworkListElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, NETWORK_DETAILED_VIEW_WIFI_TOGGLE_ELEMENT_ID, "kNetworkDetailedViewWifiToggleElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, NETWORK_FEATURE_TILE_DRILL_IN_ARROW_ELEMENT_ID, "kNetworkFeatureTileDrillInArrowElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, OVERVIEW_DESK_BAR_ELEMENT_ID, "kOverviewDeskBarElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, OVERVIEW_DESK_BAR_NEW_DESK_BUTTON_ELEMENT_ID, "kOverviewDeskBarNewDeskButtonElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, QUICK_INSERT_ELEMENT_ID, "kQuickInsertElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, QUICK_INSERT_EMOJI_BAR_ELEMENT_ID, "kQuickInsertEmojiBarElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, QUICK_INSERT_EMOJI_ITEM_ELEMENT_ID, "kQuickInsertEmojiItemElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, QUICK_INSERT_GIF_ELEMENT_ID, "kQuickInsertGifElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, QUICK_INSERT_MORE_EMOJIS_ELEMENT_ID, "kQuickInsertMoreEmojisElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, QUICK_INSERT_PREVIEW_BUBBLE_ELEMENT_ID, "kQuickInsertPreviewBubbleElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, QUICK_INSERT_SEARCH_FIELD_TEXTFIELD_ELEMENT_ID, "kQuickInsertSearchFieldTextfieldElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, QUICK_INSERT_SEARCH_RESULTS_PAGE_ELEMENT_ID, "kQuickInsertSearchResultsPageElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, QUICK_INSERT_SEARCH_RESULTS_LIST_ITEM_ELEMENT_ID, "kQuickInsertSearchResultsListItemElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, QUICK_INSERT_SEARCH_RESULTS_IMAGE_ITEM_ELEMENT_ID, "kQuickInsertSearchResultsImageItemElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, QUICK_INSERT_SEARCH_RESULTS_IMAGE_ROW_ELEMENT_ID, "kQuickInsertSearchResultsImageRowElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, QUICK_SETTINGS_AUDIO_DETAILED_VIEW_AUDIO_SETTINGS_BUTTON_ELEMENT_ID, "kQuickSettingsAudioDetailedViewAudioSettingsButtonElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, QUICK_SETTINGS_AUDIO_DETAILED_VIEW_BUTTON_ELEMENT_ID, "kQuickSettingsAudioDetailedViewButtonElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, QUICK_SETTINGS_SETTINGS_BUTTON_ELEMENT_ID, "kQuickSettingsSettingsButtonElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, QUICK_SETTINGS_VIEW_ELEMENT_ID, "kQuickSettingsViewElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, SEARCH_BOX_VIEW_ELEMENT_ID, "kSearchBoxViewElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, SETTINGS_APP_ELEMENT_ID, "kSettingsAppElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, SHELF_VIEW_ELEMENT_ID, "kShelfViewElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, TRAY_DETAILED_VIEW_PROGRESS_BAR_ELEMENT_ID, "kTrayDetailedViewProgressBarElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, UNIFIED_SYSTEM_TRAY_ELEMENT_ID, "kUnifiedSystemTrayElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, WARN_BEFORE_DISCONNECTING_BLUETOOTH_DIALOG_ELEMENT_ID, "kWarnBeforeDisconnectingBluetoothDialogElementId");
ui_base_s3::unique_identifier_value!(pub ElementIdentifier, WELCOME_TOUR_DIALOG_ELEMENT_ID, "kWelcomeTourDialogElementId");

/// `ash::kHomeButtonElementName`.
pub const HOME_BUTTON_ELEMENT_NAME: &str = "kHomeButtonElementName";
/// `ash::kUnifiedSystemTrayElementName`.
pub const UNIFIED_SYSTEM_TRAY_ELEMENT_NAME: &str = "kUnifiedSystemTrayElementName";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_distinct_and_named_as_in_cpp() {
        let all = [
            APP_LIST_BUBBLE_VIEW_ELEMENT_ID,
            ASSISTANT_DIALOG_PLATE_ELEMENT_ID,
            BLUETOOTH_DETAILED_VIEW_PAIR_NEW_DEVICE_ELEMENT_ID,
            BLUETOOTH_DETAILED_VIEW_TOGGLE_ELEMENT_ID,
            BLUETOOTH_FEATURE_TILE_TOGGLE_ELEMENT_ID,
            BLUETOOTH_FEATURE_TILE_DRILL_IN_ARROW_ELEMENT_ID,
            CALENDAR_VIEW_ELEMENT_ID,
            CELLULAR_MANAGED_SIM_LOCK_NOTIFICATION_ELEMENT_ID,
            CELLULAR_HOTSPOT_AUTO_DISABLE_NOTIFICATION_ELEMENT_ID,
            CELLULAR_HOTSPOT_INTERNAL_ERROR_NOTIFICATION_ELEMENT_ID,
            CELLULAR_HOTSPOT_WIFI_ENABLED_NOTIFICATION_ELEMENT_ID,
            CELLULAR_HOTSPOT_PROHIBITED_BY_POLICY_NOTIFICATION_ELEMENT_ID,
            EMOJI_PICKER_ELEMENT_ID,
            ENTERPRISE_MANAGED_VIEW,
            EXPLORE_APP_ELEMENT_ID,
            FACE_GAZE_BUBBLE_ELEMENT_ID,
            FILES_APP_ELEMENT_ID,
            HOLDING_SPACE_TRAY_ELEMENT_ID,
            HOME_BUTTON_ELEMENT_ID,
            HOTSPOT_DETAILED_VIEW_TOGGLE_ELEMENT_ID,
            HOTSPOT_FEATURE_TILE_DRILL_IN_ARROW_ELEMENT_ID,
            LOGIN_USER_VIEW_ELEMENT_ID,
            NETWORK_ADD_ESIM_ELEMENT_ID,
            NETWORK_DETAILED_VIEW_CONFIGURE_NETWORK_BUTTON_ELEMENT_ID,
            NETWORK_DETAILED_VIEW_MOBILE_DATA_TOGGLE_ELEMENT_ID,
            NETWORK_DETAILED_VIEW_WIFI_NETWORK_LIST_ELEMENT_ID,
            NETWORK_DETAILED_VIEW_WIFI_TOGGLE_ELEMENT_ID,
            NETWORK_FEATURE_TILE_DRILL_IN_ARROW_ELEMENT_ID,
            OVERVIEW_DESK_BAR_ELEMENT_ID,
            OVERVIEW_DESK_BAR_NEW_DESK_BUTTON_ELEMENT_ID,
            QUICK_INSERT_ELEMENT_ID,
            QUICK_INSERT_EMOJI_BAR_ELEMENT_ID,
            QUICK_INSERT_EMOJI_ITEM_ELEMENT_ID,
            QUICK_INSERT_GIF_ELEMENT_ID,
            QUICK_INSERT_MORE_EMOJIS_ELEMENT_ID,
            QUICK_INSERT_PREVIEW_BUBBLE_ELEMENT_ID,
            QUICK_INSERT_SEARCH_FIELD_TEXTFIELD_ELEMENT_ID,
            QUICK_INSERT_SEARCH_RESULTS_PAGE_ELEMENT_ID,
            QUICK_INSERT_SEARCH_RESULTS_LIST_ITEM_ELEMENT_ID,
            QUICK_INSERT_SEARCH_RESULTS_IMAGE_ITEM_ELEMENT_ID,
            QUICK_INSERT_SEARCH_RESULTS_IMAGE_ROW_ELEMENT_ID,
            QUICK_SETTINGS_AUDIO_DETAILED_VIEW_AUDIO_SETTINGS_BUTTON_ELEMENT_ID,
            QUICK_SETTINGS_AUDIO_DETAILED_VIEW_BUTTON_ELEMENT_ID,
            QUICK_SETTINGS_SETTINGS_BUTTON_ELEMENT_ID,
            QUICK_SETTINGS_VIEW_ELEMENT_ID,
            SEARCH_BOX_VIEW_ELEMENT_ID,
            SETTINGS_APP_ELEMENT_ID,
            SHELF_VIEW_ELEMENT_ID,
            TRAY_DETAILED_VIEW_PROGRESS_BAR_ELEMENT_ID,
            UNIFIED_SYSTEM_TRAY_ELEMENT_ID,
            WELCOME_TOUR_DIALOG_ELEMENT_ID,
            WARN_BEFORE_DISCONNECTING_BLUETOOTH_DIALOG_ELEMENT_ID,
        ];
        for (i, a) in all.iter().enumerate() {
            for b in all.iter().skip(i + 1) {
                assert_ne!(a, b);
            }
        }
        assert_eq!(
            APP_LIST_BUBBLE_VIEW_ELEMENT_ID.get_name(),
            "kAppListBubbleViewElementId"
        );
        assert_eq!(HOME_BUTTON_ELEMENT_NAME, "kHomeButtonElementName");
    }
}
