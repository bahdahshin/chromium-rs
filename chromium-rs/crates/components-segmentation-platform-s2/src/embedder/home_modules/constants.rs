// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/home_modules/constants.{h,cc}`.

use components_segmentation_platform_s1::embedder::home_modules::tips_manager::constants::TipIdentifier;

// Input context keys for ephemeral iOS modules.
pub const IS_NEW_USER: &str = "is_new_user";
/// The same value as the C++ constant.
pub const IS_SYNCED: &str = "is_sycned";
pub const LACKS_ENHANCED_SAFE_BROWSING: &str = "lacks_enhanced_safe_browsing";
pub const LENS_ALLOWED_BY_ENTERPRISE_POLICY: &str = "lens_allowed_by_enterprise_policy";
pub const PASSWORD_MANAGER_ALLOWED_BY_ENTERPRISE_POLICY: &str =
    "password_manager_allowed_by_enterprise_policy";
pub const ENHANCED_SAFE_BROWSING_ALLOWED_BY_ENTERPRISE_POLICY: &str =
    "enhanced_safe_browsing_allowed_by_enterprise_policy";
pub const IS_PHONE_FORM_FACTOR: &str = "is_phone_form_factor";
pub const LENS_NOT_USED_RECENTLY: &str = "lens_not_used_recently";
pub const DID_NOT_SEE_ADDRESS_BAR_POSITION_CHOICE_SCREEN: &str =
    "did_not_see_address_bar_position_choice_screen";
pub const NO_SAVED_PASSWORDS: &str = "no_saved_passwords";
pub const DID_NOT_USE_PASSWORD_AUTOFILL: &str = "did_not_use_password_autofill";
pub const SEND_TAB_INFOBAR_RECEIVED_IN_LAST_SESSION: &str =
    "send_tab_infobar_received_in_last_session";
pub const APP_BUNDLE_APPS_INSTALLED_COUNT: &str = "app_bundle_apps_installed_count";
pub const IS_DEFAULT_BROWSER_CHROME_IOS: &str = "is_default_browser_chrome_ios";
pub const NUM_PRICE_DROPS_IN_SHOPPING_LIST: &str = "num_price_drops_in_shopping_list";
pub const LACKS_NTP_BACKGROUND: &str = "lacks_ntp_background";
pub const NTP_BACKGROUND_NOT_SELECTED_RECENTLY: &str = "ntp_background_not_selected_recently";
pub const NOT_OPT_IN_TIPS_NOTIFICATIONS: &str = "not_opt_in_tips_notifications";
pub const TIPS_OPT_IN_PROMPT_NOT_RECEIVED_RECENTLY: &str =
    "tips_opt_in_prompt_not_received_recently";
pub const NEVER_CUSTOMIZE_NTP: &str = "never_customize_ntp";
pub const GEMINI_LOCATION_ELIGIBLE: &str = "gemini_location_eligible";
pub const GEMINI_ACCOUNT_AND_POLICY_ELIGIBLE: &str = "gemini_account_and_policy_eligible";
pub const GEMINI_NOT_USED_RECENTLY: &str = "gemini_not_used_recently";
pub const AI_MODE_NOT_USED_RECENTLY: &str = "ai_mode_not_used_recently";

// Input context keys for ephemeral Android modules.
pub const IS_USER_SIGNED_IN: &str = "is_user_signed_in";
pub const SHOULD_SHOW_NON_ROLE_MANAGER_DEFAULT_BROWSER_PROMO: &str =
    "should_show_non_role_manager_default_browser_promo";
pub const HAS_DEFAULT_BROWSER_PROMO_SHOWN_IN_OTHER_SURFACE: &str =
    "has_default_browser_promo_shown_in_other_surface";
pub const DEFAULT_BROWSER_PROMO_SHOWN_COUNT: &str = "default_browser_shown_count";
pub const TAB_GROUP_EXISTS: &str = "tab_group_exists";
pub const NUMBER_OF_TABS: &str = "number_of_tabs";
pub const TAB_GROUP_PROMO_SHOWN_COUNT: &str = "tab_group_shown_count";
pub const EDUCATIONAL_TIP_SHOWN_COUNT: &str = "educational_tip_shown_count";
pub const SYNCED_TAB_GROUP_EXISTS: &str = "synced_tab_group_exists";
pub const TAB_GROUP_SYNC_PROMO_SHOWN_COUNT: &str = "tab_group_sync_shown_count";
pub const COUNT_OF_CLEARING_BROWSING_DATA: &str = "count_of_clearing_browsing_data";
pub const COUNT_OF_CLEARING_BROWSING_DATA_THROUGH_QUICK_DELETE: &str =
    "count_of_clearing_browsing_data_through_quick_delete";
