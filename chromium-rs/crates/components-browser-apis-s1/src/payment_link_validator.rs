// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/facilitated_payments/core/validation/payment_link_validator.h`
//! and its `.cc`.
//!
//! Recognises the payment link schemes that facilitated payments support.

use url_s1::url_canon::Replacements;
use url_s2::gurl::GURL;

/// The prefixes that a valid payment link starts with. The list is the same
/// as in the C++ and the payment link spec.
const VALID_PREFIXES: [&[u8]; 7] = [
    b"duitnow://paynet.com.my",
    b"shopeepay://shopeepay.com.my",
    b"tngd://tngdigital.com.my",
    b"https://www.itmx.co.th/facilitated-payment/prompt-pay",
    b"momo://app?",
    b"https://api.doku.com/facilitated-payment/dana",
    b"https://dana.id/facilitated-payment/dana",
];

/// `PaymentLinkValidator::Scheme`: the list of supported payment link schemes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scheme {
    #[default]
    Invalid = 0,
    DuitNow = 1,
    ShopeePay = 2,
    Tngd = 3,
    PromptPay = 4,
    Momo = 5,
    Dana = 6,
}

/// `payments::facilitated::PaymentLinkValidator`.
#[derive(Debug, Default)]
pub struct PaymentLinkValidator;

impl PaymentLinkValidator {
    /// `PaymentLinkValidator::PaymentLinkValidator()`.
    pub fn new() -> Self {
        Self
    }

    /// `PaymentLinkValidator::GetScheme`. Returns the `Scheme` of the link.
    pub fn get_scheme(&self, payment_link_url: &GURL) -> Scheme {
        if !payment_link_url.is_valid() {
            return Scheme::Invalid;
        }
        let spec = payment_link_url.spec();
        if !VALID_PREFIXES.iter().any(|prefix| spec.starts_with(prefix)) {
            return Scheme::Invalid;
        }
        if payment_link_url.scheme_is(b"duitnow") {
            return Scheme::DuitNow;
        }
        if payment_link_url.scheme_is(b"shopeepay") {
            return Scheme::ShopeePay;
        }
        if payment_link_url.scheme_is(b"tngd") {
            return Scheme::Tngd;
        }
        if payment_link_url.scheme_is(b"momo") {
            return Scheme::Momo;
        }
        if payment_link_url.path() == b"/facilitated-payment/prompt-pay"
            && spec.starts_with(b"https://www.itmx.co.th/facilitated-payment/prompt-pay")
        {
            return Scheme::PromptPay;
        }
        if payment_link_url.path() == b"/facilitated-payment/dana"
            && (spec.starts_with(b"https://dana.id/facilitated-payment/dana")
                || spec.starts_with(b"https://api.doku.com/facilitated-payment/dana"))
        {
            return Scheme::Dana;
        }
        Scheme::Invalid
    }

    /// `PaymentLinkValidator::SanitizeForPaymentAppRetrieval`. Removes the
    /// query, the fragment, the port and the credentials.
    pub fn sanitize_for_payment_app_retrieval(payment_link_url: &GURL) -> GURL {
        let deps = url_parse_s1::Url::default();
        let mut replacements = Replacements::<u8>::new(
            payment_link_url.spec(),
            payment_link_url.parsed_for_possibly_invalid_spec(),
        );
        replacements.clear_query();
        replacements.clear_ref();
        replacements.clear_port();
        replacements.clear_username();
        replacements.clear_password();
        payment_link_url.replace_components(&deps, &replacements)
    }
}

#[cfg(test)]
mod tests {
    use url_parse_s1::gurl;

    use super::*;

    #[test]
    fn valid_urls() {
        let validator = PaymentLinkValidator::new();
        let valid_urls = [
            gurl("duitnow://paynet.com.my?path=fake_path"),
            gurl("shopeepay://shopeepay.com.my?path=fake_path"),
            gurl("tngd://tngdigital.com.my?path=fake_path"),
            gurl("https://www.itmx.co.th/facilitated-payment/prompt-pay?path=fake_path"),
            gurl("momo://app?path=fake_path"),
            gurl("https://api.doku.com/facilitated-payment/dana?path=fake_path"),
            gurl("https://dana.id/facilitated-payment/dana?path=fake_path"),
        ];
        for link in &valid_urls {
            assert_ne!(
                validator.get_scheme(link),
                Scheme::Invalid,
                "Failed for: {:?}",
                link.spec()
            );
        }
    }

    #[test]
    fn invalid_urls() {
        let validator = PaymentLinkValidator::new();
        let invalid_urls = [
            gurl("duitnow://invalid.com"),
            gurl("https://www.google.com"),
            gurl("shopeepay://wrongdomain.com/order"),
            gurl("duitnow://"),
            gurl("https://www.itmx.co.th/facilitated-payment/prompt-Pay?path=fake_path"),
            gurl("https://www.itmx.co.th/facilitated-payment/prompt-pay2?path=fake_path"),
            gurl("https://www.itmx.co.th:8080/facilitated-payment/prompt-pay"),
            gurl("https://localhost/facilitated-payment/prompt-pay?code=ABC"),
            gurl("http://www.itmx.co.th/facilitated-payment/prompt-pay?code=ABC"),
        ];
        for link in &invalid_urls {
            assert_eq!(
                validator.get_scheme(link),
                Scheme::Invalid,
                "Failed for: {:?}",
                link.spec()
            );
        }
    }

    #[test]
    fn empty_link() {
        let validator = PaymentLinkValidator::new();
        assert_eq!(validator.get_scheme(&gurl("")), Scheme::Invalid);
    }

    #[test]
    fn case_sensitive() {
        let validator = PaymentLinkValidator::new();
        assert_eq!(
            validator.get_scheme(&gurl("tngd://TNGDIGITAL.COM.MY/abc1234")),
            Scheme::Invalid
        );
    }

    #[test]
    fn sanitize_for_payment_app_retrieval() {
        let link = gurl("https://www.itmx.co.th/facilitated-payment/prompt-pay?path=fake_path");
        assert_eq!(
            PaymentLinkValidator::sanitize_for_payment_app_retrieval(&link),
            gurl("https://www.itmx.co.th/facilitated-payment/prompt-pay")
        );
    }

    #[test]
    fn sanitize_for_payment_app_retrieval_extra_case() {
        let link = gurl(
            "https://username:password@www.itmx.co.th:8080/facilitated-payment/prompt-pay?path=fake_path#anchor",
        );
        assert_eq!(
            PaymentLinkValidator::sanitize_for_payment_app_retrieval(&link),
            gurl("https://www.itmx.co.th/facilitated-payment/prompt-pay")
        );
    }
}
