// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/ash/floating_sso/cookie_sync_conversions.{h,cc}`: the
//! conversions between a `CanonicalCookie` and the Sync `CookieSpecifics`
//! proto.
//!
//! The C++ functions read the cookie flags and the partition key without an
//! environment. Here the conversions take the `CookieEnv` that the cookie
//! code needs: the secure flag depends on the scheme-bound feature, and the
//! partition key is parsed with the URL functions and the public suffix list.
//!
//! ## Differences from the C++
//! - An unknown value of a proto enum maps to the enum's first value, which is
//!   the default that the C++ proto getters return for an unset field.
//! - A `CHECK` in `ToSyncProto` becomes a `None` result.

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::sync::protocol::cookie_specifics::{
    CookieSpecifics, CookieSpecifics_CookiePriority, CookieSpecifics_CookieSameSite,
    CookieSpecifics_CookieSourceScheme, CookieSpecifics_CookieSourceType,
    CookieSpecifics_SerializedCookiePartitionKey,
};
use net_cookies_s1::canonical_cookie::{CanonicalCookie, CanonicalCookieFromStorageCallSite};
use net_cookies_s1::cookie_util::CookieEnv;
use net_cookies_s2::cookie_constants::{
    CookiePriority, CookieSameSite, CookieSourceScheme, CookieSourceType,
};
use net_cookies_s2::cookie_partition_key::CookiePartitionKey;
use url_s2::url_util::UrlFunctions;

/// `DeserializeTime`: `base::Time::FromDeltaSinceWindowsEpoch`.
fn deserialize_time(proto_time: i64) -> Time {
    Time::from_origin(TimeDelta::from_micros(proto_time))
}

fn cookie_same_site_from_proto_enum(proto_enum: CookieSpecifics_CookieSameSite) -> CookieSameSite {
    match proto_enum.0 {
        1 => CookieSameSite::NoRestriction,
        2 => CookieSameSite::LaxMode,
        3 => CookieSameSite::StrictMode,
        _ => CookieSameSite::Unspecified,
    }
}

fn proto_enum_from_cookie_same_site(same_site: CookieSameSite) -> CookieSpecifics_CookieSameSite {
    match same_site {
        CookieSameSite::Unspecified => CookieSpecifics_CookieSameSite::UNSPECIFIED,
        CookieSameSite::NoRestriction => CookieSpecifics_CookieSameSite::NO_RESTRICTION,
        CookieSameSite::LaxMode => CookieSpecifics_CookieSameSite::LAX_MODE,
        CookieSameSite::StrictMode => CookieSpecifics_CookieSameSite::STRICT_MODE,
    }
}

fn cookie_priority_from_proto_enum(proto_enum: CookieSpecifics_CookiePriority) -> CookiePriority {
    match proto_enum.0 {
        1 => CookiePriority::Low,
        2 => CookiePriority::Medium,
        3 => CookiePriority::High,
        _ => CookiePriority::Medium,
    }
}

fn proto_enum_from_cookie_priority(priority: CookiePriority) -> CookieSpecifics_CookiePriority {
    match priority {
        CookiePriority::Low => CookieSpecifics_CookiePriority::LOW,
        CookiePriority::Medium => CookieSpecifics_CookiePriority::MEDIUM,
        CookiePriority::High => CookieSpecifics_CookiePriority::HIGH,
    }
}

fn cookie_source_scheme_from_proto_enum(
    proto_enum: CookieSpecifics_CookieSourceScheme,
) -> CookieSourceScheme {
    match proto_enum.0 {
        1 => CookieSourceScheme::NonSecure,
        2 => CookieSourceScheme::Secure,
        _ => CookieSourceScheme::Unset,
    }
}

fn proto_enum_from_cookie_source_scheme(
    source_scheme: CookieSourceScheme,
) -> CookieSpecifics_CookieSourceScheme {
    match source_scheme {
        CookieSourceScheme::Unset => CookieSpecifics_CookieSourceScheme::UNSET,
        CookieSourceScheme::NonSecure => CookieSpecifics_CookieSourceScheme::NON_SECURE,
        CookieSourceScheme::Secure => CookieSpecifics_CookieSourceScheme::SECURE,
    }
}

