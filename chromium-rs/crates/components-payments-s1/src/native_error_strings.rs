// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The error messages of the payments code, from
//! `components/payments/core/native_error_strings.cc`. Placeholders are `$1` to `$9`
//! and are filled in with `base::ReplaceStringPlaceholders`.

// The messages keep the order and text of the C++ file. Each constant has the C++ name in Rust style.

/// C++ `kCannotAbortWithoutInit`.
pub const CANNOT_ABORT_WITHOUT_INIT: &str = "Attempted abort without initialization.";
/// C++ `kCannotAbortWithoutShow`.
pub const CANNOT_ABORT_WITHOUT_SHOW: &str = "Attempted abort without show.";
/// C++ `kCannotCallCanMakePaymentWithoutInit`.
pub const CANNOT_CALL_CAN_MAKE_PAYMENT_WITHOUT_INIT: &str =
    "Attempted canMakePayment without initialization.";
/// C++ `kCannotCallHasEnrolledInstrumentWithoutInit`.
pub const CANNOT_CALL_HAS_ENROLLED_INSTRUMENT_WITHOUT_INIT: &str =
    "Attempted hasEnrolledInstrument without initialization.";
/// C++ `kCannotCompleteWithoutInit`.
pub const CANNOT_COMPLETE_WITHOUT_INIT: &str = "Attempted complete without initialization.";
/// C++ `kCannotCompleteWithoutShow`.
pub const CANNOT_COMPLETE_WITHOUT_SHOW: &str = "Attempted complete without show.";
/// C++ `kCannotResolveServiceWorkerScope`.
pub const CANNOT_RESOLVE_SERVICE_WORKER_SCOPE: &str =
    "Cannot resolve the \"serviceworker\".\"scope\" $1 in web app manifest $2.";
/// C++ `kCannotResolveServiceWorkerUrl`.
pub const CANNOT_RESOLVE_SERVICE_WORKER_URL: &str =
    "Cannot resolve the \"serviceworker\".\"src\" $1 in web app manifest $2.";
/// C++ `kCannotRetryWithoutInit`.
pub const CANNOT_RETRY_WITHOUT_INIT: &str = "Attempted retry without initialization.";
/// C++ `kCannotRetryWithoutShow`.
pub const CANNOT_RETRY_WITHOUT_SHOW: &str = "Attempted retry without show.";
/// C++ `kCrossOriginPaymentMethodManifestNotAllowed`.
pub const CROSS_ORIGIN_PAYMENT_METHOD_MANIFEST_NOT_ALLOWED: &str =
    "Cross-origin payment method manifest \"$1\" not allowed for the payment method \"$2\".";
/// C++ `kCrossOriginServiceWorkerScopeNotAllowed`.
pub const CROSS_ORIGIN_SERVICE_WORKER_SCOPE_NOT_ALLOWED: &str =
    "Cross-origin \"serviceworker\".\"scope\" $1 not allowed in web app manifest $2.";
/// C++ `kCrossOriginServiceWorkerUrlNotAllowed`.
pub const CROSS_ORIGIN_SERVICE_WORKER_URL_NOT_ALLOWED: &str =
    "Cross-origin \"serviceworker\".\"src\" $1 not allowed in web app manifest $2.";
/// C++ `kCrossOriginWebAppManifestNotAllowed`.
pub const CROSS_ORIGIN_WEB_APP_MANIFEST_NOT_ALLOWED: &str =
    "Cross-origin default application $1 not allowed in payment method manifest $2.";
/// C++ `kDetailedInvalidSslCertificateMessageFormat`.
pub const DETAILED_INVALID_SSL_CERTIFICATE_MESSAGE_FORMAT: &str =
    "SSL certificate is not valid. Security level: $.";
/// C++ `kHttpStatusCodeNotAllowed`.
pub const HTTP_STATUS_CODE_NOT_ALLOWED: &str =
    "HTTP status code $1 \"$2\" not allowed for payment method manifest \"$3\".";
