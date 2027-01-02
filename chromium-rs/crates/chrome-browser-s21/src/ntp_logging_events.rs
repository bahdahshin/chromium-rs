// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/common/search/ntp_logging_events.h`.
//!
//! The values are written to the logs, so they are not renumbered. The values
//! that were deleted are listed in the comments, and they are not reused.

/// `NTPLoggingEventType`: the events of the new tab page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum NtpLoggingEventType {
    StaticLogoShownFromCache = 30,
    StaticLogoClicked = 34,
    AnimatedLogoClicked = 36,
    OneGoogleBarShown = 37,
    BackgroundCustomized = 38,
    ShortcutCustomized = 39,
    CustomizeChromeBackgroundSelectCollection = 47,
    CustomizeChromeBackgroundSelectImage = 48,
    CustomizeChromeBackgroundCancel = 49,
    CustomizeChromeBackgroundDone = 50,
    CustomizeLocalImageCancel = 51,
    CustomizeLocalImageDone = 52,
    CustomizeShortcutRemove = 53,
    CustomizeShortcutCancel = 54,
    CustomizeShortcutDone = 55,
    CustomizeShortcutUndo = 56,
    CustomizeShortcutRestoreAll = 57,
    CustomizeShortcutAdd = 58,
    CustomizeShortcutUpdate = 59,
    MiddleSlotPromoShown = 60,
    MiddleSlotPromoLinkClicked = 61,
    CustomizeShortcutToggleType = 62,
    CustomizeShortcutToggleVisibility = 63,
    CustomizationMenuOpened = 64,
    CustomizationMenuCancel = 65,
    CustomizationMenuDone = 66,
    BackgroundUploadFromDevice = 67,
    BackgroundOpenCollection = 68,
    BackgroundSelectImage = 69,
    BackgroundImageSet = 71,
    BackgroundBackClick = 72,
    BackgroundDefaultSelected = 73,
    BackgroundUploadCancel = 75,
    BackgroundUploadDone = 76,
    BackgroundImageReset = 77,
    CustomizeShortcutCustomLinksClicked = 78,
    CustomizeShortcutMostVisitedClicked = 79,
    CustomizeShortcutVisibilityToggleClicked = 80,
    BackgroundRefreshToggleClicked = 81,
    BackgroundDailyRefreshEnabled = 82,
    AppRendered = 84,
    CustomizePersonalShortcutToggleVisibility = 85,
    CustomizeEnterpriseShortcutRemove = 86,
    CustomizeEnterpriseShortcutUndo = 87,
    CustomizeEnterpriseShortcutRestoreAll = 88,
    CustomizeEnterpriseShortcutUpdate = 89,
    CustomizeEnterpriseShortcutToggleVisibility = 90,
    ShortcutsAutoRemove = 91,
    ShortcutsAutoRemoveUndo = 92,
    AnimatedLogoShownFromCache = 93,
}

/// `NTP_EVENT_TYPE_LAST`: the last value.
pub const NTP_EVENT_TYPE_LAST: NtpLoggingEventType =
    NtpLoggingEventType::AnimatedLogoShownFromCache;

/// The deleted values, as the C++ comments name them.
pub const DELETED_NTP_LOGGING_EVENTS: &[&str] = &[
    "NTP_SERVER_SIDE_SUGGESTION = 0",
    "NTP_CLIENT_SIDE_SUGGESTION = 1",
    "NTP_TILE = 2",
    "NTP_THUMBNAIL_TILE = 3",
    "NTP_GRAY_TILE = 4",
    "NTP_EXTERNAL_TILE = 5",
    "NTP_THUMBNAIL_ERROR = 6",
    "NTP_GRAY_TILE_FALLBACK = 7",
    "NTP_EXTERNAL_TILE_FALLBACK = 8",
    "NTP_MOUSEOVER = 9",
    "NTP_TILE_LOADED = 10",
    "NTP_ALL_TILES_LOADED = 11",
    "NTP_ALL_TILES_RECEIVED = 12",
    "NTP_VOICE_ACTION_ACTIVATE_SEARCH_BOX = 13",
    "NTP_VOICE_ACTION_ACTIVATE_KEYBOARD = 14",
    "NTP_VOICE_ACTION_CLOSE_OVERLAY = 15",
    "NTP_VOICE_ACTION_QUERY_SUBMITTED = 16",
    "NTP_VOICE_ACTION_SUPPORT_LINK_CLICKED = 17",
    "NTP_VOICE_ACTION_TRY_AGAIN_LINK = 18",
    "NTP_VOICE_ACTION_TRY_AGAIN_MIC_BUTTON = 19",
    "NTP_VOICE_ERROR_NO_SPEECH = 20",
    "NTP_VOICE_ERROR_ABORTED = 21",
    "NTP_VOICE_ERROR_AUDIO_CAPTURE = 22",
    "NTP_VOICE_ERROR_NETWORK = 23",
    "NTP_VOICE_ERROR_NOT_ALLOWED = 24",
    "NTP_VOICE_ERROR_SERVICE_NOT_ALLOWED = 25",
    "NTP_VOICE_ERROR_BAD_GRAMMAR = 26",
    "NTP_VOICE_ERROR_LANGUAGE_NOT_SUPPORTED = 27",
    "NTP_VOICE_ERROR_NO_MATCH = 28",
    "NTP_VOICE_ERROR_OTHER = 29",
    "NTP_STATIC_LOGO_SHOWN_FRESH = 31",
    "NTP_CTA_LOGO_SHOWN_FROM_CACHE = 32",
    "NTP_CTA_LOGO_SHOWN_FRESH = 33",
    "NTP_CTA_LOGO_CLICKED = 35",
    "NTP_MODULES_SHOWN = 83",
    "NTP_CUSTOMIZE_CHROME_BACKGROUNDS_CLICKED = 40",
    "NTP_CUSTOMIZE_LOCAL_IMAGE_CLICKED = 41",
    "NTP_CUSTOMIZE_RESTORE_BACKGROUND_CLICKED = 42",
    "NTP_CUSTOMIZE_ATTRIBUTION_CLICKED = 43",
    "NTP_CUSTOMIZE_ADD_SHORTCUT_CLICKED = 44",
    "NTP_CUSTOMIZE_EDIT_SHORTCUT_CLICKED = 45",
    "NTP_CUSTOMIZE_RESTORE_SHORTCUTS_CLICKED = 46",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_the_logged_numbers() {
        assert_eq!(NtpLoggingEventType::StaticLogoShownFromCache as i32, 30);
        assert_eq!(NtpLoggingEventType::StaticLogoClicked as i32, 34);
        assert_eq!(
            NtpLoggingEventType::BackgroundDailyRefreshEnabled as i32,
            82
        );
        assert_eq!(NTP_EVENT_TYPE_LAST as i32, 93);
    }

    #[test]
    fn deleted_values_are_listed() {
        assert_eq!(DELETED_NTP_LOGGING_EVENTS.len(), 42);
    }
}
