// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Payments feature flags, from `components/payments/core/features.h` and
//! `features.cc`.
//!
//! The defaults are those of Linux and ChromeOS. Where the C++ default differs
//! between those two, there is one constant for each (`*_CHROMEOS` and
//! `*_LINUX`). Where it differs only for Android or Windows, the Linux and
//! ChromeOS default is used.
//!
//! The C++ `base::FeatureList` is global. Here the state is read from a
//! [`FeatureList`] that is passed in.

use chromium_base::feature::{EnumFeatureParam, Feature, FeatureParam};

/// C++ `CredentialDiscoveryMode`: where Secure Payment Confirmation looks for
/// credentials.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialDiscoveryMode {
    /// Query only the local profile database.
    UserDatabaseOnly = 0,
    /// Query both the OS credential store and the local profile database in
    /// parallel. The OS credential store results take precedence if available.
    Hybrid = 1,
    /// Query only the OS credential store.
    OsOnly = 2,
}

/// C++ `CredentialDiscoveryModeToString`.
pub const fn credential_discovery_mode_to_string(mode: CredentialDiscoveryMode) -> &'static str {
    match mode {
        CredentialDiscoveryMode::UserDatabaseOnly => "database-only",
        CredentialDiscoveryMode::Hybrid => "hybrid",
        CredentialDiscoveryMode::OsOnly => "os-only",
    }
}

/// Master toggle for all experimental features that will ship in the next
/// release.
pub const WEB_PAYMENTS_EXPERIMENTAL_FEATURES: Feature = Feature {
    name: "WebPaymentsExperimentalFeatures",
    enabled_by_default: false,
};

/// Used to control whether the Payment Sheet can be skipped for Payment
/// Requests with a single URL based payment app and no other info requested.
pub const WEB_PAYMENTS_SINGLE_APP_UI_SKIP: Feature = Feature {
    name: "WebPaymentsSingleAppUiSkip",
    enabled_by_default: true,
};

/// Used to control whether the invoking TWA can handle payments for app store
/// payment method identifiers. The default on ChromeOS is enabled.
pub const APP_STORE_BILLING_CHROMEOS: Feature = Feature {
    name: "AppStoreBilling",
    enabled_by_default: true,
};

/// `kAppStoreBilling` on Linux, where it is disabled by default.
pub const APP_STORE_BILLING_LINUX: Feature = Feature {
    name: "AppStoreBilling",
    enabled_by_default: false,
};

/// Used to control whether to remove the restriction that TWA has to be
/// installed from specific app stores.
pub const APP_STORE_BILLING_DEBUG: Feature = Feature {
    name: "AppStoreBillingDebug",
    enabled_by_default: false,
};

/// Used to control whether allow crawling just-in-time installable payment app.
pub const WEB_PAYMENTS_JUST_IN_TIME_PAYMENT_APP: Feature = Feature {
    name: "WebPaymentsJustInTimePaymentApp",
    enabled_by_default: true,
};

/// Used to test icon refetch for JIT installed apps with missing icons.
pub const ALLOW_JIT_INSTALLATION_WHEN_APP_ICON_IS_MISSING: Feature = Feature {
    name: "AllowJITInstallationWhenAppIconIsMissing",
    enabled_by_default: false,
};

/// Delays the dimming dialog background when the UI is skipped.
pub const DELAY_NATIVE_PAYMENT_APP_SCRIM_SHOW: Feature = Feature {
    name: "DelayNativePaymentAppScrimShow",
    enabled_by_default: true,
};

/// Used to reject the apps with partial delegation.
pub const ENFORCE_FULL_DELEGATION: Feature = Feature {
    name: "EnforceFullDelegation",
    enabled_by_default: false,
};

/// Controls the approach for discovering available Secure Payment Confirmation
/// credentials.
pub const SECURE_PAYMENT_CONFIRMATION_CREDENTIAL_DISCOVERY_MODE: Feature = Feature {
    name: "SecurePaymentConfirmationCredentialDiscoveryMode",
    enabled_by_default: true,
};

/// The `mode` parameter of the credential discovery feature. The default on
/// Android is OS only, on Windows hybrid, and on Linux and ChromeOS the user
/// database only.
pub const CREDENTIAL_DISCOVERY_MODE_PARAM: EnumFeatureParam<CredentialDiscoveryMode> =
    EnumFeatureParam {
        feature: &SECURE_PAYMENT_CONFIRMATION_CREDENTIAL_DISCOVERY_MODE,
        name: "mode",
        default: CredentialDiscoveryMode::UserDatabaseOnly,
        options: &[
            ("database-only", CredentialDiscoveryMode::UserDatabaseOnly),
            ("hybrid", CredentialDiscoveryMode::Hybrid),
            ("os-only", CredentialDiscoveryMode::OsOnly),
        ],
    };