/// C++ `kInstallingMultipleDefaultAppsNotSupported`.
pub const INSTALLING_MULTIPLE_DEFAULT_APPS_NOT_SUPPORTED: &str =
    "Installing multiple payment handlers from a single payment method manifest is not supported.";
/// C++ `kInvalidInitiatorFrame`.
pub const INVALID_INITIATOR_FRAME: &str = "Cannot initialize PaymentRequest in an invalid frame.";
/// C++ `kInvalidManifestUrl`.
pub const INVALID_MANIFEST_URL: &str =
    "\"$1\" is not a valid payment manifest URL with HTTPS scheme (or HTTP scheme for localhost).";
/// C++ `kInvalidServiceWorkerScope`.
pub const INVALID_SERVICE_WORKER_SCOPE: &str =
    "\"serviceworker\".\"scope\" must be a non-empty UTF8 string.";
/// C++ `kInvalidServiceWorkerUrl`.
pub const INVALID_SERVICE_WORKER_URL: &str =
    "\"serviceworker\".\"src\" must be a non-empty UTF8 string.";
/// C++ `kInvalidSslCertificate`.
pub const INVALID_SSL_CERTIFICATE: &str = "SSL certificate is not valid.";
/// C++ `kInvalidWebAppIcon`.
pub const INVALID_WEB_APP_ICON: &str =
    "Failed to download or decode a non-empty icon for payment app with \"$1\" manifest.";
/// C++ `kMultiplePaymentMethodsNotSupportedFormat`.
pub const MULTIPLE_PAYMENT_METHODS_NOT_SUPPORTED_FORMAT: &str =
    "The payment methods $ are not supported.";
/// C++ `kNoResponseToPaymentEvent`.
pub const NO_RESPONSE_TO_PAYMENT_EVENT: &str =
    "Payment handler did not respond to \"paymentrequest\" event.";
/// C++ `kNotInitialized`.
pub const NOT_INITIALIZED: &str = "Not initialized.";
/// C++ `kNotShown`.
pub const NOT_SHOWN: &str = "Not shown.";
/// C++ `kPaymentManifestCrossSiteRedirectNotAllowed`.
pub const PAYMENT_MANIFEST_CROSS_SITE_REDIRECT_NOT_ALLOWED: &str =
    "Cross-site redirect from \"$1\" to \"$2\" not allowed for payment manifests.";
/// C++ `kPaymentManifestDownloadFailed`.
pub const PAYMENT_MANIFEST_DOWNLOAD_FAILED: &str = "Unable to download payment manifest \"$1\".";
/// C++ `kPaymentManifestDownloadFailedWithNetworkError`.
pub const PAYMENT_MANIFEST_DOWNLOAD_FAILED_WITH_NETWORK_ERROR: &str =
    "Unable to download payment manifest \"$1\". $2 ($3)";
/// C++ `kPaymentManifestDownloadFailedWithHttpStatusCode`.
pub const PAYMENT_MANIFEST_DOWNLOAD_FAILED_WITH_HTTP_STATUS_CODE: &str =
    "Unable to download payment manifest \"$1\". HTTP $2 $3.";
/// C++ `kPaymentManifestCSPDenied`.
pub const PAYMENT_MANIFEST_CSPDENIED: &str =
    "Content Security Policy denied the download of payment manifest \"$1\".";
/// C++ `kPaymentDetailsNotObject`.
pub const PAYMENT_DETAILS_NOT_OBJECT: &str =
    "Payment app returned invalid response. \"details\" field is not a dictionary.";
/// C++ `kPaymentDetailsStringifyError`.
pub const PAYMENT_DETAILS_STRINGIFY_ERROR: &str =
    "Payment app returned invalid response. Unable to JSON-serialize \"details\".";
/// C++ `kPaymentEventBrowserError`.
pub const PAYMENT_EVENT_BROWSER_ERROR: &str =
    "Browser encountered an error when firing the \"paymentrequest\" event in the payment handler.";
