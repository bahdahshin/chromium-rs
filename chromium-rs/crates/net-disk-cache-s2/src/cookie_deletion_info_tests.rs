// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `cookie_deletion_info.rs`, from `cookie_deletion_info_unittest.cc`.

use std::collections::BTreeSet;

use chromium_base::time::{Time, TimeDelta};
use chromium_base::token::{TestRandom, UnguessableToken};
use net_cookies_s1::canonical_cookie::CanonicalCookie;
use net_cookies_s2::cookie_access_params::CookieAccessParams;
use net_cookies_s2::cookie_constants::{
    CookieAccessSemantics, CookiePriority, CookieSameSite, CookieScopeSemantics,
    CookieSourceScheme, CookieSourceType,
};
use net_cookies_s2::cookie_partition_key::{AncestorChainBit, CookiePartitionKey};
use url_parse_s1::gurl;

use super::*;
use crate::test_support::Fixture;

fn now() -> Time {
    Time::from_time_t(1_700_000_000)
}

fn set_of(values: &[&str]) -> BTreeSet<String> {
    values.iter().map(|s| (*s).to_owned()).collect()
}

fn params() -> CookieAccessParams {
    CookieAccessParams {
        access_semantics: CookieAccessSemantics::Unknown,
        scope_semantics: CookieScopeSemantics::Unknown,
        delegate_treats_url_as_trustworthy: false,
    }
}

fn params_trustworthy() -> CookieAccessParams {
    CookieAccessParams {
        delegate_treats_url_as_trustworthy: true,
        ..params()
    }
}

/// `CanonicalCookie::CreateUnsafeCookieForTesting` with the arguments of the
/// C++ tests: last access and last update are `now()`, and the cookie is not
/// HttpOnly.
fn unsafe_cookie(
    name: &str,
    value: &str,
    domain: &str,
    path: &str,
    creation: Time,
    expiration: Time,
    secure: bool,
) -> CanonicalCookie {
    CanonicalCookie::create_unsafe_cookie_for_testing(
        name,
        value,
        domain,
        path,
        creation,
        expiration,
        now(),
        now(),
        secure,
        false,
        CookieSameSite::NoRestriction,
        CookiePriority::Medium,
        CookieSourceType::Other,
        None,
        CookieSourceScheme::Unset,
        -1,
    )
}

/// The cookie of `CookieDeletionInfoMatchName` and the other tests with a
/// `.example.com` domain.
fn example_cookie(name: &str, value: &str) -> CanonicalCookie {
    unsafe_cookie(name, value, ".example.com", "/path", now(), Time::MAX, true)
}

#[test]
fn time_range_values() {
    let range = TimeRange::default();
    assert_eq!(Time::default(), range.start());
    assert_eq!(Time::default(), range.end());

    let test_start = Time::from_time_t(1000);
    let test_end = Time::from_time_t(10000);
    assert_eq!(
        test_start,
        TimeRange::new(test_start, Time::default()).start()
    );
    assert_eq!(
        Time::default(),
        TimeRange::new(test_start, Time::default()).end()
    );
    assert_eq!(test_start, TimeRange::new(test_start, test_end).start());
    assert_eq!(test_end, TimeRange::new(test_start, test_end).end());

    let mut range2 = TimeRange::default();
    range2.set_start(test_start);
    assert_eq!(test_start, range2.start());
    assert_eq!(Time::default(), range2.end());
    range2.set_end(test_end);
    assert_eq!(test_start, range2.start());
    assert_eq!(test_end, range2.end());
}

