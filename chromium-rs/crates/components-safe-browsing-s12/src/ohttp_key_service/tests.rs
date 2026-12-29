// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`super`], ported from `ohttp_key_service_unittest.cc`.
//!
//! The network is [`FakeUrlLoaderFactory`]. The time is the [`TaskQueue`] of
//! the fixture, which moves only when the test moves it. The key configs are
//! parsed by [`FakeKeyConfigs`], which accepts the one suite of the key in the
//! RFC 9458 example and nothing else.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::feature::{Feature, FeatureList};
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_prefs_s2::pref_service::PrefService;
use components_safe_browsing_s2::features::{
    HASH_PREFIX_REAL_TIME_LOOKUPS, HASH_PREFIX_REAL_TIME_LOOKUPS_OHTTP_KEY_SERVICE_FOR_ESB,
    HASH_PREFIX_REAL_TIME_LOOKUPS_SAMPLE_PING,
};
use components_safe_browsing_s3::hash_realtime_utils::GoogleChromeBrandingPretenderForTesting;
use components_safe_browsing_s3::registry::SimplePrefRegistry;
use components_safe_browsing_s3::safe_browsing_prefs::{
    prefs, register_profile_prefs, set_safe_browsing_state, SafeBrowsingState,
};
use components_variations_s1::pref_names::VARIATIONS_COUNTRY;
use net_http_s1::http_status_code::HttpStatusCode;

use super::*;
use crate::test_support::{
    install_simple_url_loader_environment, make_prefs, FakeUrlLoaderFactory,
};

/// The key fetch URL of the feature, without the API key.
const EXPECTED_KEY_FETCH_SERVER_URL: &str =
    "https://www.gstatic.com/ohttp_gateway/hpke_public_keys/v1/sbc_prod";

/// The key of RFC 9458 Appendix A.
fn test_ohttp_key() -> Vec<u8> {
    vec![
        0x01, 0x00, 0x20, 0x31, 0xe1, 0xf0, 0x5a, 0x74, 0x01, 0x02, 0x11, 0x52, //
        0x20, 0xe9, 0xaf, 0x91, 0x8f, 0x73, 0x86, 0x74, 0xae, 0xc9, 0x5f, 0x54, //
        0xdb, 0x6e, 0x04, 0xeb, 0x70, 0x5a, 0xae, 0x8e, 0x79, 0x81, 0x55, 0x00, //
        0x08, 0x00, 0x01, 0x00, 0x01, 0x00, 0x01, 0x00, 0x03,
    ]
}

/// The base64 encoding of [`test_ohttp_key`].
const ENCODED_TEST_OHTTP_KEY: &str = "AQAgMeHwWnQBAhFSIOmvkY9zhnSuyV9U224E63Baro55gVUACAABAAEAAQAD";

/// The valid key with one bit flipped in the public key.
fn test_old_ohttp_key() -> Vec<u8> {
    let mut key = test_ohttp_key();
    if let Some(last) = key.last_mut() {
        *last ^= 1;
    }
    key
}

/// The valid key with another bit flipped in the public key.
fn test_new_ohttp_key() -> Vec<u8> {
    let mut key = test_ohttp_key();
    if let Some(last) = key.last_mut() {
        *last ^= 2;
    }
    key
}

fn test_invalid_ohttp_key() -> Vec<u8> {
    b"invalid_key".to_vec()
}

/// A stand-in for `quiche::ObliviousHttpKeyConfigs`. It parses the encoding of
/// the draft for the one KEM of the RFC example (X25519, 32-byte public keys) and
/// for HKDF-SHA256 with the AES-GCM and ChaCha20 AEADs. Each key config has the
/// key id, the KEM, the public key, and a list of (KDF, AEAD) pairs.
struct FakeKeyConfigs;

impl ObliviousHttpKeyConfigsParser for FakeKeyConfigs {
    fn parse_concatenated_keys(&self, data: &[u8]) -> Option<usize> {
        const X25519: u16 = 0x0020;
        const HKDF_SHA256: u16 = 0x0001;
        let mut rest = data;
        let mut count = 0;
        while !rest.is_empty() {
            let kem = u16::from_be_bytes([*rest.get(1)?, *rest.get(2)?]);
            if kem != X25519 {
                return None;
            }
            let suites_len = usize::from(u16::from_be_bytes([*rest.get(35)?, *rest.get(36)?]));
            if suites_len == 0 || suites_len % 4 != 0 {
                return None;
            }
            let end = 37 + suites_len;
            for suite in rest.get(37..end)?.chunks(4) {
                let [kdf_hi, kdf_lo, aead_hi, aead_lo] = suite else {
                    return None;
                };
                let kdf = u16::from_be_bytes([*kdf_hi, *kdf_lo]);
                let aead = u16::from_be_bytes([*aead_hi, *aead_lo]);
                if kdf != HKDF_SHA256 || !(1..=3).contains(&aead) {
                    return None;
                }
            }
            rest = rest.get(end..)?;
            count += 1;
        }
        Some(count)
    }
}

type Log = Rc<RefCell<Vec<Option<Vec<u8>>>>>;

fn new_log() -> Log {
    Rc::new(RefCell::new(Vec::new()))
}

/// A callback that appends what it is run with to `log`.
fn log_callback(log: &Log) -> Callback {
    let log = log.clone();
    Box::new(move |key| log.borrow_mut().push(key))
}