/// C++ `kPaymentEventInternalError`.
pub const PAYMENT_EVENT_INTERNAL_ERROR: &str =
    "Payment handler encountered an internal error when handling the \"paymentrequest\" event.";
/// C++ `kPaymentEventRejected`.
pub const PAYMENT_EVENT_REJECTED: &str = "Payment handler rejected the promise passed into PaymentRequestEvent.respondWith(). This is how payment handlers close their own window programmatically.";
/// C++ `kReachedMaximumNumberOfRedirects`.
pub const REACHED_MAXIMUM_NUMBER_OF_REDIRECTS: &str =
    "Unable to download the payment manifest because reached the maximum number of redirects.";
/// C++ `kPaymentEventServiceWorkerError`.
pub const PAYMENT_EVENT_SERVICE_WORKER_ERROR: &str = "Payment handler failed to provide a response because either the \"paymentrequest\" event took too long or the service worker stopped for some reason or was killed before the request finished.";
/// C++ `kPaymentEventTimeout`.
pub const PAYMENT_EVENT_TIMEOUT: &str = "The \"paymentrequest\" event timed out after 5 minutes.";
/// C++ `kPaymentHandlerInsecureNavigation`.
pub const PAYMENT_HANDLER_INSECURE_NAVIGATION: &str = "The payment handler navigated to a page with insecure context, invalid certificate state, or malicious content.";
/// C++ `kPaymentHandlerInstallFailed`.
pub const PAYMENT_HANDLER_INSTALL_FAILED: &str = "Failed to install the payment handler.";
/// C++ `kPaymentHandlerInstallFailedForMethod`.
pub const PAYMENT_HANDLER_INSTALL_FAILED_FOR_METHOD: &str =
    "Failed to install the payment handler for \"$1\".";
/// C++ `kPaymentHandlerActivityDied`.
pub const PAYMENT_HANDLER_ACTIVITY_DIED: &str =
    "The payment handler is closed because the Android activity is destroyed.";
/// C++ `kPaymentHandlerFailToLoadMainFrame`.
pub const PAYMENT_HANDLER_FAIL_TO_LOAD_MAIN_FRAME: &str =
    "The payment handler fails to load the page.";
/// C++ `kSinglePaymentMethodNotSupportedFormat`.
pub const SINGLE_PAYMENT_METHOD_NOT_SUPPORTED_FORMAT: &str =
    "The payment method $ is not supported.";
/// C++ `kCanMakePaymentEventRejected`.
pub const CAN_MAKE_PAYMENT_EVENT_REJECTED: &str =
    "Payment handler rejected the promise passed into CanMakePaymentEvent.respondWith().";
/// C++ `kCanMakePaymentEventTimeout`.
pub const CAN_MAKE_PAYMENT_EVENT_TIMEOUT: &str = "The \"canmakepayment\" event timed out.";
/// C++ `kCanMakePaymentEventNoResponse`.
pub const CAN_MAKE_PAYMENT_EVENT_NO_RESPONSE: &str =
    "Payment handler did not respond to \"canmakepayment\" event.";
/// C++ `kCanMakePaymentEventBooleanConversionError`.
pub const CAN_MAKE_PAYMENT_EVENT_BOOLEAN_CONVERSION_ERROR: &str =
    "Unable to convert the value of \"canmakepayment\" response to a boolean.";
/// C++ `kCanMakePaymentEventBrowserError`.
pub const CAN_MAKE_PAYMENT_EVENT_BROWSER_ERROR: &str =
    "Browser encountered an error when firing the \"canmakepayment\" event in the payment handler.";
