// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `RestrictedCookieManagerTest` for the policy of the reads and the
//! writes: third-party blocking, the devtools override, the SameSite rules of
//! the chrome scheme, and the access notifications that the policy produces.

use super::*;

use chromium_mojom::services::network::public::mojom::cookie_access_observer::CookieAccessDetails_Type::{
    kChange, kRead,
};
use chromium_mojom::services::network::public::mojom::cookie_manager::CookieSameSite as CookieSameSite_m;
use chromium_mojom::services::network::public::mojom::restricted_cookie_manager::CookieMatchType::STARTS_WITH as StartsWith;
use net_cookies_s2::cookie_inclusion_status::{ExclusionReason, WarningReason};
use url_4::scheme_registry::SchemeType;
use url_s2::url_util::{add_standard_scheme, ScopedSchemeRegistryForTests};

/// Whether `ops` has an access of `ty` to `url` with the cookie line `line`,
/// whose status includes the cookie.
fn has_included_op(
    ops: &[RecordedOp],
    ty: CookieAccessDetails_Type,
    url: &str,
    line: &str,
) -> bool {
    ops.iter()
        .any(|op| op.r#type == ty && op.url == url && op.cookie_line == line && op.is_include())
}

/// Whether `ops` has an access of `ty` to `url` with the cookie line `line`,
/// whose status has exactly the exclusion reasons `reasons`.
fn has_excluded_op(
    ops: &[RecordedOp],
    ty: CookieAccessDetails_Type,
    url: &str,
    line: &str,
    reasons: &[ExclusionReason],
) -> bool {
    let want = exclusion_bits(reasons);
    ops.iter().any(|op| {
        op.r#type == ty && op.url == url && op.cookie_line == line && op.exclusions == want
    })
}

/// `CookieSameSite::UNSPECIFIED` of the mojom parameters.
const UNSPECIFIED: CookieSameSite_m = CookieSameSite_m::UNSPECIFIED;

#[test]
fn set_canonical_cookie_policy() {
    // SetCanonicalCookiePolicy: a third-party write is allowed unless the
    // devtools override disables third-party cookies, and blocked writes are
    // still reported.
    for_each_parameter_set(|f| {
        let devtools_disabled = f
            .devtools
            .contains(&CookieSettingOverride::ForceDisableThirdPartyCookies);
        f.override_isolation(other_isolation_info());

        // With the default settings, setting a third-party cookie is OK unless
        // devtools overrides.
        let ok = set_canonical_via_service_applying(
            &f.service,
            &canonical_params("A", "B", "", true, false),
            &default_url(),
            &SiteForCookies::default(),
            &default_origin(),
            devtools_disabled,
        );
        assert_eq!(ok, !devtools_disabled);

        f.wait_for_callback();
        let ops = f.recorded.borrow().clone();
        if devtools_disabled {
            assert!(has_excluded_op(
                &ops,
                kChange,
                "https://example.com/",
                "A=B",
                &[ExclusionReason::UserPreferences],
            ));
        } else {
            assert_eq!(ops.len(), 1);
            assert!(has_included_op(
                &ops,
                kChange,
                "https://example.com/",
                "A=B"
            ));
        }

        // Not if third-party cookies are disabled, though.
        f.change_settings(|s| s.set_block_third_party_cookies(true));
        let ok = set_canonical_via_service_applying(
            &f.service,
            &canonical_params_created_now("A2", "B2", ""),
            &default_url(),
            &SiteForCookies::default(),
            &default_origin(),
            devtools_disabled,
        );
        assert!(!ok);

        f.wait_for_callback();
        let ops = f.recorded.borrow().clone();
        assert!(has_excluded_op(
            &ops,
            kChange,
            "https://example.com/",
            "A2=B2",
            &[ExclusionReason::UserPreferences],
        ));

        // Read back, in first-party context.
        f.override_isolation(default_isolation_info(&f.settings));
        let cookies = f.get_all_for_url_full(
            &f.service,
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            name_options("A", StartsWith),
            false,
            devtools_disabled,
            false,
        );
        if devtools_disabled {
            assert!(cookies.is_empty());
            // The cookie was never set, so no operation reads it.
            assert_eq!(f.recorded_activity(&f.service).len(), 2);
        } else {
            assert_cookies(&cookies, &[("A", "B")]);
            let ops = f.recorded_activity(&f.service);
            assert!(has_included_op(
                &ops,
                kRead,
                "https://example.com/test/",
                "A=B",
            ));
        }
    });
}

/// `SetCanonicalCookie` with an explicit devtools flag, the C++ `apply_devtools_overrides`.
fn set_canonical_via_service_applying(
    service: &RestrictedCookieManager,
    params: &RestrictedCanonicalCookieParams,
    url: &GURL,
    site_for_cookies: &SiteForCookies,
    top_frame_origin: &Origin,
    apply_devtools_overrides: bool,
) -> bool {
    let outcome = Rc::new(Cell::new(false));
    let sink = outcome.clone();
    service.set_canonical_cookie(
        params,
        url,
        site_for_cookies,
        top_frame_origin,
        StorageAccessApiStatus::kNone,
        false,
        apply_devtools_overrides,
        Box::new(move |ok| sink.set(ok)),
    );
    outcome.get()
}

/// The parameters with the creation time of `base::Time::Now()`, as the C++
/// test passes them for `A2`.
fn canonical_params_created_now(
    name: &str,
    value: &str,
    domain: &str,
) -> RestrictedCanonicalCookieParams {
    let mut params = canonical_params(name, value, domain, true, false);
    params.creation = system_now();
    params
}

#[test]
fn set_canonical_cookie_policy_warn_actual() {
    // SetCanonicalCookiePolicyWarnActual: an UNSPECIFIED SameSite write is
    // refused, with the warning that the default is treated as Lax.
    for_each_parameter_set(|f| {
        f.service
            .override_isolation_info_for_testing(other_isolation_info());
        let mut params = canonical_params("A", "B", "", false, false);
        params.creation = system_now();
        params.same_site = UNSPECIFIED;
        let ok = set_canonical_via_service(
            &f.service,
            &params,
            &default_url(),
            &SiteForCookies::default(),
            &default_origin(),
            StorageAccessApiStatus::kNone,
        );
        assert!(!ok);

        f.wait_for_callback();
        let ops = f.recorded.borrow().clone();
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].r#type, kChange);
        assert_eq!(ops[0].url, "https://example.com/");
        assert_eq!(ops[0].cookie_line, "A=B");
        assert_eq!(
            ops[0].exclusions,
            exclusion_bits(&[ExclusionReason::SamesiteUnspecifiedTreatedAsLax])
        );
    });
}