/// Sets the overrides of `features`, as `ScopedFeatureList::InitWithFeatures`
/// does. The earlier overrides are dropped.
fn init_features(features: &RefCell<FeatureList>, enabled: &[&Feature], disabled: &[&Feature]) {
    let mut list = FeatureList::default();
    for feature in enabled {
        list.set_enabled(feature, true);
    }
    for feature in disabled {
        list.set_enabled(feature, false);
    }
    *features.borrow_mut() = list;
}

/// The settings of a fixture, as the C++ fixture classes set them.
#[derive(Clone, Copy)]
struct Setup {
    hash_prefix_feature: bool,
    esb_feature: bool,
    background_lookups_allowed: bool,
    country: Option<&'static str>,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            hash_prefix_feature: true,
            esb_feature: true,
            background_lookups_allowed: true,
            country: None,
        }
    }
}

/// The C++ `OhttpKeyServiceTest` fixture.
struct Fixture {
    queue: TaskQueue,
    features: Rc<RefCell<FeatureList>>,
    factory: Rc<FakeUrlLoaderFactory>,
    prefs: Rc<PrefService>,
    local_state: Rc<PrefService>,
    country: Rc<RefCell<Option<String>>>,
    histograms: Histograms,
    service: Option<OhttpKeyService>,
    /// Pretends that the build has Google Chrome branding, for the whole test.
    _branding: GoogleChromeBrandingPretenderForTesting,
}

impl Fixture {
    fn new() -> Self {
        Self::with(Setup::default())
    }

    fn with(setup: Setup) -> Self {
        let branding = GoogleChromeBrandingPretenderForTesting::new();
        let queue = TaskQueue::default();
        let features = Rc::new(RefCell::new(FeatureList::default()));
        let mut enabled: Vec<&Feature> = Vec::new();
        let mut disabled: Vec<&Feature> = Vec::new();
        if setup.hash_prefix_feature {
            enabled.push(&HASH_PREFIX_REAL_TIME_LOOKUPS);
        } else {
            disabled.push(&HASH_PREFIX_REAL_TIME_LOOKUPS);
        }
        if setup.esb_feature {
            enabled.push(&HASH_PREFIX_REAL_TIME_LOOKUPS_OHTTP_KEY_SERVICE_FOR_ESB);
        } else {
            disabled.push(&HASH_PREFIX_REAL_TIME_LOOKUPS_OHTTP_KEY_SERVICE_FOR_ESB);
        }
        init_features(&features, &enabled, &disabled);
        let prefs = {
            let features = features.clone();
            make_prefs(move |registry| register_profile_prefs(registry, &features.borrow()))
        };
        let local_state =
            make_prefs(|registry| registry.register_string_pref(VARIATIONS_COUNTRY, "", 0));
        install_simple_url_loader_environment(&queue);
        let country = Rc::new(RefCell::new(setup.country.map(str::to_owned)));
        let mut fixture = Self {
            queue,
            features,
            factory: FakeUrlLoaderFactory::new(),
            prefs,
            local_state,
            country,
            histograms: Histograms::default(),
            service: None,
            _branding: branding,
        };
        fixture.service = Some(fixture.make_service(setup.background_lookups_allowed));
        fixture
    }

    /// A service on this fixture's prefs, network and time.
    fn make_service(&self, background_lookups_allowed: bool) -> OhttpKeyService {
        let country = self.country.clone();
        let deps = OhttpKeyServiceDeps {
            queue: self.queue.clone(),
            url_loader_factory: self.factory.as_factory(),
            pref_service: Some(self.prefs.clone()),
            local_state: Some(self.local_state.clone()),
            features: self.features.clone(),
            country_getter: Box::new(move || country.borrow().clone()),
            api_key: Box::new(String::new),
            key_configs: Rc::new(FakeKeyConfigs),
            histograms: self.histograms.clone(),
        };
        OhttpKeyService::new(deps, background_lookups_allowed)
    }

    fn svc(&self) -> &OhttpKeyService {
        self.service.as_ref().expect("the fixture has a service")
    }

    fn svc_mut(&mut self) -> &mut OhttpKeyService {
        self.service.as_mut().expect("the fixture has a service")
    }

    /// `RunUntilIdle()`.
    fn run(&self) {
        self.queue.run_until_idle();
    }

    /// `FastForwardBy(delta)`.
    fn fast_forward(&self, delta: TimeDelta) {
        self.queue.fast_forward_by(delta);
    }

    fn now(&self) -> Time {
        self.queue.now()
    }

    /// The URL of the key fetch, with the query of the API key if there is one.
    /// The fixture's API key is empty, so there is no query.
    fn expected_key_fetch_url(&self) -> String {
        EXPECTED_KEY_FETCH_SERVER_URL.to_owned()
    }

    /// `SetupSuccessResponse()`: answers the fetch with the valid key, and checks
    /// the request.
    fn setup_success_response(&self) {
        let expected_url = self.expected_key_fetch_url();
        self.factory.set_interceptor(move |request: &URLRequest| {
            assert_eq!(expected_url, request.url.url);
            assert_eq!(CredentialsMode::kOmit, request.credentials_mode);
            assert!(request
                .headers
                .headers
                .iter()
                .any(|header| header.key == "X-OhttpPublickey-Fst"));
        });
        self.factory
            .add_response(&self.expected_key_fetch_url(), &test_ohttp_key(), 200);
    }

