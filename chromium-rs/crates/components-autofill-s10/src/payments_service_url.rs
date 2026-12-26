// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/payments/payments_service_url.h`
//! and `.cc`: the URLs of the Google Payments endpoints and of the Wallet
//! settings pages.
//!
//! The C++ reads `base::CommandLine::ForCurrentProcess()`. Here the command
//! line is passed in as `command_line`, so the caller decides which one is
//! used.

use chromium_base::command_line::CommandLine;
use components_autofill_s4::autofill_switches::WALLET_SERVICE_USE_SANDBOX;
use url_parse_s1::Url;
use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::bnpl_issuer_id::IssuerId;

// Service URLs used for calls to Google Payments endpoints.
const PROD_PAYMENTS_SERVICE_URL: &str = "https://payments.google.com/";
const SANDBOX_PAYMENTS_SECURE_SERVICE_URL: &str = "https://payments.sandbox.google.com/";

// Origins of execution used by Google Pay's pay.js script
const PROD_GOOGLE_PAY_SCRIPT_ORIGIN: &str = "https://pay.google.com/";
const SANDBOX_GOOGLE_PAY_SCRIPT_ORIGIN: &str = "https://pay.sandbox.google.com/";

// URLs used when opening the Google Wallet settings page from
// chrome://settings/payments.
// LINT.IfChange(WALLET_REMINDER_NOTICE_URLS)
const PROD_WALLET_MANAGE_SETTINGS_URL: &str = "https://wallet.google.com/wallet?\
p=settings&utm_source=chrome&utm_medium=settings&utm_campaign=settings";
const SANDBOX_WALLET_MANAGE_SETTINGS_URL: &str = "https://wallet-web.sandbox.google.com/wallet?\
p=settings&utm_source=chrome&utm_medium=settings&utm_campaign=settings";
// LINT.ThenChange(//chrome/android/java/src/org/chromium/chrome/browser/autofill/settings/AutofillPaymentMethodsConstants.java:WALLET_REMINDER_NOTICE_URLS)

// URLs used when opening the Payment methods management page from
// chrome://settings/payments.
const PROD_PAYMENTS_MANAGE_CARDS_URL: &str = "https://wallet.google.com/wallet?\
p=paymentmethods&utm_source=chrome&utm_medium=settings&utm_campaign=\
paymentmethods";
const SANDBOX_PAYMENTS_MANAGE_CARDS_URL: &str = "https://wallet-web.sandbox.google.com/wallet?\
p=paymentmethods&utm_source=chrome&utm_medium=settings&utm_campaign=\
paymentmethods";

// URLs used when opening the passes page, or specifically the loyalty cards
// page, from chrome://settings/payments.
const PROD_MANAGE_PASSES_URL: &str = "https://wallet.google.com/wallet?\
p=passes&utm_source=chrome&utm_medium=settings&utm_campaign=passes";
const SANDBOX_MANAGE_PASSES_URL: &str = "https://wallet-web.sandbox.google.com/wallet?\
p=passes&utm_source=chrome&utm_medium=settings&utm_campaign=passes";
const MANAGE_LOYALTY_CARDS_URL: &str = "https://wallet.google.com/wallet?\
p=passes&utm_source=chrome&utm_medium=settings&utm_campaign=loyalty";

// LINT.IfChange
const VIRTUAL_CARD_ENROLLMENT_SUPPORT_URL: &str =
    "https://support.google.com/googlepay/answer/11234179";
// LINT.ThenChange(//chrome/android/java/src/org/chromium/chrome/browser/ChromeStringConstants.java)

// BNPL provider terms support URLs.
// crbug.com/397446359: change the URL once terms redirect support pages are
// finalized.
const BNPL_AFFIRM_TERMS_URL: &str = "https://support.google.com/googlepay?p=bnpl_autofill_chrome";
const BNPL_ZIP_TERMS_URL: &str = "https://support.google.com/googlepay?p=bnpl_autofill_chrome";
const BNPL_KLARNA_TERMS_URL: &str = "https://support.google.com/googlepay?p=bnpl_autofill_chrome";

/// `url::Origin` functions take the URL parser as `deps`. The parser that the
/// C++ reaches through globals is the one of `url_parse_s1`.
fn deps() -> Url<'static> {
    Url::default()
}

