// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Feature flags and their parameters, from
//! `components/feature_engagement/public/feature_constants.h` and `.cc`.
//!
//! The features are the ones that the C++ defines for the Linux and ChromeOS
//! builds, with `ENABLE_EXTENSIONS_CORE` on and Chromium branding off. A
//! feature whose C++ definition is behind another platform, such as Android,
//! iOS, Windows or Google Chrome branding, is not here. Its name is the C++
//! identifier without the leading `k`, as `BASE_FEATURE` derives it.

use chromium_base::feature::{EnumFeatureParam, Feature, FeatureParam};
use chromium_base::time::TimeDelta;

/// `IsOnDeviceStorageEnabled()` for the Linux and ChromeOS builds, where the C++
/// returns `false` without reading a feature. The iOS branch is not ported.
pub fn is_on_device_storage_enabled() -> bool {
    false
}

pub const IPH_DEMO_MODE: Feature = Feature {
    name: "IPH_DemoMode",
    enabled_by_default: false,
};

pub const IPH_DUMMY_FEATURE: Feature = Feature {
    name: "IPH_Dummy",
    enabled_by_default: false,
};

pub const IPH_BATTERY_SAVER_MODE_FEATURE: Feature = Feature {
    name: "IPH_BatterySaverMode",
    enabled_by_default: true,
};

pub const IPH_COMPANION_SIDE_PANEL_FEATURE: Feature = Feature {
    name: "IPH_CompanionSidePanel",
    enabled_by_default: true,
};

pub const IPH_COMPANION_SIDE_PANEL_REGION_SEARCH_FEATURE: Feature = Feature {
    name: "IPH_CompanionSidePanelRegionSearch",
    enabled_by_default: true,
};

pub const IPH_COMPOSE_MSBB_SETTINGS_FEATURE: Feature = Feature {
    name: "IPH_ComposeMSBBSettingsFeature",
    enabled_by_default: false,
};

pub const IPH_COMPOSE_NEW_BADGE_FEATURE: Feature = Feature {
    name: "IPH_ComposeNewBadgeFeature",
    enabled_by_default: false,
};

pub const IPH_CONTEXTUAL_TASKS_EPHEMERAL_TOOLBAR_BUTTON_FEATURE: Feature = Feature {
    name: "IPH_ContextualTasksEphemeralToolbarButton",
    enabled_by_default: true,
};

pub const IPH_CONTEXTUAL_TASKS_PINNED_ICON_CHANGED_FEATURE: Feature = Feature {
    name: "IPH_ContextualTasksPinnedIconChanged",
    enabled_by_default: false,
};

pub const IPH_CRITICAL_ACTION_APP_MENU_FEATURE: Feature = Feature {
    name: "IPH_CriticalActionAppMenu",
    enabled_by_default: true,
};

pub const IPH_CRITICAL_ACTION_FILTER_CHIP_FEATURE: Feature = Feature {
    name: "IPH_CriticalActionFilterChip",
    enabled_by_default: true,
};

pub const IPH_DELIGHT_DINO_BOOKMARK_FEATURE: Feature = Feature {
    name: "IPH_DelightDinoBookmark",
    enabled_by_default: false,
};

pub const IPH_DESKTOP_SHARED_HIGHLIGHTING_FEATURE: Feature = Feature {
    name: "IPH_DesktopSharedHighlighting",
    enabled_by_default: false,
};

pub const IPH_DESKTOP_CUSTOMIZE_CHROME_EXPERIMENT_FEATURE: Feature = Feature {
    name: "IPH_DesktopCustomizeChromeExperiment",
    enabled_by_default: false,
};

pub const IPH_DESKTOP_CUSTOMIZE_CHROME_AUTO_OPEN_FEATURE: Feature = Feature {
    name: "IPH_DesktopCustomizeChromeAutoOpen",
    enabled_by_default: false,
};

pub const IPH_DESKTOP_NTP_WIDGET_PRESETS_FEATURE: Feature = Feature {
    name: "IPH_DesktopNtpWidgetPresets",
    enabled_by_default: false,
};

pub const IPH_DESKTOP_REALBOX_CONTEXTUAL_SEARCH_FEATURE: Feature = Feature {
    name: "IPH_DesktopRealboxContextualSearchFeature",
    enabled_by_default: true,
};

pub const IPH_DICTATION_FEATURE: Feature = Feature {
    name: "IPH_Dictation",
    enabled_by_default: false,
};