    /// Sets the old key in memory and a pending new key for the next fetch.
    fn setup_old_key_and_pending_new_key(&self) {
        // The expiration is a little later than the async threshold, so the async
        // workflow does not update the key.
        self.svc().set_ohttp_key_for_testing(OhttpKeyAndExpiration {
            key: test_old_ohttp_key(),
            expiration: self.now() + TimeDelta::from_days(6),
        });
        self.factory
            .add_response(&self.expected_key_fetch_url(), &test_new_ohttp_key(), 200);
    }

    /// `FastForwardAndVerifyKeyValue(expected)`: a server-triggered fetch waits up
    /// to a minute.
    fn fast_forward_and_verify_key_value(&self, expected: &[u8]) {
        self.fast_forward(TimeDelta::from_minutes(1));
        self.run();
        assert_eq!(Some(expected.to_vec()), self.cached_key());
    }

    /// The key in memory, as `get_ohttp_key_for_testing()->key`.
    fn cached_key(&self) -> Option<Vec<u8>> {
        self.svc().get_ohttp_key_for_testing().map(|key| key.key)
    }

    fn cached_expiration(&self) -> Option<Time> {
        self.svc()
            .get_ohttp_key_for_testing()
            .map(|key| key.expiration)
    }

    fn set_safe_browsing_state(&self, state: SafeBrowsingState) {
        set_safe_browsing_state(
            &self.prefs,
            &self.features.borrow(),
            &self.queue,
            state,
            false,
            false,
        );
    }

    fn set_country(&self, country: &str) {
        *self.country.borrow_mut() = Some(country.to_owned());
    }

    fn histogram_count(&self, name: &str, sample: FetchTriggerReason) -> usize {
        self.histograms.count(name, sample as i64)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // The C++ TearDown calls Shutdown() before the service is destroyed.
        if let Some(service) = self.service.as_mut() {
            service.shutdown();
        }
    }
}

const PREF_KEY: &str = prefs::SAFE_BROWSING_HASH_REAL_TIME_OHTTP_KEY;
const PREF_EXPIRATION: &str = prefs::SAFE_BROWSING_HASH_REAL_TIME_OHTTP_EXPIRATION_TIME;
const PREF_KEY_FETCH_URL: &str = prefs::SAFE_BROWSING_HASH_REAL_TIME_OHTTP_KEY_FETCH_URL;

/// The network time of a fetch, in the histograms of the C++ tests.
fn network_time_histogram(suffix: &str) -> String {
    format!("{HISTOGRAM_NETWORK_TIME}{suffix}")
}

fn bucket(histograms: &Histograms, name: &str, sample: i64) -> usize {
    histograms.count(name, sample)
}

fn valid_key(key: Vec<u8>) -> Option<Vec<u8>> {
    Some(key)
}

#[test]
fn get_ohttp_key_success() {
    let fx = Fixture::new();
    fx.setup_success_response();
    let log = new_log();
    fx.svc().get_ohttp_key(log_callback(&log));
    fx.run();

    assert_eq!(vec![valid_key(test_ohttp_key())], *log.borrow());
    let key = fx
        .svc()
        .get_ohttp_key_for_testing()
        .expect("a key is cached");
    assert_eq!(fx.now() + TimeDelta::from_days(3), key.expiration);
    assert_eq!(test_ohttp_key(), key.key);
    assert_eq!(ENCODED_TEST_OHTTP_KEY, fx.prefs.get_string(PREF_KEY));
    assert_eq!(
        fx.now() + TimeDelta::from_days(3),
        fx.prefs.get_time(PREF_EXPIRATION)
    );
    assert_eq!(
        EXPECTED_KEY_FETCH_SERVER_URL,
        fx.prefs.get_string(PREF_KEY_FETCH_URL)
    );

    assert_eq!(
        1,
        fx.histogram_count(
            HISTOGRAM_FETCH_KEY_TRIGGER_REASON,
            FetchTriggerReason::DuringHashRealTimeLookup
        )
    );
    assert_eq!(
        1,
        bucket(
            &fx.histograms,
            HISTOGRAM_OUTCOME,
            FetchOutcome::Success as i64
        )
    );
    assert_eq!(1, bucket(&fx.histograms, HISTOGRAM_NUM_KEYS, 1));
    assert_eq!(1, fx.histograms.total(HISTOGRAM_NETWORK_TIME));
    assert_eq!(1, fx.histograms.total(&network_time_histogram(".Success")));
}

#[test]
fn get_ohttp_key_network_failure() {
    let fx = Fixture::new();
    fx.factory
        .add_response(&fx.expected_key_fetch_url(), &test_ohttp_key(), 403);
    let log = new_log();
    fx.svc().get_ohttp_key(log_callback(&log));
    fx.run();

    assert_eq!(vec![None], *log.borrow());
    // The key should not be cached if key fetch fails.
    assert_eq!(None, fx.cached_key());
    assert_eq!("", fx.prefs.get_string(PREF_KEY));
    assert_eq!(Time::default(), fx.prefs.get_time(PREF_EXPIRATION));
    assert_eq!("", fx.prefs.get_string(PREF_KEY_FETCH_URL));
    assert_eq!(
        1,
        bucket(
            &fx.histograms,
            HISTOGRAM_OUTCOME,
            FetchOutcome::NetworkError as i64
        )
    );
    assert_eq!(1, fx.histograms.total(HISTOGRAM_NETWORK_TIME));
    assert_eq!(1, fx.histograms.total(&network_time_histogram(".Failure")));
}

