// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/base/signin_prefs_keys.h`.
//!
//! The key names of the per-account preferences that `SigninPrefs` stores. In
//! C++ the constants are `inline constexpr std::string_view`. Here they are
//! `&str` constants, named as in C++ without the leading `k`.
//!
//! The Android-only key `kDeviceSignalsPermanentConsentReceived` is not here: it
//! is compiled only for Android, and it names a key of the device signals
//! component, which is not ported.

// Pref used to track the last time the user signed in to Chrome as primary
// account.
pub const CHROME_LAST_SIGNIN_TIME: &str = "ChromeLastSigninTime";

// Pref used to track the last time the user signed out of Chrome.
pub const CHROME_LAST_SIGNOUT_TIME: &str = "kChromeLastSignoutTime";

// Pref used to store the user choice for the Chrome Signin Intercept.
pub const CHROME_SIGNIN_INTERCEPTION_USER_CHOICE: &str = "ChromeSigninInterceptionUserChoice";

// Pref used to track the last time the Chrome Signin bubble was declined.
pub const CHROME_SIGNIN_INTERCEPTION_LAST_BUBBLE_DECLINE_TIME: &str =
    "ChromeSigninInterceptionLastBubbleDeclineTime";

// Pref used to track the number of times the Chrome Signin bubble was
// reprompted.
pub const CHROME_SIGNIN_INTERCEPTION_REPROMPT_COUNT: &str = "ChromeSigninInterceptionRepromptCount";

// Pref used to store the number of dismisses of the Chrome Signin Bubble.
pub const CHROME_SIGNIN_INTERCEPTION_DISMISS_COUNT: &str = "ChromeSigninInterceptionDismissCount";

// Pref to store the number of times the password bubble signin promo has been
// shown per account.
pub const PASSWORD_SIGN_IN_PROMO_SHOWN_COUNT: &str = "PasswordSignInPromoShownCount";

// Pref to store the number of times the address bubble signin promo has been
// shown per account.
pub const ADDRESS_SIGN_IN_PROMO_SHOWN_COUNT: &str = "AddressSignInPromoShownCount";

// Pref to store the number of times the bookmark bubble signin promo has been
// shown per account.
pub const BOOKMARK_SIGN_IN_PROMO_SHOWN_COUNT: &str = "BookmarkSignInPromoShownCount";

// Pref to store the number of times any autofill bubble signin promo has been
// dismissed per account.
pub const AUTOFILL_SIGN_IN_PROMO_DISMISS_COUNT: &str = "AutofillSignInPromoDismissCount";

// Pref to store the number of times the bookmark manager signin promo has been
// shown per account.
pub const BOOKMARK_MANAGER_SIGN_IN_PROMO_SHOWN_COUNT: &str = "BookmarkManagerSignInPromoShownCount";

// Pref to store the number of times the bookmark manager signin promo has been
// dismissed per account.
pub const BOOKMARK_MANAGER_SIGN_IN_PROMO_DISMISS_COUNT: &str =
    "BookmarkManagerSignInPromoDismissCount";

// Pref to store the number of times the Search AI Mode bubble signin promo has
// been shown per account.
pub const SEARCH_AI_MODE_SIGN_IN_PROMO_SHOWN_COUNT: &str = "SearchAIModeSignInPromoShownCount";

// Pref to store the number of times the Search AI Mode bubble signin promo has
// been dismissed per account.
pub const SEARCH_AI_MODE_SIGN_IN_PROMO_DISMISS_COUNT: &str = "SearchAIModeSignInPromoDismissCount";

// Pref used to track the last time the Search AI Mode bubble signin promo was
// shown.
pub const SEARCH_AI_MODE_SIGN_IN_PROMO_LAST_IMPRESSION_TIME: &str =
    "SearchAIModeSignInPromoLastImpressionTime";

// Registers that the sign in occurred with an explicit user action from the
// bubble that appears after installing an extension. False by default.
pub const EXTENSIONS_EXPLICIT_BROWSER_SIGNIN_ENABLED: &str =
    "ExtensionsExplicitBrowserSigninEnabled";

// Registers that the sign in occurred with an explicit user action from the
// bookmark sign-in promo. False by default.
pub const BOOKMARKS_EXPLICIT_BROWSER_SIGNIN_ENABLED: &str = "BookmarksExplicitBrowserSigninEnabled";

// History sync promo on the history page.
//
// A timestamp of the last time the history sync promo was dismissed.
pub const HISTORY_PAGE_HISTORY_SYNC_PROMO_LAST_DISMISSED_TIMESTAMP: &str =
    "history_page.history_sync_promo_last_dismissed_timestamp";