pub const IPH_DICTATION_HOTKEY_FEATURE: Feature = Feature {
    name: "IPH_DictationHotkey",
    enabled_by_default: false,
};

pub const IPH_DISCARD_RING_FEATURE: Feature = Feature {
    name: "IPH_DiscardRing",
    enabled_by_default: true,
};

pub const IPH_DOWNLOAD_ESB_PROMO_FEATURE: Feature = Feature {
    name: "IPH_DownloadEsbPromo",
    enabled_by_default: true,
};

pub const IPH_EXPLICIT_BROWSER_SIGNIN_PREFERENCE_REMEMBERED_FEATURE: Feature = Feature {
    name: "IPH_ExplicitBrowserSigninPreferenceRemembered",
    enabled_by_default: true,
};

pub const IPH_EXTENSIONS_MENU_FEATURE: Feature = Feature {
    name: "IPH_ExtensionsMenu",
    enabled_by_default: false,
};

pub const IPH_EXTENSIONS_REQUEST_ACCESS_BUTTON_FEATURE: Feature = Feature {
    name: "IPH_ExtensionsRequestAccessButton",
    enabled_by_default: false,
};

pub const IPH_EXTENSIONS_ZERO_STATE_PROMO_FEATURE: Feature = Feature {
    name: "IPH_ExtensionsZeroStatePromo",
    enabled_by_default: false,
};

pub const IPH_FOCUS_HELP_BUBBLE_SCREEN_READER_PROMO_FEATURE: Feature = Feature {
    name: "IPH_FocusHelpBubbleScreenReaderPromo",
    enabled_by_default: true,
};

pub const IPHGMC_CAST_START_STOP_FEATURE: Feature = Feature {
    name: "IPH_GMCCastStartStop",
    enabled_by_default: true,
};

pub const IPHGMC_LOCAL_MEDIA_CASTING_FEATURE: Feature = Feature {
    name: "IPH_GMCLocalMediaCasting",
    enabled_by_default: true,
};

pub const IPHGMC_SAVE_VIDEO_FRAME_FEATURE: Feature = Feature {
    name: "IPH_GMCSaveVideoFrame",
    enabled_by_default: true,
};

pub const IPH_GLASS_FRAME_OPT_IN_FEATURE: Feature = Feature {
    name: "IPH_GlassFrameOptIn",
    enabled_by_default: false,
};

pub const IPH_GLASS_FRAME_OPT_OUT_FEATURE: Feature = Feature {
    name: "IPH_GlassFrameOptOut",
    enabled_by_default: false,
};

pub const IPH_GLIC_ASK_GEMINI_WAYFINDING_FEATURE: Feature = Feature {
    name: "IPH_GlicAskGeminiWayfinding",
    enabled_by_default: false,
};

pub const IPH_GLIC_PROMO_FEATURE: Feature = Feature {
    name: "IPH_GlicPromo",
    enabled_by_default: false,
};

pub const IPH_GLIC_TRUST_FIRST_ONBOARDING_SHORTCUT_SNOOZE_PROMO_FEATURE: Feature = Feature {
    name: "IPH_GlicTrustFirstOnboardingShortcutSnoozePromo",
    enabled_by_default: true,
};

pub const IPH_GLIC_TRY_IT_FEATURE: Feature = Feature {
    name: "IPH_GlicTryIt",
    enabled_by_default: false,
};

pub const IPH_INDIGO_CONTEXT_MENU_SNOOZE_FEATURE: Feature = Feature {
    name: "IPH_IndigoContextMenuSnooze",
    enabled_by_default: true,
};

pub const IPH_INDIGO_CONTEXT_MENU_TOAST_FEATURE: Feature = Feature {
    name: "IPH_IndigoContextMenuToast",
    enabled_by_default: true,
};

pub const IPH_MEMORY_SAVER_MODE_FEATURE: Feature = Feature {
    name: "IPH_HighEfficiencyMode",
    enabled_by_default: true,
};

pub const IPH_MULTISTEP_FILTER_PROMO_FEATURE: Feature = Feature {
    name: "IPH_MultistepFilterPromo",
    enabled_by_default: false,
};

pub const IPH_LENS_OVERLAY_FEATURE: Feature = Feature {
    name: "IPH_LensOverlay",
    enabled_by_default: false,
};

pub const IPH_OMNIBOX_ASK_G_LENS_ICON_FEATURE: Feature = Feature {
    name: "IPH_OmniboxAskGLensIcon",
    enabled_by_default: true,
};