/// Parses a constant spec, as `GURL(const char*)` does.
fn gurl_of(spec: &str) -> GURL {
    url_parse_s1::gurl(spec)
}

/// Returns true if production Payments URLs should be used or false if sandbox
/// should be used.
pub fn is_payments_production_enabled(command_line: &CommandLine) -> bool {
    // If the command line flag exists, it takes precedence.
    let sandbox_enabled = command_line.switch_value(WALLET_SERVICE_USE_SANDBOX);
    sandbox_enabled.is_empty() || sandbox_enabled != "1"
}

/// Returns the base URL to use for calls to Google Payments endpoints.
pub fn get_base_secure_url(command_line: &CommandLine) -> GURL {
    gurl_of(if is_payments_production_enabled(command_line) {
        PROD_PAYMENTS_SERVICE_URL
    } else {
        SANDBOX_PAYMENTS_SECURE_SERVICE_URL
    })
}

/// Returns the Origin used by Google Pay's pay.js script.
pub fn get_google_pay_script_origin(command_line: &CommandLine) -> Origin {
    Origin::create(
        &deps(),
        &gurl_of(if is_payments_production_enabled(command_line) {
            PROD_GOOGLE_PAY_SCRIPT_ORIGIN
        } else {
            SANDBOX_GOOGLE_PAY_SCRIPT_ORIGIN
        }),
    )
}

/// Returns the URL to navigate to in order to allow the user to update their
/// settings. See the header for the difference between the three functions.
pub fn get_manage_settings_url(command_line: &CommandLine) -> GURL {
    gurl_of(if is_payments_production_enabled(command_line) {
        PROD_WALLET_MANAGE_SETTINGS_URL
    } else {
        SANDBOX_WALLET_MANAGE_SETTINGS_URL
    })
}

/// Returns the top level page that contains a list of instruments.
pub fn get_manage_instruments_url(command_line: &CommandLine) -> GURL {
    gurl_of(if is_payments_production_enabled(command_line) {
        PROD_PAYMENTS_MANAGE_CARDS_URL
    } else {
        SANDBOX_PAYMENTS_MANAGE_CARDS_URL
    })
}

/// Returns the detail page for `instrument_id`: the top level page with
/// `&id=` appended to its query.
pub fn get_manage_instrument_url(command_line: &CommandLine, instrument_id: i64) -> GURL {
    let url = get_manage_instruments_url(command_line);
    let mut new_query = url.get_query();
    new_query.extend_from_slice(b"&id=");
    new_query.extend_from_slice(instrument_id.to_string().as_bytes());
    let mut replacements = Replacements::<u8>::default();
    replacements.set_query_str(&new_query);
    url.replace_components(&deps(), &replacements)
}

/// Returns the URL of the passes page.
pub fn get_manage_passes_url(command_line: &CommandLine) -> GURL {
    gurl_of(if is_payments_production_enabled(command_line) {
        PROD_MANAGE_PASSES_URL
    } else {
        SANDBOX_MANAGE_PASSES_URL
    })
}

/// Returns the URL of the loyalty cards page. It is the same in production and
/// in the sandbox.
pub fn get_manage_loyalty_cards_url() -> GURL {
    gurl_of(MANAGE_LOYALTY_CARDS_URL)
}

/// Returns the URL of the addresses page. Billing addresses are now managed as
/// a part of the payment instrument.
pub fn get_manage_addresses_url(command_line: &CommandLine) -> GURL {
    get_manage_instruments_url(command_line)
}

/// Returns the support URL for users to learn more about virtual cards during
/// the virtual card enrollment bubble.
pub fn get_virtual_card_enrollment_support_url() -> GURL {
    gurl_of(VIRTUAL_CARD_ENROLLMENT_SUPPORT_URL)
}

/// Returns the support URL for the BNPL issuer terms for `issuer_id`.
///
/// # Panics
///
/// Panics for `IssuerId::BnplAfterpay`: the C++ reaches `NOTREACHED()` there,
/// and it is not handled yet.
pub fn get_bnpl_terms_url(issuer_id: IssuerId) -> GURL {
    match issuer_id {
        IssuerId::BnplAffirm => gurl_of(BNPL_AFFIRM_TERMS_URL),
        IssuerId::BnplZip => gurl_of(BNPL_ZIP_TERMS_URL),
        // crbug.com/408268581: handle the Afterpay issuer enum value when
        // adding Afterpay to the BNPL flow.
        IssuerId::BnplAfterpay => panic!("NOTREACHED: BNPL Afterpay terms URL"),
        IssuerId::BnplKlarna => gurl_of(BNPL_KLARNA_TERMS_URL),
    }
}