// A boolean preference to store whether the history sync promo was shown one
// more time after the user dismissed it.
pub const HISTORY_PAGE_HISTORY_SYNC_PROMO_SHOWN_AFTER_DISMISSAL: &str =
    "history_page.history_sync_promo_shown_after_dismissal";
// An integer preference to store the number of times the history sync promo has
// been shown on the history page.
pub const HISTORY_PAGE_HISTORY_SYNC_PROMO_SHOWN_COUNT: &str = "history.sync_promo_shown_count";

// Number of times the Bookmark Batch Upload promo was dismissed.
pub const BOOKMARK_BATCH_UPLOAD_PROMO_DISMISS_COUNT: &str = "BookmarkBatchUploadPromoDismissCount";
// The time at which the last Bookmark Batch Upload promo was dismissed.
pub const BOOKMARK_BATCH_UPLOAD_PROMO_LAST_DISMISS_TIME: &str =
    "BookmarkBatchUploadPromoLastDismissTime";

// The remaining number of local data items that were not moved after the last
// batch upload.
pub const BATCH_UPLOAD_LAST_UPLOAD_REMAINING_LOCAL_DATA_COUNT: &str =
    "BatchUploadLastUploadRemainingLocalDataCount";

pub const POLICY_DISCLAIMER_LAST_REGISTRATION_FAILURE_TIME: &str =
    "PolicyDisclaimerLastRegistrationFailureTime";

// The stable account ID for metrics.
pub const ACCOUNT_METRICS_ID: &str = "AccountMetricsId";
// Boolean indicating if the account is capped for metrics ID allocation.
// Being capped means no new IDs will be allocated because the limit of 100
// accounts has been reached.
pub const ACCOUNT_METRICS_ID_IS_CAPPED: &str = "AccountMetricsIdIsCapped";

// Smart Account Switching tag (`SigninPrefs::AccountSwitchingTag`) of the
// account, the time of the promo-initiated switch that set it, and the
// base64-encoded `signin::GaiaIdHash` of the original account (stored on the
// target account for both in-profile and new-profile switches).
pub const ACCOUNT_SWITCHING_TAG: &str = "AccountSwitchingTag";
pub const ACCOUNT_SWITCHING_TIME: &str = "AccountSwitchingTime";
pub const ACCOUNT_SWITCHING_SOURCE_ACCOUNT_HASH: &str = "AccountSwitchingSourceAccountHash";

// Rolling 28-day UTC active-day bitmask and last active UTC day for measuring
// Google web account alignment (automatically pruned by
// `SigninPrefs::RemoveAllAccountPrefsExcept()` on sign-out/cookie clear).
pub const GOOGLE_WEB_ACTIVE_DAYS_BITMASK: &str = "GoogleWebActiveDaysBitmask";
pub const GOOGLE_WEB_LAST_ACTIVE_DAY: &str = "GoogleWebLastActiveDay";

// Pref sub-dictionary key inside the main account metadata dictionary to store
// cross-device signin promo details.
pub const CROSS_DEVICE_PROMO_PREFS: &str = "CrossDevicePromoPrefs";
// Dictionary keys for data type specific promo data.
pub const CROSS_DEVICE_PROMO_HISTORY_DICT_KEY: &str = "history";
pub const CROSS_DEVICE_PROMO_BOOKMARK_SAVE_DICT_KEY: &str = "bookmark_save";
pub const CROSS_DEVICE_PROMO_PASSWORD_SAVE_DICT_KEY: &str = "password_save";
pub const CROSS_DEVICE_PROMO_ADDRESS_SAVE_DICT_KEY: &str = "address_save";
pub const CROSS_DEVICE_PROMO_PAYMENT_SAVE_DICT_KEY: &str = "payment_save";
// Sub-dictionary serialization keys to be used per data type.
pub const CROSS_DEVICE_PROMO_SHOWN_COUNT_KEY: &str = "shown_count";
pub const CROSS_DEVICE_PROMO_DISMISSED_COUNT_KEY: &str = "dismissed_count";
pub const CROSS_DEVICE_PROMO_LAST_DISMISSED_TIME_KEY: &str = "last_dismissed_time";

// Parent path for data-type sub-dictionaries under `CROSS_DEVICE_PROMO_PREFS`.
pub const CROSS_DEVICE_PROMO_ROOT_PARENTS: [&str; 1] = [CROSS_DEVICE_PROMO_PREFS];

