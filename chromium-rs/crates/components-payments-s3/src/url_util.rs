// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/payments/core/url_util.h` and `url_util.cc`.
//!
//! `UrlUtil` is a class with only static methods in C++. Here its methods are
//! associated functions. The C++ reads the process-wide secure origin
//! allowlist (`network::SecureOriginAllowlist`, from the
//! `--unsafely-treat-insecure-origin-as-secure` switch) and `net::IsLocalhost`;
//! the allowlist lookup is a method of [`UrlUtilDeps`], and `IsLocalhost` is
//! `net_base_s1::url_util::is_localhost`.

use net_base_s1::url_util::is_localhost;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// What the URL checks need from outside the slice: the URL functions that
/// `Origin::Create` uses, and the secure origin allowlist.
pub trait UrlUtilDeps: UrlFunctions {
    /// `network::SecureOriginAllowlist::GetInstance().IsOriginAllowlisted(origin)`.
    fn is_origin_allowlisted(&self, origin: &Origin) -> bool;
}

/// The flag for whether file:// URLs are valid.
#[derive(Clone, Copy, PartialEq, Eq)]
enum File {
    IsAllowedForLocalDevelopment,
    IsProhibited,
}

/// The flag for whether username and password are valid in the URL.
#[derive(Clone, Copy, PartialEq, Eq)]
enum UsernamePassword {
    NoRestrictions,
    IsProhibited,
}

/// The flag for whether only https:// scheme is allowed or other non-https
/// cryptographic schemes are allowed as well.
#[derive(Clone, Copy, PartialEq, Eq)]
enum CryptographicSchemes {
    OnlyHttps,
    All,
}

/// The flag for whether about:blank is allowed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AboutBlank {
    IsAllowedInPaymentHandlerWindow,
    IsProhibited,
}

/// The flag for whether path, query, and ref are allowed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PathQueryRef {
    NoRestrictions,
    ProhibitedInSupportedOrigins,
}

/// `payments::UrlUtil`: use case specific URL validity checks for web payment
/// APIs.
pub struct UrlUtil;

/// `IsValidUrlForPayments`: whether `url` is valid for Web Payment APIs.
fn is_valid_url_for_payments<D: UrlUtilDeps>(
    deps: &D,
    url: &GURL,
    file: File,
    username_password: UsernamePassword,
    cryptographic_schemes: CryptographicSchemes,
    about_blank: AboutBlank,
    path_query_ref: PathQueryRef,
) -> bool {
    if !url.is_valid() {
        return false;
    }
    if url.is_about_blank() {
        return about_blank == AboutBlank::IsAllowedInPaymentHandlerWindow;
    }
    if url.scheme_is_file() {
        return file == File::IsAllowedForLocalDevelopment;
    }
    if (url.has_username() || url.has_password())
        && username_password == UsernamePassword::IsProhibited
    {
        return false;
    }
    if (url.has_ref() || url.has_query() || url.get_path() != b"/")
        && path_query_ref == PathQueryRef::ProhibitedInSupportedOrigins
    {
        return false;
    }
    if url.scheme_is(b"https") {
        return true;
    }
    if url.scheme_is_cryptographic() {
        return cryptographic_schemes == CryptographicSchemes::All;
    }
    // Only HTTP schemes are allowed for both localhost and
    // --unsafely-treat-insecure-origin-as-secure=<origin>.
    if !url.scheme_is(b"http") {
        return false;
    }
    if is_localhost(url) {
        return true;
    }
    // Check for --unsafely-treat-insecure-origin-as-secure=<origin>.
    deps.is_origin_allowlisted(&Origin::create(deps, url))
}

impl UrlUtil {
    /// `UrlUtil::IsValidUrlBasedPaymentMethodIdentifier`: validation according
    /// to <https://w3c.github.io/payment-method-id/#validation>, with
    /// exceptions for local development.
    pub fn is_valid_url_based_payment_method_identifier<D: UrlUtilDeps>(
        deps: &D,
        url: &GURL,
    ) -> bool {
        is_valid_url_for_payments(
            deps,
            url,
            File::IsProhibited,
            UsernamePassword::IsProhibited,
            CryptographicSchemes::OnlyHttps,
            AboutBlank::IsProhibited,
            PathQueryRef::NoRestrictions,
        )
    }