#[test]
fn time_range_contains() {
    // The default range matches all time values.
    let mut range = TimeRange::default();
    assert!(range.contains(now()));
    assert!(range.contains(Time::MAX));

    // With a start, but no end.
    let test_min_epoch = 1000;
    range.set_start(Time::from_time_t(test_min_epoch));
    assert!(!range.contains(Time::from_origin(TimeDelta::MIN)));
    assert!(!range.contains(Time::from_time_t(test_min_epoch - 1)));
    assert!(range.contains(Time::from_time_t(test_min_epoch)));
    assert!(range.contains(Time::from_time_t(test_min_epoch + 1)));
    assert!(range.contains(Time::MAX));

    // With an end, but no start.
    let test_max_epoch = 10_000_000;
    range = TimeRange::default();
    range.set_end(Time::from_time_t(test_max_epoch));
    assert!(range.contains(Time::from_origin(TimeDelta::MIN)));
    assert!(range.contains(Time::from_time_t(test_max_epoch - 1)));
    assert!(!range.contains(Time::from_time_t(test_max_epoch)));
    assert!(!range.contains(Time::from_time_t(test_max_epoch + 1)));
    assert!(!range.contains(Time::MAX));

    // With both a start and an end.
    range.set_start(Time::from_time_t(test_min_epoch));
    assert!(!range.contains(Time::from_origin(TimeDelta::MIN)));
    assert!(!range.contains(Time::from_time_t(test_min_epoch - 1)));
    assert!(range.contains(Time::from_time_t(test_min_epoch)));
    assert!(range.contains(Time::from_time_t(test_min_epoch + 1)));
    assert!(range.contains(Time::from_time_t(test_max_epoch - 1)));
    assert!(!range.contains(Time::from_time_t(test_max_epoch)));
    assert!(!range.contains(Time::from_time_t(test_max_epoch + 1)));
    assert!(!range.contains(Time::MAX));

    // And where start == end: only that time matches.
    range = TimeRange::new(
        Time::from_time_t(test_min_epoch),
        Time::from_time_t(test_min_epoch),
    );
    assert!(!range.contains(Time::from_origin(TimeDelta::MIN)));
    assert!(!range.contains(Time::from_time_t(test_min_epoch - 1)));
    assert!(range.contains(Time::from_time_t(test_min_epoch)));
    assert!(!range.contains(Time::from_time_t(test_min_epoch + 1)));
}

#[test]
fn cookie_deletion_info_match_session_control() {
    let persistent_cookie = unsafe_cookie(
        "persistent-cookie",
        "persistent-value",
        "persistent-domain",
        "persistent-path",
        now(),
        Time::MAX,
        true,
    );
    let session_cookie = unsafe_cookie(
        "session-cookie",
        "session-value",
        "session-domain",
        "session-path",
        now(),
        Time::default(),
        true,
    );
    let fixture = Fixture::new(now());
    let env = fixture.env();

    let mut delete_info = CookieDeletionInfo::default();
    assert!(delete_info.matches(&env, &persistent_cookie, &params()));
    assert!(delete_info.matches(&env, &session_cookie, &params()));

    delete_info.session_control = SessionControl::PersistentCookies;
    assert!(delete_info.matches(&env, &persistent_cookie, &params()));
    assert!(!delete_info.matches(&env, &session_cookie, &params()));

    delete_info.session_control = SessionControl::SessionCookies;
    assert!(!delete_info.matches(&env, &persistent_cookie, &params()));
    assert!(delete_info.matches(&env, &session_cookie, &params()));
}

#[test]
fn cookie_deletion_info_match_host() {
    let domain_cookie = unsafe_cookie(
        "domain-cookie",
        "domain-cookie-value",
        ".example.com",
        "/path",
        now(),
        Time::MAX,
        true,
    );
    let host_cookie = unsafe_cookie(
        "host-cookie",
        "host-cookie-value",
        "thehost.hosting.com",
        "/path",
        now(),
        Time::MAX,
        true,
    );
    assert!(domain_cookie.is_domain_cookie());
    assert!(host_cookie.is_host_cookie());
    let fixture = Fixture::new(now());
    let env = fixture.env();

    let mut delete_info = CookieDeletionInfo::default();
    assert!(delete_info.matches(&env, &domain_cookie, &params()));
    assert!(delete_info.matches(&env, &host_cookie, &params()));

    delete_info.host = Some("thehost.hosting.com".to_owned());
    assert!(!delete_info.matches(&env, &domain_cookie, &params()));
    assert!(delete_info.matches(&env, &host_cookie, &params()));

    delete_info.host = Some("otherhost.hosting.com".to_owned());
    assert!(!delete_info.matches(&env, &domain_cookie, &params()));
    assert!(!delete_info.matches(&env, &host_cookie, &params()));

    delete_info.host = Some("thehost.otherhosting.com".to_owned());
    assert!(!delete_info.matches(&env, &domain_cookie, &params()));
    assert!(!delete_info.matches(&env, &host_cookie, &params()));
}

