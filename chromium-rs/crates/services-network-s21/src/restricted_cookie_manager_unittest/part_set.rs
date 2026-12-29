// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `RestrictedCookieManagerTest` for the writes of cookies: the
//! canonical cookie and the cookie string, and the domain checks of both.

use super::*;

use chromium_mojom::services::network::public::mojom::cookie_access_observer::CookieAccessDetails_Type::kChange;
use chromium_mojom::services::network::public::mojom::restricted_cookie_manager::CookieMatchType::EQUALS as Equals;
use net_cookies_s2::cookie_inclusion_status::ExclusionReason;
use url_s2::url_util::ScopedSchemeRegistryForTests;

const BAD_DOMAIN: &str = "Setting cookies on other domains is disallowed.";

/// `IsolationInfo::CreateForInternalRequest(origin)` with the suffixes of the
/// fixture.
pub(crate) fn internal_isolation(settings: &CookieSettings, origin: &Origin) -> IsolationInfo {
    IsolationInfo::create_for_internal_request(&Url::default(), settings.suffixes(), origin)
}

/// The parameters of `RestrictedCanonicalCookieParams("new-name", "new-value",
/// domain, "/", ...)` with the secure flag of the C++ tests.
fn params(name: &str, value: &str, domain: &str) -> RestrictedCanonicalCookieParams {
    canonical_params(name, value, domain, true, false)
}

/// The recorded accesses of the observer of `f`, after the notifications of
/// `f.service` are sent (`WaitForCallback()`).
fn recorded_after_wait(f: &Fixture) -> Vec<RecordedOp> {
    f.recorded_activity(&f.service)
}

#[test]
fn set_canonical_cookie() {
    // SetCanonicalCookie: a write from the bound origin is stored and read back.
    for_each_parameter_set(|f| {
        let ok = set_canonical_via_service(
            &f.service,
            &params("new-name", "new-value", "example.com"),
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
        );
        assert!(ok);

        let cookies = f.get_all_for_url(
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            name_options("new-name", Equals),
        );
        assert_cookies(&cookies, &[("new-name", "new-value")]);
    });
}

