// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `RestrictedCookieManagerTest` for partitioned cookies: the
//! partition key that a cookie gets from the context it is set in.

use super::part_set::internal_isolation;
use super::*;

use chromium_base::token::{SystemRandom, UnguessableToken};
use chromium_mojom::services::network::public::mojom::restricted_cookie_manager::RestrictedCookiePartition as RestrictedCookiePartition_m;
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s2::network_isolation_partition::NetworkIsolationPartition as Nip;
use net_base_s3::network_isolation_key::NetworkIsolationKey;
use net_base_s4::isolation_info::RequestType;
use net_cookies_s2::cookie_partition_key::AncestorChainBit;

/// The parameters of a partitioned cookie named `name` with the value `value`.
fn partitioned_params(name: &str, value: &str) -> RestrictedCanonicalCookieParams {
    let mut params = canonical_params(name, value, "", true, false);
    params.partitioned = RestrictedCookiePartition_m::PARTITIONED;
    params
}

#[test]
fn partition_key_from_script() {
    // PartitionKeyFromScript: a partitioned cookie written by a script gets the
    // partition key of the top-level site it is written in.
    for_each_parameter_set(|f| {
        let cookie_url = gurl("https://example.com");
        let top_url = gurl("https://foo.com");
        let top_origin = Origin::create(&Url::default(), &top_url);
        let site = site_of(&f.settings, &top_url);
        f.override_isolation(internal_isolation(&f.settings, &top_origin));

        assert!(set_canonical_via_service(
            &f.service,
            &partitioned_params("__Host-foo", "bar"),
            &cookie_url,
            &site,
            &top_origin,
            StorageAccessApiStatus::kNone,
        ));

        let cookies = f.get_all_for_url(&cookie_url, &site, &top_origin, get_all_cookies_options());
        assert_cookies(&cookies, &[("__Host-foo", "bar")]);
        assert!(cookies[0].is_partitioned());
        let expected = CookiePartitionKey::from_url_for_testing(
            &Url::default(),
            &*test_suffix_list(),
            &top_url,
            AncestorChainBit::CrossSite,
            None,
        );
        assert_eq!(cookies[0].partition_key(), Some(&expected));
    });
}

#[test]
fn partition_key_with_nonce_set_partitioned_cookie() {
    // PartitionKeyWithNonce_SetPartitionedCookie: partitioned cookies set in a
    // nonced context use that nonced partition key, whatever they were set with.
    for_each_parameter_set(|f| {
        let cookie_url = gurl("https://example.com");
        let top_url = gurl("https://foo.com");
        let top_origin = Origin::create(&Url::default(), &top_url);
        let site = site_of(&f.settings, &top_url);
        let nonce = UnguessableToken::create(&SystemRandom);
        let nonced = IsolationInfo::create(
            &Url::default(),
            &*test_suffix_list(),
            RequestType::MainFrame,
            top_origin.clone(),
            top_origin.clone(),
            site.clone(),
            Some(nonce),
            Nip::General,
            None,
        );
        let nik = NetworkIsolationKey::new(
            SchemefulSite::from_origin(&Url::default(), &*test_suffix_list(), &top_origin),
            SchemefulSite::from_origin(&Url::default(), &*test_suffix_list(), &top_origin),
            Some(nonce),
            Nip::General,
        )
        .expect("the nonce is not zero");
        let nonced_key = CookiePartitionKey::from_network_isolation_key(
            &Url::default(),
            &*test_suffix_list(),
            &nik,
            nonced.site_for_cookies(),
            &SchemefulSite::from_origin(&Url::default(), &*test_suffix_list(), &top_origin),
            nonced.is_main_frame_request(),
        );

        f.override_isolation(nonced);
        assert!(set_canonical_via_service(
            &f.service,
            &partitioned_params("__Host-structured", "foo"),
            &cookie_url,
            &site,
            &top_origin,
            StorageAccessApiStatus::kNone,
        ));
        set_cookie_from_string_via(
            &f.service,
            &cookie_url,
            &site,
            &top_origin,
            StorageAccessApiStatus::kNone,
            false,
            false,
            "__Host-via_string=bar; Secure; SameSite=None; Path=/; Partitioned",
        );

        let mut cookies =
            f.get_all_for_url(&cookie_url, &site, &top_origin, get_all_cookies_options());
        cookies.sort_by(|a, b| a.name().cmp(b.name()));
        assert_eq!(cookies.len(), 2);
        assert_eq!(cookies[0].name(), "__Host-structured");
        assert_eq!(cookies[1].name(), "__Host-via_string");
        assert_eq!(cookies[0].partition_key(), nonced_key.as_ref());
        assert_eq!(cookies[1].partition_key(), nonced_key.as_ref());
    });
}

