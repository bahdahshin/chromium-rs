// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `RestrictedCookieManagerTest` for the reads of cookies: the
//! storage access checks, the access notifications, the cookie string and the
//! ad tagging.

use super::*;

use chromium_mojom::services::network::public::mojom::cookie_access_observer::CookieAccessDetails_Type::kRead;
use chromium_mojom::services::network::public::mojom::restricted_cookie_manager::CookieMatchType::{
    EQUALS as Equals, STARTS_WITH as StartsWith,
};
use services_network_s15::cookie_manager_shared_mojom_traits::site_for_cookies_to_mojom;
use services_network_s10::cookie_manager_mojom_traits::schemeful_site_to_mojom;
use services_network_s6::features::ENFORCE_STORAGE_ACCESS_API_RESTRICTIONS;

pub(crate) const NOT_ALLOWED_REASON: &str =
    "RestrictedCookieManager: storage_access_api_status must be kNone when storage access is not allowed";

/// The mojom form of `site`, as the manager reports it to its observer.
fn site_mojom(
    site: &SiteForCookies,
) -> chromium_mojom::services::network::public::mojom::site_for_cookies::SiteForCookies {
    site_for_cookies_to_mojom(site, schemeful_site_to_mojom).unwrap_or_default()
}

/// One recorded access, as the C++ `MatchesCookieOp` compares it: the type,
/// the URL, the site, the cookie line and whether it was included.
type OpSummary = (CookieAccessDetails_Type, String, String, bool);

fn summarize(ops: &[RecordedOp]) -> Vec<OpSummary> {
    let mut out: Vec<OpSummary> = ops
        .iter()
        .map(|op| {
            (
                op.r#type,
                op.url.clone(),
                op.cookie_line.clone(),
                op.is_include(),
            )
        })
        .collect();
    out.sort();
    out
}

/// `UnorderedElementsAre` over the recorded accesses of a read of the default
/// URL with the default site: each entry is (cookie line, included).
fn assert_default_reads(ops: &[RecordedOp], expected: &[(&str, bool)]) {
    let mut want: Vec<OpSummary> = expected
        .iter()
        .map(|(line, include)| {
            (
                kRead,
                "https://example.com/test/".to_string(),
                line.to_string(),
                *include,
            )
        })
        .collect();
    want.sort();
    assert_eq!(summarize(ops), want);
    let site = site_mojom(&default_site_for_cookies(&default_settings()));
    assert!(ops.iter().all(|op| op.site_for_cookies == site));
}

/// The settings of the default fixture, for the default site.
fn default_settings() -> Rc<CookieSettings> {
    build_settings(&FeatureList::default(), &[])
}

/// The reply of a `GetCookiesString` that the test does not look at.
fn cookies_of(reply: &CookiesString) -> &str {
    &reply.cookies
}

/// The cookies of `service` for the default URL of the storage access tests.
fn storage_cookies(
    f: &Fixture,
    service: &RestrictedCookieManager,
    status: StorageAccessApiStatus,
    options: CookieManagerGetOptions,
) -> Vec<CanonicalCookie> {
    f.get_all_for_url_full(
        service,
        &default_url_with_path(),
        &SiteForCookies::default(),
        &other_origin(),
        status,
        options,
        false,
        false,
        false,
    )
}

#[test]
fn cookie_version() {
    // CookieVersion: the version is at its initial value until a write, and
    // a write changes it.
    for_each_parameter_set(|f| {
        let first = get_cookies_string(
            &f.service,
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            false,
        );
        assert_eq!(first.version, crate::shared_memory_version::INITIAL_VERSION);

        let second = get_cookies_string(
            &f.service,
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            false,
        );
        assert_eq!(
            second.version,
            crate::shared_memory_version::INITIAL_VERSION
        );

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

        let third = get_cookies_string(
            &f.service,
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            false,
        );
        assert_ne!(
            third.version,
            crate::restricted_cookie_manager::INVALID_COOKIE_VERSION
        );
        assert_ne!(third.version, crate::shared_memory_version::INITIAL_VERSION);
    });
}