/// Used to control whether SecurePaymentConfirmation stores newly created
/// credentials in the OS-level credential store (skipping saving to the
/// user-profile database). The default on Android is enabled.
pub const SECURE_PAYMENT_CONFIRMATION_STORE_CREDENTIALS_IN_OS: Feature = Feature {
    name: "SecurePaymentConfirmationStoreCredentialsInOS",
    enabled_by_default: false,
};

/// Used to control whether Payment Request/Handler dialogs are rejected if the
/// browser window is too small to contain them.
pub const PAYMENT_REQUEST_REJECT_TOO_SMALL_WINDOWS: Feature = Feature {
    name: "PaymentRequestRejectTooSmallWindows",
    enabled_by_default: false,
};

/// Used to control whether Payment Handler dialog includes an initiator during
/// the URL load.
pub const PAYMENT_HANDLER_DIALOG_USE_INITIATOR_IN_URL_LOAD: Feature = Feature {
    name: "PaymentHandlerDialogUseInitiatorInUrlLoad",
    enabled_by_default: true,
};

/// Used to control whether the Payment Handler dialog uses the invoking frame's
/// security origin (instead of the top-level `WebContents` URL) as
/// `initiator_origin` during the URL load.
pub const PAYMENT_HANDLER_DIALOG_USE_FRAME_ORIGIN_AS_INITIATOR: Feature = Feature {
    name: "PaymentHandlerDialogUseFrameOriginAsInitiator",
    enabled_by_default: true,
};

/// Used to control whether to support HTML head <meta name="theme-color"> in
/// Payment Handler dialog headers.
pub const PAYMENT_HANDLER_HTML_HEAD_THEME_COLOR: Feature = Feature {
    name: "PaymentHandlerHtmlHeadThemeColor",
    enabled_by_default: true,
};

/// Used to control whether Payment Handler dialog requires user interaction
/// before resolving a success payment response.
pub const PAYMENT_REQUEST_MANDATORY_PAYMENT_APP_UI: Feature = Feature {
    name: "PaymentRequestMandatoryPaymentAppUi",
    enabled_by_default: true,
};

/// Used to control whether camera access with interactive permission prompt
/// and indicator is allowed in Payment Handler windows.
pub const PAYMENT_HANDLER_CAMERA_ACCESS_UX: Feature = Feature {
    name: "PaymentHandlerCameraAccessUx",
    enabled_by_default: true,
};

/// Used to control whether the top-level page of a Payment Handler window can
/// resize the window at runtime through window.resizeTo(). The arguments are
/// interpreted as the size of the payment handler web contents.
pub const PAYMENT_HANDLER_DYNAMIC_CUSTOM_SIZE: Feature = Feature {
    name: "PaymentHandlerDynamicCustomSize",
    enabled_by_default: false,
};

/// Used to control whether 3D-Secure telemetry is collected.
pub const THREE_D_SECURE_TELEMETRY: Feature = Feature {
    name: "ThreeDSecureTelemetry",
    enabled_by_default: true,
};

/// Used to control whether 3D-Secure telemetry is collected on iOS.
pub const THREE_D_SECURE_TELEMETRY_FOR_IOS: Feature = Feature {
    name: "ThreeDSecureTelemetryForIos",
    enabled_by_default: true,
};

/// Used to enforce Local Network Access (LNA) for payment requests by setting
/// the client security state on the resource request.
pub const PAYMENT_REQUEST_ENFORCE_LNA_WITH_CLIENT_SECURITY_STATE: Feature = Feature {
    name: "PaymentRequestEnforceLNAWithClientSecurityState",
    enabled_by_default: true,
};

/// Used to control whether user-initiated browser reloads on non-error
/// documents reset the once-per-navigation activationless PaymentRequest.show()
/// allowance.
pub const PAYMENT_REQUEST_RESET_ACTIVATIONLESS_SHOW_ON_RELOAD: Feature = Feature {
    name: "PaymentRequestResetActivationlessShowOnReload",
    enabled_by_default: true,
};

/// Used to control whether the Page Info icon in Payment Handler dialog headers
/// follows the HTML head <meta name="theme-color">.
pub const PAYMENT_HANDLER_PAGE_INFO_THEME_COLOR: Feature = Feature {
    name: "PaymentHandlerPageInfoThemeColor",
    enabled_by_default: true,
};

/// Used to control whether checkout and order confirmation telemetry is
/// collected on allowlisted merchant navigations.
pub const CHECKOUT_TELEMETRY: Feature = Feature {
    name: "CheckoutTelemetry",
    enabled_by_default: false,
};

/// Regex used to match merchant checkout URLs when collecting checkout
/// telemetry.
pub const CHECKOUT_TELEMETRY_CHECKOUT_URL_REGEX: FeatureParam<&'static str> = FeatureParam {
    feature: &CHECKOUT_TELEMETRY,
    name: "checkout_url_regex",
    default: concat!(
        "/checkout(?:[/?#]|$)",
        "|/checkouts(?:[/?#]|$)",
        "|/payment(?:[/?#]|$)",
        "|/shipping(?:[/?#]|$)",
        "|/place-order(?:[/?#]|$)"
    ),
};