#[test]
fn cookie_deletion_info_match_name() {
    let cookie1 = example_cookie("cookie1-name", "cookie1-value");
    let cookie2 = example_cookie("cookie2-name", "cookie2-value");
    let fixture = Fixture::new(now());
    let env = fixture.env();

    let delete_info = CookieDeletionInfo {
        name: Some("cookie1-name".to_owned()),
        ..Default::default()
    };
    assert!(delete_info.matches(&env, &cookie1, &params()));
    assert!(!delete_info.matches(&env, &cookie2, &params()));
}

#[test]
fn cookie_deletion_info_match_value() {
    let cookie1 = example_cookie("cookie1-name", "cookie1-value");
    let cookie2 = example_cookie("cookie2-name", "cookie2-value");
    let fixture = Fixture::new(now());
    let env = fixture.env();

    let delete_info = CookieDeletionInfo {
        value_for_testing: Some("cookie2-value".to_owned()),
        ..Default::default()
    };
    assert!(!delete_info.matches(&env, &cookie1, &params()));
    assert!(delete_info.matches(&env, &cookie2, &params()));
}

#[test]
fn cookie_deletion_info_match_url() {
    let cookie = unsafe_cookie(
        "cookie-name",
        "cookie-value",
        "www.example.com",
        "/path",
        now(),
        Time::MAX,
        true,
    );
    let fixture = Fixture::new(now());
    let env = fixture.env();

    let mut delete_info = CookieDeletionInfo {
        url: Some(gurl("https://www.example.com/path")),
        ..Default::default()
    };
    assert!(delete_info.matches(&env, &cookie, &params()));

    delete_info.url = Some(gurl("https://www.example.com/another/path"));
    assert!(!delete_info.matches(&env, &cookie, &params()));

    // A secure cookie does not match an http:// URL.
    delete_info.url = Some(gurl("http://www.example.com/path"));
    assert!(!delete_info.matches(&env, &cookie, &params()));

    // Unless the delegate treats the URL as trustworthy.
    assert!(delete_info.matches(&env, &cookie, &params_trustworthy()));
}

#[test]
fn cookie_deletion_info_domain_matches_domain() {
    let fixture = Fixture::new(now());
    let env = fixture.env();
    let test_min_epoch = 1000;
    let test_max_epoch = 10_000_000;

    let mut delete_info = CookieDeletionInfo::default();
    delete_info
        .creation_range
        .set_start(Time::from_time_t(test_min_epoch));
    delete_info
        .creation_range
        .set_end(Time::from_time_t(test_max_epoch));

    let create_cookie = |cookie_domain: &str| {
        unsafe_cookie(
            "test-cookie",
            "cookie-value",
            cookie_domain,
            "cookie/path",
            Time::from_time_t(test_min_epoch + 1),
            Time::MAX,
            true,
        )
    };

    // With an empty domain list and the default match action, everything matches.
    assert!(delete_info.matches(&env, &create_cookie("example.com"), &params()));

    let extension_hostname = "mgndgikekgjfcpckkfioiadnlibdjbkf";
    delete_info.domains_and_ips_to_delete =
        Some(set_of(&["example.com", "another.com", "192.168.0.1"]));
    assert!(delete_info.matches(&env, &create_cookie(".example.com"), &params()));
    assert!(delete_info.matches(&env, &create_cookie("example.com"), &params()));
    assert!(delete_info.matches(&env, &create_cookie(".another.com"), &params()));
    assert!(delete_info.matches(&env, &create_cookie("192.168.0.1"), &params()));
    assert!(!delete_info.matches(&env, &create_cookie(".nomatch.com"), &params()));
    assert!(!delete_info.matches(&env, &create_cookie("192.168.0.2"), &params()));
    assert!(!delete_info.matches(&env, &create_cookie(extension_hostname), &params()));
}