    /// `UrlUtil::IsValidSupportedOrigin`: whether `url` is a valid origin for
    /// the "supported_origins" field in the payment method manifest. Only
    /// scheme, hostname, and port number are allowed.
    pub fn is_valid_supported_origin<D: UrlUtilDeps>(deps: &D, url: &GURL) -> bool {
        is_valid_url_for_payments(
            deps,
            url,
            File::IsProhibited,
            UsernamePassword::IsProhibited,
            CryptographicSchemes::OnlyHttps,
            AboutBlank::IsProhibited,
            PathQueryRef::ProhibitedInSupportedOrigins,
        )
    }

    /// `UrlUtil::IsValidManifestUrl`: whether `url` is valid for a payment
    /// method manifest or web app manifest fetched in a web payment flow.
    pub fn is_valid_manifest_url<D: UrlUtilDeps>(deps: &D, url: &GURL) -> bool {
        is_valid_url_for_payments(
            deps,
            url,
            File::IsProhibited,
            UsernamePassword::NoRestrictions,
            CryptographicSchemes::All,
            AboutBlank::IsProhibited,
            PathQueryRef::NoRestrictions,
        )
    }

    /// `UrlUtil::IsOriginAllowedToUseWebPaymentApis`: whether the page at
    /// `url` may use the web payment APIs.
    pub fn is_origin_allowed_to_use_web_payment_apis<D: UrlUtilDeps>(deps: &D, url: &GURL) -> bool {
        is_valid_url_for_payments(
            deps,
            url,
            File::IsAllowedForLocalDevelopment,
            UsernamePassword::NoRestrictions,
            CryptographicSchemes::All,
            AboutBlank::IsProhibited,
            PathQueryRef::NoRestrictions,
        )
    }

    /// `UrlUtil::IsValidUrlInPaymentHandlerWindow`: whether the page at `url`
    /// may be displayed in a payment handler window.
    pub fn is_valid_url_in_payment_handler_window<D: UrlUtilDeps>(deps: &D, url: &GURL) -> bool {
        is_valid_url_for_payments(
            deps,
            url,
            File::IsAllowedForLocalDevelopment,
            UsernamePassword::NoRestrictions,
            CryptographicSchemes::All,
            AboutBlank::IsAllowedInPaymentHandlerWindow,
            PathQueryRef::NoRestrictions,
        )
    }

    /// `UrlUtil::IsLocalDevelopmentUrl`: whether the page at `url` would
    /// typically be used for local development. `url` must be valid.
    pub fn is_local_development_url<D: UrlUtilDeps>(deps: &D, url: &GURL) -> bool {
        debug_assert!(url.is_valid());
        if url.scheme_is_file() {
            return true;
        }
        if is_localhost(url) {
            return true;
        }
        deps.is_origin_allowlisted(&Origin::create(deps, url))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::{gurl, Url};

    /// The origin that the C++ tests pass with
    /// `--unsafely-treat-insecure-origin-as-secure`.
    const ALLOWED_ORIGIN: &str = "http://allowed.insecure.origin.for.test";

    /// The test fake for the secure origin allowlist: it accepts exactly the
    /// one origin that the C++ test sets on the command line.
    impl UrlUtilDeps for Url<'_> {
        fn is_origin_allowlisted(&self, origin: &Origin) -> bool {
            *origin == Origin::create(self, &gurl(ALLOWED_ORIGIN))
        }
    }

