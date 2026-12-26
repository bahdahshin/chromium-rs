// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/autofill_switches.h` and `.cc`:
//! the names of the command line switches of Autofill.

/// Sets the API key that is used when calling the Autofill API, instead of
/// Chrome's baked key.
pub const AUTOFILL_API_KEY: &str = "autofill-api-key";

/// Directory with an `index.json` file and the custom form control scripts it
/// references.
pub const AUTOFILL_CUSTOM_FORM_CONTROL_SCRIPTS_DIR: &str =
    "autofill-custom-form-control-scripts-dir";

/// Overrides the default autofill server URL with "scheme://host[:port]/prefix/".
pub const AUTOFILL_SERVER_URL: &str = "autofill-server-url";

/// The number of days after which to reset the registry of autofill events for
/// which an upload has been sent.
pub const AUTOFILL_UPLOAD_THROTTLING_PERIOD_IN_DAYS: &str =
    "autofill-upload-throttling-period-in-days";

/// Automatically grants permission prompts for email verification for testing.
pub const AUTO_GRANT_EMAIL_VERIFICATION_PERMISSION_FOR_TESTING: &str =
    "auto-grant-email-verification-permission-for-testing";

/// Ignores autocomplete="off" for Autofill data (profiles and credit cards).
pub const IGNORE_AUTOCOMPLETE_OFF_FOR_AUTOFILL: &str = "ignore-autocomplete-off-autofill";

/// Annotates forms with Autofill field type predictions.
pub const SHOW_AUTOFILL_TYPE_PREDICTIONS: &str = "show-autofill-type-predictions";

/// Annotates forms and fields with Autofill signatures.
pub const SHOW_AUTOFILL_SIGNATURES: &str = "show-autofill-signatures";

/// Uses the sandbox Online Wallet service URL (for developer testing).
pub const WALLET_SERVICE_USE_SANDBOX: &str = "wallet-service-use-sandbox";