#[test]
fn cookie_deletion_info_matches_domain_list() {
    let fixture = Fixture::new(now());
    let env = fixture.env();
    let create_cookie = |cookie_domain: &str| {
        unsafe_cookie(
            "test-cookie",
            "cookie-value",
            cookie_domain,
            "cookie/path",
            now(),
            Time::MAX,
            false,
        )
    };

    let mut delete_info = CookieDeletionInfo::default();
    // With two empty lists (default), any domain matches.
    assert!(delete_info.matches(&env, &create_cookie("anything.com"), &params()));

    // With only a "to delete" list.
    delete_info.domains_and_ips_to_delete = Some(set_of(&["includea.com", "includeb.com"]));
    assert!(delete_info.matches(&env, &create_cookie("includea.com"), &params()));
    assert!(delete_info.matches(&env, &create_cookie("includeb.com"), &params()));
    assert!(!delete_info.matches(&env, &create_cookie("anything.com"), &params()));

    // With only a "to ignore" list.
    delete_info.domains_and_ips_to_delete = None;
    delete_info.domains_and_ips_to_ignore = Some(set_of(&["exclude.com"]));
    assert!(delete_info.matches(&env, &create_cookie("anything.com"), &params()));
    assert!(!delete_info.matches(&env, &create_cookie("exclude.com"), &params()));

    // Now with both lists populated.
    //
    //  +----------------------+
    //  | to_delete            |  outside.com
    //  |                      |
    //  |  left.com  +---------------------+
    //  |            | mid.com | to_ignore |
    //  |            |         |           |
    //  +------------|---------+           |
    //               |           right.com |
    //               |                     |
    //               +---------------------+
    delete_info.domains_and_ips_to_delete = Some(set_of(&["left.com", "mid.com"]));
    delete_info.domains_and_ips_to_ignore = Some(set_of(&["mid.com", "right.com"]));
    assert!(delete_info.matches(&env, &create_cookie("left.com"), &params()));
    assert!(!delete_info.matches(&env, &create_cookie("mid.com"), &params()));
    assert!(!delete_info.matches(&env, &create_cookie("right.com"), &params()));
    assert!(!delete_info.matches(&env, &create_cookie("outside.com"), &params()));

    // An empty list of deleted domains deletes nothing.
    delete_info.domains_and_ips_to_delete = Some(BTreeSet::new());
    delete_info.domains_and_ips_to_ignore = None;
    assert!(!delete_info.matches(&env, &create_cookie("outside.com"), &params()));

    // An empty list of ignored domains deletes everything.
    delete_info.domains_and_ips_to_delete = None;
    delete_info.domains_and_ips_to_ignore = Some(BTreeSet::new());
    assert!(delete_info.matches(&env, &create_cookie("inside.com"), &params()));
}

#[test]
fn matches_with_cookie_access_semantics() {
    let fixture = Fixture::new(now());
    let env = fixture.env();
    // A cookie with an unspecified SameSite.
    let cookie = CanonicalCookie::create_for_testing(
        &env,
        &gurl("https://www.example.com"),
        "cookie=1",
        now(),
        CookieSourceType::Other,
        None,
        None,
        None,
    )
    .expect("cookie is created");

    let delete_info = CookieDeletionInfo {
        url: Some(gurl("https://www.example.com/path")),
        ..Default::default()
    };
    assert!(delete_info.matches(&env, &cookie, &params()));
    for semantics in [
        CookieAccessSemantics::Legacy,
        CookieAccessSemantics::Nonlegacy,
    ] {
        let params = CookieAccessParams {
            access_semantics: semantics,
            scope_semantics: CookieScopeSemantics::Unknown,
            delegate_treats_url_as_trustworthy: false,
        };
        assert!(delete_info.matches(&env, &cookie, &params));
    }
}