    fn check_all(inputs: &[&str], expected: bool, check: fn(&Url<'_>, &GURL) -> bool) {
        let deps = Url::default();
        for input in inputs {
            assert_eq!(check(&deps, &gurl(input)), expected, "input: {input}");
        }
    }

    #[test]
    fn valid_url_based_payment_method_identifier() {
        check_all(
            &[
                ALLOWED_ORIGIN,
                "http://localhost:8080",
                "http://localhost",
                "https://chromium.org/hello",
                "https://chromium.org/hello?world",
                "https://chromium.org/hello#world",
                "https://chromium.org/",
                "https://chromium.org",
            ],
            true,
            |deps, url| UrlUtil::is_valid_url_based_payment_method_identifier(deps, url),
        );
    }

    #[test]
    fn invalid_url_based_payment_method_identifier() {
        check_all(
            &[
                "about:blank",
                "file:///home/user/test.html",
                "http://chromium.org",
                "https://username@chromium.org",
                "https://username:password@chromium.org",
                "wss://chromium.org",
            ],
            false,
            |deps, url| UrlUtil::is_valid_url_based_payment_method_identifier(deps, url),
        );
    }

    #[test]
    fn valid_supported_origin() {
        check_all(
            &[
                ALLOWED_ORIGIN,
                "http://localhost:8080",
                "http://localhost",
                "https://chromium.org/",
                "https://chromium.org",
            ],
            true,
            |deps, url| UrlUtil::is_valid_supported_origin(deps, url),
        );
    }

    #[test]
    fn invalid_supported_origin() {
        check_all(
            &[
                "about:blank",
                "file:///home/user/test.html",
                "http://chromium.org",
                "https://chromium.org/hello",
                "https://chromium.org/hello?world",
                "https://chromium.org/hello#world",
                "https://username@chromium.org",
                "https://username:password@chromium.org",
                "wss://chromium.org",
            ],
            false,
            |deps, url| UrlUtil::is_valid_supported_origin(deps, url),
        );
    }

    #[test]
    fn valid_manifest_url() {
        check_all(
            &[
                ALLOWED_ORIGIN,
                "http://localhost:8080",
                "http://localhost",
                "https://chromium.org/hello",
                "https://chromium.org/hello?world",
                "https://chromium.org/hello#world",
                "https://chromium.org/",
                "https://chromium.org",
                "https://username@chromium.org",
                "https://username:password@chromium.org",
                "wss://chromium.org",
            ],
            true,
            |deps, url| UrlUtil::is_valid_manifest_url(deps, url),
        );
    }

    #[test]
    fn invalid_manifest_url() {
        check_all(
            &[
                "about:blank",
                "file:///home/user/test.html",
                "http://chromium.org",
            ],
            false,
            |deps, url| UrlUtil::is_valid_manifest_url(deps, url),
        );
    }

    #[test]
    fn origin_allowed_to_use_web_payment_apis() {
        check_all(
            &[
                "file:///home/user/test.html",
                ALLOWED_ORIGIN,
                "http://localhost:8080",
                "http://localhost",
                "https://chromium.org/hello",
                "https://chromium.org/hello?world",
                "https://chromium.org/hello#world",
                "https://chromium.org/",
                "https://chromium.org",
                "https://username@chromium.org",
                "https://username:password@chromium.org",
                "wss://chromium.org",
            ],
            true,
            |deps, url| UrlUtil::is_origin_allowed_to_use_web_payment_apis(deps, url),
        );
    }

    #[test]
    fn origin_prohibited_from_using_web_payment_apis() {
        check_all(
            &["about:blank", "http://chromium.org"],
            false,
            |deps, url| UrlUtil::is_origin_allowed_to_use_web_payment_apis(deps, url),
        );
    }

    #[test]
    fn valid_url_in_payment_handler_window() {
        check_all(
            &[
                "about:blank",
                "file:///home/user/test.html",
                ALLOWED_ORIGIN,
                "http://localhost:8080",
                "http://localhost",
                "https://chromium.org/hello",
                "https://chromium.org/hello?world",
                "https://chromium.org/hello#world",
                "https://chromium.org/",
                "https://chromium.org",
                "https://username@chromium.org",
                "https://username:password@chromium.org",
                "wss://chromium.org",
            ],
            true,
            |deps, url| UrlUtil::is_valid_url_in_payment_handler_window(deps, url),
        );
    }

    #[test]
    fn invalid_url_in_payment_handler_window() {
        check_all(&["http://chromium.org"], false, |deps, url| {
            UrlUtil::is_valid_url_in_payment_handler_window(deps, url)
        });
    }

    #[test]
    fn is_local_development_url() {
        check_all(
            &[
                "file:///home/user/test.html",
                ALLOWED_ORIGIN,
                "http://localhost:8080",
                "http://localhost",
            ],
            true,
            |deps, url| UrlUtil::is_local_development_url(deps, url),
        );
    }

    #[test]
    fn is_not_local_development_url() {
        check_all(
            &[
                "about:blank",
                "http://chromium.org",
                "https://chromium.org/hello",
                "https://chromium.org/hello?world",
                "https://chromium.org/hello#world",
                "https://chromium.org/",
                "https://chromium.org",
                "https://username@chromium.org",
                "https://username:password@chromium.org",
                "wss://chromium.org",
            ],
            false,
            |deps, url| UrlUtil::is_local_development_url(deps, url),
        );
    }
}