#[test]
fn get_ohttp_key_empty_response() {
    let fx = Fixture::new();
    fx.factory
        .add_response(&fx.expected_key_fetch_url(), b"", 200);
    let log = new_log();
    fx.svc().get_ohttp_key(log_callback(&log));
    fx.run();

    assert_eq!(vec![None], *log.borrow());
    // The empty key should not be cached.
    assert_eq!(None, fx.cached_key());
    assert_eq!("", fx.prefs.get_string(PREF_KEY));
    assert_eq!(Time::default(), fx.prefs.get_time(PREF_EXPIRATION));
    assert_eq!("", fx.prefs.get_string(PREF_KEY_FETCH_URL));
    assert_eq!(
        1,
        bucket(
            &fx.histograms,
            HISTOGRAM_OUTCOME,
            FetchOutcome::EmptyResponse as i64
        )
    );
    assert_eq!(1, fx.histograms.total(HISTOGRAM_NETWORK_TIME));
    assert_eq!(1, fx.histograms.total(&network_time_histogram(".Empty")));
}

#[test]
fn get_ohttp_key_invalid_response() {
    let fx = Fixture::new();
    fx.factory
        .add_response(&fx.expected_key_fetch_url(), &test_invalid_ohttp_key(), 200);
    let log = new_log();
    fx.svc().get_ohttp_key(log_callback(&log));
    fx.run();

    assert_eq!(vec![None], *log.borrow());
    // The invalid key should not be cached.
    assert_eq!(None, fx.cached_key());
    assert_eq!("", fx.prefs.get_string(PREF_KEY));
    assert_eq!(Time::default(), fx.prefs.get_time(PREF_EXPIRATION));
    assert_eq!("", fx.prefs.get_string(PREF_KEY_FETCH_URL));
    assert_eq!(
        1,
        bucket(
            &fx.histograms,
            HISTOGRAM_OUTCOME,
            FetchOutcome::InvalidResponse as i64
        )
    );
    assert_eq!(1, fx.histograms.total(HISTOGRAM_NETWORK_TIME));
    assert_eq!(1, fx.histograms.total(&network_time_histogram(".Invalid")));
}

#[test]
fn get_ohttp_key_backoff() {
    let fx = Fixture::new();
    fx.factory
        .add_response(&fx.expected_key_fetch_url(), &test_ohttp_key(), 403);
    // Wait for 2 minutes, so the async workflow triggers the backoff mode.
    fx.fast_forward(TimeDelta::from_minutes(2));
    fx.run();
    fx.setup_success_response();
    let log = new_log();
    // Although the success response is set up, the key is empty because the
    // service is in backoff mode.
    fx.svc().get_ohttp_key(log_callback(&log));
    fx.run();
    assert_eq!(vec![None], *log.borrow());
}

#[test]
fn get_ohttp_key_api_timeout_then_success() {
    // The API timeout lets the network call continue.
    let fx = Fixture::new();
    let log1 = new_log();
    let log2 = new_log();
    fx.svc().get_ohttp_key(log_callback(&log1));
    fx.fast_forward(TimeDelta::from_secs(2));
    fx.run();
    fx.svc().get_ohttp_key(log_callback(&log2));
    fx.fast_forward(TimeDelta::from_secs(2));
    fx.run();
    fx.setup_success_response();
    fx.run();
    assert_eq!(vec![None], *log1.borrow());
    assert_eq!(vec![valid_key(test_ohttp_key())], *log2.borrow());
    assert_eq!(1, fx.factory.total_requests());
}

#[test]
fn get_ohttp_key_async_then_api_timeout() {
    // The API timeout is triggered even if there is an ongoing async call.
    let fx = Fixture::new();
    fx.fast_forward(TimeDelta::from_secs(10));
    fx.run();
    assert_eq!(1, fx.factory.total_requests());
    let log1 = new_log();
    let log2 = new_log();
    fx.svc().get_ohttp_key(log_callback(&log1));
    fx.fast_forward(TimeDelta::from_secs(2));
    fx.run();
    fx.svc().get_ohttp_key(log_callback(&log2));
    fx.fast_forward(TimeDelta::from_secs(2));
    fx.run();
    fx.setup_success_response();
    fx.run();
    assert_eq!(vec![None], *log1.borrow());
    assert_eq!(vec![valid_key(test_ohttp_key())], *log2.borrow());
    assert_eq!(1, fx.factory.total_requests());
}

#[test]
fn get_ohttp_key_multiple_timeouts() {
    let fx = Fixture::new();
    let log1 = new_log();
    let log2 = new_log();
    let log3 = new_log();
    fx.svc().get_ohttp_key(log_callback(&log1));
    fx.fast_forward(TimeDelta::from_secs(1));
    fx.run();
    fx.svc().get_ohttp_key(log_callback(&log2));
    fx.fast_forward(TimeDelta::from_secs(1));
    fx.run();
    fx.svc().get_ohttp_key(log_callback(&log3));
    fx.fast_forward(TimeDelta::from_secs(1));
    fx.run();
    assert_eq!(vec![None], *log1.borrow());
    fx.fast_forward(TimeDelta::from_secs(1));
    fx.run();
    assert_eq!(vec![None], *log2.borrow());
    fx.fast_forward(TimeDelta::from_secs(1));
    fx.run();
    assert_eq!(vec![None], *log3.borrow());
    assert_eq!(1, fx.factory.total_requests());
}