pub const QUICK_DELETE_PROMO_SHOWN_COUNT: &str = "quick_delete_shown_count";
pub const IS_ELIGIBLE_TO_HISTORY_OPT_IN: &str = "is_eligible_to_history_opt_in";
pub const HISTORY_SYNC_PROMO_SHOWN_COUNT: &str = "history_sync_promo_shown_count";
pub const NTP_THEME_PROMO_SHOWN_COUNT: &str = "ntp_theme_promo_shown_count";
pub const SUPPORT_CUSTOMIZED_NTP_THEME: &str = "support_customized_ntp_theme";
pub const HAS_CUSTOMIZED_NTP_BACKGROUND: &str = "has_customized_ntp_background";
pub const HAS_THEME_TIP_BOTTOM_SHEET_BEEN_SHOWN: &str = "has_theme_tip_bottom_sheet_been_shown";
pub const THEME_TIP_BOTTOM_SHEET_SHOWN_COUNT: &str = "theme_tip_bottom_sheet_shown_count";
pub const HAS_NTP_THEME_PROMO_SHOWN_IN_OTHER_SURFACE: &str =
    "has_ntp_theme_promo_shown_in_other_surface";
pub const NTP_THEME_IPH_SHOWN_COUNT: &str = "ntp_theme_iph_shown_count";
pub const IS_ELIGIBLE_TO_TIPS_OPT_IN: &str = "is_eligible_to_tips_opt_in";
pub const TIPS_NOTIFICATIONS_PROMO_SHOWN_COUNT: &str = "tips_notifications_promo_shown_count";
pub const FUSEBOX_ATTACHMENT_SUBMISSION_COUNT: &str = "fusebox_attachment_submission_count";
pub const FUSEBOX_NON_CONVENTIONAL_QUERY_COUNT: &str = "fusebox_non_conventional_query_count";
pub const FUSEBOX_PROMO_SHOWN_COUNT: &str = "fusebox_promo_shown_count";
pub const IS_FUSEBOX_ELIGIBLE: &str = "is_fusebox_eligible";

pub const AUXILIARY_SEARCH_AVAILABLE: &str = "auxiliary_search_available";

/// Placeholder output label for the segmentation model executor.
pub const PLACEHOLDER_EPHEMERAL_MODULE_LABEL: &str = "placeholder_module";

// Labels for ephemeral iOS modules.
pub const PRICE_TRACKING_NOTIFICATION_PROMO: &str = "price_tracking_promo";
pub const ADDRESS_BAR_POSITION_EPHEMERAL_MODULE: &str = "address_bar_position_ephemeral_module";
pub const AUTOFILL_PASSWORDS_EPHEMERAL_MODULE: &str = "autofill_passwords_ephemeral_module";
pub const ENHANCED_SAFE_BROWSING_EPHEMERAL_MODULE: &str = "enhanced_safe_browsing_ephemeral_module";
pub const SAVE_PASSWORDS_EPHEMERAL_MODULE: &str = "save_passwords_ephemeral_module";
pub const LENS_EPHEMERAL_MODULE: &str = "lens_ephemeral_module";
pub const SEND_TAB_NOTIFICATION_PROMO: &str = "send_tab_promo";
pub const APP_BUNDLE_PROMO_EPHEMERAL_MODULE: &str = "app_bundle_promo_ephemeral_module";
pub const DEFAULT_BROWSER_PROMO_EPHEMERAL_MODULE: &str = "default_browser_promo_ephemeral_module";
pub const NTP_THEME_EPHEMERAL_MODULE: &str = "ntp_theme_ephemeral_module";
pub const TIPS_NOTIFICATIONS_EPHEMERAL_MODULE: &str = "tips_notifications_ephemeral_module";
pub const NTP_CUSTOMIZATION_EPHEMERAL_MODULE: &str = "ntp_customization_ephemeral_module";
pub const GEMINI_EPHEMERAL_MODULE: &str = "gemini_ephemeral_module";

// Variation labels for ephemeral iOS modules. Lens variation labels:
pub const LENS_EPHEMERAL_MODULE_SEARCH_VARIATION: &str = "lens_ephemeral_module_search_variation";
pub const LENS_EPHEMERAL_MODULE_SHOP_VARIATION: &str = "lens_ephemeral_module_shop_variation";
pub const LENS_EPHEMERAL_MODULE_TRANSLATE_VARIATION: &str =
    "lens_ephemeral_module_translate_variation";

/// `kLensEphemeralModuleVariationLabels`: the set of Lens variation labels.
pub const LENS_EPHEMERAL_MODULE_VARIATION_LABELS: &[&str] = &[
    LENS_EPHEMERAL_MODULE_SEARCH_VARIATION,
    LENS_EPHEMERAL_MODULE_SHOP_VARIATION,
    LENS_EPHEMERAL_MODULE_TRANSLATE_VARIATION,
];