pub const IPH_OMNIBOX_EVERYWHERE_LENS_PROMO_FEATURE: Feature = Feature {
    name: "IPH_OmniboxEverywhereLensPromo",
    enabled_by_default: false,
};

pub const IPH_TAB_AUDIO_MUTING_FEATURE: Feature = Feature {
    name: "IPH_TabAudioMuting",
    enabled_by_default: false,
};

pub const IPH_PASSWORDS_SAVE_PRIMING_PROMO_FEATURE: Feature = Feature {
    name: "IPH_PasswordsSavePrimingPromo",
    enabled_by_default: true,
};

pub const IPH_PASSWORDS_SAVE_RECOVERY_PROMO_FEATURE: Feature = Feature {
    name: "IPH_PasswordsSaveRecoveryPromo",
    enabled_by_default: true,
};

pub const IPH_PASSWORDS_MANAGEMENT_BUBBLE_AFTER_SAVE_FEATURE: Feature = Feature {
    name: "IPH_PasswordsManagementBubbleAfterSave",
    enabled_by_default: true,
};

pub const IPH_PASSWORDS_MANAGEMENT_BUBBLE_DURING_SIGNIN_FEATURE: Feature = Feature {
    name: "IPH_PasswordsManagementBubbleDuringSignin",
    enabled_by_default: true,
};

pub const IPH_PASSWORDS_WEB_APP_PROFILE_SWITCH_FEATURE: Feature = Feature {
    name: "IPH_PasswordsWebAppProfileSwitch",
    enabled_by_default: true,
};

pub const IPH_PASSWORD_MANAGER_SHORTCUT_FEATURE: Feature = Feature {
    name: "IPH_PasswordManagerShortcut",
    enabled_by_default: false,
};

pub const IPH_PASSWORD_SHARING_FEATURE: Feature = Feature {
    name: "IPH_PasswordSharingFeature",
    enabled_by_default: true,
};

pub const IPH_PDF_GLIC_SUMMARIZE_FEATURE: Feature = Feature {
    name: "IPH_PdfGlicSummarizeFeature",
    enabled_by_default: true,
};

pub const IPH_PDF_INK_SIGNATURES_FEATURE: Feature = Feature {
    name: "IPH_PdfInkSignatures",
    enabled_by_default: true,
};

pub const IPH_PDF_SEARCHIFY_FEATURE: Feature = Feature {
    name: "IPH_PdfSearchifyFeature",
    enabled_by_default: true,
};

pub const IPH_PDF_TEXT_ANNOTATIONS_FEATURE: Feature = Feature {
    name: "IPH_PdfTextAnnotations",
    enabled_by_default: true,
};

pub const IPH_PDF_TRANSLATE_BUBBLE_FEATURE: Feature = Feature {
    name: "IPH_PdfTranslateBubble",
    enabled_by_default: false,
};

pub const IPH_PERFORMANCE_INTERVENTION_DIALOG_FEATURE: Feature = Feature {
    name: "IPH_PerformanceInterventionDialogFeature",
    enabled_by_default: true,
};

pub const IPH_POWER_BOOKMARKS_SIDE_PANEL_FEATURE: Feature = Feature {
    name: "IPH_PowerBookmarksSidePanel",
    enabled_by_default: false,
};

pub const IPH_PRICE_INSIGHTS_PAGE_ACTION_ICON_LABEL_FEATURE: Feature = Feature {
    name: "IPH_PriceInsightsPageActionIconLabelFeature",
    enabled_by_default: true,
};

pub const IPH_PRICE_TRACKING_EMAIL_CONSENT_FEATURE: Feature = Feature {
    name: "IPH_PriceTrackingEmailConsentFeature",
    enabled_by_default: true,
};

pub const IPH_PRICE_TRACKING_PAGE_ACTION_ICON_LABEL_FEATURE: Feature = Feature {
    name: "IPH_PriceTrackingPageActionIconLabelFeature",
    enabled_by_default: true,
};

pub const IPH_READING_LIST_DISCOVERY_FEATURE: Feature = Feature {
    name: "IPH_ReadingListDiscovery",
    enabled_by_default: false,
};

pub const IPH_READING_LIST_ENTRY_POINT_FEATURE: Feature = Feature {
    name: "IPH_ReadingListEntryPoint",
    enabled_by_default: false,
};