fn cookie_source_type_from_proto_enum(
    proto_enum: CookieSpecifics_CookieSourceType,
) -> CookieSourceType {
    match proto_enum.0 {
        1 => CookieSourceType::HTTP,
        2 => CookieSourceType::Script,
        _ => CookieSourceType::Other,
    }
}

fn proto_enum_from_cookie_source_type(
    source_type: CookieSourceType,
) -> CookieSpecifics_CookieSourceType {
    match source_type {
        CookieSourceType::HTTP => CookieSpecifics_CookieSourceType::HTTP,
        CookieSourceType::Script => CookieSpecifics_CookieSourceType::SCRIPT,
        CookieSourceType::Other => CookieSpecifics_CookieSourceType::OTHER,
    }
}

/// `ToMicrosSinceWindowsEpoch`: the time format used in `CookieSpecifics`.
pub fn to_micros_since_windows_epoch(time: Time) -> i64 {
    time.since_origin().in_micros()
}

/// `FromSyncProto`: the cookie that `proto` holds, or `None` if some member
/// of `proto` cannot be deserialized or the cookie is not canonical.
pub fn from_sync_proto<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    proto: &CookieSpecifics,
) -> Option<CanonicalCookie> {
    let partition_key_proto = proto.partition_key();
    let partition_key: Option<CookiePartitionKey> = CookiePartitionKey::from_storage(
        env.deps,
        env.suffixes,
        partition_key_proto.top_level_site(),
        partition_key_proto.has_cross_site_ancestor(),
    )
    .ok()?;

    // Returns None if the resulting cookie is not canonical.
    // ATTENTION: If you change this code after changing something in
    // `CanonicalCookie`, make sure that the changes are fully reflected in
    // components/sync/protocol/cookie_specifics.proto and in `to_sync_proto`
    // below.
    CanonicalCookie::from_storage(
        env,
        proto.name().to_owned(),
        proto.value().to_owned(),
        proto.domain().to_owned(),
        proto.path().to_owned(),
        deserialize_time(proto.creation_time_windows_epoch_micros()),
        deserialize_time(proto.expiry_time_windows_epoch_micros()),
        deserialize_time(proto.last_access_time_windows_epoch_micros()),
        deserialize_time(proto.last_update_time_windows_epoch_micros()),
        proto.secure(),
        proto.httponly(),
        cookie_same_site_from_proto_enum(proto.site_restrictions()),
        cookie_priority_from_proto_enum(proto.priority()),
        partition_key,
        cookie_source_scheme_from_proto_enum(proto.source_scheme()),
        proto.source_port(),
        cookie_source_type_from_proto_enum(proto.source_type()),
        CanonicalCookieFromStorageCallSite::ChromeOsCookieSyncConversions,
    )
}

/// `SerializedKey`: the string form of `cookie.StrictlyUniqueKey()` that is
/// used as the client tag in Sync. `None` if the partition key cannot be
/// serialized.
pub fn serialized_key<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    cookie: &CanonicalCookie,
) -> Option<String> {
    let serialized_partition_key =
        CookiePartitionKey::serialize(env.deps, cookie.partition_key()).ok()?;

    let strict_unique_key = cookie.strictly_unique_key();
    // The source scheme and the port are always set in a strict key.
    let source_scheme = strict_unique_key.source_scheme()?;
    let source_port = strict_unique_key.port()?;

    // We just concatenate all involved strings.
    let mut serialized_key = String::new();
    serialized_key.push_str(serialized_partition_key.top_level_site());
    serialized_key.push_str(if serialized_partition_key.has_cross_site_ancestor() {
        "true"
    } else {
        "false"
    });
    serialized_key.push_str(strict_unique_key.name());
    serialized_key.push_str(strict_unique_key.domain());
    serialized_key.push_str(strict_unique_key.path());
    serialized_key.push_str(&(source_scheme as i32).to_string());
    serialized_key.push_str(&source_port.to_string());
    Some(serialized_key)
}