/// Regex used to match order confirmation URLs when collecting checkout
/// telemetry.
pub const CHECKOUT_TELEMETRY_ORDER_CONFIRMATION_URL_REGEX: FeatureParam<&'static str> =
    FeatureParam {
        feature: &CHECKOUT_TELEMETRY,
        name: "order_confirmation_url_regex",
        default: concat!(
            "/order-confirmation(?:[/?#]|$)",
            "|/order/success(?:[/?#]|$)",
            "|/thank-you(?:[/?#]|$)",
            "|/thankyou(?:[/?#]|$)",
            "|/order-placed(?:[/?#]|$)",
            "|/receipt(?:[/?#]|$)"
        ),
    };

/// Regex used to match merchant page titles when collecting checkout telemetry.
pub const CHECKOUT_TELEMETRY_CHECKOUT_TITLE_REGEX: FeatureParam<&'static str> = FeatureParam {
    feature: &CHECKOUT_TELEMETRY,
    name: "checkout_title_regex",
    default: concat!(
        r"\bcheckout\b",
        r"|\bcheckouts\b",
        r"|\bpayment\b",
        r"|\bshipping\b",
        r"|\bplace[- ]order\b"
    ),
};

/// Regex used to match order confirmation page titles when collecting checkout
/// telemetry.
pub const CHECKOUT_TELEMETRY_ORDER_CONFIRMATION_TITLE_REGEX: FeatureParam<&'static str> =
    FeatureParam {
        feature: &CHECKOUT_TELEMETRY,
        name: "order_confirmation_title_regex",
        default: concat!(
            r"\border[- ]confirmation\b",
            r"|\border[/ ]success\b",
            r"|\bthank[- ]you\b",
            r"|\bthankyou\b",
            r"|\border[- ]placed\b",
            r"|\breceipt\b"
        ),
    };

/// Killswitch for rejecting PaymentRequest from opaque origins (e.g. sandboxed
/// pages or iframes without allow-same-origin).
pub const PAYMENT_REQUEST_REJECT_OPAQUE_ORIGINS: Feature = Feature {
    name: "PaymentRequestRejectOpaqueOrigins",
    enabled_by_default: true,
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn credential_discovery_mode_strings() {
        assert_eq!(
            "database-only",
            credential_discovery_mode_to_string(CredentialDiscoveryMode::UserDatabaseOnly)
        );
        assert_eq!(
            "hybrid",
            credential_discovery_mode_to_string(CredentialDiscoveryMode::Hybrid)
        );
        assert_eq!(
            "os-only",
            credential_discovery_mode_to_string(CredentialDiscoveryMode::OsOnly)
        );
    }

    #[test]
    fn credential_discovery_mode_param_defaults_and_options() {
        let mut features = FeatureList::default();
        assert_eq!(
            CredentialDiscoveryMode::UserDatabaseOnly,
            CREDENTIAL_DISCOVERY_MODE_PARAM.get(&features)
        );
        features.set_param(
            &SECURE_PAYMENT_CONFIRMATION_CREDENTIAL_DISCOVERY_MODE,
            "mode",
            "hybrid",
        );
        assert_eq!(
            CredentialDiscoveryMode::Hybrid,
            CREDENTIAL_DISCOVERY_MODE_PARAM.get(&features)
        );
        features.set_param(
            &SECURE_PAYMENT_CONFIRMATION_CREDENTIAL_DISCOVERY_MODE,
            "mode",
            "unknown",
        );
        assert_eq!(
            CredentialDiscoveryMode::UserDatabaseOnly,
            CREDENTIAL_DISCOVERY_MODE_PARAM.get(&features)
        );
    }

    #[test]
    fn checkout_telemetry_regexes_default() {
        let features = FeatureList::default();
        assert!(CHECKOUT_TELEMETRY_CHECKOUT_URL_REGEX
            .get_string(&features)
            .starts_with("/checkout(?:[/?#]|$)|/checkouts"));
        assert!(CHECKOUT_TELEMETRY_ORDER_CONFIRMATION_TITLE_REGEX
            .get_string(&features)
            .ends_with(r"|\breceipt\b"));
    }

    #[test]
    fn default_states() {
        let features = FeatureList::default();
        assert!(!features.is_enabled(&WEB_PAYMENTS_EXPERIMENTAL_FEATURES));
        assert!(features.is_enabled(&WEB_PAYMENTS_SINGLE_APP_UI_SKIP));
        assert!(features.is_enabled(&APP_STORE_BILLING_CHROMEOS));
        assert!(!features.is_enabled(&APP_STORE_BILLING_LINUX));
        assert!(!features.is_enabled(&CHECKOUT_TELEMETRY));
        assert!(features.is_enabled(&PAYMENT_REQUEST_REJECT_OPAQUE_ORIGINS));
    }
}