pub const IPH_READING_LIST_IN_SIDE_PANEL_FEATURE: Feature = Feature {
    name: "IPH_ReadingListInSidePanel",
    enabled_by_default: false,
};

pub const IPH_READING_MODE_AI_PLAYBACK_FEATURE: Feature = Feature {
    name: "IPH_ReadingModeAiPlayback",
    enabled_by_default: false,
};

pub const IPH_READING_MODE_AI_PLAYBACK_SETTINGS_FEATURE: Feature = Feature {
    name: "IPH_ReadingModeAiPlaybackSettings",
    enabled_by_default: false,
};

pub const IPH_READING_MODE_KEYBOARD_SHORTCUT_FEATURE: Feature = Feature {
    name: "IPH_ReadingModeKeyboardShortcut",
    enabled_by_default: true,
};

pub const IPH_READING_MODE_LINE_FOCUS_FEATURE: Feature = Feature {
    name: "IPH_ReadingModeLineFocus",
    enabled_by_default: true,
};

pub const IPH_READING_MODE_PAGE_ACTION_LABEL_FEATURE: Feature = Feature {
    name: "IPH_ReadingModePageActionLabel",
    enabled_by_default: true,
};

pub const IPH_READING_MODE_PRESENTATION_MODE_FEATURE: Feature = Feature {
    name: "IPH_ReadingModePresentationMode",
    enabled_by_default: true,
};

pub const IPH_SEND_TAB_TO_SELF_TUTORIAL_FEATURE: Feature = Feature {
    name: "IPH_SendTabToSelfTutorial",
    enabled_by_default: false,
};

pub const IPH_SHOPPING_COLLECTION_FEATURE: Feature = Feature {
    name: "IPH_ShoppingCollectionFeature",
    enabled_by_default: true,
};

pub const IPH_SMART_TAB_SHARING_DEFAULT_ON_FEATURE: Feature = Feature {
    name: "IPH_SmartTabSharingDefaultOnFeature",
    enabled_by_default: false,
};

pub const IPH_SMART_TAB_SHARING_FEATURE: Feature = Feature {
    name: "IPH_SmartTabSharingFeature",
    enabled_by_default: false,
};

pub const IPH_SMART_TAB_SHARING_TRY_IT_FEATURE: Feature = Feature {
    name: "IPH_SmartTabSharingTryItFeature",
    enabled_by_default: false,
};

pub const IPH_SIDE_BY_SIDE_PINNABLE_FEATURE: Feature = Feature {
    name: "IPH_SideBySidePinnableFeature",
    enabled_by_default: true,
};

pub const IPH_SIDE_BY_SIDE_TAB_SWITCH_FEATURE: Feature = Feature {
    name: "IPH_SideBySideTabSwitchFeature",
    enabled_by_default: true,
};

pub const IPH_SPLIT_VIEW_HORIZONTAL_INDIRECT_ACCESS_FEATURE: Feature = Feature {
    name: "IPH_SplitViewHorizontalIndirectAccessFeature",
    enabled_by_default: true,
};

pub const IPH_VERTICAL_TABS_EXPAND_ON_HOVER_FEATURE: Feature = Feature {
    name: "IPH_VerticalTabsExpandOnHoverFeature",
    enabled_by_default: true,
};

pub const IPH_VERTICAL_TABS_POST_UNDO_FEATURE: Feature = Feature {
    name: "IPH_VerticalTabsPostUndoFeature",
    enabled_by_default: true,
};

pub const IPH_VERTICAL_TABS_TAB_GROUPS_IN_ORGANIZER_FEATURE: Feature = Feature {
    name: "IPH_VerticalTabsTabGroupsInOrganizerFeature",
    enabled_by_default: true,
};

pub const IPH_VERTICAL_TABSTRIP_TUTORIAL_FEATURE: Feature = Feature {
    name: "IPH_VerticalTabstripTutorialFeature",
    enabled_by_default: true,
};

pub const IPH_TAB_GROUPS_FOCUSING_FEATURE: Feature = Feature {
    name: "IPH_TabGroupsFocusingFeature",
    enabled_by_default: false,
};

pub const IPH_TAB_GROUPS_NON_GROUP_FOCUSING_FEATURE: Feature = Feature {
    name: "IPH_TabGroupsNonGroupFocusingFeature",
    enabled_by_default: true,
};

pub const IPH_TAB_GROUPS_UNFOCUSING_FEATURE: Feature = Feature {
    name: "IPH_TabGroupsUnfocusingFeature",
    enabled_by_default: true,
};