#[test]
fn get_all_for_url_blank_filter() {
    // GetAllForUrlBlankFilter: the blank filter gets every cookie of the URL,
    // and the cookie string has the same cookies in the order of the store.
    for_each_parameter_set(|f| {
        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");
        f.set_session_cookie("cookie-name-2", "cookie-value-2", "example.com", "/");
        f.set_session_cookie(
            "other-cookie-name",
            "other-cookie-value",
            "not-example.com",
            "/",
        );

        let cookies = f.get_all_for_default_url(get_all_cookies_options());
        assert_cookies(
            &cookies,
            &[
                ("cookie-name", "cookie-value"),
                ("cookie-name-2", "cookie-value-2"),
            ],
        );

        let reply = get_cookies_string(
            &f.service,
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            false,
        );
        assert!(reply.region.is_none());
        assert_eq!(
            cookies_of(&reply),
            "cookie-name=cookie-value; cookie-name-2=cookie-value-2"
        );

        let reply = get_cookies_string(
            &f.service,
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            true,
        );
        assert!(reply.region.is_some());
        assert_eq!(
            cookies_of(&reply),
            "cookie-name=cookie-value; cookie-name-2=cookie-value-2"
        );
    });
}

#[test]
fn get_all_for_url_equals_match_with_storage_access() {
    // GetAllForUrlEqualsMatch_WithStorageAccess: a third-party read needs a
    // storage access status other than kNone, once third-party cookies are blocked.
    for_each_parameter_set(|f| {
        f.override_isolation(third_party_isolation_info());
        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");
        f.change_settings(block_third_party_with_storage_access);

        let cookies = f.get_all_for_url_full(
            &f.service,
            &default_url_with_path(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kNone,
            name_options("cookie-name", Equals),
            false,
            false,
            false,
        );
        assert!(cookies.is_empty());

        // When `storage_access_api_status` is not kNone, Storage Access grants may
        // be used to access cookies.
        let cookies = f.get_all_for_url_full(
            &f.service,
            &default_url_with_path(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kAccessViaAPI,
            name_options("cookie-name", Equals),
            false,
            false,
            false,
        );
        assert_cookies(&cookies, &[("cookie-name", "cookie-value")]);
    });
}

#[test]
fn storage_access_not_potentially_allowed_rejects_get_all_for_url() {
    // StorageAccessNotPotentiallyAllowed_RejectsGetAllForUrl.
    for_each_parameter_set(|f| {
        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");
        f.change_settings(block_third_party_with_storage_access);
        let local = f.create_service(&third_party_isolation_info(), false, false);

        // kNone is allowed (returns no cookies because 3PCs are blocked).
        let cookies = storage_cookies(
            f,
            &local,
            StorageAccessApiStatus::kNone,
            get_all_cookies_options(),
        );
        assert!(cookies.is_empty());
        assert!(!f.received_bad_from(&local));

        // kAccessViaAPI is rejected with a bad message and returns no cookies.
        f.expect_bad_message(NOT_ALLOWED_REASON);
        let cookies = storage_cookies(
            f,
            &local,
            StorageAccessApiStatus::kAccessViaAPI,
            get_all_cookies_options(),
        );
        assert!(cookies.is_empty());
        assert!(f.received_bad_from(&local));
    });
}

#[test]
fn storage_access_not_potentially_allowed_rejects_get_cookies_string() {
    // StorageAccessNotPotentiallyAllowed_RejectsGetCookiesString.
    for_each_parameter_set(|f| {
        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");
        f.change_settings(block_third_party_with_storage_access);
        let local = f.create_service(&third_party_isolation_info(), false, false);

        let reply = get_cookies_string(
            &local,
            &default_url_with_path(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kNone,
            false,
        );
        assert!(!f.received_bad_from(&local));
        assert!(cookies_of(&reply).is_empty());

        f.expect_bad_message(NOT_ALLOWED_REASON);
        let reply = get_cookies_string(
            &local,
            &default_url_with_path(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kAccessViaAPI,
            false,
        );
        assert!(f.received_bad_from(&local));
        assert_eq!(
            reply.version,
            crate::restricted_cookie_manager::INVALID_COOKIE_VERSION
        );
        assert!(cookies_of(&reply).is_empty());
    });
}

#[test]
fn storage_access_not_potentially_allowed_rejects_set_canonical_cookie() {
    // StorageAccessNotPotentiallyAllowed_RejectsSetCanonicalCookie.
    for_each_parameter_set(|f| {
        f.change_settings(block_third_party_with_storage_access);
        let local = f.create_service(&third_party_isolation_info(), false, false);

        f.expect_bad_message(NOT_ALLOWED_REASON);
        let ok = set_canonical_via_service(
            &local,
            &canonical_params("new-name", "new-value", "example.com", true, false),
            &default_url_with_path(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kAccessViaAPI,
        );
        assert!(!ok);
        assert!(f.received_bad_from(&local));
        let cookies = f.get_all_for_default_url(get_all_cookies_options());
        assert!(cookies.is_empty());
    });
}

#[test]
fn storage_access_not_potentially_allowed_rejects_set_cookie_from_string() {
    // StorageAccessNotPotentiallyAllowed_RejectsSetCookieFromString.
    for_each_parameter_set(|f| {
        f.change_settings(block_third_party_with_storage_access);
        let local = f.create_service(&third_party_isolation_info(), false, false);

        f.expect_bad_message(NOT_ALLOWED_REASON);
        set_cookie_from_string_via(
            &local,
            &default_url_with_path(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kAccessViaAPI,
            false,
            false,
            "new-name=new-value; Secure; SameSite=None; Path=/",
        );
        assert!(f.received_bad_from(&local));
        assert!(f.recorded.borrow().is_empty());
        let cookies = f.get_all_for_default_url(get_all_cookies_options());
        assert!(cookies.is_empty());
    });
}

#[test]
fn storage_access_not_potentially_allowed_rejects_cookies_enabled_for() {
    // StorageAccessNotPotentiallyAllowed_RejectsCookiesEnabledFor.
    for_each_parameter_set(|f| {
        f.change_settings(block_third_party_with_storage_access);
        let local = f.create_service(&third_party_isolation_info(), false, false);

        let enabled = local.cookies_enabled_for(
            &default_url_with_path(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kNone,
            false,
        );
        assert!(!f.received_bad_from(&local));
        assert!(!enabled);

        f.expect_bad_message(NOT_ALLOWED_REASON);
        let enabled = local.cookies_enabled_for(
            &default_url_with_path(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kAccessViaAPI,
            false,
        );
        assert!(f.received_bad_from(&local));
        assert!(!enabled);
    });
}

#[test]
fn storage_access_not_potentially_allowed_feature_disabled_allows_access() {
    // StorageAccessNotPotentiallyAllowed_FeatureDisabledAllowsAccess.
    for (role, overrides) in parameter_sets() {
        let mut features = FeatureList::default();
        features.set_enabled(&ENFORCE_STORAGE_ACCESS_API_RESTRICTIONS, false);
        let mut f = Fixture::with_features(role, overrides, features);
        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");
        f.change_settings(block_third_party_with_storage_access);
        let local = f.create_service(&third_party_isolation_info(), false, false);

        let cookies = storage_cookies(
            &f,
            &local,
            StorageAccessApiStatus::kAccessViaAPI,
            get_all_cookies_options(),
        );
        assert_cookies(&cookies, &[("cookie-name", "cookie-value")]);
        assert!(!f.received_bad_from(&local));

        let enabled = local.cookies_enabled_for(
            &default_url_with_path(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kAccessViaAPI,
            false,
        );
        assert!(!f.received_bad_from(&local));
        assert!(enabled);
    }
}

#[test]
fn strips_storage_access_grant_eligible_override() {
    // StripsStorageAccessGrantEligibleOverride: the constructor drops
    // kStorageAccessGrantEligible, so kNone cannot use the grant.
    for_each_parameter_set(|f| {
        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");
        f.change_settings(block_third_party_with_storage_access);
        let local = RestrictedCookieManager::new(
            f.role,
            f.store.clone(),
            f.settings.clone(),
            default_origin(),
            third_party_isolation_info(),
            CookieSettingOverrides::from([CookieSettingOverride::StorageAccessGrantEligible]),
            f.devtools.clone(),
            false,
            true,
            Some(Box::new(RecordingObserver {
                ops: f.recorded.clone(),
            })),
            None,
        );

        let cookies = storage_cookies(
            f,
            &local,
            StorageAccessApiStatus::kNone,
            get_all_cookies_options(),
        );
        assert!(cookies.is_empty());

        let cookies = storage_cookies(
            f,
            &local,
            StorageAccessApiStatus::kAccessViaAPI,
            get_all_cookies_options(),
        );
        assert_cookies(&cookies, &[("cookie-name", "cookie-value")]);
    });
}

#[test]
fn get_all_for_url_skip_access_notification() {
    // GetAllForUrlSkipAccessNotification: a read whose access results do not
    // change is not reported again.
    for_each_parameter_set(|f| {
        f.set_session_cookie("cookie1", "value1", "example.com", "/");
        f.set_session_cookie("cookie2", "value2", "example.com", "/");
        f.set_session_cookie("cookie3", "value3", "example.com", "/");

        let cookies = f.get_all_for_default_url(get_all_cookies_options());
        assert_eq!(cookies.len(), 3);
        let ops = f.recorded_activity(&f.service);
        assert_default_reads(
            &ops,
            &[
                ("cookie1=value1", true),
                ("cookie2=value2", true),
                ("cookie3=value3", true),
            ],
        );
        f.clear_recorded();

        // Modify one of the cookies and do another get.
        f.set_session_cookie("cookie2", "updated-value2", "example.com", "/");
        let cookies = f.get_all_for_default_url(get_all_cookies_options());
        assert_eq!(cookies.len(), 3);

        // There should only be an access notification for the modified cookie.
        let ops = f.recorded_activity(&f.service);
        assert_default_reads(&ops, &[("cookie2=updated-value2", true)]);
    });
}

#[test]
fn get_all_for_url_cant_skip_access_notification_for_too_many_cookies() {
    // GetAllForUrlCantSkipAccessNotificationForTooManyCookies: more cookies
    // than the access cache holds are reported on every read.
    for_each_parameter_set(|f| {
        for i in 0..101 {
            f.set_session_cookie(&format!("cookie{i}"), "value1", "example.com", "/");
        }
        for _ in 0..2 {
            let cookies = f.get_all_for_default_url(get_all_cookies_options());
            assert_eq!(cookies.len(), 101);
            let ops = f.recorded_activity(&f.service);
            assert_eq!(ops.len(), 101);
            f.clear_recorded();
        }
    });
}

#[test]
fn get_cookies_string_from_wrong_origin() {
    // GetCookiesStringFromWrongOrigin: a URL of another origin is a bad
    // message, and the reply has no cookies and no version.
    for_each_parameter_set(|f| {
        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");
        f.set_session_cookie("cookie-name-2", "cookie-value-2", "example.com", "/");
        f.set_session_cookie(
            "other-cookie-name",
            "other-cookie-value",
            "notexample.com",
            "/",
        );

        f.expect_bad_message("Incorrect url origin");
        let reply = get_cookies_string(
            &f.service,
            &other_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            false,
        );
        assert!(f.received_bad_message());
        assert!(cookies_of(&reply).is_empty());
        assert_eq!(
            reply.version,
            crate::restricted_cookie_manager::INVALID_COOKIE_VERSION
        );
        assert!(reply.region.is_none());

        // One more time but also requesting some shared memory.
        let reply = get_cookies_string(
            &f.service,
            &other_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            true,
        );
        assert!(f.received_bad_message());
        assert!(cookies_of(&reply).is_empty());
        assert_eq!(
            reply.version,
            crate::restricted_cookie_manager::INVALID_COOKIE_VERSION
        );
        assert!(reply.region.is_none());
    });
}

#[test]
fn get_cookies_string_from_opaque_origin() {
    // GetCookiesStringFromOpaqueOrigin.
    for_each_parameter_set(|f| {
        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");
        f.override_origin(Origin::default());

        f.expect_bad_message("Access is denied in this context");
        let reply = get_cookies_string(
            &f.service,
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            true,
        );
        assert!(f.received_bad_message());
        assert_eq!(cookies_of(&reply), "");
        assert_eq!(
            reply.version,
            crate::restricted_cookie_manager::INVALID_COOKIE_VERSION
        );
        assert!(reply.region.is_none());
    });
}

#[test]
fn get_all_ad_tagged() {
    // GetAllAdTagged: the access notification says whether the read is tagged.
    for_each_parameter_set(|f| {
        f.override_isolation(other_isolation_info());
        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");

        let cookies = f.get_all_for_url_full(
            &f.service,
            &default_url_with_path(),
            &SiteForCookies::default(),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            name_options("cookie-name", StartsWith),
            true,
            false,
            false,
        );
        assert_eq!(cookies.len(), 1);
        let ops = f.recorded_activity(&f.service);
        assert!(ops.last().is_some_and(|op| op.is_ad_tagged));
        f.clear_recorded();

        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");
        let _ = f.get_all_for_url_full(
            &f.service,
            &default_url_with_path(),
            &SiteForCookies::default(),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            name_options("cookie-name", StartsWith),
            false,
            false,
            false,
        );
        let ops = f.recorded_activity(&f.service);
        assert!(ops.last().is_some_and(|op| !op.is_ad_tagged));
    });
}

#[test]
fn set_cookie_ad_tagged() {
    // SetCookieAdTagged: a write from an ad-tagged call is reported as tagged.
    for_each_parameter_set(|f| {
        f.override_isolation(other_isolation_info());
        set_cookie_from_string_via(
            &f.service,
            &default_url_with_path(),
            &SiteForCookies::default(),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            true,
            false,
            "cookie-name=cookie-value;path=/",
        );
        let ops = f.recorded_activity(&f.service);
        assert!(ops.last().is_some_and(|op| op.is_ad_tagged));
        f.clear_recorded();

        set_cookie_from_string_via(
            &f.service,
            &default_url_with_path(),
            &SiteForCookies::default(),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            false,
            false,
            "cookie-name=cookie-value;path=/",
        );
        let ops = f.recorded_activity(&f.service);
        assert!(ops.last().is_some_and(|op| !op.is_ad_tagged));
    });
}