#[test]
fn cookies_enabled_for() {
    // CookiesEnabledFor: third-party access is allowed unless devtools overrides,
    // and blocked when third-party cookies are blocked.
    for_each_parameter_set(|f| {
        let devtools_disabled = f
            .devtools
            .contains(&CookieSettingOverride::ForceDisableThirdPartyCookies);
        f.override_isolation(other_isolation_info());

        let result = f.service.cookies_enabled_for(
            &default_url(),
            &SiteForCookies::default(),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            devtools_disabled,
        );
        assert_ne!(result, devtools_disabled);

        // Third-party cookies disabled.
        f.change_settings(|s| s.set_block_third_party_cookies(true));
        let result = f.service.cookies_enabled_for(
            &default_url(),
            &SiteForCookies::default(),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            devtools_disabled,
        );
        assert!(!result);

        // First-party ones still OK.
        f.override_isolation(default_isolation_info(&f.settings));
        let result = f.service.cookies_enabled_for(
            &default_url(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            devtools_disabled,
        );
        assert!(result);
    });
}

#[test]
fn cookies_enabled_for_with_storage_access() {
    // CookiesEnabledFor_WithStorageAccess: a storage access grant enables the
    // cookies for a status other than kNone.
    for_each_parameter_set(|f| {
        f.override_isolation(third_party_isolation_info());
        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");
        f.change_settings(block_third_party_with_storage_access);

        let result = f.service.cookies_enabled_for(
            &default_url(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kNone,
            false,
        );
        assert!(!result);

        // When `storage_access_api_status` is not kNone, access is allowed since
        // there's a matching permission grant.
        let result = f.service.cookies_enabled_for(
            &default_url(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kAccessViaAPI,
            false,
        );
        assert!(result);
    });
}

#[test]
fn same_site_cookies_special_scheme() {
    // SameSiteCookiesSpecialScheme: SameSite cookies are set and read when the
    // site for cookies is the chrome scheme and the origin is secure.
    let _registry = ScopedSchemeRegistryForTests::new();
    assert!(add_standard_scheme("chrome", SchemeType::WithHost).is_ok());
    for_each_parameter_set(|f| {
        f.change_settings(|s| s.set_secure_origin_cookies_allowed_schemes(&["chrome".to_string()]));

        let chrome_url = gurl("chrome://whatever");
        let https_url = gurl("https://example.com/test");
        let http_url = gurl("http://example.com/test");
        let https_origin = Origin::create(&Url::default(), &https_url);
        let http_origin = Origin::create(&Url::default(), &http_url);
        let chrome_origin = Origin::create(&Url::default(), &chrome_url);
        let chrome_site = site_of(&f.settings, &chrome_url);

        // Test if site_for_cookies is chrome, then SameSite cookies can be set and
        // gotten if the origin is secure.
        f.override_isolation(isolation_info_of(
            chrome_origin.clone(),
            https_origin.clone(),
            chrome_site.clone(),
        ));
        f.override_origin(https_origin.clone());
        assert!(set_canonical_via_service(
            &f.service,
            &samesite_params("strict-cookie", "1", CookieSameSite_m::STRICT_MODE),
            &https_url,
            &chrome_site,
            &chrome_origin,
            StorageAccessApiStatus::kNone,
        ));
        assert!(set_canonical_via_service(
            &f.service,
            &samesite_params("lax-cookie", "1", CookieSameSite_m::LAX_MODE),
            &https_url,
            &chrome_site,
            &chrome_origin,
            StorageAccessApiStatus::kNone,
        ));
        let cookies = f.get_all_for_url(
            &https_url,
            &chrome_site,
            &chrome_origin,
            get_all_cookies_options(),
        );
        assert_eq!(cookies.len(), 2);

        // Test if site_for_cookies is chrome, then SameSite cookies cannot be set
        // and gotten if the origin is not secure.
        f.override_isolation(isolation_info_of(
            chrome_origin.clone(),
            http_origin.clone(),
            chrome_site.clone(),
        ));
        f.override_origin(http_origin.clone());
        assert!(!set_canonical_via_service(
            &f.service,
            &samesite_params("strict-cookie", "2", CookieSameSite_m::STRICT_MODE),
            &http_url,
            &chrome_site,
            &chrome_origin,
            StorageAccessApiStatus::kNone,
        ));
        assert!(!set_canonical_via_service(
            &f.service,
            &samesite_params("lax-cookie", "2", CookieSameSite_m::LAX_MODE),
            &http_url,
            &chrome_site,
            &chrome_origin,
            StorageAccessApiStatus::kNone,
        ));
        let cookies = f.get_all_for_url(
            &http_url,
            &chrome_site,
            &chrome_origin,
            get_all_cookies_options(),
        );
        assert!(cookies.is_empty());
    });
}

/// The parameters of a cookie for `example.com` with the given SameSite mode, as
/// the C++ test writes them: not secure, not httponly.
fn samesite_params(
    name: &str,
    value: &str,
    same_site: CookieSameSite_m,
) -> RestrictedCanonicalCookieParams {
    let mut params = canonical_params(name, value, "example.com", false, false);
    params.same_site = same_site;
    params
}

#[test]
fn get_all_for_url_policy() {
    // GetAllForUrlPolicy: third-party reads are allowed unless devtools
    // disables them, and blocking third-party cookies excludes the read.
    for_each_parameter_set(|f| {
        let devtools_disabled = f
            .devtools
            .contains(&CookieSettingOverride::ForceDisableThirdPartyCookies);
        f.override_isolation(other_isolation_info());
        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");

        // With the default policy, all cookies are readable, even third-party,
        // unless devtools overrides.
        let cookies = f.get_all_for_url_full(
            &f.service,
            &default_url_with_path(),
            &SiteForCookies::default(),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            name_options("cookie-name", StartsWith),
            false,
            devtools_disabled,
            false,
        );
        if devtools_disabled {
            assert!(cookies.is_empty());
        } else {
            assert_cookies(&cookies, &[("cookie-name", "cookie-value")]);
        }

        f.wait_for_callback();
        let ops = f.recorded.borrow().clone();
        if devtools_disabled {
            assert_eq!(ops.len(), 1);
            assert_eq!(ops[0].r#type, kRead);
            assert_eq!(ops[0].url, "https://example.com/test/");
            assert_eq!(ops[0].cookie_line, "cookie-name=cookie-value");
            assert_eq!(
                ops[0].exclusions,
                exclusion_bits(&[ExclusionReason::UserPreferences])
            );
        } else {
            assert_eq!(ops.len(), 1);
            assert!(has_included_op(
                &ops,
                kRead,
                "https://example.com/test/",
                "cookie-name=cookie-value"
            ));
        }

        // Disabling getting third-party cookies works correctly.
        f.change_settings(|s| s.set_block_third_party_cookies(true));
        let cookies = f.get_all_for_url_full(
            &f.service,
            &default_url_with_path(),
            &SiteForCookies::default(),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            name_options("cookie-name", StartsWith),
            false,
            devtools_disabled,
            false,
        );
        assert!(cookies.is_empty());

        f.wait_for_callback();
        let ops = f.recorded.borrow().clone();
        if devtools_disabled {
            // No additional activity when 3PCs are forced, because the second
            // access was not a change in result.
            assert_eq!(ops.len(), 1);
        } else {
            // The second access is reported, excluded by the user preferences.
            assert_eq!(ops.len(), 2);
            assert_eq!(ops[1].r#type, kRead);
            assert_eq!(ops[1].url, "https://example.com/test/");
            assert_eq!(ops[1].cookie_line, "cookie-name=cookie-value");
            assert_eq!(
                ops[1].exclusions,
                exclusion_bits(&[ExclusionReason::UserPreferences])
            );
        }
    });
}

#[test]
fn filtered_cookie_access_events() {
    // FilteredCookieAccessEvents: a third-party read warns about the phaseout.
    // Repeated reads are not reported again, but a change of the access
    // result (allowed, blocked, allowed) is.
    let phaseout = warning_bits(&[WarningReason::ThirdPartyPhaseout]);
    for_each_parameter_set(|f| {
        f.override_isolation(other_isolation_info());
        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");

        // With the default policy, all cookies are readable, even third-party.
        let cookies = f.get_all_for_url(
            &default_url_with_path(),
            &SiteForCookies::default(),
            &default_origin(),
            name_options("cookie-name", StartsWith),
        );
        assert_cookies(&cookies, &[("cookie-name", "cookie-value")]);
        let ops = f.recorded_activity(&f.service);
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].r#type, kRead);
        assert_eq!(ops[0].cookie_line, "cookie-name=cookie-value");
        assert!(ops[0].is_include());
        assert_eq!(ops[0].warnings, phaseout);

        // A second cookie access should not generate a notification.
        let cookies = f.get_all_for_url(
            &default_url_with_path(),
            &SiteForCookies::default(),
            &default_origin(),
            name_options("cookie-name", StartsWith),
        );
        assert_cookies(&cookies, &[("cookie-name", "cookie-value")]);
        assert_eq!(f.recorded_activity(&f.service).len(), 1);

        // Change the cookie with a new value so that a cookie access event is
        // possible, then block the cookie access.
        f.set_session_cookie("cookie-name", "new-cookie-value", "example.com", "/");
        f.change_settings(|s| s.set_block_third_party_cookies(true));
        let cookies = f.get_all_for_url(
            &default_url_with_path(),
            &SiteForCookies::default(),
            &default_origin(),
            name_options("cookie-name", StartsWith),
        );
        assert!(cookies.is_empty());

        // A change in access result (allowed -> blocked) should generate a new
        // notification.
        assert_eq!(f.recorded_activity(&f.service).len(), 2);

        // Allow the cookie access.
        f.change_settings(|s| s.set_block_third_party_cookies(false));
        let cookies = f.get_all_for_url(
            &default_url_with_path(),
            &SiteForCookies::default(),
            &default_origin(),
            name_options("cookie-name", StartsWith),
        );
        assert_cookies(&cookies, &[("cookie-name", "new-cookie-value")]);

        // A change in access result (blocked -> allowed) should generate a new
        // notification.
        let ops = f.recorded_activity(&f.service);
        assert!(ops.iter().any(|op| {
            op.r#type == kRead
                && op.cookie_line == "cookie-name=new-cookie-value"
                && op.is_include()
                && op.warnings == phaseout
        }));
    });
}

#[test]
fn get_all_for_url_policy_warn_actual() {
    // GetAllForUrlPolicyWarnActual: a cookie that legacy semantics accepted is
    // excluded by the nonlegacy semantics of the read, and the exclusion is
    // reported. The C++ test is a TEST_P, so it runs for each parameter set.
    for_each_parameter_set(|f| {
        f.set_access_delegate(
            TestAccessDelegate::default()
                .expect_domain("example.com", CookieAccessSemantics::Legacy),
        );
        f.override_isolation(other_isolation_info());
        f.set_session_cookie_with_secure("cookie-name", "cookie-value", "example.com", "/", false);

        // Now test get using the default, nonlegacy, semantics.
        f.set_access_delegate(TestAccessDelegate::default());
        let cookies = f.get_all_for_url(
            &default_url_with_path(),
            &SiteForCookies::default(),
            &default_origin(),
            name_options("cookie-name", StartsWith),
        );
        assert!(cookies.is_empty());

        let ops = f.recorded_activity(&f.service);
        assert_eq!(ops.len(), 1);
        assert_eq!(ops[0].r#type, kRead);
        assert_eq!(ops[0].url, "https://example.com/test/");
        assert_eq!(ops[0].cookie_line, "cookie-name=cookie-value");
        assert_eq!(
            ops[0].exclusions,
            exclusion_bits(&[ExclusionReason::SamesiteNoneInsecure])
        );
    });
}