/// C++ `kCanMakePaymentEventInternalError`.
pub const CAN_MAKE_PAYMENT_EVENT_INTERNAL_ERROR: &str = "Payment handler encountered an error (e.g., threw a JavaScript exception) while responding to \"canmakepayment\" event.";
/// C++ `kCanMakePaymentEventNoUrlBasedPaymentMethods`.
pub const CAN_MAKE_PAYMENT_EVENT_NO_URL_BASED_PAYMENT_METHODS: &str = "Browser did not fire \"canmakepayment\" event because the payment handler does not support any URL-based payment methods.";
/// C++ `kCanMakePaymentEventNotInstalled`.
pub const CAN_MAKE_PAYMENT_EVENT_NOT_INSTALLED: &str = "Browser did not fire \"canmakepayment\" event because the payment handler is not yet installed. It will be installed on demand when the user selects it.";
/// C++ `kCanMakePaymentEventNoExplicitlyVerifiedMethods`.
pub const CAN_MAKE_PAYMENT_EVENT_NO_EXPLICITLY_VERIFIED_METHODS: &str = "Browser did not fire \"canmakepayment\" event because the payment handler does not support any explicitly verified payment methods.";
/// C++ `kGenericPaymentMethodNotSupportedMessage`.
pub const GENERIC_PAYMENT_METHOD_NOT_SUPPORTED_MESSAGE: &str = "Payment method not supported.";
/// C++ `kNoLinkHeader`.
pub const NO_LINK_HEADER: &str =
    "No \"Link: rel=payment-method-manifest\" HTTP header found at \"$1\".";
/// C++ `kNoContentInPaymentManifest`.
pub const NO_CONTENT_IN_PAYMENT_MANIFEST: &str = "No content found in payment manifest \"$1\".";
/// C++ `kUnableToInvokeAndroidPaymentApps`.
pub const UNABLE_TO_INVOKE_ANDROID_PAYMENT_APPS: &str = "Unable to invoke Android apps.";
/// C++ `kUserClosedPaymentApp`.
pub const USER_CLOSED_PAYMENT_APP: &str = "User closed the payment app.";
/// C++ `kMoreThanOneService`.
pub const MORE_THAN_ONE_SERVICE: &str =
    "Found more than one IS_READY_TO_PAY service, but at most one service is supported.";
/// C++ `kCredentialIdsRequired`.
pub const CREDENTIAL_IDS_REQUIRED: &str = "The \"secure-payment-confirmation\" method requires a non-empty \"credentialIds\" array of non-empty arrays.";
/// C++ `kTimeoutTooLong`.
pub const TIMEOUT_TOO_LONG: &str =
    "The \"secure-payment-confirmation\" method requires at most 1 hour \"timeout\" field.";
/// C++ `kChallengeRequired`.
pub const CHALLENGE_REQUIRED: &str =
    "The \"secure-payment-confirmation\" method requires a non-empty \"challenge\" field.";
/// C++ `kInstrumentRequired`.
pub const INSTRUMENT_REQUIRED: &str =
    "The \"secure-payment-confirmation\" method requires a \"instrument\" field.";
/// C++ `kInstrumentDisplayNameRequired`.
pub const INSTRUMENT_DISPLAY_NAME_REQUIRED: &str = "The \"secure-payment-confirmation\" method requires a non-empty \"instrument.displayName\" field.";
/// C++ `kValidInstrumentIconRequired`.
pub const VALID_INSTRUMENT_ICON_REQUIRED: &str = "The \"secure-payment-confirmation\" method requires a valid URL in the \"instrument.icon\" field.";
/// C++ `kInvalidIcon`.
pub const INVALID_ICON: &str = "The \"instrument.icon\" either could not be downloaded or decoded.";
/// C++ `kNonUtf8InstrumentDetailsString`.
pub const NON_UTF8_INSTRUMENT_DETAILS_STRING: &str = "The \"secure-payment-confirmation\" method requires the \"instrument.details\" field to be UTF8.";
/// C++ `kEmptyInstrumentDetailsString`.
pub const EMPTY_INSTRUMENT_DETAILS_STRING: &str = "The \"secure-payment-confirmation\" method requires the \"instrument.details\" field, if present, to be non-empty.";
/// C++ `kTooLongInstrumentDetailsString`.
pub const TOO_LONG_INSTRUMENT_DETAILS_STRING: &str = "The \"secure-payment-confirmation\" method requires the \"instrument.details\" field to be at most 4096 characters long.";
/// C++ `kRpIdRequired`.
pub const RP_ID_REQUIRED: &str =
    "The \"secure-payment-confirmation\" method requires a valid domain in the \"rpId\" field.";
