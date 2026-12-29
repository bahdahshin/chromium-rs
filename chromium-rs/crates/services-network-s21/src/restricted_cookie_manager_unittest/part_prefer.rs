// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `RestrictedCookieManagerTest` for the empty cookie names, the
//! wrong origins of cookie strings, and the bound cookie context.

use super::*;

use chromium_base::feature::FeatureList;
use chromium_mojom::services::network::public::mojom::restricted_cookie_manager::CookieMatchType::EQUALS as Equals;
use net_base_s3::features::COOKIE_PARSE_REJECT_EMPTY_NAME_AMBIGUOUS;
use url_4::scheme_registry::SchemeType;
use url_s2::url_util::{add_standard_scheme, ScopedSchemeRegistryForTests};

/// A feature list with the empty-name rejection enabled or disabled.
fn empty_name_features(enabled: bool) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&COOKIE_PARSE_REJECT_EMPTY_NAME_AMBIGUOUS, enabled);
    features
}

#[test]
fn set_canonical_cookie_reject_empty_name_ambiguous() {
    // SetCanonicalCookieRejectEmptyNameAmbiguous: a nameless cookie whose value
    // starts with '=' is refused while the feature is enabled.
    for (role, overrides) in parameter_sets() {
        let mut f = Fixture::with_features(role, overrides.clone(), empty_name_features(true));
        let ok = set_canonical_via_service(
            &f.service,
            &canonical_params("", "=__Host-session=evil", "example.com", true, false),
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
        );
        assert!(!ok);

        // If the feature is disabled, it should succeed.
        f = Fixture::with_features(role, overrides.clone(), empty_name_features(false));
        let ok = set_canonical_via_service(
            &f.service,
            &canonical_params("", "=__Host-session=evil", "example.com", true, false),
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
        );
        assert!(ok);
    }
}

#[test]
fn set_cookie_from_string_reject_empty_name_ambiguous() {
    // SetCookieFromStringRejectEmptyNameAmbiguous: the same for a cookie string.
    for (role, overrides) in parameter_sets() {
        let f = Fixture::with_features(role, overrides.clone(), empty_name_features(true));
        set_cookie_from_string_via(
            &f.service,
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            false,
            false,
            "=foo=bar; Secure; path=/",
        );
        let cookies = f.get_all_for_default_url(name_options("", Equals));
        assert!(cookies.is_empty());

        // If the feature is disabled, it should succeed.
        let f = Fixture::with_features(role, overrides.clone(), empty_name_features(false));
        set_cookie_from_string_via(
            &f.service,
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            false,
            false,
            "=foo=bar; Secure; path=/",
        );
        let cookies = f.get_all_for_default_url(name_options("", Equals));
        assert_cookies(&cookies, &[("", "foo=bar")]);
    }
}

#[test]
fn set_cookie_from_string_wrong_origin() {
    // SetCookieFromStringWrongOrigin: a URL of another origin is a bad message.
    for_each_parameter_set(|f| {
        f.expect_bad_message("Incorrect url origin");
        set_cookie_from_string_via(
            &f.service,
            &other_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            false,
            false,
            "new-name=new-value;path=/",
        );
        assert!(f.received_bad_message());
    });
}

#[test]
fn set_cookie_from_string_invalid_cookie_and_wrong_origin() {
    // SetCookieFromStringInvalidCookieAndWrongOrigin: a cookie that fails to
    // parse is not recorded, because the URL has no access anyway.
    for_each_parameter_set(|f| {
        f.expect_bad_message("Incorrect url origin");
        set_cookie_from_string_via(
            &f.service,
            &other_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            false,
            false,
            "bad\u{1}name=value",
        );
        assert!(f.received_bad_message());
        assert!(f.recorded_activity(&f.service).is_empty());
    });
}

#[test]
fn set_cookie_from_string_invalid_cookie_and_wrong_origin_no_observer() {
    // SetCookieFromStringInvalidCookieAndWrongOriginNoObserver: the same check
    // with a manager that has no observer.
    for_each_parameter_set(|f| {
        let local = RestrictedCookieManager::new(
            f.role,
            f.store.clone(),
            f.settings.clone(),
            default_origin(),
            default_isolation_info(&f.settings),
            CookieSettingOverrides::default(),
            f.devtools.clone(),
            false,
            true,
            None,
            None,
        );
        f.expect_bad_message("Incorrect url origin");
        set_cookie_from_string_via(
            &local,
            &other_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            false,
            false,
            "bad\u{1}name=value",
        );
        assert!(f.received_bad_from(&local));
    });
}