#[test]
fn set_canonical_cookie_with_storage_access() {
    // SetCanonicalCookie_WithStorageAccess: a write with a storage access
    // status other than kNone is allowed when third-party cookies are blocked.
    for_each_parameter_set(|f| {
        f.override_isolation(third_party_isolation_info());
        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");
        f.change_settings(block_third_party_with_storage_access);

        let ok = set_canonical_via_service(
            &f.service,
            &params("new-name", "new-value", "example.com"),
            &default_url_with_path(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kNone,
        );
        assert!(!ok);

        // When `storage_access_api_status` is not kNone, the write should succeed.
        let ok = set_canonical_via_service(
            &f.service,
            &params("new-name", "new-value", "example.com"),
            &default_url_with_path(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kAccessViaAPI,
        );
        assert!(ok);
    });
}

#[test]
fn set_canonical_cookie_http_only() {
    // SetCanonicalCookieHttpOnly: only the network role may write an httponly
    // cookie, and only the network role may read it back.
    for_each_parameter_set(|f| {
        let mut httponly = canonical_params("new-name", "new-value", "example.com", true, true);
        httponly.same_site = CookieSameSite_mojom::NO_RESTRICTION;
        let ok = set_canonical_via_service(
            &f.service,
            &httponly,
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
        );
        assert_eq!(f.role == RestrictedCookieManagerRole::NETWORK, ok);

        let cookies = f.get_all_for_url(
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            name_options("new-name", Equals),
        );
        if f.role == RestrictedCookieManagerRole::SCRIPT {
            assert!(cookies.is_empty());
        } else {
            assert_cookies(&cookies, &[("new-name", "new-value")]);
        }
    });
}

#[test]
fn set_cookie_from_string() {
    // SetCookieFromString: a cookie string is stored, and a second string with
    // the same name replaces the value.
    for_each_parameter_set(|f| {
        set_cookie_from_string_via(
            &f.service,
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            false,
            false,
            "new-name=new-value;path=/",
        );
        let cookies = f.get_all_for_url(
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            name_options("new-name", Equals),
        );
        assert_cookies(&cookies, &[("new-name", "new-value")]);

        set_cookie_from_string_via(
            &f.service,
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            false,
            false,
            "new-name=updated-value;path=/",
        );
        let cookies = f.get_all_for_url(
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            name_options("new-name", Equals),
        );
        assert_cookies(&cookies, &[("new-name", "updated-value")]);
    });
}

#[test]
fn set_cookie_from_string_cross_origin() {
    // SetCookieFromStringCrossOrigin: a cross-site write is stored only when
    // the devtools override does not disable third-party cookies.
    for_each_parameter_set(|f| {
        f.override_isolation(other_isolation_info());
        let devtools_disabled = f
            .devtools
            .contains(&CookieSettingOverride::ForceDisableThirdPartyCookies);
        set_cookie_from_string_via(
            &f.service,
            &default_url_with_path(),
            &SiteForCookies::default(),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            false,
            devtools_disabled,
            "new-name=new-value;path=/; SameSite=none; Secure",
        );
        let cookies = f.get_all_for_url_full(
            &f.service,
            &default_url_with_path(),
            &SiteForCookies::default(),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            name_options("new-name", Equals),
            false,
            devtools_disabled,
            false,
        );
        if devtools_disabled {
            assert!(cookies.is_empty());
        } else {
            assert_cookies(&cookies, &[("new-name", "new-value")]);
        }
    });
}

#[test]
fn set_canonical_cookie_from_wrong_origin() {
    // SetCanonicalCookieFromWrongOrigin: a URL of another origin is a bad message.
    for_each_parameter_set(|f| {
        f.expect_bad_message("Incorrect url origin");
        let ok = set_canonical_via_service(
            &f.service,
            &params("new-name", "new-value", "notexample.com"),
            &other_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
        );
        assert!(!ok);
        assert!(f.received_bad_message());
    });
}

#[test]
fn set_cookie_from_string_with_mismatching_domain() {
    // SetCookieFromStringWithMismatchingDomain: the caller is not told about a
    // domain that does not match, because the cookie string is not parsed there.
    for_each_parameter_set(|f| {
        set_cookie_from_string_via(
            &f.service,
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            false,
            false,
            "new-name=new-value;path=/;domain=not-example.com",
        );
        assert!(!f.received_bad_message());
    });
}

#[test]
fn set_cookie_from_string_with_public_suffix_domain() {
    // SetCookieFromStringWithPublicSuffixDomain.
    for_each_parameter_set(|f| {
        for domain in ["com", ".com"] {
            set_cookie_from_string_via(
                &f.service,
                &default_url_with_path(),
                &default_site_for_cookies(&f.settings),
                &default_origin(),
                StorageAccessApiStatus::kNone,
                false,
                false,
                &format!("new-name=new-value;path=/;domain={domain}"),
            );
            assert!(!f.received_bad_message());

            let cookies = f.get_all_for_url(
                &default_url_with_path(),
                &default_site_for_cookies(&f.settings),
                &default_origin(),
                name_options("new-name", Equals),
            );
            assert!(cookies.is_empty());
        }
    });
}

#[test]
fn set_cookie_from_string_with_non_standard_scheme_uppercase_host() {
    // SetCookieFromStringWithNonStandardSchemeUppercaseHost: a domain that
    // differs in case from the host is a silent failure, not a bad message.
    let _registry = ScopedSchemeRegistryForTests::new();
    assert!(url_s2::url_util::enable_non_standard_schemes_for_android_web_view().is_ok());
    for_each_parameter_set(|f| {
        let custom_url = gurl("custom://MyHost/test/");
        let custom_origin = Origin::create(&Url::default(), &custom_url);
        let custom_site = site_of(&f.settings, &custom_url);
        f.override_isolation(isolation_info_of(
            custom_origin.clone(),
            custom_origin.clone(),
            custom_site.clone(),
        ));
        f.override_origin(custom_origin.clone());

        set_cookie_from_string_via(
            &f.service,
            &custom_url,
            &custom_site,
            &custom_origin,
            StorageAccessApiStatus::kNone,
            false,
            false,
            "new-name=new-value;path=/",
        );
        assert!(!f.received_bad_message());
        let cookies = f.get_all_for_url(
            &custom_url,
            &custom_site,
            &custom_origin,
            name_options("new-name", Equals),
        );
        assert!(cookies.is_empty());
        assert!(recorded_after_wait(f).is_empty());
    });
}

#[test]
fn set_cookie_from_string_with_non_standard_scheme_uppercase_host_unrelated_error_recorded() {
    // SetCookieFromStringWithNonStandardSchemeUppercaseHost_UnrelatedErrorRecorded:
    // the observer is told about the invalid prefix even though the domain fails.
    let _registry = ScopedSchemeRegistryForTests::new();
    assert!(url_s2::url_util::enable_non_standard_schemes_for_android_web_view().is_ok());
    for_each_parameter_set(|f| {
        let custom_url = gurl("custom://MyHost/test/");
        let custom_origin = Origin::create(&Url::default(), &custom_url);
        let custom_site = site_of(&f.settings, &custom_url);
        f.override_isolation(isolation_info_of(
            custom_origin.clone(),
            custom_origin.clone(),
            custom_site.clone(),
        ));
        f.override_origin(custom_origin.clone());

        set_cookie_from_string_via(
            &f.service,
            &custom_url,
            &custom_site,
            &custom_origin,
            StorageAccessApiStatus::kNone,
            false,
            false,
            "__Secure-new-name=new-value;path=/",
        );
        assert!(!f.received_bad_message());

        let ops = recorded_after_wait(f);
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].r#type, kChange);
        assert_eq!(ops[0].url, "custom://MyHost/test/");
        assert_eq!(ops[0].cookie_line, "__Secure-new-name=new-value;path=/");
        assert_eq!(
            ops[0].exclusions,
            exclusion_bits(&[ExclusionReason::InvalidPrefix])
        );
    });
}

#[test]
fn set_canonical_cookie_from_opaque_origin() {
    // SetCanonicalCookieFromOpaqueOrigin.
    for_each_parameter_set(|f| {
        f.override_origin(Origin::default());
        f.expect_bad_message("Access is denied in this context");
        let ok = set_canonical_via_service(
            &f.service,
            &params("new-name", "new-value", "example.com"),
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
        );
        assert!(!ok);
        assert!(f.received_bad_message());
    });
}

#[test]
fn set_canonical_cookie_with_mismatching_domain() {
    // SetCanonicalCookieWithMismatchingDomain.
    for_each_parameter_set(|f| {
        f.expect_bad_message(BAD_DOMAIN);
        let ok = set_canonical_via_service(
            &f.service,
            &params("new-name", "new-value", "not-example.com"),
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
        );
        assert!(!ok);
        assert!(f.received_bad_message());
    });
}

#[test]
fn set_canonical_cookie_with_public_suffix_domain() {
    // SetCanonicalCookieWithPublicSuffixDomain: a renderer cannot set a domain
    // cookie on a public suffix, even when it suffix-matches the host.
    let cases = [
        ("https://example.com/test/", "com"),
        ("https://example.com/test/", ".com"),
        ("https://sub.example.co.uk/test/", "co.uk"),
        ("https://sub.example.co.uk/test/", ".co.uk"),
        ("https://sub.example.co.uk/test/", "uk"),
        ("https://sub.appspot.com/test/", "appspot.com"),
        ("https://sub.appspot.com/test/", ".appspot.com"),
    ];
    for_each_parameter_set(|f| {
        for (url_text, domain) in cases {
            let url = gurl(url_text);
            let origin = Origin::create(&Url::default(), &url);
            let site = site_of(&f.settings, &url);
            f.override_isolation(internal_isolation(&f.settings, &origin));
            f.override_origin(origin.clone());

            f.reset_received_bad();
            f.expect_bad_message(BAD_DOMAIN);
            let ok = set_canonical_via_service(
                &f.service,
                &params("new-name", "new-value", domain),
                &url,
                &site,
                &origin,
                StorageAccessApiStatus::kNone,
            );
            assert!(!ok, "{url_text} {domain}");
            assert!(f.received_bad_message(), "{url_text} {domain}");

            let cookies = f.get_all_for_url(&url, &site, &origin, name_options("new-name", Equals));
            assert!(cookies.is_empty(), "{url_text} {domain}");
        }
    });
}

#[test]
fn set_canonical_cookie_from_public_suffix_origin() {
    // SetCanonicalCookieFromPublicSuffixOrigin: a public suffix as the origin
    // cannot set a domain cookie, and a domain of the suffix itself is host-only.
    for_each_parameter_set(|f| {
        let suffix_url = gurl("https://co.uk/test/");
        let suffix_origin = Origin::create(&Url::default(), &suffix_url);
        let suffix_site = site_of(&f.settings, &suffix_url);
        f.override_isolation(internal_isolation(&f.settings, &suffix_origin));
        f.override_origin(suffix_origin.clone());

        // Attempting to set a cookie on a parent TLD must fail.
        for domain in ["uk", ".uk"] {
            let ok = set_canonical_via_service(
                &f.service,
                &params("new-name", "new-value", domain),
                &suffix_url,
                &suffix_site,
                &suffix_origin,
                StorageAccessApiStatus::kNone,
            );
            assert!(!ok, "{domain}");
        }
        let cookies = f.get_all_for_url(
            &suffix_url,
            &suffix_site,
            &suffix_origin,
            name_options("new-name", Equals),
        );
        assert!(cookies.is_empty());

        // A domain attribute that matches the public suffix host itself is
        // coerced into a host-only cookie, never a domain cookie.
        for domain in ["co.uk", ".co.uk"] {
            let ok = set_canonical_via_service(
                &f.service,
                &params("host-only", "value", domain),
                &suffix_url,
                &suffix_site,
                &suffix_origin,
                StorageAccessApiStatus::kNone,
            );
            assert!(ok, "{domain}");
            let cookies = f.get_all_for_url(
                &suffix_url,
                &suffix_site,
                &suffix_origin,
                name_options("host-only", Equals),
            );
            assert_eq!(cookies.len(), 1);
            assert!(cookies[0].is_host_cookie());
            assert_eq!(cookies[0].domain(), "co.uk");
        }
    });
}

#[test]
fn set_canonical_cookie_with_invalid_domain() {
    // SetCanonicalCookieWithInvalidDomain: a domain that fails validation is
    // refused without a bad message.
    let invalid = [
        "sub.example.com",
        ".sub.example.com",
        "..example.com",
        "%2eexample.com",
        "example.com; httponly",
        " example.com",
        "example.com\n",
    ];
    for_each_parameter_set(|f| {
        f.reset_received_bad();
        for domain in invalid {
            let ok = set_canonical_via_service(
                &f.service,
                &params("new-name", "new-value", domain),
                &default_url_with_path(),
                &default_site_for_cookies(&f.settings),
                &default_origin(),
                StorageAccessApiStatus::kNone,
            );
            assert!(!ok, "{domain}");
            assert!(!f.received_bad_message(), "{domain}");
        }
        let cookies = f.get_all_for_default_url(name_options("new-name", Equals));
        assert!(cookies.is_empty());
    });
}

#[test]
fn set_canonical_cookie_from_ip_address_origin() {
    // SetCanonicalCookieFromIpAddressOrigin: an IP address origin cannot set a
    // domain cookie on a partial address, and a matching address is host-only.
    for_each_parameter_set(|f| {
        let ip_url = gurl("https://127.0.0.1/test/");
        let ip_origin = Origin::create(&Url::default(), &ip_url);
        let ip_site = site_of(&f.settings, &ip_url);
        f.override_isolation(internal_isolation(&f.settings, &ip_origin));
        f.override_origin(ip_origin.clone());

        // IP address origins cannot set cookies on partial IP suffixes or other hosts.
        for domain in ["0.0.1", ".0.0.1", "1", "192.168.0.1"] {
            f.reset_received_bad();
            let ok = set_canonical_via_service(
                &f.service,
                &params("new-name", "new-value", domain),
                &ip_url,
                &ip_site,
                &ip_origin,
                StorageAccessApiStatus::kNone,
            );
            assert!(!ok, "{domain}");
            assert!(!f.received_bad_message(), "{domain}");
        }
        let cookies = f.get_all_for_url(
            &ip_url,
            &ip_site,
            &ip_origin,
            name_options("new-name", Equals),
        );
        assert!(cookies.is_empty());

        // A matching IP domain attribute, with or without a leading dot, is host-only.
        for domain in ["127.0.0.1", ".127.0.0.1"] {
            let ok = set_canonical_via_service(
                &f.service,
                &params("host-only", "value", domain),
                &ip_url,
                &ip_site,
                &ip_origin,
                StorageAccessApiStatus::kNone,
            );
            assert!(ok, "{domain}");
            let cookies = f.get_all_for_url(
                &ip_url,
                &ip_site,
                &ip_origin,
                name_options("host-only", Equals),
            );
            assert_eq!(cookies.len(), 1);
            assert!(cookies[0].is_host_cookie());
        }
    });
}