#[test]
fn matches_cookie_partition_key_collection() {
    let fixture = Fixture::new(now());
    let env = fixture.env();
    let partition_key = |url: &str| {
        CookiePartitionKey::from_url_for_testing(
            env.deps,
            env.suffixes,
            &gurl(url),
            AncestorChainBit::CrossSite,
            None,
        )
    };
    let key = partition_key("https://www.foo.com");
    let other_key = partition_key("https://www.bar.com");
    let empty_collection = CookiePartitionKeyCollection::default();
    let singleton_collection = CookiePartitionKeyCollection::from_key(key.clone());
    let multiple_keys_collection =
        CookiePartitionKeyCollection::from_keys(BTreeSet::from([key.clone(), other_key.clone()]));
    let all_keys_collection = CookiePartitionKeyCollection::contains_all();
    let other_key_singleton_collection = CookiePartitionKeyCollection::from_key(other_key);

    struct TestCase {
        desc: &'static str,
        filter: CookiePartitionKeyCollection,
        cookie_partition_key: Option<CookiePartitionKey>,
        expects_match: bool,
    }
    let cases = [
        // An unpartitioned cookie always matches.
        TestCase {
            desc: "Unpartitioned empty collection",
            filter: empty_collection.clone(),
            cookie_partition_key: None,
            expects_match: true,
        },
        TestCase {
            desc: "Unpartitioned singleton collection",
            filter: singleton_collection.clone(),
            cookie_partition_key: None,
            expects_match: true,
        },
        TestCase {
            desc: "Unpartitioned multiple keys",
            filter: multiple_keys_collection.clone(),
            cookie_partition_key: None,
            expects_match: true,
        },
        TestCase {
            desc: "Unpartitioned all keys",
            filter: all_keys_collection.clone(),
            cookie_partition_key: None,
            expects_match: true,
        },
        // A partitioned cookie matches only the collections that contain its key.
        TestCase {
            desc: "Partitioned empty collection",
            filter: empty_collection,
            cookie_partition_key: Some(key.clone()),
            expects_match: false,
        },
        TestCase {
            desc: "Partitioned singleton collection",
            filter: singleton_collection,
            cookie_partition_key: Some(key.clone()),
            expects_match: true,
        },
        TestCase {
            desc: "Partitioned multiple keys",
            filter: multiple_keys_collection,
            cookie_partition_key: Some(key.clone()),
            expects_match: true,
        },
        TestCase {
            desc: "Partitioned all keys",
            filter: all_keys_collection,
            cookie_partition_key: Some(key.clone()),
            expects_match: true,
        },
        TestCase {
            desc: "Partitioned mismatched keys",
            filter: other_key_singleton_collection,
            cookie_partition_key: Some(key),
            expects_match: false,
        },
    ];

    for test_case in cases {
        let cookie = CanonicalCookie::create_for_testing(
            &env,
            &gurl("https://www.example.com"),
            "__Host-foo=bar; Secure; Path=/; Partitioned",
            now(),
            CookieSourceType::Other,
            None,
            test_case.cookie_partition_key,
            None,
        )
        .expect("cookie is created");
        let delete_info = CookieDeletionInfo {
            cookie_partition_key_collection: test_case.filter,
            ..Default::default()
        };
        assert_eq!(
            test_case.expects_match,
            delete_info.matches(&env, &cookie, &params()),
            "{}",
            test_case.desc
        );
    }
}

