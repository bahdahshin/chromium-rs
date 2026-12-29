// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/features/password_features.h`
//! and `password_features.cc`.
//!
//! The C++ `kName` is `NAME` here, and `name` is the feature name that
//! `BASE_FEATURE` registers: `kName` for the one-argument form, and the given
//! string for the two-argument form. The defaults are those of the Linux
//! desktop build. Features that are defined only for Android are not ported.
//! `kPasskeyUnlockPromo` is `BASE_RUNTIME_MUTABLE_FEATURE` in C++; the
//! mutability is not modelled here.

use chromium_base::feature::Feature;

pub const ACTOR_LOGIN: Feature = Feature {
    name: "kActorLogin",
    enabled_by_default: true,
};

/// Killswitch for the conflicting permission cleanup.
pub const ACTOR_LOGIN_CONFLICTING_PERMISSION_CLEANUP: Feature = Feature {
    name: "kActorLoginConflictingPermissionCleanup",
    enabled_by_default: true,
};

pub const ACTOR_LOGIN_LOCAL_CLASSIFICATION_MODEL: Feature = Feature {
    name: "kActorLoginLocalClassificationModel",
    enabled_by_default: true,
};

/// Enables syncing password permissions.
pub const ACTOR_LOGIN_SYNCS_PASSWORD_PERMISSIONS: Feature = Feature {
    name: "kActorLoginSyncsPasswordPermissions",
    enabled_by_default: true,
};

pub const APPLY_CLIENTSIDE_MODEL_PREDICTIONS_FOR_PASSWORD_TYPES: Feature = Feature {
    name: "kApplyClientsideModelPredictionsForPasswordTypes",
    enabled_by_default: false,
};

pub const AUTOFILL_PERSONALIZATION_AND_TRUST_PASSWORD_SURVEY: Feature = Feature {
    name: "kAutofillPersonalizationAndTrustPasswordSurvey",
    enabled_by_default: false,
};

pub const BIOMETRIC_TOUCH_TO_FILL: Feature = Feature {
    name: "kBiometricTouchToFill",
    enabled_by_default: false,
};

/// Delete undecryptable passwords from the login database. Disabled on Linux.
pub const CLEAR_UNDECRYPTABLE_PASSWORDS: Feature = Feature {
    name: "kClearUndecryptablePasswords",
    enabled_by_default: false,
};

/// The feature is registered as `ClearUndecryptablePasswordsInSync`.
pub const CLEAR_UNDECRYPTABLE_PASSWORDS_ON_SYNC: Feature = Feature {
    name: "ClearUndecryptablePasswordsInSync",
    enabled_by_default: true,
};

/// Enables the Unified UI for the Password Manager.
pub const CREDENTIAL_MANAGEMENT_UNIFIED_UI: Feature = Feature {
    name: "kCredentialManagementUnifiedUi",
    enabled_by_default: true,
};

/// Destroys a `PasswordStore` together with its profile.
pub const DESTROY_PASSWORD_STORE_ON_PROFILE_SHUTDOWN: Feature = Feature {
    name: "kDestroyPasswordStoreOnProfileShutdown",
    enabled_by_default: false,
};

/// Killswitch for the device reauth refactor.
pub const DEVICE_REAUTH_REFACTOR: Feature = Feature {
    name: "kDeviceReauthRefactor",
    enabled_by_default: true,
};

/// Enables Phase 2 of the Mojo JavaScript API migration.
pub const ENABLE_PASSWORD_MANAGER_MOJO_API_PHASE2: Feature = Feature {
    name: "kEnablePasswordManagerMojoApiPhase2",
    enabled_by_default: true,
};

/// Enables the Desktop Passkey unlock promo card UI flow.
pub const PASSKEY_UNLOCK_PROMO: Feature = Feature {
    name: "kPasskeyUnlockPromo",
    enabled_by_default: false,
};

/// Enables the Desktop Trusted Vault unlock UI flow.
pub const TRUSTED_VAULT_DESKTOP_UNLOCK: Feature = Feature {
    name: "kTrustedVaultDesktopUnlock",
    enabled_by_default: false,
};

/// Fetches the change password URL if the credential has been leaked.
pub const FETCH_CHANGE_PASSWORD_URL_FOR_PASSWORD_CHANGE: Feature = Feature {
    name: "kFetchChangePasswordUrlForPasswordChange",
    enabled_by_default: true,
};

/// The feature is registered as `fill-on-account-select`.
pub const FILL_ON_ACCOUNT_SELECT: Feature = Feature {
    name: "fill-on-account-select",
    enabled_by_default: false,
};