#[cfg(test)]
mod tests {
    use std::panic;

    use super::*;

    fn command_line_with_sandbox(value: &str) -> CommandLine {
        let mut command_line = CommandLine::from_argv(["chrome"]);
        command_line.append_switch(WALLET_SERVICE_USE_SANDBOX, value);
        command_line
    }

    #[test]
    fn check_sandbox_urls() {
        let command_line = command_line_with_sandbox("1");

        let expected_manage_payment_methods_url = b"https://wallet-web.sandbox.google.com/wallet?\
p=paymentmethods&utm_source=chrome&utm_medium=settings&utm_campaign=\
paymentmethods";
        let expected_manage_settings_url = b"https://wallet-web.sandbox.google.com/wallet?\
p=settings&utm_source=chrome&utm_medium=settings&utm_campaign=settings";
        let expected_manage_passes_url = b"https://wallet-web.sandbox.google.com/wallet?\
p=passes&utm_source=chrome&utm_medium=settings&utm_campaign=passes";

        assert_eq!(
            get_manage_instruments_url(&command_line).spec(),
            expected_manage_payment_methods_url
        );
        assert_eq!(
            get_manage_addresses_url(&command_line).spec(),
            expected_manage_payment_methods_url
        );
        assert_eq!(
            get_manage_settings_url(&command_line).spec(),
            expected_manage_settings_url
        );
        assert_eq!(
            get_manage_passes_url(&command_line).spec(),
            expected_manage_passes_url
        );
    }

    #[test]
    fn check_prod_urls() {
        let command_line = command_line_with_sandbox("0");

        let expected_manage_payment_methods_url = b"https://wallet.google.com/wallet?\
p=paymentmethods&utm_source=chrome&utm_medium=settings&utm_campaign=\
paymentmethods";
        let expected_manage_settings_url = b"https://wallet.google.com/wallet?\
p=settings&utm_source=chrome&utm_medium=settings&utm_campaign=settings";
        let expected_manage_passes_url = b"https://wallet.google.com/wallet?\
p=passes&utm_source=chrome&utm_medium=settings&utm_campaign=passes";

        assert_eq!(
            get_manage_instruments_url(&command_line).spec(),
            expected_manage_payment_methods_url
        );
        assert_eq!(
            get_manage_addresses_url(&command_line).spec(),
            expected_manage_payment_methods_url
        );
        assert_eq!(
            get_manage_settings_url(&command_line).spec(),
            expected_manage_settings_url
        );
        assert_eq!(
            get_manage_passes_url(&command_line).spec(),
            expected_manage_passes_url
        );
    }

    #[test]
    fn url_with_instrument_id() {
        let command_line = command_line_with_sandbox("0");
        let expected_url = b"https://wallet.google.com/wallet?\
p=paymentmethods&utm_source=chrome&utm_medium=settings&utm_campaign=\
paymentmethods&id=123";

        assert_eq!(
            get_manage_instrument_url(&command_line, 123).spec(),
            expected_url
        );
    }

    #[test]
    fn bnpl_terms_url() {
        let expected_url = b"https://support.google.com/googlepay?p=bnpl_autofill_chrome";

        assert_eq!(
            get_bnpl_terms_url(IssuerId::BnplAffirm).spec(),
            expected_url
        );
        assert_eq!(get_bnpl_terms_url(IssuerId::BnplZip).spec(), expected_url);
        assert_eq!(
            get_bnpl_terms_url(IssuerId::BnplKlarna).spec(),
            expected_url
        );
    }

    // C++ `EXPECT_NOTREACHED_DEATH`: NOTREACHED() is a fatal error in the
    // debug build, and this port panics in every build.
    #[test]
    fn bnpl_terms_url_afterpay_is_not_reached() {
        let result = panic::catch_unwind(|| get_bnpl_terms_url(IssuerId::BnplAfterpay));
        assert!(result.is_err());
    }
}