/// C++ `kPayeeOriginOrPayeeNameRequired`.
pub const PAYEE_ORIGIN_OR_PAYEE_NAME_REQUIRED: &str = "The \"secure-payment-confirmation\" method requires a non-empty \"payeeOrigin\" or \"payeeName\" field.";
/// C++ `kPayeeOriginMustBeHttps`.
pub const PAYEE_ORIGIN_MUST_BE_HTTPS: &str = "The \"secure-payment-confirmation\" method requires that the \"payeeOrigin\" field must be https.";
/// C++ `kNonNullPaymentEntityLogoRequired`.
pub const NON_NULL_PAYMENT_ENTITY_LOGO_REQUIRED: &str = "The \"secure-payment-confirmation\" method requires that each entry in \"paymentEntitiesLogos\" is non-null.";
/// C++ `kValidLogoUrlRequired`.
pub const VALID_LOGO_URL_REQUIRED: &str = "The \"secure-payment-confirmation\" method requires that each entry in \"paymentEntitiesLogos\" has a valid URL in the \"url\" field.";
/// C++ `kValidLogoUrlSchemeRequired`.
pub const VALID_LOGO_URL_SCHEME_REQUIRED: &str = "The \"secure-payment-confirmation\" method requires that each entry in \"paymentEntitiesLogos\" has a URL whose scheme is one of \"https\", \"http\", or \"data\" in the \"url\" field.";
/// C++ `kLogoLabelRequired`.
pub const LOGO_LABEL_REQUIRED: &str = "The \"secure-payment-confirmation\" method requires that each entry in \"paymentEntitiesLogos\" has a non-empty \"label\" field.";
/// C++ `kSpcDisabledMustBeNull`.
pub const SPC_DISABLED_MUST_BE_NULL: &str =
    "If the SPC feature is disabled, secure_payment_confirmation must be null";
/// C++ `kSpcMustBeOnlyPaymentMethod`.
pub const SPC_MUST_BE_ONLY_PAYMENT_METHOD: &str =
    "If present, \"secure-payment-confirmation\" must be the only payment method";
/// C++ `kSpcUnsupportedOptions`.
pub const SPC_UNSUPPORTED_OPTIONS: &str = "The \"secure-payment-confirmation\" payment method does not support requestPayerName, requestPayerEmail, requestPayerPhone, or requestShipping";
/// C++ `kSpcEnabledMustNotBeNull`.
pub const SPC_ENABLED_MUST_NOT_BE_NULL: &str =
    "If the SPC feature is enabled, secure_payment_confirmation must not be null";
/// C++ `kInternalError`.
pub const INTERNAL_ERROR: &str =
    "An internal error occurred during validation of SecurePaymentConfirmationRequest.";
/// C++ `kPaymentMethodManifestNotDictionary`.
pub const PAYMENT_METHOD_MANIFEST_NOT_DICTIONARY: &str =
    "Payment method manifest must be a JSON dictionary.";
/// C++ `kWebAppManifestNotDictionary`.
pub const WEB_APP_MANIFEST_NOT_DICTIONARY: &str = "Web app manifest must be a JSON dictionary.";
/// C++ `kManifestMemberNotList`.
pub const MANIFEST_MEMBER_NOT_LIST: &str = "\"$1\" must be a list.";
/// C++ `kManifestMemberTooManyEntries`.
pub const MANIFEST_MEMBER_TOO_MANY_ENTRIES: &str = "\"$1\" must contain at most $2 entries.";
/// C++ `kManifestMemberEntriesNotUtf8`.
pub const MANIFEST_MEMBER_ENTRIES_NOT_UTF8: &str = "Each entry in \"$1\" must be UTF8 string.";
/// C++ `kInvalidDefaultApplicationUrl`.
pub const INVALID_DEFAULT_APPLICATION_URL: &str = "\"$1\" entry in \"$2\" is not a valid URL with HTTPS scheme and is not a valid localhost URL with HTTP scheme.";
/// C++ `kSupportedOriginsNotList`.
pub const SUPPORTED_ORIGINS_NOT_LIST: &str = "\"$1\" must be a list of origins.";
/// C++ `kSupportedOriginEntriesNotUtf8`.
pub const SUPPORTED_ORIGIN_ENTRIES_NOT_UTF8: &str =
    "Each entry in \"$1\" must be UTF8 string that starts with \"$2\" or \"$3\" (for localhost).";