#[test]
fn get_ohttp_key_multiple_requests() {
    let fx = Fixture::new();
    let log1 = new_log();
    let log2 = new_log();
    fx.svc().get_ohttp_key(log_callback(&log1));
    fx.svc().get_ohttp_key(log_callback(&log2));
    fx.run();
    fx.setup_success_response();
    fx.run();
    assert_eq!(vec![valid_key(test_ohttp_key())], *log1.borrow());
    assert_eq!(vec![valid_key(test_ohttp_key())], *log2.borrow());
    // The URL loader sends only one request.
    assert_eq!(1, fx.factory.total_requests());
}

#[test]
fn get_ohttp_key_with_valid_cache() {
    let fx = Fixture::new();
    fx.setup_success_response();
    fx.svc().set_ohttp_key_for_testing(OhttpKeyAndExpiration {
        key: test_old_ohttp_key(),
        expiration: fx.now() + TimeDelta::from_hours(1),
    });
    let log = new_log();
    // The old key is returned, because it has not expired.
    fx.svc().get_ohttp_key(log_callback(&log));
    fx.run();
    assert_eq!(vec![valid_key(test_old_ohttp_key())], *log.borrow());
}

#[test]
fn get_ohttp_key_with_expired_cache() {
    let fx = Fixture::new();
    fx.setup_success_response();
    fx.svc().set_ohttp_key_for_testing(OhttpKeyAndExpiration {
        key: test_old_ohttp_key(),
        expiration: fx.now() - TimeDelta::from_hours(1),
    });
    let log1 = new_log();
    // The new key is fetched, because the old key has expired.
    fx.svc().get_ohttp_key(log_callback(&log1));
    fx.run();
    assert_eq!(vec![valid_key(test_ohttp_key())], *log1.borrow());

    fx.factory
        .add_response(&fx.expected_key_fetch_url(), &test_new_ohttp_key(), 200);
    fx.fast_forward(TimeDelta::from_days(1));
    let log2 = new_log();
    // The new key is not fetched, because the old key has not expired.
    fx.svc().get_ohttp_key(log_callback(&log2));
    fx.run();
    assert_eq!(vec![valid_key(test_ohttp_key())], *log2.borrow());
}

#[test]
fn get_ohttp_key_safe_browsing_disabled() {
    let fx = Fixture::new();
    fx.setup_success_response();
    fx.set_safe_browsing_state(SafeBrowsingState::NoSafeBrowsing);
    let log = new_log();
    fx.svc().get_ohttp_key(log_callback(&log));
    fx.run();
    assert_eq!(vec![None], *log.borrow());
}

/// The body of `GetOhttpKey_EnhancedProtectionWithoutBackgroundLookups`, one
/// instance per value of the parameter, which is the ESB feature.
fn enhanced_protection_without_background_lookups(esb_feature: bool) {
    let fx = Fixture::with(Setup {
        esb_feature,
        background_lookups_allowed: false,
        ..Setup::default()
    });
    fx.setup_success_response();
    fx.set_safe_browsing_state(SafeBrowsingState::EnhancedProtection);
    let log = new_log();
    fx.svc().get_ohttp_key(log_callback(&log));
    fx.run();
    if esb_feature {
        assert_eq!(vec![valid_key(test_ohttp_key())], *log.borrow());
    } else {
        assert_eq!(vec![None], *log.borrow());
    }
}

#[test]
fn get_ohttp_key_enhanced_protection_without_background_lookups_esb_feature_enabled() {
    enhanced_protection_without_background_lookups(true);
}

#[test]
fn get_ohttp_key_enhanced_protection_without_background_lookups_esb_feature_disabled() {
    enhanced_protection_without_background_lookups(false);
}

#[test]
fn get_ohttp_key_background_lookups_allowed() {
    let fx = Fixture::new();
    init_features(
        &fx.features,
        &[&HASH_PREFIX_REAL_TIME_LOOKUPS_SAMPLE_PING],
        &[],
    );
    fx.setup_success_response();
    fx.set_safe_browsing_state(SafeBrowsingState::EnhancedProtection);
    let log = new_log();
    fx.svc().get_ohttp_key(log_callback(&log));
    fx.run();
    assert_eq!(vec![valid_key(test_ohttp_key())], *log.borrow());
}

#[test]
fn get_ohttp_key_location_disabled() {
    let fx = Fixture::with(Setup {
        country: Some("cn"),
        ..Setup::default()
    });
    fx.setup_success_response();
    let log = new_log();
    fx.svc().get_ohttp_key(log_callback(&log));
    fx.run();
    assert_eq!(vec![None], *log.borrow());
}

#[test]
fn get_ohttp_key_feature_disabled() {
    let fx = Fixture::with(Setup {
        hash_prefix_feature: false,
        ..Setup::default()
    });
    fx.setup_success_response();
    let log = new_log();
    fx.svc().get_ohttp_key(log_callback(&log));
    fx.run();
    assert_eq!(vec![None], *log.borrow());
}