pub const IPH_SIDE_PANEL_GENERIC_PINNABLE_FEATURE: Feature = Feature {
    name: "IPH_SidePanelGenericPinnableFeature",
    enabled_by_default: true,
};

pub const IPH_SIDE_PANEL_LENS_OVERLAY_PINNABLE_FEATURE: Feature = Feature {
    name: "IPH_SidePanelLensOverlayPinnableFeature",
    enabled_by_default: true,
};

pub const IPH_SIDE_PANEL_LENS_OVERLAY_PINNABLE_FOLLOWUP_FEATURE: Feature = Feature {
    name: "IPH_SidePanelLensOverlayPinnableFollowupFeature",
    enabled_by_default: true,
};

pub const IPH_SIDE_PANEL_CONTEXTUAL_TASKS_PINNABLE_FEATURE: Feature = Feature {
    name: "IPH_SidePanelContextualTasksPinnableFeature",
    enabled_by_default: true,
};

pub const IPH_SIDE_SEARCH_AUTO_TRIGGERING_FEATURE: Feature = Feature {
    name: "IPH_SideSearchAutoTriggering",
    enabled_by_default: false,
};

pub const IPH_SIDE_SEARCH_PAGE_ACTION_LABEL_FEATURE: Feature = Feature {
    name: "IPH_SideSearchPageActionLabel",
    enabled_by_default: false,
};

pub const IPH_PWA_QUIET_NOTIFICATION_FEATURE: Feature = Feature {
    name: "IPH_PwaQuietNotification",
    enabled_by_default: true,
};

pub const IPH_TAB_GROUPS_SAVE_V2_INTRO_FEATURE: Feature = Feature {
    name: "IPH_TabGroupsSaveV2Intro",
    enabled_by_default: true,
};

pub const IPH_TAB_GROUPS_SAVE_V2_CLOSE_GROUP_FEATURE: Feature = Feature {
    name: "IPH_TabGroupsSaveV2CloseGroup",
    enabled_by_default: true,
};

pub const IPH_TAB_SCROLL_BUTTON_FEATURE: Feature = Feature {
    name: "IPH_TabScrollButtonFeature",
    enabled_by_default: false,
};

pub const IPH_DESKTOP_SNOOZE_FEATURE: Feature = Feature {
    name: "IPH_DesktopSnoozeFeature",
    enabled_by_default: false,
};

pub const IPH_DESKTOP_PWA_INSTALL_FEATURE: Feature = Feature {
    name: "IPH_DesktopPwaInstall",
    enabled_by_default: false,
};

pub const IPH_PROFILE_SWITCH_FEATURE: Feature = Feature {
    name: "IPH_ProfileSwitch",
    enabled_by_default: true,
};

pub const IPH_WEB_UI_HELP_BUBBLE_TEST_FEATURE: Feature = Feature {
    name: "IPH_WebUiHelpBubbleTest",
    enabled_by_default: false,
};

pub const IPH_PRICE_TRACKING_IN_SIDE_PANEL_FEATURE: Feature = Feature {
    name: "IPH_PriceTrackingInSidePanel",
    enabled_by_default: true,
};

pub const IPH_BACK_NAVIGATION_MENU_FEATURE: Feature = Feature {
    name: "IPH_BackNavigationMenu",
    enabled_by_default: false,
};

pub const IPH_BOOKMARK_BAR_SIMPLIFIED_FEATURE: Feature = Feature {
    name: "IPH_BookmarkBarSimplified",
    enabled_by_default: true,
};

pub const IPH_EXTENSIONS_MANAGE_SITE_ACCESS_TUTORIAL: Feature = Feature {
    name: "IPH_ExtensionsManageSiteAccessTutorial",
    enabled_by_default: false,
};

pub const IPH_EXTENSIONS_PINNED_BY_DEFAULT_FEATURE: Feature = Feature {
    name: "IPH_ExtensionsPinnedByDefault",
    enabled_by_default: false,
};

pub const IPH_AUTOFILL_BNPL_AFFIRM_OR_ZIP_SUGGESTION_FEATURE: Feature = Feature {
    name: "IPH_AutofillBnplAffirmOrZipSuggestion",
    enabled_by_default: true,
};