/// `ToSyncProto`: the proto of `cookie`, or `None` if some member of the
/// cookie cannot be serialized.
pub fn to_sync_proto<D: UrlFunctions>(
    env: &CookieEnv<'_, D>,
    cookie: &CanonicalCookie,
) -> Option<CookieSpecifics> {
    let serialized_partition_key =
        CookiePartitionKey::serialize(env.deps, cookie.partition_key()).ok()?;

    // The only way for this to have no value is when the partition key
    // cannot be serialized, and that was handled above.
    let serialized_key = serialized_key(env, cookie)?;

    Some(CookieSpecifics {
        unique_key: Some(serialized_key),
        name: Some(cookie.name().to_owned()),
        value: Some(cookie.value().to_owned()),
        domain: Some(cookie.domain().to_owned()),
        path: Some(cookie.path().to_owned()),
        creation_time_windows_epoch_micros: Some(to_micros_since_windows_epoch(
            cookie.creation_date(),
        )),
        expiry_time_windows_epoch_micros: Some(to_micros_since_windows_epoch(cookie.expiry_date())),
        last_access_time_windows_epoch_micros: Some(to_micros_since_windows_epoch(
            cookie.last_access_date(),
        )),
        last_update_time_windows_epoch_micros: Some(to_micros_since_windows_epoch(
            cookie.last_update_date(),
        )),
        secure: Some(cookie.is_secure(env)),
        httponly: Some(cookie.is_http_only()),
        site_restrictions: Some(proto_enum_from_cookie_same_site(cookie.same_site())),
        priority: Some(proto_enum_from_cookie_priority(cookie.priority())),
        source_scheme: Some(proto_enum_from_cookie_source_scheme(cookie.source_scheme())),
        partition_key: Some(CookieSpecifics_SerializedCookiePartitionKey {
            top_level_site: Some(serialized_partition_key.top_level_site().to_owned()),
            has_cross_site_ancestor: Some(serialized_partition_key.has_cross_site_ancestor()),
            unknown_fields: Vec::new(),
        }),
        source_port: Some(cookie.source_port()),
        source_type: Some(proto_enum_from_cookie_source_type(cookie.source_type())),
        unknown_fields: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;
    use chromium_base::metrics::Histograms;
    use chromium_base::token::{SystemRandom, UnguessableToken};
    use net_base_s1::registry_controlled_domain::RuleList;
    use net_cookies_s1::cookie_util::CookieEnv;
    use net_cookies_s2::cookie_constants::CookieSourceType;
    use net_cookies_s2::cookie_inclusion_status::CookieInclusionStatus;
    use net_cookies_s2::cookie_partition_key::AncestorChainBit;
    use third_party_api::icu::Idna;
    use url_parse_s1::Url;
    use url_s2::gurl::GURL;

    /// IDNA without ICU: no host that is not ASCII can be converted.
    struct NoIdna;

    impl Idna for NoIdna {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    /// `cookie_sync_test_util.h`.
    const UNIQUE_KEYS_FOR_TESTS: [&str; 4] = [
        "https://toplevelsite.comtrueFirstNamewww.example.com/baz219",
        "https://toplevelsite.comtrueSecondNamewww.example.com/baz219",
        "https://toplevelsite.comtrueThirdNamewww.example.com/baz219",
        "https://toplevelsite.comtrueFourthNamewww.example.com/baz219",
    ];
    const NAMES_FOR_TESTS: [&str; 4] = ["FirstName", "SecondName", "ThirdName", "FourthName"];
    const VALUE_FOR_TESTS: &str = "TestValue";
    const DOMAIN_FOR_TESTS: &str = "www.example.com";
    const PATH_FOR_TESTS: &str = "/baz";
    const TOP_LEVEL_SITE_FOR_TESTING: &str = "https://toplevelsite.com";
    const URL_FOR_TESTING: &str = "https://www.example.com/test/foo.html";
    const PORT_FOR_TESTS: i32 = 19;

    /// `CreateCookieSpecificsForTest`.
    fn create_cookie_specifics_for_test(
        unique_key: &str,
        name: &str,
        creation_time: Time,
        persistent: bool,
        domain: &str,
    ) -> CookieSpecifics {
        let creation_time_formatted = to_micros_since_windows_epoch(creation_time);
        let expiry_time = if persistent {
            to_micros_since_windows_epoch(creation_time + TimeDelta::from_days(10))
        } else {
            0
        };
        CookieSpecifics {
            unique_key: Some(unique_key.to_owned()),
            name: Some(name.to_owned()),
            value: Some(VALUE_FOR_TESTS.to_owned()),
            domain: Some(domain.to_owned()),
            path: Some(PATH_FOR_TESTS.to_owned()),
            creation_time_windows_epoch_micros: Some(creation_time_formatted),
            expiry_time_windows_epoch_micros: Some(expiry_time),
            last_access_time_windows_epoch_micros: Some(creation_time_formatted),
            last_update_time_windows_epoch_micros: Some(creation_time_formatted),
            secure: Some(true),
            httponly: Some(false),
            site_restrictions: Some(CookieSpecifics_CookieSameSite::UNSPECIFIED),
            priority: Some(CookieSpecifics_CookiePriority::MEDIUM),
            source_scheme: Some(CookieSpecifics_CookieSourceScheme::SECURE),
            partition_key: Some(CookieSpecifics_SerializedCookiePartitionKey {
                top_level_site: Some(TOP_LEVEL_SITE_FOR_TESTING.to_owned()),
                has_cross_site_ancestor: Some(true),
                unknown_fields: Vec::new(),
            }),
            source_port: Some(PORT_FOR_TESTS),
            source_type: Some(CookieSpecifics_CookieSourceType::HTTP),
            unknown_fields: Vec::new(),
        }
    }

    /// `CreatePredefinedCookieSpecificsForTest`.
    fn create_predefined_cookie_specifics_for_test(
        i: usize,
        creation_time: Time,
        persistent: bool,
    ) -> CookieSpecifics {
        assert!(i < NAMES_FOR_TESTS.len());
        create_cookie_specifics_for_test(
            UNIQUE_KEYS_FOR_TESTS[i],
            NAMES_FOR_TESTS[i],
            creation_time,
            persistent,
            DOMAIN_FOR_TESTS,
        )
    }

    /// The state that a `CookieEnv` borrows, as in the cookie tests.
    struct Fixture {
        features: FeatureList,
        histograms: Histograms,
        now: Time,
        deps: Url<'static>,
        idna: NoIdna,
        suffixes: RuleList,
        should_record: Box<dyn Fn() -> bool>,
    }

    impl Fixture {
        fn new(now: Time) -> Self {
            Self {
                features: FeatureList::default(),
                histograms: Histograms::default(),
                now,
                deps: Url::default(),
                idna: NoIdna,
                suffixes: RuleList::new(&["com", "net", "org", "uk", "gov.uk", "de", "vu"], &[]),
                should_record: Box::new(|| true),
            }
        }

        fn env(&self) -> CookieEnv<'_, Url<'static>> {
            CookieEnv {
                deps: &self.deps,
                idna: &self.idna,
                suffixes: &self.suffixes,
                features: &self.features,
                now: self.now,
                histograms: &self.histograms,
                should_record_subsampled: &*self.should_record,
            }
        }
    }

    /// `base::Time::Now()` of the tests: a fixed time in 2022.
    fn fixed_now() -> Time {
        Time::from_origin(TimeDelta::from_secs(13_300_000_000))
    }

    fn gurl(text: &str) -> GURL {
        url_parse_s1::gurl(text)
    }

    // Verify that a cookie can be written to proto and then restored from it
    // without loosing any data.
    #[test]
    fn cookie_to_proto_and_back() {
        let fixture = Fixture::new(fixed_now());
        let env = fixture.env();
        // Partition key is the hardest cookie field to serialize, so
        // make sure that we can handle both partitioned and non-partitioned
        // cookies.
        for is_partitioned in [false, true] {
            let cookie_line = format!(
                "{}={} Path={}; Secure{}",
                NAMES_FOR_TESTS[0],
                VALUE_FOR_TESTS,
                PATH_FOR_TESTS,
                if is_partitioned { "; Partitioned;" } else { "" }
            );
            let creation_time = fixed_now();
            let server_time = None;
            let partition_key = CookiePartitionKey::from_url_for_testing(
                env.deps,
                env.suffixes,
                &gurl(TOP_LEVEL_SITE_FOR_TESTING),
                AncestorChainBit::CrossSite,
                None,
            );
            let cookie = CanonicalCookie::create_for_testing(
                &env,
                &gurl(URL_FOR_TESTING),
                &cookie_line,
                creation_time,
                CookieSourceType::Other,
                server_time,
                Some(partition_key),
                None,
            );

            let cookie = cookie.expect("cookie");
            assert_eq!(cookie.is_partitioned(), is_partitioned);

            let sync_specifics = to_sync_proto(&env, &cookie);

            let sync_specifics = sync_specifics.expect("sync specifics");

            let restored_cookie = from_sync_proto(&env, &sync_specifics);

            let restored_cookie = restored_cookie.expect("restored cookie");

            assert!(restored_cookie.has_equivalent_data_members(&cookie));
        }
    }

    // Verify that reading a cookie from Sync proto and then writing it back
    // without changes results in the same proto.
    #[test]
    fn proto_to_cookie_and_back() {
        let fixture = Fixture::new(fixed_now());
        let env = fixture.env();
        let sync_specifics = create_predefined_cookie_specifics_for_test(0, fixed_now(), false);

        let cookie = from_sync_proto(&env, &sync_specifics);
        let cookie = cookie.expect("cookie");

        let restored_specifics = to_sync_proto(&env, &cookie);
        let restored_specifics = restored_specifics.expect("restored specifics");

        assert_eq!(sync_specifics, restored_specifics);
    }

    // Verify that a cookie with non-serializable partition key can't be
    // saved in a Sync proto.
    #[test]
    fn partition_key_should_be_serializable() {
        let fixture = Fixture::new(fixed_now());
        let env = fixture.env();
        let cookie_line = format!(
            "{}={}; Partitioned; Path={}; Secure",
            NAMES_FOR_TESTS[0], VALUE_FOR_TESTS, PATH_FOR_TESTS
        );
        let creation_time = fixed_now();
        let server_time = None;
        // Partition key with a nonce can't be serialized.
        let partition_key_with_nonce = Some(CookiePartitionKey::from_url_for_testing(
            env.deps,
            env.suffixes,
            &gurl(TOP_LEVEL_SITE_FOR_TESTING),
            AncestorChainBit::CrossSite,
            Some(UnguessableToken::create(&SystemRandom)),
        ));
        let mut status = CookieInclusionStatus::default();
        let cookie = CanonicalCookie::create(
            &env,
            &gurl(URL_FOR_TESTING),
            &cookie_line,
            creation_time,
            server_time,
            partition_key_with_nonce,
            CookieSourceType::HTTP,
            Some(&mut status),
        );

        let cookie = cookie.expect("cookie");

        let sync_specifics = to_sync_proto(&env, &cookie);

        assert!(sync_specifics.is_none());
    }

    // Verify that we don't build a CanonicalCookie object if the cookie
    // saved in Sync proto is not canonical.
    #[test]
    fn non_canonical_cookie_in_proto() {
        let fixture = Fixture::new(fixed_now());
        let env = fixture.env();
        let mut sync_specifics = create_predefined_cookie_specifics_for_test(0, fixed_now(), false);
        // Overwrite creation time to be null while keeping last_access time a valid
        // value. This should result in a failure when trying to build a
        // CanonicalCookie object.
        sync_specifics.creation_time_windows_epoch_micros = Some(0);
        assert!(sync_specifics.last_access_time_windows_epoch_micros() > 0);

        let cookie = from_sync_proto(&env, &sync_specifics);

        assert!(cookie.is_none());
    }
}