/// A second service on the same prefs, which reads the prefs when it starts.
fn service_on_prefs(fx: &Fixture) -> OhttpKeyService {
    fx.make_service(true)
}

#[test]
fn populate_key_from_pref_valid_key() {
    let fx = Fixture::new();
    fx.prefs.set_string(PREF_KEY, ENCODED_TEST_OHTTP_KEY);
    fx.prefs
        .set_time(PREF_EXPIRATION, fx.now() + TimeDelta::from_days(10));
    fx.prefs
        .set_string(PREF_KEY_FETCH_URL, EXPECTED_KEY_FETCH_SERVER_URL);

    let service = service_on_prefs(&fx);
    let key = service
        .get_ohttp_key_for_testing()
        .expect("the key is populated");
    assert_eq!(fx.now() + TimeDelta::from_days(10), key.expiration);
    assert_eq!(test_ohttp_key(), key.key);

    fx.prefs
        .set_time(PREF_EXPIRATION, fx.now() - TimeDelta::from_days(10));
    let service = service_on_prefs(&fx);
    assert_eq!(None, service.get_ohttp_key_for_testing());
}

#[test]
fn populate_key_from_pref_empty_key() {
    let fx = Fixture::new();
    fx.prefs
        .set_time(PREF_EXPIRATION, fx.now() + TimeDelta::from_days(10));
    let service = service_on_prefs(&fx);
    assert_eq!(None, service.get_ohttp_key_for_testing());
}

#[test]
fn populate_key_from_pref_key_fetch_url_changed() {
    let fx = Fixture::new();
    fx.prefs.set_string(PREF_KEY, ENCODED_TEST_OHTTP_KEY);
    fx.prefs
        .set_time(PREF_EXPIRATION, fx.now() + TimeDelta::from_days(10));
    fx.prefs
        .set_string(PREF_KEY_FETCH_URL, "https://example.invalid/hpkekeyconfig");
    let service = service_on_prefs(&fx);
    assert_eq!(None, service.get_ohttp_key_for_testing());
}

#[test]
fn populate_key_from_pref_missing_key_fetch_url_in_prefs() {
    let fx = Fixture::new();
    fx.prefs.set_string(PREF_KEY, ENCODED_TEST_OHTTP_KEY);
    fx.prefs
        .set_time(PREF_EXPIRATION, fx.now() + TimeDelta::from_days(10));
    let service = service_on_prefs(&fx);
    assert_eq!(None, service.get_ohttp_key_for_testing());
}

#[test]
fn async_fetch() {
    let fx = Fixture::new();
    fx.setup_success_response();
    fx.run();
    let original_expiration = fx.now() + TimeDelta::from_days(3);
    assert_eq!(Some(original_expiration), fx.cached_expiration());

    let original_bucket_count = fx.histogram_count(
        HISTOGRAM_FETCH_KEY_TRIGGER_REASON,
        FetchTriggerReason::AsyncFetch,
    );

    fx.fast_forward(TimeDelta::from_days(1));
    fx.run();
    assert_eq!(Some(original_expiration), fx.cached_expiration());

    fx.fast_forward(TimeDelta::from_days(1));
    fx.run();
    // The OHTTP key is extended by the async fetch.
    assert_eq!(
        Some(original_expiration + TimeDelta::from_days(2)),
        fx.cached_expiration()
    );

    assert_eq!(
        original_bucket_count + 1,
        fx.histogram_count(
            HISTOGRAM_FETCH_KEY_TRIGGER_REASON,
            FetchTriggerReason::AsyncFetch
        )
    );
}

#[test]
fn async_fetch_pref_changes() {
    let fx = Fixture::new();
    init_features(
        &fx.features,
        &[&HASH_PREFIX_REAL_TIME_LOOKUPS_SAMPLE_PING],
        &[],
    );
    fx.setup_success_response();
    fx.run();
    let expiration1 = fx.now() + TimeDelta::from_days(3);
    assert_eq!(Some(expiration1), fx.cached_expiration());

    fx.set_safe_browsing_state(SafeBrowsingState::NoSafeBrowsing);
    fx.fast_forward(TimeDelta::from_days(2));
    fx.run();
    // The expiration is not extended because the service is disabled.
    assert_eq!(Some(expiration1), fx.cached_expiration());

    let expiration2 = fx.now() + TimeDelta::from_days(3);
    fx.set_safe_browsing_state(SafeBrowsingState::EnhancedProtection);
    fx.run();
    // The expiration is updated, because the service is enabled under enhanced
    // protection.
    assert_eq!(Some(expiration2), fx.cached_expiration());

    let expiration3 = fx.now() + TimeDelta::from_days(3);
    fx.set_safe_browsing_state(SafeBrowsingState::StandardProtection);
    fx.run();
    // The service is re-enabled, so the expiration date is updated.
    assert_eq!(Some(expiration3), fx.cached_expiration());

    fx.prefs
        .set_boolean(prefs::HASH_PREFIX_REAL_TIME_CHECKS_ALLOWED_BY_POLICY, false);
    fx.fast_forward(TimeDelta::from_days(2));
    fx.run();
    // The expiration is not extended because the service is disabled.
    assert_eq!(Some(expiration3), fx.cached_expiration());

    let expiration4 = fx.now() + TimeDelta::from_days(3);
    fx.prefs
        .set_boolean(prefs::HASH_PREFIX_REAL_TIME_CHECKS_ALLOWED_BY_POLICY, true);
    fx.run();
    // The service is re-enabled, so the expiration date is updated.
    assert_eq!(Some(expiration4), fx.cached_expiration());

    fx.set_country("cn");
    fx.local_state.set_string(VARIATIONS_COUNTRY, "cn");
    fx.fast_forward(TimeDelta::from_days(2));
    fx.run();
    // The expiration is not extended because the service is disabled.
    assert_eq!(Some(expiration4), fx.cached_expiration());

    fx.set_country("us");
    fx.local_state.set_string(VARIATIONS_COUNTRY, "us");
    fx.run();
    // The service is re-enabled, so the expiration date is updated.
    assert_eq!(
        Some(fx.now() + TimeDelta::from_days(3)),
        fx.cached_expiration()
    );
}