pub const IPH_AUTOFILL_BNPL_AFFIRM_ZIP_OR_KLARNA_SUGGESTION_FEATURE: Feature = Feature {
    name: "IPH_AutofillBnplAffirmZipOrKlarnaSuggestion",
    enabled_by_default: true,
};

pub const IPH_AUTOFILL_CARD_INFO_RETRIEVAL_SUGGESTION_FEATURE: Feature = Feature {
    name: "IPH_AutofillCardInfoRetrievalSuggestion",
    enabled_by_default: true,
};

pub const IPH_AUTOFILL_CREDIT_CARD_BENEFIT_FEATURE: Feature = Feature {
    name: "IPH_AutofillCreditCardBenefit",
    enabled_by_default: true,
};

pub const IPH_AUTOFILL_DISABLED_VIRTUAL_CARD_SUGGESTION_FEATURE: Feature = Feature {
    name: "IPH_AutofillDisabledVirtualCardSuggestion",
    enabled_by_default: true,
};

pub const IPH_AUTOFILL_DOWNSTREAM_CARD_AWARENESS_FEATURE: Feature = Feature {
    name: "IPH_AutofillDownstreamCardAwareness",
    enabled_by_default: true,
};

pub const IPH_AUTOFILL_EXTERNAL_ACCOUNT_PROFILE_SUGGESTION_FEATURE: Feature = Feature {
    name: "IPH_AutofillExternalAccountProfileSuggestion",
    enabled_by_default: true,
};

pub const IPH_AUTOFILL_HOME_WORK_PROFILE_SUGGESTION_FEATURE: Feature = Feature {
    name: "IPH_AutofillHomeWorkProfileSuggestion",
    enabled_by_default: true,
};

pub const IPH_AUTOFILL_ACCOUNT_NAME_EMAIL_SUGGESTION_FEATURE: Feature = Feature {
    name: "IPH_AutofillAccountNameEmailSuggestion",
    enabled_by_default: true,
};

pub const IPH_AUTOFILL_AI_VALUABLES_FEATURE: Feature = Feature {
    name: "IPH_AutofillAiValuables",
    enabled_by_default: true,
};

pub const IPH_AUTOFILL_AMBIENT_AUTOFILL_SPII_DISCLAIMER: Feature = Feature {
    name: "IPH_AutofillAmbientAutofillSpiiDisclaimer",
    enabled_by_default: true,
};

pub const IPH_AUTOFILL_VIRTUAL_CARD_CVC_SUGGESTION_FEATURE: Feature = Feature {
    name: "IPH_AutofillVirtualCardCVCSuggestion",
    enabled_by_default: true,
};

pub const IPH_AUTOFILL_VIRTUAL_CARD_SUGGESTION_FEATURE: Feature = Feature {
    name: "IPH_AutofillVirtualCardSuggestion",
    enabled_by_default: true,
};

pub const IPH_AUTOFILL_ENABLE_LOYALTY_CARDS_FEATURE: Feature = Feature {
    name: "IPH_AutofillEnableLoyaltyCards",
    enabled_by_default: true,
};

pub const IPH_AUTOFILL_OMNIBOX_PAYMENT_CHIP_FEATURE: Feature = Feature {
    name: "IPH_AutofillOmniboxPaymentChip",
    enabled_by_default: true,
};

pub const IPH_AUTOFILL_WALLET_DIRECT_OFFERS_FEATURE: Feature = Feature {
    name: "IPH_AutofillWalletDirectOffers",
    enabled_by_default: false,
};

pub const IPH_GROWTH_FRAMEWORK: Feature = Feature {
    name: "IPH_GrowthFramework",
    enabled_by_default: true,
};

pub const IPH_GOOGLE_ONE_OFFER_NOTIFICATION_FEATURE: Feature = Feature {
    name: "IPH_GoogleOneOfferNotification",
    enabled_by_default: false,
};

pub const IPH_DESKTOP_PW_AS_LINK_CAPTURING_LAUNCH: Feature = Feature {
    name: "IPH_DesktopPWAsLinkCapturingLaunch",
    enabled_by_default: true,
};

pub const IPH_DESKTOP_PW_AS_LINK_CAPTURING_LAUNCH_APP_IN_TAB: Feature = Feature {
    name: "IPH_DesktopPWAsLinkCapturingLaunchAppInTab",
    enabled_by_default: true,
};

pub const IPH_SUPERVISED_USER_PROFILE_SIGNIN_FEATURE: Feature = Feature {
    name: "IPH_SupervisedUserProfileSignin",
    enabled_by_default: true,
};