#[test]
fn matches_exclude_unpartitioned_cookies() {
    let fixture = Fixture::new(now());
    let env = fixture.env();
    let foo_key = CookiePartitionKey::from_url_for_testing(
        env.deps,
        env.suffixes,
        &gurl("https://foo.com"),
        AncestorChainBit::CrossSite,
        None,
    );
    let random = TestRandom::default();
    random.0.set(7);
    let nonced_key = CookiePartitionKey::from_url_for_testing(
        env.deps,
        env.suffixes,
        &gurl("https://foo.com"),
        AncestorChainBit::CrossSite,
        Some(UnguessableToken::create(&random)),
    );

    struct TestCase {
        desc: &'static str,
        cookie_partition_key: Option<CookiePartitionKey>,
        partitioned_state_only: bool,
        expects_match: bool,
    }
    let cases = [
        TestCase {
            desc: "Unpartitioned cookie not excluded",
            cookie_partition_key: None,
            partitioned_state_only: false,
            expects_match: true,
        },
        TestCase {
            desc: "Unpartitioned cookie excluded",
            cookie_partition_key: None,
            partitioned_state_only: true,
            expects_match: false,
        },
        TestCase {
            desc: "Partitioned cookie when unpartitioned not excluded",
            cookie_partition_key: Some(foo_key.clone()),
            partitioned_state_only: false,
            expects_match: true,
        },
        TestCase {
            desc: "Partitioned cookie when unpartitioned excluded",
            cookie_partition_key: Some(foo_key),
            partitioned_state_only: true,
            expects_match: true,
        },
        TestCase {
            desc: "Nonced partitioned cookie when unpartitioned not excluded",
            cookie_partition_key: Some(nonced_key.clone()),
            partitioned_state_only: false,
            expects_match: true,
        },
        TestCase {
            desc: "Nonced partitioned cookie when unpartitioned excluded",
            cookie_partition_key: Some(nonced_key),
            partitioned_state_only: true,
            expects_match: true,
        },
    ];

    for test_case in cases {
        let cookie = CanonicalCookie::create_for_testing(
            &env,
            &gurl("https://www.example.com"),
            "__Host-foo=bar; Secure; Path=/; Partitioned",
            now(),
            CookieSourceType::Other,
            None,
            test_case.cookie_partition_key,
            None,
        )
        .expect("cookie is created");
        let delete_info = CookieDeletionInfo {
            partitioned_state_only: test_case.partitioned_state_only,
            ..Default::default()
        };
        assert_eq!(
            test_case.expects_match,
            delete_info.matches(&env, &cookie, &params()),
            "{}",
            test_case.desc
        );
    }
}

#[test]
fn single_matching_registrable_domain() {
    let fixture = Fixture::new(now());
    let env = fixture.env();

    // The default deletion info matches all cookies, so it has no single domain.
    {
        let delete_info = CookieDeletionInfo::default();
        assert_eq!(None, delete_info.single_matching_registrable_domain(&env));
    }

    // `host` names a single host or domain cookie target.
    {
        let mut delete_info = CookieDeletionInfo {
            host: Some("www.example.com".to_owned()),
            ..Default::default()
        };
        assert_eq!(
            Some("example.com".to_owned()),
            delete_info.single_matching_registrable_domain(&env)
        );
        delete_info.host = Some("example.com".to_owned());
        assert_eq!(
            Some("example.com".to_owned()),
            delete_info.single_matching_registrable_domain(&env)
        );
        delete_info.host = Some("192.168.1.1".to_owned());
        assert_eq!(
            Some("192.168.1.1".to_owned()),
            delete_info.single_matching_registrable_domain(&env)
        );
    }

    // `url` constrains the matching cookies to the domain key of the URL.
    {
        let mut delete_info = CookieDeletionInfo {
            url: Some(gurl("https://sub.example.com/path?query=1")),
            ..Default::default()
        };
        assert_eq!(
            Some("example.com".to_owned()),
            delete_info.single_matching_registrable_domain(&env)
        );
        delete_info.url = Some(gurl("invalid-url"));
        assert_eq!(None, delete_info.single_matching_registrable_domain(&env));
    }

    // `domains_and_ips_to_delete` with one canonical domain gives that domain. A
    // subdomain entry or several domains give `None`.
    {
        let mut delete_info = CookieDeletionInfo {
            domains_and_ips_to_delete: Some(set_of(&["example.com"])),
            ..Default::default()
        };
        assert_eq!(
            Some("example.com".to_owned()),
            delete_info.single_matching_registrable_domain(&env)
        );
        delete_info.domains_and_ips_to_delete = Some(set_of(&["www.example.com"]));
        assert_eq!(None, delete_info.single_matching_registrable_domain(&env));
        delete_info.domains_and_ips_to_delete = Some(set_of(&["a.com", "b.com"]));
        assert_eq!(None, delete_info.single_matching_registrable_domain(&env));
    }
}