// Remove this test case when the kHashPrefixRealTimeLookupsSamplePing feature
// is fully rolled out (crbug.com/336547987).
#[test]
fn async_fetch_pref_changes_background_hprt_disabled() {
    let fx = Fixture::new();
    init_features(
        &fx.features,
        &[],
        &[
            &HASH_PREFIX_REAL_TIME_LOOKUPS_SAMPLE_PING,
            &HASH_PREFIX_REAL_TIME_LOOKUPS_OHTTP_KEY_SERVICE_FOR_ESB,
        ],
    );
    fx.setup_success_response();
    fx.run();
    let expiration1 = fx.now() + TimeDelta::from_days(3);
    assert_eq!(Some(expiration1), fx.cached_expiration());

    fx.set_safe_browsing_state(SafeBrowsingState::NoSafeBrowsing);
    fx.fast_forward(TimeDelta::from_days(2));
    fx.run();
    // The expiration is not extended because the service is disabled.
    assert_eq!(Some(expiration1), fx.cached_expiration());

    fx.set_safe_browsing_state(SafeBrowsingState::EnhancedProtection);
    fx.fast_forward(TimeDelta::from_days(2));
    fx.run();
    assert_eq!(Some(expiration1), fx.cached_expiration());

    let expiration2 = fx.now() + TimeDelta::from_days(3);
    fx.set_safe_browsing_state(SafeBrowsingState::StandardProtection);
    fx.run();
    // The service is re-enabled, so the expiration date is updated.
    assert_eq!(Some(expiration2), fx.cached_expiration());

    fx.prefs
        .set_boolean(prefs::HASH_PREFIX_REAL_TIME_CHECKS_ALLOWED_BY_POLICY, false);
    fx.fast_forward(TimeDelta::from_days(2));
    fx.run();
    // The expiration is not extended because the service is disabled.
    assert_eq!(Some(expiration2), fx.cached_expiration());

    let expiration3 = fx.now() + TimeDelta::from_days(3);
    fx.prefs
        .set_boolean(prefs::HASH_PREFIX_REAL_TIME_CHECKS_ALLOWED_BY_POLICY, true);
    fx.run();
    // The service is re-enabled, so the expiration date is updated.
    assert_eq!(Some(expiration3), fx.cached_expiration());

    fx.set_country("cn");
    fx.local_state.set_string(VARIATIONS_COUNTRY, "cn");
    fx.fast_forward(TimeDelta::from_days(2));
    fx.run();
    // The expiration is not extended because the service is disabled.
    assert_eq!(Some(expiration3), fx.cached_expiration());

    fx.set_country("us");
    fx.local_state.set_string(VARIATIONS_COUNTRY, "us");
    fx.run();
    // The service is re-enabled, so the expiration date is updated.
    assert_eq!(
        Some(fx.now() + TimeDelta::from_days(3)),
        fx.cached_expiration()
    );
}

#[test]
fn async_fetch_backoff() {
    let fx = Fixture::new();
    fx.factory
        .add_response(&fx.expected_key_fetch_url(), &test_ohttp_key(), 403);
    let forward_and_check = |forward: TimeDelta, expected: Option<Vec<u8>>| {
        fx.fast_forward(forward);
        fx.run();
        assert_eq!(expected, fx.cached_key());
    };

    // Try to fetch a new key three times in a row with the minimum wait time
    // before entering the backoff mode.
    forward_and_check(TimeDelta::from_minutes(0), None);
    forward_and_check(TimeDelta::from_minutes(1), None);
    forward_and_check(TimeDelta::from_minutes(1), None);

    // Enter the backoff mode, and wait for 5 minutes before retrying.
    forward_and_check(TimeDelta::from_minutes(5), None);
    // Try two more times after exiting the backoff mode, with the minimum wait.
    forward_and_check(TimeDelta::from_minutes(1), None);
    forward_and_check(TimeDelta::from_minutes(1), None);

    // Set up a successful response.
    fx.factory
        .add_response(&fx.expected_key_fetch_url(), &test_ohttp_key(), 200);
    // Enter the backoff mode again with a longer duration.
    forward_and_check(TimeDelta::from_minutes(9), None);
    // The key is fetched successfully after exiting the backoff mode.
    forward_and_check(TimeDelta::from_minutes(1), valid_key(test_ohttp_key()));

    fx.factory
        .add_response(&fx.expected_key_fetch_url(), &test_new_ohttp_key(), 200);
    // After exiting the backoff mode, a new key is fetched based on the key
    // expiration date.
    forward_and_check(TimeDelta::from_days(1), valid_key(test_ohttp_key()));
    forward_and_check(TimeDelta::from_days(1), valid_key(test_new_ohttp_key()));
}