pub const IP_HI_OS_PASSWORD_PROMO_DESKTOP_FEATURE: Feature = Feature {
    name: "IPH_iOSPasswordPromoDesktop",
    enabled_by_default: true,
};

pub const IP_HI_OS_ADDRESS_PROMO_DESKTOP_FEATURE: Feature = Feature {
    name: "IPH_iOSAddressPromoDesktop",
    enabled_by_default: true,
};

pub const IP_HI_OS_PAYMENT_PROMO_DESKTOP_FEATURE: Feature = Feature {
    name: "IPH_iOSPaymentPromoDesktop",
    enabled_by_default: true,
};

pub const IP_HI_OS_LENS_PROMO_DESKTOP_FEATURE: Feature = Feature {
    name: "IPH_iOSLensPromoDesktop",
    enabled_by_default: true,
};

pub const IP_HI_OS_ENHANCED_BROWSING_DESKTOP_FEATURE: Feature = Feature {
    name: "IPH_iOSEnhancedBrowsingDesktop",
    enabled_by_default: true,
};

pub const IP_HI_OS_TAB_GROUPS_DESKTOP_FEATURE: Feature = Feature {
    name: "IPH_iOSTabGroupsDesktop",
    enabled_by_default: true,
};

pub const IP_HI_OS_PRICE_TRACKING_DESKTOP_FEATURE: Feature = Feature {
    name: "IPH_iOSPriceTrackingDesktop",
    enabled_by_default: true,
};

pub const IP_HI_OS_SAFETY_PROMO_DESKTOP_FEATURE: Feature = Feature {
    name: "IPH_iOSSafetyPromoDesktop",
    enabled_by_default: true,
};

/// `IPHExtensionsZeroStatePromoVariant`: the variant of the zero-state
/// extensions promo, shown to users with no extensions installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IPHExtensionsZeroStatePromoVariant {
    /// A custom action IPH. Triggering the action opens a new tab to the Chrome
    /// Web Store home page.
    CustomActionIph,
    /// A custom UI IPH, presenting the user with different collections of
    /// extension collections in cr-chip buttons.
    CustomUiChipIphV1,
    /// Same as above, but with a slightly different color scheme to highlight
    /// the chips button, and a different selection of links.
    CustomUiChipIphV2,
    /// Same as V2, but with a slightly different selection of links and orders.
    CustomUiChipIphV3,
    /// A custom UI IPH, presenting the user with different collections of
    /// extension collections in plain text links.
    CustomUiPlainLinkIph,
}

pub const IPH_EXTENSIONS_ZERO_STATE_PROMO_VARIANT_OPTIONS: &[(
    &str,
    IPHExtensionsZeroStatePromoVariant,
)] = &[
    (
        "custom-action-iph",
        IPHExtensionsZeroStatePromoVariant::CustomActionIph,
    ),
    (
        "custom-ui-chip-iph",
        IPHExtensionsZeroStatePromoVariant::CustomUiChipIphV1,
    ),
    (
        "custom-ui-chip-iph-v2",
        IPHExtensionsZeroStatePromoVariant::CustomUiChipIphV2,
    ),
    (
        "custom-ui-chip-iph-v3",
        IPHExtensionsZeroStatePromoVariant::CustomUiChipIphV3,
    ),
    (
        "custom-ui-plain-link-iph",
        IPHExtensionsZeroStatePromoVariant::CustomUiPlainLinkIph,
    ),
];

/// `kIPHExtensionsZeroStatePromoVariantParam`, of `kIPHExtensionsZeroStatePromoFeature`.
pub const IPH_EXTENSIONS_ZERO_STATE_PROMO_VARIANT_PARAM: EnumFeatureParam<
    IPHExtensionsZeroStatePromoVariant,
> = EnumFeatureParam {
    feature: &IPH_EXTENSIONS_ZERO_STATE_PROMO_FEATURE,
    name: "x_iph-variant",
    default: IPHExtensionsZeroStatePromoVariant::CustomUiChipIphV2,
    options: IPH_EXTENSIONS_ZERO_STATE_PROMO_VARIANT_OPTIONS,
};

/// `kIPHLensOverlayUrlAllowFilters`, of `kIPHLensOverlayFeature`.
pub const IPH_LENS_OVERLAY_URL_ALLOW_FILTERS: FeatureParam<&'static str> = FeatureParam {
    feature: &IPH_LENS_OVERLAY_FEATURE,
    name: "x_url_allow_filters",
    default: "[]",
};