/// `CanonicalCookie::CreateForTesting(url, line, now, kOther, nullopt, key)`
/// with the environment of `settings`.
fn cookie_for_testing(
    settings: &CookieSettings,
    url: &GURL,
    line: &str,
    key: Option<CookiePartitionKey>,
) -> CanonicalCookie {
    let deps = Url::default();
    let idna = NoIdna;
    let histograms = Histograms::default();
    let should_record = never_record;
    let env = env_for(settings, &deps, &idna, &histograms, &should_record);
    CanonicalCookie::create_for_testing(
        &env,
        url,
        line,
        system_now(),
        CookieSourceType::Other,
        None,
        key,
        None,
    )
    .expect("the cookie line is valid")
}

/// `CookiePartitionKey::FromNetworkIsolationKey` of `isolation` for a request
/// to `url`.
fn partition_key_of(isolation: &IsolationInfo, url: &GURL) -> Option<CookiePartitionKey> {
    CookiePartitionKey::from_network_isolation_key(
        &Url::default(),
        &*test_suffix_list(),
        isolation.network_isolation_key(),
        isolation.site_for_cookies(),
        &SchemefulSite::from_url(&Url::default(), &*test_suffix_list(), url),
        isolation.is_main_frame_request(),
    )
}

#[test]
fn partitioned_cookies() {
    // PartitionedCookies: a partitioned cookie is seen, and its changes are
    // seen, only in the top-level site that it was set in.
    for_each_parameter_set(|f| {
        let cookie_url = gurl("https://example.com");
        let top_url = gurl("https://sub.foo.com");
        let site = site_of(&f.settings, &top_url);
        let top_origin = Origin::create(&Url::default(), &top_url);
        let isolation = internal_isolation(&f.settings, &top_origin);
        f.override_isolation(isolation.clone());
        set_cookie_from_string_via(
            &f.service,
            &cookie_url,
            &site,
            &top_origin,
            StorageAccessApiStatus::kNone,
            false,
            false,
            "__Host-foo=bar; Secure; SameSite=None; Path=/; Partitioned",
        );

        {
            // A request from the same top-level site.
            let cookies =
                f.get_all_for_url(&cookie_url, &site, &top_origin, get_all_cookies_options());
            assert_eq!(cookies.len(), 1);
            assert!(cookies[0].is_partitioned());
            let expected = CookiePartitionKey::from_url_for_testing(
                &Url::default(),
                &*test_suffix_list(),
                &gurl("https://foo.com"),
                AncestorChainBit::CrossSite,
                None,
            );
            assert_eq!(cookies[0].partition_key(), Some(&expected));
            assert_eq!(cookies[0].name(), "__Host-foo");
            assert_eq!(cookies[0].source_type(), CookieSourceType::Script);

            let listener = f.add_listener(
                &cookie_url,
                &site,
                &top_origin,
                StorageAccessApiStatus::kNone,
            );

            // Update partitioned cookie Max-Age: None -> 7200.
            let cookie = cookie_for_testing(
                &f.settings,
                &cookie_url,
                "__Host-foo=bar; Secure; SameSite=None; Path=/; Partitioned; Max-Age=7200",
                partition_key_of(&isolation, &cookie_url),
            );
            assert!(f.set_canonical_cookie(&cookie, "https", false));

            // The listener of this top-level site sees the change.
            assert_eq!(listener.changes.borrow().len(), 1);
        }

        {
            // A request from another top-level site.
            let other_url = gurl("https://foo.bar.com");
            let other_site = site_of(&f.settings, &other_url);
            let other_origin = Origin::create(&Url::default(), &other_url);
            let other_isolation = internal_isolation(&f.settings, &other_origin);
            f.override_isolation(other_isolation);

            let cookies = f.get_all_for_url(
                &cookie_url,
                &other_site,
                &other_origin,
                get_all_cookies_options(),
            );
            assert!(cookies.is_empty());

            let listener = f.add_listener(
                &cookie_url,
                &other_site,
                &other_origin,
                StorageAccessApiStatus::kNone,
            );

            // The second listener is registered with the original isolation, so
            // its change tells that the first one was either called or skipped.
            f.override_isolation(isolation.clone());
            let second_listener = f.add_listener(
                &cookie_url,
                &site,
                &top_origin,
                StorageAccessApiStatus::kNone,
            );

            // Update partitioned cookie Max-Age: 7200 -> 3600.
            let cookie = cookie_for_testing(
                &f.settings,
                &cookie_url,
                "__Host-foo=bar; Secure; SameSite=None; Path=/; Partitioned; Max-Age=3600",
                partition_key_of(&isolation, &cookie_url),
            );
            assert!(f.set_canonical_cookie(&cookie, "https", false));

            // The listener of the other top-level site sees no change.
            assert!(!second_listener.changes.borrow().is_empty());
            assert!(listener.changes.borrow().is_empty());
        }
    });
}