#[test]
fn async_fetch_rescheduled_based_on_backoff_remaining_time() {
    let fx = Fixture::new();
    fx.setup_success_response();

    // The next async fetch is set to 1 hour. Attempt to make the service enter
    // the backoff mode at 55 minutes 30 seconds.
    fx.fast_forward(TimeDelta::from_secs(55 * 60 + 30));
    fx.run();
    fx.svc().set_ohttp_key_for_testing(OhttpKeyAndExpiration {
        key: test_old_ohttp_key(),
        expiration: fx.now() - TimeDelta::from_hours(1),
    });
    fx.factory
        .add_response(&fx.expected_key_fetch_url(), &test_ohttp_key(), 403);
    let log = new_log();
    for _ in 0..3 {
        fx.svc().get_ohttp_key(log_callback(&log));
        fx.run();
    }
    assert_eq!(vec![None, None, None], *log.borrow());

    fx.setup_success_response();
    // The async fetch is triggered, but the service is in backoff mode, so it is
    // rescheduled in 30 seconds.
    fx.fast_forward(TimeDelta::from_secs(4 * 60 + 30));
    fx.run();
    assert_eq!(Some(test_old_ohttp_key()), fx.cached_key());

    // The service exits the backoff mode, and a new key is fetched.
    fx.fast_forward(TimeDelta::from_secs(30));
    fx.run();
    assert_eq!(Some(test_ohttp_key()), fx.cached_key());
}

#[test]
fn notify_lookup_response_success_fetch() {
    let fx = Fixture::new();
    fx.setup_old_key_and_pending_new_key();
    fx.svc()
        .notify_lookup_response(&test_old_ohttp_key(), HttpStatusCode::HTTP_OK.0);
    fx.fast_forward_and_verify_key_value(&test_old_ohttp_key());
}

#[test]
fn notify_lookup_response_key_related_http_failure() {
    let fx = Fixture::new();
    fx.setup_old_key_and_pending_new_key();
    fx.run();

    fx.svc().notify_lookup_response(
        &test_old_ohttp_key(),
        HttpStatusCode::HTTP_UNPROCESSABLE_CONTENT.0,
    );
    // The HTTP status error is a hard failure, so the key is cleared immediately.
    assert_eq!(None, fx.cached_key());

    fx.fast_forward_and_verify_key_value(&test_new_ohttp_key());

    assert_eq!(
        1,
        fx.histogram_count(
            HISTOGRAM_FETCH_KEY_TRIGGER_REASON,
            FetchTriggerReason::KeyRelatedHttpErrorCode
        )
    );
}

// Regression test for https://crbug.com/1494853
#[test]
fn notify_lookup_response_backoff() {
    let fx = Fixture::new();
    fx.factory
        .add_response(&fx.expected_key_fetch_url(), &test_ohttp_key(), 403);
    // Wait for 2 minutes, so the async workflow triggers the backoff mode.
    fx.fast_forward(TimeDelta::from_minutes(2));
    fx.run();
    fx.setup_success_response();
    fx.setup_old_key_and_pending_new_key();
    fx.svc().notify_lookup_response(
        &test_old_ohttp_key(),
        HttpStatusCode::HTTP_UNPROCESSABLE_CONTENT.0,
    );

    // The HTTP status error is a hard failure, so the key is cleared immediately.
    assert_eq!(None, fx.cached_key());

    fx.fast_forward(TimeDelta::from_minutes(1));
    fx.run();

    // Still empty, because the service is in backoff mode and the fetch fails.
    assert_eq!(None, fx.cached_key());
}

#[test]
fn notify_lookup_response_log_first_lookup_response_histogram() {
    let fx = Fixture::new();
    fx.setup_old_key_and_pending_new_key();
    fx.run();

    fx.svc().notify_lookup_response(
        &test_old_ohttp_key(),
        HttpStatusCode::HTTP_UNPROCESSABLE_CONTENT.0,
    );
    // The histogram is not logged, because the key is not a new one.
    assert_eq!(0, fx.histograms.total(HISTOGRAM_FIRST_LOOKUP_RESPONSE_CODE));

    fx.fast_forward_and_verify_key_value(&test_new_ohttp_key());

    fx.svc()
        .notify_lookup_response(&test_new_ohttp_key(), HttpStatusCode::HTTP_OK.0);
    assert_eq!(
        vec![i64::from(HttpStatusCode::HTTP_OK.0)],
        fx.histograms.samples(HISTOGRAM_FIRST_LOOKUP_RESPONSE_CODE)
    );

    fx.svc()
        .notify_lookup_response(&test_new_ohttp_key(), HttpStatusCode::HTTP_OK.0);
    // The histogram is not logged again, because it is not the first lookup
    // response with this key.
    assert_eq!(1, fx.histograms.total(HISTOGRAM_FIRST_LOOKUP_RESPONSE_CODE));
}

#[test]
fn shutdown() {
    let mut fx = Fixture::new();
    let log = new_log();
    // The pending callbacks are run during shutdown.
    fx.svc().get_ohttp_key(log_callback(&log));
    fx.svc_mut().shutdown();
    fx.run();
    assert_eq!(vec![None], *log.borrow());
}