// Labels for ephemeral Android modules.
pub const DEFAULT_BROWSER_PROMO: &str = "DefaultBrowserPromo";
pub const TAB_GROUP_PROMO: &str = "TabGroupPromo";
pub const TAB_GROUP_SYNC_PROMO: &str = "TabGroupSyncPromo";
pub const QUICK_DELETE_PROMO: &str = "QuickDeletePromo";
pub const HISTORY_SYNC_PROMO: &str = "HistorySyncPromo";
pub const NTP_THEME_PROMO: &str = "NtpThemePromo";
pub const TIPS_NOTIFICATIONS_PROMO: &str = "TipsNotificationsPromo";
pub const FUSEBOX_PROMO: &str = "FuseboxPromo";

// General limits for ephemeral Android modules.
/// The display frequency limit of the general educational tip card on Android:
/// it is shown at most once within this many days.
pub const DAYS_TO_SHOW_EPHEMERAL_CARD_ONCE: i32 = 3;
/// The display frequency limit of each educational tip card on Android: each
/// card is shown at most once within this many days.
pub const DAYS_TO_SHOW_EACH_EPHEMERAL_CARD_ONCE: i32 = 7;
/// The maximum visibility count of each educational tip card on Android,
/// except the default browser promo card.
pub const SINGLE_EPHEMERAL_CARD_MAX_IMPRESSIONS: i32 = 10;

/// Command line switch key that selects the test module backend ranker.
pub const EPHEMERAL_MODULE_BACKEND_RANKER_TEST_OVERRIDE: &str = "test-ephemeral-module-ranker";

/// `TipIdentifierForOutputLabel`: the tip for an output `label`. An unknown
/// label gives `TipIdentifier::Unknown`. The label is bytes, as it comes from
/// the model outputs.
pub fn tip_identifier_for_output_label(label: &[u8]) -> TipIdentifier {
    let is = |name: &str| label == name.as_bytes();
    if is(LENS_EPHEMERAL_MODULE) || is(LENS_EPHEMERAL_MODULE_SEARCH_VARIATION) {
        return TipIdentifier::LensSearch;
    }
    if is(LENS_EPHEMERAL_MODULE_SHOP_VARIATION) {
        return TipIdentifier::LensShop;
    }
    if is(LENS_EPHEMERAL_MODULE_TRANSLATE_VARIATION) {
        return TipIdentifier::LensTranslate;
    }
    if is(ADDRESS_BAR_POSITION_EPHEMERAL_MODULE) {
        return TipIdentifier::AddressBarPosition;
    }
    if is(SAVE_PASSWORDS_EPHEMERAL_MODULE) {
        return TipIdentifier::SavePasswords;
    }
    if is(AUTOFILL_PASSWORDS_EPHEMERAL_MODULE) {
        return TipIdentifier::AutofillPasswords;
    }
    if is(ENHANCED_SAFE_BROWSING_EPHEMERAL_MODULE) {
        return TipIdentifier::EnhancedSafeBrowsing;
    }
    if is(NTP_THEME_EPHEMERAL_MODULE) {
        return TipIdentifier::NtpTheme;
    }
    if is(TIPS_NOTIFICATIONS_EPHEMERAL_MODULE) {
        return TipIdentifier::TipsNotifications;
    }
    if is(NTP_CUSTOMIZATION_EPHEMERAL_MODULE) {
        return TipIdentifier::NtpCustomization;
    }
    if is(GEMINI_EPHEMERAL_MODULE) {
        return TipIdentifier::Gemini;
    }
    TipIdentifier::Unknown
}

/// `OutputLabelForTipIdentifier`: the output label of `identifier`, or `None`
/// for an unknown tip.
pub fn output_label_for_tip_identifier(identifier: TipIdentifier) -> Option<&'static str> {
    match identifier {
        TipIdentifier::LensSearch => Some(LENS_EPHEMERAL_MODULE_SEARCH_VARIATION),
        TipIdentifier::LensShop => Some(LENS_EPHEMERAL_MODULE_SHOP_VARIATION),
        TipIdentifier::LensTranslate => Some(LENS_EPHEMERAL_MODULE_TRANSLATE_VARIATION),
        TipIdentifier::AddressBarPosition => Some(ADDRESS_BAR_POSITION_EPHEMERAL_MODULE),
        TipIdentifier::SavePasswords => Some(SAVE_PASSWORDS_EPHEMERAL_MODULE),
        TipIdentifier::AutofillPasswords => Some(AUTOFILL_PASSWORDS_EPHEMERAL_MODULE),
        TipIdentifier::EnhancedSafeBrowsing => Some(ENHANCED_SAFE_BROWSING_EPHEMERAL_MODULE),
        TipIdentifier::NtpTheme => Some(NTP_THEME_EPHEMERAL_MODULE),
        TipIdentifier::TipsNotifications => Some(TIPS_NOTIFICATIONS_EPHEMERAL_MODULE),
        TipIdentifier::NtpCustomization => Some(NTP_CUSTOMIZATION_EPHEMERAL_MODULE),
        TipIdentifier::Gemini => Some(GEMINI_EPHEMERAL_MODULE),
        TipIdentifier::Unknown => None,
    }
}