/// Marks all submitted credentials as leaked.
pub const MARK_ALL_CREDENTIALS_AS_LEAKED: Feature = Feature {
    name: "kMarkAllCredentialsAsLeaked",
    enabled_by_default: false,
};

/// Killswitch for blocking cert error exceptions.
pub const PASSWORD_BLOCK_CERT_ERROR_EXCEPTIONS: Feature = Feature {
    name: "kPasswordBlockCertErrorExceptions",
    enabled_by_default: true,
};

/// Killswitch for blocking filling on pages with insecure content.
pub const PASSWORD_BLOCK_INSECURE_CONTENT: Feature = Feature {
    name: "kPasswordBlockInsecureContent",
    enabled_by_default: true,
};

/// Re-checks `IsFillingEnabled()` before filling passwords.
pub const PASSWORD_CHECK_FILLING_ENABLED_BEFORE_FILL: Feature = Feature {
    name: "kPasswordCheckFillingEnabledBeforeFill",
    enabled_by_default: true,
};

/// Kill switch for the scrollable credential list in the manage bubble.
pub const MANAGE_PASSWORDS_BUBBLE_SCROLLABLE_LIST: Feature = Feature {
    name: "kManagePasswordsBubbleScrollableList",
    enabled_by_default: true,
};

/// Kill switch for suppressing password bubbles in HTML fullscreen.
pub const PASSWORD_BUBBLE_SUPPRESS_IN_FULLSCREEN: Feature = Feature {
    name: "kPasswordBubbleSuppressInFullscreen",
    enabled_by_default: true,
};

/// Enables a warning banner for compromised credentials in the details card.
pub const PASSWORD_COMPROMISE_WARNING_IN_DETAILS_CARD: Feature = Feature {
    name: "kPasswordCompromiseWarningInDetailsCard",
    enabled_by_default: false,
};

/// Enables the actor PasswordChangeTool.
pub const CHANGE_PASSWORD_TOOL: Feature = Feature {
    name: "kChangePasswordTool",
    enabled_by_default: false,
};

/// Populate the `date_last_filled` timestamp for passwords.
pub const PASSWORD_DATE_LAST_FILLED: Feature = Feature {
    name: "kPasswordDateLastFilled",
    enabled_by_default: true,
};

/// Enables running the clientside form classifier to parse password forms.
pub const PASSWORD_FORM_CLIENTSIDE_CLASSIFIER: Feature = Feature {
    name: "kPasswordFormClientsideClassifier",
    enabled_by_default: true,
};

/// Kill switch for dropping fullscreen and checking pointer lock before
/// showing or accepting password generation popups.
pub const PASSWORD_GENERATION_DROP_FULLSCREEN_AND_CHECK_POINTER_LOCK: Feature = Feature {
    name: "kPasswordGenerationDropFullscreenAndCheckPointerLock",
    enabled_by_default: true,
};

/// Kill switch for ignoring early accepts of password generation popups.
pub const PASSWORD_GENERATION_IGNORE_EARLY_ACCEPTS: Feature = Feature {
    name: "kPasswordGenerationIgnoreEarlyAccepts",
    enabled_by_default: true,
};

/// Enables logging the content of chrome://password-manager-internals to the
/// terminal.
pub const PASSWORD_MANAGER_LOG_TO_TERMINAL: Feature = Feature {
    name: "kPasswordManagerLogToTerminal",
    enabled_by_default: false,
};

/// Enables the `OnDeviceEncryptionMetricsReporter` service.
pub const PASSWORD_MANAGER_ON_DEVICE_ENCRYPTION_METRICS_REPORTER: Feature = Feature {
    name: "kPasswordManagerOnDeviceEncryptionMetricsReporter",
    enabled_by_default: true,
};

/// Killswitch for recording the time-to-unlock metrics.
pub const PASSWORD_MANAGER_ON_DEVICE_ENCRYPTION_TIME_TO_UNLOCK_METRICS: Feature = Feature {
    name: "kPasswordManagerOnDeviceEncryptionTimeToUnlockMetrics",
    enabled_by_default: true,
};

/// Performs additional security checks before adding "Select password".
pub const PASSWORD_MANUAL_FALLBACK_SECURITY_CHECKS: Feature = Feature {
    name: "kPasswordManualFallbackSecurityChecks",
    enabled_by_default: true,
};

/// Doesn't trigger the password manual fallback flow for opaque origins.
pub const PASSWORD_MANUAL_FALLBACK_SKIP_OPAQUE_ORIGINS: Feature = Feature {
    name: "kPasswordManualFallbackSkipOpaqueOrigins",
    enabled_by_default: true,
};