/// `kIPHLensOverlayUrlBlockFilters`, of `kIPHLensOverlayFeature`.
pub const IPH_LENS_OVERLAY_URL_BLOCK_FILTERS: FeatureParam<&'static str> = FeatureParam {
    feature: &IPH_LENS_OVERLAY_FEATURE,
    name: "x_url_block_filters",
    default: "[]",
};

/// `kIPHLensOverlayUrlPathMatchAllowPatterns`, of `kIPHLensOverlayFeature`.
pub const IPH_LENS_OVERLAY_URL_PATH_MATCH_ALLOW_PATTERNS: FeatureParam<&'static str> =
    FeatureParam {
        feature: &IPH_LENS_OVERLAY_FEATURE,
        name: "x_url_path_match_allow_patterns",
        default: "[]",
    };

/// `kIPHLensOverlayUrlForceAllowedUrlMatchPatterns`, of `kIPHLensOverlayFeature`.
pub const IPH_LENS_OVERLAY_URL_FORCE_ALLOWED_URL_MATCH_PATTERNS: FeatureParam<&'static str> =
    FeatureParam {
        feature: &IPH_LENS_OVERLAY_FEATURE,
        name: "x_url_forced_allowed_match_patterns",
        default: "[]",
    };

/// `kIPHLensOverlayUrlPathMatchBlockPatterns`, of `kIPHLensOverlayFeature`.
pub const IPH_LENS_OVERLAY_URL_PATH_MATCH_BLOCK_PATTERNS: FeatureParam<&'static str> =
    FeatureParam {
        feature: &IPH_LENS_OVERLAY_FEATURE,
        name: "x_url_path_match_block_patterns",
        default: "[]",
    };

/// `kIPHLensOverlayDelayTime`, of `kIPHLensOverlayFeature`: seven seconds.
pub const IPH_LENS_OVERLAY_DELAY_TIME: FeatureParam<TimeDelta> = FeatureParam {
    feature: &IPH_LENS_OVERLAY_FEATURE,
    name: "x_wait_time",
    default: TimeDelta::from_secs(7),
};

/// `kIPHVerticalTabstripTutorialMinTabsParam`, of `kIPHVerticalTabstripTutorialFeature`.
pub const IPH_VERTICAL_TABSTRIP_TUTORIAL_MIN_TABS_PARAM: FeatureParam<i32> = FeatureParam {
    feature: &IPH_VERTICAL_TABSTRIP_TUTORIAL_FEATURE,
    name: "x_min_tabs_for_promo",
    default: 20,
};

/// `IPHVerticalTabstripTutorialVariant`: the experiment arms for the Vertical
/// Tabs IPH.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IPHVerticalTabstripTutorialVariant {
    /// Control: existing 2-step right-click tutorial and copy.
    Control = 0,
    /// 1-click entry with "Try moving your tabs to the side" headline.
    TryMoving = 1,
    /// 1-click entry with "See more of your page titles" headline.
    SeeMoreTitles = 2,
    /// 1-click entry with "Crowded tabs?" headline.
    CrowdedTabs = 3,
}

pub const IPH_VERTICAL_TABSTRIP_TUTORIAL_VARIANT_OPTIONS: &[(
    &str,
    IPHVerticalTabstripTutorialVariant,
)] = &[
    ("control", IPHVerticalTabstripTutorialVariant::Control),
    ("try_moving", IPHVerticalTabstripTutorialVariant::TryMoving),
    (
        "see_more_titles",
        IPHVerticalTabstripTutorialVariant::SeeMoreTitles,
    ),
    (
        "crowded_tabs",
        IPHVerticalTabstripTutorialVariant::CrowdedTabs,
    ),
];

/// `kIPHVerticalTabstripTutorialVariantParam`, of `kIPHVerticalTabstripTutorialFeature`.
pub const IPH_VERTICAL_TABSTRIP_TUTORIAL_VARIANT_PARAM: EnumFeatureParam<
    IPHVerticalTabstripTutorialVariant,
> = EnumFeatureParam {
    feature: &IPH_VERTICAL_TABSTRIP_TUTORIAL_FEATURE,
    name: "x_iph_variant",
    default: IPHVerticalTabstripTutorialVariant::Control,
    options: IPH_VERTICAL_TABSTRIP_TUTORIAL_VARIANT_OPTIONS,
};