/// C++ `kInvalidSupportedOrigin`.
pub const INVALID_SUPPORTED_ORIGIN: &str = "\"$1\" entry in \"$2\" is not a valid origin with HTTPS scheme and is not a valid localhost origin with HTTP scheme.";
/// C++ `kRelatedApplicationsNotListOfDictionaries`.
pub const RELATED_APPLICATIONS_NOT_LIST_OF_DICTIONARIES: &str =
    "\"$1\" must be a list of dictionaries.";
/// C++ `kRelatedApplicationsTooManyEntries`.
pub const RELATED_APPLICATIONS_TOO_MANY_ENTRIES: &str =
    "\"$1\" must contain at most $2 entries with \"$3\": \"$4\".";
/// C++ `kRelatedApplicationMissingMembers`.
pub const RELATED_APPLICATION_MISSING_MEMBERS: &str =
    "Each \"$1\": \"$2\" entry in \"$3\" must contain \"$4\", \"$5\", and \"$6\".";
/// C++ `kManifestMemberNotNonEmptyAsciiString`.
pub const MANIFEST_MEMBER_NOT_NON_EMPTY_ASCII_STRING: &str =
    "\"$1\" must be a non-empty ASCII string.";
/// C++ `kManifestMemberNotNumberString`.
pub const MANIFEST_MEMBER_NOT_NUMBER_STRING: &str =
    "\"$1\" must be a string convertible into a number.";
/// C++ `kFingerprintsNotNonEmptyList`.
pub const FINGERPRINTS_NOT_NON_EMPTY_LIST: &str =
    "\"$1\" must be a non-empty list of at most $2 items.";
/// C++ `kInvalidFingerprintEntry`.
pub const INVALID_FINGERPRINT_ENTRY: &str = "Each entry in \"$1\" must be a dictionary with \"type\": \"sha256_cert\" and a non-empty ASCII string \"value\".";
/// C++ `kServiceWorkerNotDictionary`.
pub const SERVICE_WORKER_NOT_DICTIONARY: &str =
    "\"$1\" must be a dictionary in your web app manifest.";
/// C++ `kServiceWorkerSrcNotNonEmptyUtf8String`.
pub const SERVICE_WORKER_SRC_NOT_NON_EMPTY_UTF8_STRING: &str =
    "\"$1\".\"$2\" must be a non-empty UTF8 string.";
/// C++ `kSupportedDelegationsNotNonEmptyList`.
pub const SUPPORTED_DELEGATIONS_NOT_NON_EMPTY_LIST: &str =
    "\"$1.$2\" must be a non-empty list of at most $3 entries.";
/// C++ `kDelegationNotPrintableAsciiString`.
pub const DELEGATION_NOT_PRINTABLE_ASCII_STRING: &str =
    "Entries in delegation list must be printable ASCII strings.";
/// C++ `kInvalidDelegationValue`.
pub const INVALID_DELEGATION_VALUE: &str = "\"$1\" is not a valid value in \"$2\" array.";
/// C++ `kPaymentMemberMissingSupportedDelegations`.
pub const PAYMENT_MEMBER_MISSING_SUPPORTED_DELEGATIONS: &str =
    "\"$1\" member must have \"$2\" list";
/// C++ `kPaymentMemberNotDictionary`.
pub const PAYMENT_MEMBER_NOT_DICTIONARY: &str = "\"$1\" member must be a dictionary";