// Common parent paths for each data type's cross-device promo prefs within an
// account dictionary.
pub const CROSS_DEVICE_HISTORY_PROMO_PARENTS: [&str; 2] = [
    CROSS_DEVICE_PROMO_PREFS,
    CROSS_DEVICE_PROMO_HISTORY_DICT_KEY,
];
pub const CROSS_DEVICE_BOOKMARK_SAVE_PROMO_PARENTS: [&str; 2] = [
    CROSS_DEVICE_PROMO_PREFS,
    CROSS_DEVICE_PROMO_BOOKMARK_SAVE_DICT_KEY,
];
pub const CROSS_DEVICE_PASSWORD_SAVE_PROMO_PARENTS: [&str; 2] = [
    CROSS_DEVICE_PROMO_PREFS,
    CROSS_DEVICE_PROMO_PASSWORD_SAVE_DICT_KEY,
];
pub const CROSS_DEVICE_ADDRESS_SAVE_PROMO_PARENTS: [&str; 2] = [
    CROSS_DEVICE_PROMO_PREFS,
    CROSS_DEVICE_PROMO_ADDRESS_SAVE_DICT_KEY,
];
pub const CROSS_DEVICE_PAYMENT_SAVE_PROMO_PARENTS: [&str; 2] = [
    CROSS_DEVICE_PROMO_PREFS,
    CROSS_DEVICE_PROMO_PAYMENT_SAVE_DICT_KEY,
];

// Dictionary pref that contains all the values related to the avatar button
// promo counts.
pub const AVATAR_BUTTON_PROMO_COUNT_DICTIONARY: &str = "AvatarButtonPromoCountDictionary";

// Common parent path for avatar button promo prefs within an account
// dictionary.
pub const AVATAR_BUTTON_PROMO_PARENTS: [&str; 1] = [AVATAR_BUTTON_PROMO_COUNT_DICTIONARY];

// Shown and used counts for each avatar button promo variant, stored under
// `AVATAR_BUTTON_PROMO_COUNT_DICTIONARY`.
pub const AVATAR_BUTTON_HISTORY_SYNC_PROMO_SHOWN_COUNT: &str =
    "AvatarButtonHistorySyncPromoShownCount";
pub const AVATAR_BUTTON_HISTORY_SYNC_PROMO_USED_COUNT: &str =
    "AvatarButtonHistorySyncPromoUsedCount";
pub const AVATAR_BUTTON_BATCH_UPLOAD_PROMO_SHOWN_COUNT: &str =
    "AvatarButtonBatchUploadPromoShownCount";
pub const AVATAR_BUTTON_BATCH_UPLOAD_PROMO_USED_COUNT: &str =
    "AvatarButtonBatchUploadPromoUsedCount";
pub const AVATAR_BUTTON_BATCH_UPLOAD_BOOKMARK_PROMO_SHOWN_COUNT: &str =
    "AvatarButtonBatchUploadBookmarkPromoShownCount";
pub const AVATAR_BUTTON_BATCH_UPLOAD_BOOKMARK_PROMO_USED_COUNT: &str =
    "AvatarButtonBatchUploadBookmarkPromoUsedCount";
pub const AVATAR_BUTTON_BATCH_UPLOAD_WINDOWS10_DEPRECIATION_PROMO_SHOWN_COUNT: &str =
    "AvatarButtonBatchUploadWindows10DepreciationPromoShownCount";
pub const AVATAR_BUTTON_BATCH_UPLOAD_WINDOWS10_DEPRECIATION_PROMO_USED_COUNT: &str =
    "AvatarButtonBatchUploadWindows10DepreciationPromoUsedCount";
// Shown count, used count, and last-shown timestamp for the avatar button
// sign-in promo, stored per `GaiaId` under `AVATAR_BUTTON_PROMO_COUNT_DICTIONARY`
// when an account is present (or in a separate profile-scoped dictionary when
// signed out without an account).
pub const AVATAR_BUTTON_SIGNIN_PROMO_SHOWN_COUNT: &str = "AvatarButtonSigninPromoShownCount";
pub const AVATAR_BUTTON_SIGNIN_PROMO_USED_COUNT: &str = "AvatarButtonSigninPromoUsedCount";
pub const AVATAR_BUTTON_SIGNIN_PROMO_LAST_SHOWN_TIME: &str = "AvatarButtonSigninPromoLastShownTime";