#[test]
fn prefer_bound_cookie_context_for_script_get() {
    // PreferBoundCookieContextForScriptGet: with the bound context preferred,
    // the cookie is read in the context of the frame, which is same-site.
    for_each_parameter_set(|f| {
        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");
        f.change_settings(|s| s.set_block_third_party_cookies(true));

        // A renderer computing the context from the frame tree reports a
        // cross-site context, in which the cookie is not accessible.
        let cookies = f.get_all_for_url(
            &default_url(),
            &SiteForCookies::default(),
            &other_origin(),
            get_all_cookies_options(),
        );
        assert!(cookies.is_empty());

        let local = f.create_service(&default_isolation_info(&f.settings), true, true);
        let cookies = f.get_all_for_url_full(
            &local,
            &default_url(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kNone,
            get_all_cookies_options(),
            false,
            false,
            false,
        );
        assert_cookies(&cookies, &[("cookie-name", "cookie-value")]);
    });
}

#[test]
fn prefer_bound_cookie_context_for_script_set() {
    // PreferBoundCookieContextForScriptSet: a Lax-by-default cookie written in
    // the reported cross-site context is dropped, and the bound one is stored.
    for_each_parameter_set(|f| {
        set_cookie_from_string_via(
            &f.service,
            &default_url(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kNone,
            false,
            false,
            "dropped-name=dropped-value",
        );

        let local = f.create_service(&default_isolation_info(&f.settings), true, true);
        set_cookie_from_string_via(
            &local,
            &default_url(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kNone,
            false,
            false,
            "stored-name=stored-value",
        );

        let cookies = f.get_all_for_default_url(get_all_cookies_options());
        assert_cookies(&cookies, &[("stored-name", "stored-value")]);
    });
}

#[test]
fn prefer_bound_cookie_context_for_cookie_store_set() {
    // PreferBoundCookieContextForCookieStoreSet: the write is refused in the
    // reported cross-site context, and accepted in the bound context.
    for_each_parameter_set(|f| {
        f.change_settings(|s| s.set_block_third_party_cookies(true));

        let ok = set_canonical_via_service(
            &f.service,
            &canonical_params("new-name", "new-value", "example.com", true, false),
            &default_url_with_path(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kNone,
        );
        assert!(!ok);

        let local = f.create_service(&default_isolation_info(&f.settings), true, true);
        let ok = set_canonical_via_service(
            &local,
            &canonical_params("new-name", "new-value", "example.com", true, false),
            &default_url_with_path(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kNone,
        );
        assert!(ok);

        let cookies = f.get_all_for_default_url(get_all_cookies_options());
        assert_cookies(&cookies, &[("new-name", "new-value")]);
    });
}

#[test]
fn prefer_bound_cookie_context_for_cookies_enabled_for() {
    // PreferBoundCookieContextForCookiesEnabledFor.
    for_each_parameter_set(|f| {
        f.change_settings(|s| s.set_block_third_party_cookies(true));

        // A renderer computing the context from the frame tree reports a
        // cross-site context, in which cookies are blocked.
        let enabled = f.service.cookies_enabled_for(
            &default_url(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kNone,
            false,
        );
        assert!(!enabled);

        let local = f.create_service(&default_isolation_info(&f.settings), true, true);
        let enabled = local.cookies_enabled_for(
            &default_url(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kNone,
            false,
        );
        assert!(enabled);
    });
}

#[test]
fn prefer_bound_cookie_context_for_top_frame_origin() {
    // PreferBoundCookieContextForTopFrameOrigin: an extension top frame origin
    // decides the result, once the bound context is preferred.
    let _registry = ScopedSchemeRegistryForTests::new();
    assert!(add_standard_scheme("chrome-extension", SchemeType::WithHost).is_ok());
    for_each_parameter_set(|f| {
        f.change_settings(|s| {
            s.set_secure_origin_cookies_allowed_schemes(&["chrome-extension".to_string()]);
            s.set_block_third_party_cookies(true);
        });

        let extension_origin = Origin::create(
            &Url::default(),
            &gurl("chrome-extension://abcdefghijklmnopabcdefghijklmnop"),
        );
        let extension_isolation = isolation_info_of(
            extension_origin,
            default_origin(),
            SiteForCookies::default(),
        );

        let renderer_context = f.create_service(&extension_isolation, false, true);
        let enabled = renderer_context.cookies_enabled_for(
            &default_url(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kNone,
            false,
        );
        assert!(!enabled);

        let bound_context = f.create_service(&extension_isolation, true, true);
        let enabled = bound_context.cookies_enabled_for(
            &default_url(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kNone,
            false,
        );
        assert!(enabled);
    });
}