/// The user can resolve actionable errors in context during a save flow.
/// Disabled on Linux.
pub const PASSWORD_SAVE_IN_CONTEXT_ERROR_RESOLUTION: Feature = Feature {
    name: "kPasswordSaveInContextErrorResolution",
    enabled_by_default: false,
};

/// The user can resolve custom passphrase errors in context during a save
/// flow. Only has an effect on desktop.
pub const PASSWORD_SAVE_IN_CONTEXT_PASSPHRASE_ERROR_RESOLUTION: Feature = Feature {
    name: "kPasswordSaveInContextPassphraseErrorResolution",
    enabled_by_default: false,
};

/// Enables resolution of Trusted Vault encryption errors in the sign-in
/// autofill dropdown. Defined for Windows, macOS, Linux and ChromeOS.
pub const PASSWORD_SIGN_IN_IN_CONTEXT_ERROR_RESOLUTION: Feature = Feature {
    name: "kPasswordSignInInContextErrorResolution",
    enabled_by_default: false,
};

/// Kill switch for non-HTTP suggestions in HTTP manual fallback flows.
pub const PREVENT_NON_HTTP_SUGGESTIONS_IN_HTTP_MANUAL_FALLBACK_FLOWS: Feature = Feature {
    name: "kPreventNonHttpSuggestionsInHttpManualFallbackFlows",
    enabled_by_default: true,
};

/// Prevents password manager from showing save/update UI on federated login.
pub const PREVENT_PASSWORD_MANAGER_ON_FEDERATED_LOGIN: Feature = Feature {
    name: "kPreventPasswordManagerOnFederatedLogin",
    enabled_by_default: false,
};

/// Kill switch for requiring browser-side generation acceptance before
/// presaving a generated password.
pub const REQUIRE_ACCEPTED_GENERATION_FOR_PRESAVE: Feature = Feature {
    name: "kRequireAcceptedGenerationForPresave",
    enabled_by_default: true,
};

/// Enables the "Needs access to keychain, restart chrome" bubble. Enabled on
/// macOS only, so disabled on Linux.
pub const RESTART_TO_GAIN_ACCESS_TO_KEYCHAIN: Feature = Feature {
    name: "kRestartToGainAccessToKeychain",
    enabled_by_default: false,
};

/// Shows a tab with the password change after a successful change.
pub const SHOW_TAB_WITH_PASSWORD_CHANGE_ON_SUCCESS: Feature = Feature {
    name: "kShowTabWithPasswordChangeOnSuccess",
    enabled_by_default: false,
};

/// Kill switch: an ongoing biometric authentication is not cancelled when the
/// incoming fill data is unchanged.
pub const SKIP_BIOMETRIC_REAUTH_CANCEL_ON_UNCHANGED_FILL_DATA: Feature = Feature {
    name: "kSkipBiometricReauthCancelOnUnchangedFillData",
    enabled_by_default: true,
};

/// Displays at least the decryptable and never saved logins. Enabled on
/// Windows only, so disabled on Linux.
pub const SKIP_UNDECRYPTABLE_PASSWORDS: Feature = Feature {
    name: "kSkipUndecryptablePasswords",
    enabled_by_default: false,
};

/// Controls rollout of storing `PasswordString` values encrypted in memory.
pub const USE_PROCESS_BOUND_PASSWORD_STRING: Feature = Feature {
    name: "kUseProcessBoundPasswordString",
    enabled_by_default: false,
};

/// CSV password imports are parsed by the Rust parser instead of the C++ one.
pub const USE_RUST_CSV_PASSWORD_PARSER: Feature = Feature {
    name: "kUseRustCsvPasswordParser",
    enabled_by_default: false,
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn linux_defaults() {
        let features = FeatureList::default();
        assert!(features.is_enabled(&ACTOR_LOGIN));
        assert!(!features.is_enabled(&CLEAR_UNDECRYPTABLE_PASSWORDS));
        assert!(features.is_enabled(&CLEAR_UNDECRYPTABLE_PASSWORDS_ON_SYNC));
        assert!(!features.is_enabled(&SKIP_UNDECRYPTABLE_PASSWORDS));
        assert!(!features.is_enabled(&USE_PROCESS_BOUND_PASSWORD_STRING));
        assert!(!features.is_enabled(&RESTART_TO_GAIN_ACCESS_TO_KEYCHAIN));
    }

    #[test]
    fn feature_names_are_registered_names() {
        assert_eq!(
            CLEAR_UNDECRYPTABLE_PASSWORDS_ON_SYNC.name,
            "ClearUndecryptablePasswordsInSync"
        );
        assert_eq!(FILL_ON_ACCOUNT_SELECT.name, "fill-on-account-select");
    }
}