// Multi-account Smart Account Switching promo preferences (registered in
// `kRegisteredMultipleAccountsSigninPrefs` and stored in
// `signin.multiple_accounts_metadata_list`), keyed bi-directionally by the
// unordered account pair.
pub const ACCOUNT_SWITCHING_PROMO_EXPLICIT_DISMISSAL_COUNT: &str =
    "AccountSwitchingPromoExplicitDismissalCount";
pub const ACCOUNT_SWITCHING_PROMO_SUPPRESSED_BY_SWITCH: &str =
    "AccountSwitchingPromoSuppressedBySwitch";
pub const ACCOUNT_SWITCHING_SWITCH_BACK_WINDOW_START_TIME: &str =
    "AccountSwitchingSwitchBackWindowStartTime";
pub const ACCOUNT_SWITCHING_SWITCH_BACK_COUNT: &str = "AccountSwitchingSwitchBackCount";

// DEPRECATED prefs: Check `SigninPrefs::MigrateObsoleteSigninPrefs()`.
//
// Testing deprecating pref:
pub const DEPRECATED_TESTING_PREF: &str = "DeprecatingTestingPref";

// DEPRECATED(09/2026):
// Sync promo on the avatar button.
//
// Number of times the sync promo was shown in the identity pill (avatar toolbar
// button).
pub const DEPRECATED_SYNC_PROMO_IDENTITY_PILL_SHOWN_COUNT: &str = "SyncPromoIdentityPillShownCount";
// Number of times the sync promo was used (clicked) in the identity pill
// (avatar toolbar button).
pub const DEPRECATED_SYNC_PROMO_IDENTITY_PILL_USED_COUNT: &str = "SyncPromoIdentityPillUsedCount";

// DEPRECATED(09/2026):
// SigninPromoLimitsExperiment per-account shown and dismiss counts.
pub const DEPRECATED_PASSWORD_SIGN_IN_PROMO_SHOWN_COUNT_FOR_LIMITS_EXPERIMENT: &str =
    "PasswordSignInPromoShownCountForLimitsExperiment";
pub const DEPRECATED_ADDRESS_SIGN_IN_PROMO_SHOWN_COUNT_FOR_LIMITS_EXPERIMENT: &str =
    "AddressSignInPromoShownCountForLimitsExperiment";
pub const DEPRECATED_BOOKMARK_SIGN_IN_PROMO_SHOWN_COUNT_FOR_LIMITS_EXPERIMENT: &str =
    "BookmarkSignInPromoShownCountForLimitsExperiment";
pub const DEPRECATED_ADDRESS_SIGN_IN_PROMO_DISMISS_COUNT: &str = "AddressSignInPromoDismissCount";
pub const DEPRECATED_BOOKMARK_SIGN_IN_PROMO_DISMISS_COUNT: &str = "BookmarkSignInPromoDismissCount";
pub const DEPRECATED_PASSWORD_SIGN_IN_PROMO_DISMISS_COUNT: &str = "PasswordSignInPromoDismissCount";

// DEPRECATED(11/2026):
// Whether the cross-device history promo was shown after being dismissed,
// stored under `CROSS_DEVICE_HISTORY_PROMO_PARENTS`. Replaced by
// `CROSS_DEVICE_PROMO_DISMISSED_COUNT_KEY`.
pub const DEPRECATED_CROSS_DEVICE_PROMO_SHOWN_AFTER_DISMISSAL_KEY: &str = "shown_after_dismissal";

/// `kDeprecatedSigninPrefs`: all deprecated account-dict pref keys removed in
/// `SigninPrefs::MigrateObsoleteSigninPrefs()`.
pub const DEPRECATED_SIGNIN_PREFS: [&str; 9] = [
    DEPRECATED_TESTING_PREF,
    DEPRECATED_SYNC_PROMO_IDENTITY_PILL_SHOWN_COUNT,
    DEPRECATED_SYNC_PROMO_IDENTITY_PILL_USED_COUNT,
    DEPRECATED_PASSWORD_SIGN_IN_PROMO_SHOWN_COUNT_FOR_LIMITS_EXPERIMENT,
    DEPRECATED_ADDRESS_SIGN_IN_PROMO_SHOWN_COUNT_FOR_LIMITS_EXPERIMENT,
    DEPRECATED_BOOKMARK_SIGN_IN_PROMO_SHOWN_COUNT_FOR_LIMITS_EXPERIMENT,
    DEPRECATED_ADDRESS_SIGN_IN_PROMO_DISMISS_COUNT,
    DEPRECATED_BOOKMARK_SIGN_IN_PROMO_DISMISS_COUNT,
    DEPRECATED_PASSWORD_SIGN_IN_PROMO_DISMISS_COUNT,
];