#[test]
fn partition_key_with_nonce_set_unpartitioned_cookie() {
    // PartitionKeyWithNonce_SetUnpartitionedCookie: unpartitioned cookies set in
    // a nonced context become partitioned cookies of that nonced partition. They
    // are not seen outside the nonced partition.
    for_each_parameter_set(|f| {
        let cookie_url = gurl("https://example.com");
        let top_url = gurl("https://foo.com");
        let site = site_of(&f.settings, &top_url);
        let top_origin = Origin::create(&Url::default(), &top_url);
        let nonce = UnguessableToken::create(&SystemRandom);
        let nonced = IsolationInfo::create(
            &Url::default(),
            &*test_suffix_list(),
            RequestType::MainFrame,
            top_origin.clone(),
            top_origin.clone(),
            site.clone(),
            Some(nonce),
            Nip::General,
            None,
        );
        let nik = NetworkIsolationKey::new(
            SchemefulSite::from_origin(&Url::default(), &*test_suffix_list(), &top_origin),
            SchemefulSite::from_origin(&Url::default(), &*test_suffix_list(), &top_origin),
            Some(nonce),
            Nip::General,
        )
        .expect("the nonce is not zero");
        let nonced_key = CookiePartitionKey::from_network_isolation_key(
            &Url::default(),
            &*test_suffix_list(),
            &nik,
            nonced.site_for_cookies(),
            &SchemefulSite::from_origin(&Url::default(), &*test_suffix_list(), &top_origin),
            nonced.is_main_frame_request(),
        );
        let unnonced = internal_isolation(&f.settings, &top_origin);

        f.override_isolation(nonced.clone());
        assert!(set_canonical_via_service(
            &f.service,
            &canonical_params("__Host-structured", "val", "", true, false),
            &cookie_url,
            &site,
            &top_origin,
            StorageAccessApiStatus::kNone,
        ));
        set_cookie_from_string_via(
            &f.service,
            &cookie_url,
            &site,
            &top_origin,
            StorageAccessApiStatus::kNone,
            false,
            false,
            "__Host-via_string=val; Secure; SameSite=None; Path=/",
        );

        let mut cookies =
            f.get_all_for_url(&cookie_url, &site, &top_origin, get_all_cookies_options());
        cookies.sort_by(|a, b| a.name().cmp(b.name()));
        assert_eq!(cookies.len(), 2);
        assert_eq!(cookies[0].name(), "__Host-structured");
        assert_eq!(cookies[1].name(), "__Host-via_string");
        assert_eq!(cookies[0].partition_key(), nonced_key.as_ref());
        assert_eq!(cookies[1].partition_key(), nonced_key.as_ref());

        {
            // The unnonced partition cannot see the cookies or observe changes.
            f.override_isolation(unnonced.clone());
            let cookies =
                f.get_all_for_url(&cookie_url, &site, &top_origin, get_all_cookies_options());
            assert!(cookies.is_empty());

            let listener = f.add_listener(
                &cookie_url,
                &site,
                &top_origin,
                StorageAccessApiStatus::kNone,
            );

            f.override_isolation(nonced.clone());
            let second_listener = f.add_listener(
                &cookie_url,
                &site,
                &top_origin,
                StorageAccessApiStatus::kNone,
            );

            // Update cookie Max-Age: None -> 7200.
            let cookie = cookie_for_testing(
                &f.settings,
                &cookie_url,
                "__Host-structured=; Secure; SameSite=None; Path=/; Max-Age=7200",
                nonced_key.clone(),
            );
            assert!(f.set_canonical_cookie(&cookie, "https", false));

            assert!(!second_listener.changes.borrow().is_empty());
            assert!(listener.changes.borrow().is_empty());
        }

        {
            // The nonced partition cannot observe changes to the unnonced
            // partition and to unpartitioned cookies.
            f.override_isolation(unnonced.clone());
            let unpartitioned = cookie_for_testing(
                &f.settings,
                &cookie_url,
                "__Host-unpartitioned=123; Secure; SameSite=None; Path=/;",
                None,
            );
            assert!(f.set_canonical_cookie(&unpartitioned, "https", false));
            assert!(set_canonical_via_service(
                &f.service,
                &partitioned_params("__Host-bar", "baz"),
                &cookie_url,
                &site,
                &top_origin,
                StorageAccessApiStatus::kNone,
            ));

            f.override_isolation(nonced.clone());
            // The nonced partition sees its own partitioned cookies only.
            let mut seen =
                f.get_all_for_url(&cookie_url, &site, &top_origin, get_all_cookies_options());
            seen.sort_by(|a, b| a.name().cmp(b.name()));
            assert_eq!(seen.len(), 2);
            assert_eq!(seen[0].name(), "__Host-structured");
            assert_eq!(seen[1].name(), "__Host-via_string");

            let listener = f.add_listener(
                &cookie_url,
                &site,
                &top_origin,
                StorageAccessApiStatus::kNone,
            );

            f.override_isolation(unnonced.clone());
            let second_listener = f.add_listener(
                &cookie_url,
                &site,
                &top_origin,
                StorageAccessApiStatus::kNone,
            );

            // Update unpartitioned cookie Max-Age: None -> 7200.
            let cookie = cookie_for_testing(
                &f.settings,
                &cookie_url,
                "__Host-unpartitioned=123; Secure; SameSite=None; Path=/; Max-Age=7200",
                None,
            );
            assert!(f.set_canonical_cookie(&cookie, "https", false));
            assert!(!second_listener.changes.borrow().is_empty());
            assert!(listener.changes.borrow().is_empty());

            // Update unnonced partitioned cookie Max-Age: None -> 7200.
            let cookie = cookie_for_testing(
                &f.settings,
                &cookie_url,
                "__Host-bar=baz; Secure; SameSite=None; Path=/; Partitioned; Max-Age=7200",
                None,
            );
            assert!(f.set_canonical_cookie(&cookie, "https", false));
            assert!(!second_listener.changes.borrow().is_empty());
            assert!(listener.changes.borrow().is_empty());
        }
    });
}
