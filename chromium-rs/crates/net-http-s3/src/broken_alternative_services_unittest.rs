// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/broken_alternative_services_unittest.cc`.
//!
//! The C++ fixture runs on a mock clock. Here the clock is `now`, and
//! [`Fixture::fast_forward_by`] fires the expiration timer at each due time,
//! as `TestMockTimeTaskRunner::FastForwardBy` runs the posted tasks.

use chromium_base::feature::FeatureList;
use chromium_base::time::{TimeDelta, TimeTicks};
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s3::features::{
    INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE,
    INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE_PARAM, MAX_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE,
    MAX_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE_PARAM,
};
use net_base_s4::network_anonymization_key::NetworkAnonymizationKey;
use net_ssl_s1::next_proto::NextProto;
use url_parse_s1::{gurl, Url};

use crate::alternative_service::AlternativeService;
use crate::broken_alternative_services::{
    BrokenAlternativeService, BrokenAlternativeServiceList, BrokenAlternativeServices, Delegate,
    RecentlyBrokenAlternativeServices,
};

/// `kBrokenAlternativeProtocolDelaySecs`: the initial delay of the test.
const BROKEN_ALTERNATIVE_PROTOCOL_DELAY_SECS: i64 = 300;

/// Records the expired services, as `expired_alt_svcs_` does in C++.
#[derive(Default)]
struct ExpiredRecorder(Vec<BrokenAlternativeService>);

impl Delegate for ExpiredRecorder {
    fn on_expire_broken_alternative_service(
        &mut self,
        expired_alternative_service: &AlternativeService,
        network_anonymization_key: &NetworkAnonymizationKey,
    ) {
        self.0.push(BrokenAlternativeService::new(
            expired_alternative_service.clone(),
            network_anonymization_key.clone(),
            true,
        ));
    }
}

/// `NetworkAnonymizationKey::CreateSameSite(SchemefulSite(GURL("http://<host>.test")))`.
fn same_site_key(host: &str) -> NetworkAnonymizationKey {
    let graph = RuleList::new(&["test"], &[]);
    let url = gurl(&format!("http://{host}.test"));
    let site = SchemefulSite::from_url(&Url::default(), &graph, &url);
    NetworkAnonymizationKey::create_same_site(site)
}

fn quic(host: &str, key: &NetworkAnonymizationKey) -> BrokenAlternativeService {
    BrokenAlternativeService::new(
        AlternativeService::new(NextProto::ProtoQUIC, host, 443),
        key.clone(),
        true,
    )
}

fn http2(host: &str, port: u16, key: &NetworkAnonymizationKey) -> BrokenAlternativeService {
    BrokenAlternativeService::new(
        AlternativeService::new(NextProto::ProtoHTTP2, host, port),
        key.clone(),
        true,
    )
}

/// The `BrokenAlternativeServicesTest` fixture. The fixture disables the two
/// delay experiments, so the 300 seconds and 2 days apply.
struct Fixture {
    features: FeatureList,
    /// The mock clock.
    now: TimeTicks,
    services: BrokenAlternativeServices,
    expired: ExpiredRecorder,
    network_anonymization_key1: NetworkAnonymizationKey,
    network_anonymization_key2: NetworkAnonymizationKey,
}

impl Fixture {
    fn new() -> Self {
        let features = without_delay_experiments();
        let services = BrokenAlternativeServices::new(&features, 50);
        Self {
            features,
            now: TimeTicks::default(),
            services,
            expired: ExpiredRecorder::default(),
            network_anonymization_key1: same_site_key("foo"),
            network_anonymization_key2: same_site_key("bar"),
        }
    }

    /// `FastForwardBy`: moves the clock, and fires the expiration timer at
    /// every due time up to the new time.
    fn fast_forward_by(&mut self, delta: TimeDelta) {
        let target = self.now + delta;
        while let Some(due) = self.services.expiration_timer_due() {
            if due > target {
                break;
            }
            self.now = due;
            self.services
                .on_expiration_timer_fired(self.now, &mut self.expired);
        }
        self.now = target;
    }

    /// `GetPendingTaskCount()`: 1 while the expiration timer is running.
    fn pending_task_count(&self) -> usize {
        usize::from(self.services.expiration_timer_due().is_some())
    }

    fn mark_broken(&mut self, service: &BrokenAlternativeService) {
        self.services.mark_broken(&self.features, self.now, service);
    }

    fn mark_broken_until_default_network_changes(&mut self, service: &BrokenAlternativeService) {
        self.services
            .mark_broken_until_default_network_changes(&self.features, self.now, service);
    }

    fn on_default_network_changed(&mut self) {
        self.services.on_default_network_changed(&self.features);
    }

    fn is_broken(&self, service: &BrokenAlternativeService) -> bool {
        self.services.is_broken(service)
    }

    fn was_recently_broken(&mut self, service: &BrokenAlternativeService) -> bool {
        self.services.was_recently_broken(service)
    }
}

fn without_delay_experiments() -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE, false);
    features.set_enabled(&MAX_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE, false);
    features
}

fn secs(n: i64) -> TimeDelta {
    TimeDelta::from_secs(n)
}

fn mins(n: i64) -> TimeDelta {
    TimeDelta::from_secs(n * 60)
}

#[test]
fn mark_broken() {
    let mut fx = Fixture::new();
    let k1 = fx.network_anonymization_key1.clone();
    let k2 = fx.network_anonymization_key2.clone();
    let alternative_service1 = http2("foo", 443, &k1);
    let alternative_service2 = http2("foo", 1234, &k1);
    let alternative_service3 = http2("foo", 443, &k2);

    assert!(!fx.is_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert!(!fx.is_broken(&alternative_service3));

    fx.mark_broken(&alternative_service1);
    assert!(fx.is_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert!(!fx.is_broken(&alternative_service3));

    fx.mark_broken(&alternative_service2);
    assert!(fx.is_broken(&alternative_service1));
    assert!(fx.is_broken(&alternative_service2));
    assert!(!fx.is_broken(&alternative_service3));

    fx.mark_broken(&alternative_service3);
    assert!(fx.is_broken(&alternative_service1));
    assert!(fx.is_broken(&alternative_service2));
    assert!(fx.is_broken(&alternative_service3));

    fx.services.confirm(&alternative_service1);
    assert!(!fx.is_broken(&alternative_service1));
    assert!(fx.is_broken(&alternative_service2));
    assert!(fx.is_broken(&alternative_service3));

    fx.services.confirm(&alternative_service2);
    assert!(!fx.is_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert!(fx.is_broken(&alternative_service3));

    fx.services.confirm(&alternative_service3);
    assert!(!fx.is_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert!(!fx.is_broken(&alternative_service3));
    assert_eq!(0, fx.expired.0.len());
}

#[test]
fn mark_broken_until_default_network_changes() {
    let mut fx = Fixture::new();
    let k1 = fx.network_anonymization_key1.clone();
    let k2 = fx.network_anonymization_key2.clone();
    let alternative_service1 = http2("foo", 443, &k1);
    let alternative_service2 = http2("foo", 1234, &k1);
    let alternative_service3 = http2("foo", 443, &k2);

    assert!(!fx.is_broken(&alternative_service1));
    assert!(!fx.was_recently_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert!(!fx.was_recently_broken(&alternative_service2));
    assert!(!fx.is_broken(&alternative_service3));
    assert!(!fx.was_recently_broken(&alternative_service3));

    fx.mark_broken_until_default_network_changes(&alternative_service1);
    assert!(fx.is_broken(&alternative_service1));
    assert!(fx.was_recently_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert!(!fx.was_recently_broken(&alternative_service2));
    assert!(!fx.is_broken(&alternative_service3));
    assert!(!fx.was_recently_broken(&alternative_service3));

    fx.mark_broken_until_default_network_changes(&alternative_service2);
    assert!(fx.is_broken(&alternative_service1));
    assert!(fx.was_recently_broken(&alternative_service1));
    assert!(fx.is_broken(&alternative_service2));
    assert!(fx.was_recently_broken(&alternative_service2));
    assert!(!fx.is_broken(&alternative_service3));
    assert!(!fx.was_recently_broken(&alternative_service3));

    fx.mark_broken_until_default_network_changes(&alternative_service3);
    assert!(fx.is_broken(&alternative_service1));
    assert!(fx.was_recently_broken(&alternative_service1));
    assert!(fx.is_broken(&alternative_service2));
    assert!(fx.was_recently_broken(&alternative_service2));
    assert!(fx.is_broken(&alternative_service3));
    assert!(fx.was_recently_broken(&alternative_service3));

    fx.services.confirm(&alternative_service1);
    assert!(!fx.is_broken(&alternative_service1));
    assert!(!fx.was_recently_broken(&alternative_service1));
    assert!(fx.is_broken(&alternative_service2));
    assert!(fx.was_recently_broken(&alternative_service2));
    assert!(fx.is_broken(&alternative_service3));
    assert!(fx.was_recently_broken(&alternative_service3));

    fx.services.confirm(&alternative_service2);
    assert!(!fx.is_broken(&alternative_service1));
    assert!(!fx.was_recently_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert!(!fx.was_recently_broken(&alternative_service2));
    assert!(fx.is_broken(&alternative_service3));
    assert!(fx.was_recently_broken(&alternative_service3));

    fx.services.confirm(&alternative_service3);
    assert!(!fx.is_broken(&alternative_service1));
    assert!(!fx.was_recently_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert!(!fx.was_recently_broken(&alternative_service2));
    assert!(!fx.is_broken(&alternative_service3));
    assert!(!fx.was_recently_broken(&alternative_service3));
    assert_eq!(0, fx.expired.0.len());
}

#[test]
fn mark_recently_broken() {
    let mut fx = Fixture::new();
    let alternative_service1 = http2("foo", 443, &fx.network_anonymization_key1.clone());
    let alternative_service2 = http2("foo", 443, &fx.network_anonymization_key2.clone());

    assert!(!fx.is_broken(&alternative_service1));
    assert!(!fx.was_recently_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert!(!fx.was_recently_broken(&alternative_service2));

    fx.services.mark_recently_broken(&alternative_service1);
    assert!(!fx.is_broken(&alternative_service1));
    assert!(fx.was_recently_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert!(!fx.was_recently_broken(&alternative_service2));

    fx.services.mark_recently_broken(&alternative_service2);
    assert!(!fx.is_broken(&alternative_service1));
    assert!(fx.was_recently_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert!(fx.was_recently_broken(&alternative_service2));

    fx.services.confirm(&alternative_service1);
    assert!(!fx.is_broken(&alternative_service1));
    assert!(!fx.was_recently_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert!(fx.was_recently_broken(&alternative_service2));

    fx.services.confirm(&alternative_service2);
    assert!(!fx.is_broken(&alternative_service1));
    assert!(!fx.was_recently_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert!(!fx.was_recently_broken(&alternative_service2));
}

#[test]
fn on_default_network_changed() {
    let mut fx = Fixture::new();
    let k = fx.network_anonymization_key1.clone();
    let alternative_service1 = quic("foo", &k);
    let alternative_service2 = quic("bar", &k);
    let alternative_service3 = quic("foo", &fx.network_anonymization_key2.clone());

    assert!(!fx.is_broken(&alternative_service1));
    assert!(!fx.was_recently_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert!(!fx.was_recently_broken(&alternative_service2));
    assert!(!fx.is_broken(&alternative_service3));
    assert!(!fx.was_recently_broken(&alternative_service3));

    // Mark |alternative_service1| as broken until default network changes.
    fx.mark_broken_until_default_network_changes(&alternative_service1);
    assert!(fx.is_broken(&alternative_service1));
    assert!(fx.was_recently_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert!(!fx.was_recently_broken(&alternative_service2));
    assert!(!fx.is_broken(&alternative_service3));
    assert!(!fx.was_recently_broken(&alternative_service3));

    // The expiration task of |alternative_service1| is posted.
    assert_eq!(1, fx.pending_task_count());

    // One second before |alternative_service1|'s brokenness expires.
    fx.fast_forward_by(mins(5) - secs(1));
    assert!(fx.is_broken(&alternative_service1));
    assert!(fx.was_recently_broken(&alternative_service1));

    // Another second and |alternative_service1|'s brokenness expires.
    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service1));
    assert!(fx.was_recently_broken(&alternative_service1));

    // Mark |alternative_service2| as broken until default network changes.
    fx.mark_broken_until_default_network_changes(&alternative_service2);
    assert!(fx.is_broken(&alternative_service2));
    assert!(fx.was_recently_broken(&alternative_service2));
    assert!(!fx.is_broken(&alternative_service1));
    assert!(fx.was_recently_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service3));
    assert!(!fx.was_recently_broken(&alternative_service3));

    // Mark |alternative_service3| as broken.
    fx.mark_broken(&alternative_service3);
    assert!(fx.is_broken(&alternative_service3));
    assert!(fx.was_recently_broken(&alternative_service3));
    assert!(fx.is_broken(&alternative_service2));
    assert!(fx.was_recently_broken(&alternative_service2));
    assert!(!fx.is_broken(&alternative_service1));
    assert!(fx.was_recently_broken(&alternative_service1));

    // Deliver the message that a default network has changed.
    fx.on_default_network_changed();

    // Recently broken until default network change: working state.
    assert!(!fx.is_broken(&alternative_service1));
    assert!(!fx.was_recently_broken(&alternative_service1));
    // Currently broken until default network change: working state.
    assert!(!fx.is_broken(&alternative_service2));
    assert!(!fx.was_recently_broken(&alternative_service2));
    // Broken alternative service is not affected by the default network change.
    assert!(fx.is_broken(&alternative_service3));
    assert!(fx.was_recently_broken(&alternative_service3));
}

#[test]
fn expire_broken_alternative_service_on_default_network() {
    let mut fx = Fixture::new();
    let alternative_service = quic("foo", &fx.network_anonymization_key1.clone());

    fx.mark_broken_until_default_network_changes(&alternative_service);
    assert_eq!(1, fx.pending_task_count());

    fx.fast_forward_by(mins(5) - secs(1));
    assert!(fx.is_broken(&alternative_service));
    assert_eq!(0, fx.expired.0.len());
    assert_eq!(1, fx.pending_task_count());

    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service));
    assert_eq!(0, fx.pending_task_count());
    assert_eq!(1, fx.expired.0.len());
    assert_eq!(alternative_service, fx.expired.0[0]);
    assert!(fx.was_recently_broken(&alternative_service));
}

#[test]
fn expire_broken_alternate_protocol_mappings() {
    let mut fx = Fixture::new();
    let alternative_service = quic("foo", &fx.network_anonymization_key1.clone());

    fx.mark_broken(&alternative_service);
    assert_eq!(1, fx.pending_task_count());

    fx.fast_forward_by(mins(5) - secs(1));
    assert!(fx.is_broken(&alternative_service));
    assert_eq!(0, fx.expired.0.len());
    assert_eq!(1, fx.pending_task_count());

    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service));
    assert_eq!(0, fx.pending_task_count());
    assert_eq!(1, fx.expired.0.len());
    assert_eq!(alternative_service, fx.expired.0[0]);
    assert!(fx.was_recently_broken(&alternative_service));
}

#[test]
fn is_broken() {
    let mut fx = Fixture::new();
    let alternative_service = quic("foo", &NetworkAnonymizationKey::default());

    assert!(!fx.is_broken(&alternative_service));
    assert_eq!(
        None,
        fx.services.brokenness_expiration(&alternative_service)
    );

    fx.mark_broken(&alternative_service);
    assert!(fx.is_broken(&alternative_service));
    assert_eq!(
        Some(fx.now + mins(5)),
        fx.services.brokenness_expiration(&alternative_service)
    );

    // Fast forward until |alternative_service|'s brokenness expires.
    fx.fast_forward_by(mins(5));
    assert!(!fx.is_broken(&alternative_service));
    assert_eq!(
        None,
        fx.services.brokenness_expiration(&alternative_service)
    );

    fx.mark_broken(&alternative_service);
    assert!(fx.is_broken(&alternative_service));
    assert_eq!(
        Some(fx.now + mins(10)),
        fx.services.brokenness_expiration(&alternative_service)
    );

    fx.services.confirm(&alternative_service);
    assert!(!fx.is_broken(&alternative_service));
    assert_eq!(
        None,
        fx.services.brokenness_expiration(&alternative_service)
    );
}

/// Exponential backoff applies to the expiration whichever `MarkBroken`
/// method was used.
#[test]
fn broken_after_broken_on_default_network() {
    let mut fx = Fixture::new();
    let alternative_service = quic("foo", &NetworkAnonymizationKey::default());

    fx.mark_broken_until_default_network_changes(&alternative_service);
    assert!(fx.is_broken(&alternative_service));
    assert!(fx.was_recently_broken(&alternative_service));

    fx.fast_forward_by(secs(BROKEN_ALTERNATIVE_PROTOCOL_DELAY_SECS) - secs(1));
    assert!(fx.is_broken(&alternative_service));
    assert!(fx.was_recently_broken(&alternative_service));

    // Expire the brokenness after the initial delay.
    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service));
    assert!(fx.was_recently_broken(&alternative_service));

    // Mark the alternative service broken.
    fx.mark_broken(&alternative_service);
    assert!(fx.is_broken(&alternative_service));
    assert!(fx.was_recently_broken(&alternative_service));

    // The expiration delay has been doubled.
    fx.fast_forward_by(secs(BROKEN_ALTERNATIVE_PROTOCOL_DELAY_SECS * 2) - secs(1));
    assert!(fx.is_broken(&alternative_service));
    assert!(fx.was_recently_broken(&alternative_service));

    // The default network changes.
    fx.on_default_network_changed();
    assert!(fx.is_broken(&alternative_service));
    assert!(fx.was_recently_broken(&alternative_service));

    // One more second, so that the second expiration delay is reached.
    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service));
    assert!(fx.was_recently_broken(&alternative_service));
}

/// Exponential backoff applies whichever `MarkBroken` method was used, in the
/// other order.
#[test]
fn broken_on_default_network_after_broken() {
    let mut fx = Fixture::new();
    let alternative_service = quic("foo", &NetworkAnonymizationKey::default());

    fx.mark_broken(&alternative_service);
    assert!(fx.is_broken(&alternative_service));
    assert!(fx.was_recently_broken(&alternative_service));

    fx.fast_forward_by(secs(BROKEN_ALTERNATIVE_PROTOCOL_DELAY_SECS) - secs(1));
    assert!(fx.is_broken(&alternative_service));
    assert!(fx.was_recently_broken(&alternative_service));

    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service));
    assert!(fx.was_recently_broken(&alternative_service));

    // Mark the alternative service broken on the default network.
    fx.mark_broken_until_default_network_changes(&alternative_service);

    // The expiration delay has been doubled.
    fx.fast_forward_by(secs(BROKEN_ALTERNATIVE_PROTOCOL_DELAY_SECS * 2) - secs(1));
    assert!(fx.is_broken(&alternative_service));
    assert!(fx.was_recently_broken(&alternative_service));

    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service));
    assert!(fx.was_recently_broken(&alternative_service));

    // The default network changes: the service is working again.
    fx.on_default_network_changed();
    assert!(!fx.is_broken(&alternative_service));
    assert!(!fx.was_recently_broken(&alternative_service));
}

/// Exponential backoff expires a service that is broken until the default
/// network changes. When the default network changes, the backoff is cleared.
#[test]
fn broken_until_default_network_change_with_exponential_backoff() {
    let mut fx = Fixture::new();
    let alternative_service = quic("foo", &NetworkAnonymizationKey::default());

    fx.mark_broken_until_default_network_changes(&alternative_service);
    assert!(fx.is_broken(&alternative_service));
    assert!(fx.was_recently_broken(&alternative_service));
    assert_eq!(1, fx.pending_task_count());
    assert_eq!(
        Some(secs(BROKEN_ALTERNATIVE_PROTOCOL_DELAY_SECS)),
        fx.services.expiration_timer_due().map(|due| due - fx.now)
    );

    // Expire the brokenness for the 1st time.
    fx.fast_forward_by(secs(BROKEN_ALTERNATIVE_PROTOCOL_DELAY_SECS) - secs(1));
    assert!(fx.is_broken(&alternative_service));
    assert!(fx.was_recently_broken(&alternative_service));

    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service));
    assert!(fx.was_recently_broken(&alternative_service));

    fx.mark_broken_until_default_network_changes(&alternative_service);
    assert!(fx.is_broken(&alternative_service));
    assert!(fx.was_recently_broken(&alternative_service));
    assert_eq!(1, fx.pending_task_count());
    assert_eq!(
        Some(secs(BROKEN_ALTERNATIVE_PROTOCOL_DELAY_SECS * 2)),
        fx.services.expiration_timer_due().map(|due| due - fx.now)
    );

    // Expire the brokenness for the 2nd time.
    fx.fast_forward_by(secs(BROKEN_ALTERNATIVE_PROTOCOL_DELAY_SECS * 2) - secs(1));
    assert!(fx.is_broken(&alternative_service));
    assert!(fx.was_recently_broken(&alternative_service));

    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service));
    assert!(fx.was_recently_broken(&alternative_service));

    // The default network changes: the service is working, and the backoff
    // is cleared.
    fx.on_default_network_changed();
    assert!(!fx.is_broken(&alternative_service));
    assert!(!fx.was_recently_broken(&alternative_service));

    fx.mark_broken_until_default_network_changes(&alternative_service);
    assert!(fx.is_broken(&alternative_service));
    assert!(fx.was_recently_broken(&alternative_service));
    assert_eq!(1, fx.pending_task_count());
    assert_eq!(
        Some(secs(BROKEN_ALTERNATIVE_PROTOCOL_DELAY_SECS)),
        fx.services.expiration_timer_due().map(|due| due - fx.now)
    );
}

/// Tests the exponential backoff of the computed expiration delay when an
/// alternative service is marked broken. After being marked broken 10 times,
/// the max expiration delay is reached, and backoff no longer applies.
#[test]
fn exponential_backoff() {
    let mut fx = Fixture::new();
    let alternative_service = quic("foo", &NetworkAnonymizationKey::default());

    fx.mark_broken(&alternative_service);
    fx.fast_forward_by(mins(5) - secs(1));
    assert!(fx.is_broken(&alternative_service));
    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service));

    let steps: [i64; 9] = [10, 20, 40, 80, 160, 320, 640, 1280, 2560];
    for minutes in steps {
        fx.mark_broken(&alternative_service);
        fx.fast_forward_by(mins(minutes) - secs(1));
        assert!(fx.is_broken(&alternative_service));
        fx.fast_forward_by(secs(1));
        assert!(!fx.is_broken(&alternative_service));
    }

    // The max expiration delay has been reached: it does not increase.
    fx.mark_broken(&alternative_service);
    fx.fast_forward_by(mins(2880) - secs(1));
    assert!(fx.is_broken(&alternative_service));
    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service));

    fx.mark_broken(&alternative_service);
    fx.fast_forward_by(mins(2880) - secs(1));
    assert!(fx.is_broken(&alternative_service));
    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service));
}

fn test_exponential_backoff(initial_delay: TimeDelta, exponential_backoff_on_initial_delay: bool) {
    let mut fx = Fixture::new();
    fx.services.set_delay_params(
        &fx.features,
        Some(initial_delay),
        Some(exponential_backoff_on_initial_delay),
    );
    let alternative_service = BrokenAlternativeService::new(
        AlternativeService::new(NextProto::ProtoQUIC, "foo", 443),
        NetworkAnonymizationKey::default(),
        true,
    );

    fx.mark_broken(&alternative_service);
    fx.fast_forward_by(initial_delay - secs(1));
    assert!(fx.is_broken(&alternative_service));
    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service));

    for broken_count in 1..20i32 {
        fx.mark_broken(&alternative_service);
        let mut broken_delay = if exponential_backoff_on_initial_delay {
            initial_delay.mul(1i64 << broken_count)
        } else {
            secs(BROKEN_ALTERNATIVE_PROTOCOL_DELAY_SECS).mul(1i64 << (broken_count - 1))
        };
        if broken_delay > TimeDelta::from_days(2) {
            broken_delay = TimeDelta::from_days(2);
        }
        fx.fast_forward_by(broken_delay - secs(1));
        assert!(fx.is_broken(&alternative_service));
        fx.fast_forward_by(secs(1));
        assert!(!fx.is_broken(&alternative_service));
    }
}

#[test]
fn exponential_backoff_one_second_true() {
    test_exponential_backoff(secs(1), true);
}

#[test]
fn exponential_backoff_one_second_false() {
    test_exponential_backoff(secs(1), false);
}

#[test]
fn exponential_backoff_five_seconds_true() {
    test_exponential_backoff(secs(5), true);
}

#[test]
fn exponential_backoff_five_seconds_false() {
    test_exponential_backoff(secs(5), false);
}

#[test]
fn exponential_backoff_ten_seconds_true() {
    test_exponential_backoff(secs(10), true);
}

#[test]
fn exponential_backoff_ten_seconds_false() {
    test_exponential_backoff(secs(10), false);
}

#[test]
fn exponential_backoff_five_minutes_true() {
    test_exponential_backoff(secs(BROKEN_ALTERNATIVE_PROTOCOL_DELAY_SECS), true);
}

#[test]
fn exponential_backoff_five_minutes_false() {
    test_exponential_backoff(secs(BROKEN_ALTERNATIVE_PROTOCOL_DELAY_SECS), false);
}

/// Marks |alternative_service1| broken many times, so its next delay is long.
/// Then |alternative_service2| is broken for the first time, and must expire
/// first.
#[test]
fn remove_expired_broken_alt_svc() {
    let mut fx = Fixture::new();
    let alternative_service1 = quic("foo", &fx.network_anonymization_key1.clone());
    let alternative_service2 = quic("bar", &fx.network_anonymization_key2.clone());

    // Repeatedly mark |alternative_service1| broken and let it expire.
    fx.mark_broken(&alternative_service1);
    assert_eq!(1, fx.pending_task_count());
    fx.fast_forward_by(mins(5));
    assert_eq!(1, fx.expired.0.len());
    assert_eq!(alternative_service1, *fx.expired.0.last().unwrap());

    fx.mark_broken(&alternative_service1);
    assert_eq!(1, fx.pending_task_count());
    fx.fast_forward_by(mins(10));
    assert_eq!(2, fx.expired.0.len());
    assert_eq!(alternative_service1, *fx.expired.0.last().unwrap());

    fx.mark_broken(&alternative_service1);
    assert_eq!(1, fx.pending_task_count());
    fx.fast_forward_by(mins(20));
    assert_eq!(3, fx.expired.0.len());
    assert_eq!(alternative_service1, *fx.expired.0.last().unwrap());
    fx.expired.0.clear();

    // |alternative_service1| gets the longer delay, then |alternative_service2|
    // the shorter one.
    fx.mark_broken(&alternative_service1);
    fx.mark_broken(&alternative_service2);
    assert!(fx.is_broken(&alternative_service1));
    assert!(fx.is_broken(&alternative_service2));

    fx.fast_forward_by(mins(5) - secs(1));
    assert!(fx.is_broken(&alternative_service1));
    assert!(fx.is_broken(&alternative_service2));
    assert_eq!(0, fx.expired.0.len());

    fx.fast_forward_by(secs(1));
    assert!(fx.is_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert_eq!(1, fx.expired.0.len());
    assert_eq!(alternative_service2, fx.expired.0[0]);

    fx.fast_forward_by(mins(40) - mins(5) - secs(1));
    assert!(fx.is_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert_eq!(1, fx.expired.0.len());
    assert_eq!(alternative_service2, fx.expired.0[0]);

    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert_eq!(2, fx.expired.0.len());
    assert_eq!(alternative_service2, fx.expired.0[0]);
    assert_eq!(alternative_service1, fx.expired.0[1]);
}

/// Same as above, but for one alternative service with two different
/// NetworkAnonymizationKeys.
#[test]
fn remove_expired_broken_alt_svc_with_network_anonymization_key() {
    let mut fx = Fixture::new();
    let alternative_service1 = quic("foo", &fx.network_anonymization_key1.clone());
    let alternative_service2 = quic("foo", &fx.network_anonymization_key2.clone());

    fx.mark_broken(&alternative_service1);
    assert_eq!(1, fx.pending_task_count());
    fx.fast_forward_by(mins(5));
    assert_eq!(1, fx.expired.0.len());
    assert_eq!(alternative_service1, *fx.expired.0.last().unwrap());

    fx.mark_broken(&alternative_service1);
    assert_eq!(1, fx.pending_task_count());
    fx.fast_forward_by(mins(10));
    assert_eq!(2, fx.expired.0.len());
    assert_eq!(alternative_service1, *fx.expired.0.last().unwrap());

    fx.mark_broken(&alternative_service1);
    assert_eq!(1, fx.pending_task_count());
    fx.fast_forward_by(mins(20));
    assert_eq!(3, fx.expired.0.len());
    assert_eq!(alternative_service1, *fx.expired.0.last().unwrap());
    fx.expired.0.clear();

    fx.mark_broken(&alternative_service1);
    fx.mark_broken(&alternative_service2);
    assert!(fx.is_broken(&alternative_service1));
    assert!(fx.is_broken(&alternative_service2));

    fx.fast_forward_by(mins(5) - secs(1));
    assert!(fx.is_broken(&alternative_service1));
    assert!(fx.is_broken(&alternative_service2));
    assert_eq!(0, fx.expired.0.len());

    fx.fast_forward_by(secs(1));
    assert!(fx.is_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert_eq!(1, fx.expired.0.len());
    assert_eq!(alternative_service2, fx.expired.0[0]);

    fx.fast_forward_by(mins(40) - mins(5) - secs(1));
    assert!(fx.is_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert_eq!(1, fx.expired.0.len());
    assert_eq!(alternative_service2, fx.expired.0[0]);

    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert_eq!(2, fx.expired.0.len());
    assert_eq!(alternative_service2, fx.expired.0[0]);
    assert_eq!(alternative_service1, fx.expired.0[1]);
}

#[test]
fn set_broken_alternative_services() {
    let mut fx = Fixture::new();
    let key = NetworkAnonymizationKey::default();
    let alternative_service1 = quic("foo1", &key);
    let alternative_service2 = quic("foo2", &key);

    let delay1 = mins(1);
    let broken_list: BrokenAlternativeServiceList =
        vec![(alternative_service1.clone(), fx.now + delay1)];
    let mut recently_broken_map = RecentlyBrokenAlternativeServices::new(10);
    recently_broken_map.put(alternative_service1.clone(), 1);
    recently_broken_map.put(alternative_service2.clone(), 2);
    fx.services
        .set_broken_and_recently_broken_alternative_services(
            fx.now,
            broken_list,
            recently_broken_map,
        );

    assert!(fx.is_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert!(fx.was_recently_broken(&alternative_service1));
    assert!(fx.was_recently_broken(&alternative_service2));

    // |alternative_service1| expires after the delay in |broken_list|.
    fx.fast_forward_by(delay1 - secs(1));
    assert!(fx.is_broken(&alternative_service1));
    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service1));

    // The broken counts in |recently_broken_map| give the expiration delays.
    fx.mark_broken(&alternative_service2);
    fx.mark_broken(&alternative_service1);
    fx.fast_forward_by(mins(10) - secs(1));
    assert!(fx.is_broken(&alternative_service1));
    assert!(fx.is_broken(&alternative_service2));
    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service1));
    assert!(fx.is_broken(&alternative_service2));
    fx.fast_forward_by(mins(20) - mins(10) - secs(1));
    assert!(!fx.is_broken(&alternative_service1));
    assert!(fx.is_broken(&alternative_service2));
    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
}

#[test]
fn set_broken_alternative_services_with_existing() {
    let mut fx = Fixture::new();
    let key1 = fx.network_anonymization_key1.clone();
    let key2 = fx.network_anonymization_key2.clone();
    let alternative_service1 = quic("foo1", &NetworkAnonymizationKey::default());
    let alternative_service2 = quic("foo2", &key1);
    let alternative_service3 = quic("foo3", &key2);

    let broken_list: BrokenAlternativeServiceList = vec![
        (alternative_service1.clone(), fx.now + mins(3)),
        (alternative_service3.clone(), fx.now + mins(1)),
    ];
    let mut recently_broken_map = RecentlyBrokenAlternativeServices::new(10);
    recently_broken_map.put(alternative_service1.clone(), 1);
    recently_broken_map.put(alternative_service3.clone(), 1);

    // |alternative_service1| and |alternative_service2| expire in 5 minutes.
    fx.mark_broken(&alternative_service1);
    fx.mark_broken(&alternative_service2);

    // Adding |broken_list| overwrites |alternative_service1|'s expiration to 3
    // minutes, and marks |alternative_service3| broken for 1 minute.
    fx.services
        .set_broken_and_recently_broken_alternative_services(
            fx.now,
            broken_list,
            recently_broken_map,
        );
    assert!(fx.is_broken(&alternative_service1));
    assert!(fx.is_broken(&alternative_service2));
    assert!(fx.is_broken(&alternative_service3));

    fx.fast_forward_by(mins(1) - secs(1));
    assert!(fx.is_broken(&alternative_service1));
    assert!(fx.is_broken(&alternative_service2));
    assert!(fx.is_broken(&alternative_service3));
    fx.fast_forward_by(secs(1));
    assert!(fx.is_broken(&alternative_service1));
    assert!(fx.is_broken(&alternative_service2));
    assert!(!fx.is_broken(&alternative_service3));

    // |alternative_service1|'s brokenness expires in 2 more minutes.
    fx.fast_forward_by(mins(2) - secs(1));
    assert!(fx.is_broken(&alternative_service1));
    assert!(fx.is_broken(&alternative_service2));
    assert!(!fx.is_broken(&alternative_service3));
    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service1));
    assert!(fx.is_broken(&alternative_service2));
    assert!(!fx.is_broken(&alternative_service3));

    // |alternative_service2|'s brokenness expires in 2 more minutes.
    fx.fast_forward_by(mins(2) - secs(1));
    assert!(!fx.is_broken(&alternative_service1));
    assert!(fx.is_broken(&alternative_service2));
    assert!(!fx.is_broken(&alternative_service3));
    fx.fast_forward_by(secs(1));
    assert!(!fx.is_broken(&alternative_service1));
    assert!(!fx.is_broken(&alternative_service2));
    assert!(!fx.is_broken(&alternative_service3));

    // Recently broken services are in most-recently-used order.
    // SetBrokenAndRecentlyBrokenAlternativeServices() adds entries of
    // |recently_broken_map| that are not already recently broken to the back.
    // Here only |alternative_service3| is added.
    let order: Vec<BrokenAlternativeService> = fx
        .services
        .recently_broken_alternative_services()
        .iter()
        .map(|(service, _)| service.clone())
        .collect();
    assert_eq!(
        vec![
            alternative_service2.clone(),
            alternative_service1.clone(),
            alternative_service3.clone(),
        ],
        order
    );
}

#[test]
fn schedule_expire_task_after_expire() {
    let mut fx = Fixture::new();
    let key = NetworkAnonymizationKey::default();
    let alternative_service1 = quic("foo", &key);
    let alternative_service2 = quic("bar", &key);

    // |alternative_service1| expires, so its next delay is longer.
    fx.mark_broken(&alternative_service1);
    fx.fast_forward_by(mins(5));
    assert!(!fx.is_broken(&alternative_service1));
    assert_eq!(0, fx.pending_task_count());

    // Mark |alternative_service1| and |alternative_service2| broken, and let
    // |alternative_service2| expire.
    fx.mark_broken(&alternative_service1);
    fx.mark_broken(&alternative_service2);
    fx.fast_forward_by(mins(5));
    assert!(!fx.is_broken(&alternative_service2));
    assert!(fx.is_broken(&alternative_service1));
    // An expiration is scheduled for |alternative_service1|.
    assert_eq!(1, fx.pending_task_count());
}

#[test]
fn clear() {
    let mut fx = Fixture::new();
    let key = NetworkAnonymizationKey::default();
    let alternative_service1 = quic("foo", &key);
    let alternative_service2 = quic("bar", &key);

    fx.mark_broken(&alternative_service1);
    fx.services.mark_recently_broken(&alternative_service2);
    assert!(fx.is_broken(&alternative_service1));
    assert!(fx.was_recently_broken(&alternative_service1));
    assert!(fx.was_recently_broken(&alternative_service2));

    fx.services.clear();
    assert!(!fx.is_broken(&alternative_service1));
    assert!(!fx.was_recently_broken(&alternative_service1));
    assert!(!fx.was_recently_broken(&alternative_service2));

    let broken_list: BrokenAlternativeServiceList =
        vec![(alternative_service1.clone(), fx.now + mins(1))];
    let mut recently_broken_map = RecentlyBrokenAlternativeServices::new(10);
    recently_broken_map.put(alternative_service2.clone(), 2);
    fx.services
        .set_broken_and_recently_broken_alternative_services(
            fx.now,
            broken_list,
            recently_broken_map,
        );
    assert!(fx.is_broken(&alternative_service1));
    assert!(fx.was_recently_broken(&alternative_service1));
    assert!(fx.was_recently_broken(&alternative_service2));

    fx.services.clear();
    assert!(!fx.is_broken(&alternative_service1));
    assert!(!fx.was_recently_broken(&alternative_service1));
    assert!(!fx.was_recently_broken(&alternative_service2));
}

#[test]
fn initial_delay_finch_flag() {
    let mut features = FeatureList::default();
    features.set_enabled(&INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE, true);
    features.set_param(
        INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE_PARAM.feature,
        INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE_PARAM.name,
        "10s",
    );
    let mut services = BrokenAlternativeServices::new(&features, 50);
    let now = TimeTicks::default();
    let alternative_service = http2("foo", 443, &same_site_key("foo"));

    services.mark_broken(&features, now, &alternative_service);
    assert!(services.is_broken(&alternative_service));
    assert_eq!(
        Some(now + secs(10)),
        services.brokenness_expiration(&alternative_service)
    );
}

#[test]
fn max_delay_finch_flag() {
    let mut features = FeatureList::default();
    features.set_enabled(&MAX_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE, true);
    features.set_param(
        MAX_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE_PARAM.feature,
        MAX_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE_PARAM.name,
        "100s",
    );
    // The initial delay is 300 seconds, as the initial delay feature is off.
    features.set_enabled(&INITIAL_DELAY_FOR_BROKEN_ALTERNATIVE_SERVICE, false);
    let mut services = BrokenAlternativeServices::new(&features, 50);
    let mut now = TimeTicks::default();
    let alternative_service = http2("foo", 443, &same_site_key("foo"));
    let mut sink = ExpiredRecorder::default();

    services.mark_broken(&features, now, &alternative_service);
    now = now + secs(300);
    // The first brokenness expires at this time.
    services.on_expiration_timer_fired(now, &mut sink);
    services.mark_broken(&features, now, &alternative_service);
    assert!(services.is_broken(&alternative_service));
    assert_eq!(
        Some(now + secs(100)),
        services.brokenness_expiration(&alternative_service)
    );
}

/// Unlike the fixture above, this one keeps the features that ship by default:
/// 10 seconds initial, 30 minutes maximum.
#[test]
fn default_feature_state_exponential_backoff() {
    let features = FeatureList::default();
    let mut services = BrokenAlternativeServices::new(&features, 50);
    let mut now = TimeTicks::default();
    let alternative_service = BrokenAlternativeService::new(
        AlternativeService::new(NextProto::ProtoQUIC, "foo", 443),
        NetworkAnonymizationKey::default(),
        true,
    );
    let mut sink = ExpiredRecorder::default();

    let initial_delay = secs(10);
    let max_delay = mins(30);

    // The delay starts at the initial delay and doubles every time the service
    // is marked broken again, until it reaches the max delay.
    let mut expected_delay = initial_delay;
    while expected_delay < max_delay {
        services.mark_broken(&features, now, &alternative_service);
        now = now + expected_delay - secs(1);
        services.on_expiration_timer_fired(now, &mut sink);
        assert!(services.is_broken(&alternative_service));
        now = now + secs(1);
        services.on_expiration_timer_fired(now, &mut sink);
        assert!(!services.is_broken(&alternative_service));
        expected_delay = expected_delay.mul(2);
    }

    // The max delay has been reached: later delays do not increase.
    for _ in 0..3 {
        services.mark_broken(&features, now, &alternative_service);
        now = now + max_delay - secs(1);
        services.on_expiration_timer_fired(now, &mut sink);
        assert!(services.is_broken(&alternative_service));
        now = now + secs(1);
        services.on_expiration_timer_fired(now, &mut sink);
        assert!(!services.is_broken(&alternative_service));
    }
}

/// Not in C++. The stored list may name a service more than once. The last one
/// counts, and every service stays in the list once.
#[test]
fn set_broken_alternative_services_with_duplicates() {
    for has_old_entry in [false, true] {
        let mut fx = Fixture::new();
        let key = NetworkAnonymizationKey::default();
        let a = quic("a", &key);
        let b = quic("b", &key);
        if has_old_entry {
            fx.mark_broken(&a);
        }
        let list = vec![
            (a.clone(), fx.now + mins(7)),
            (b.clone(), fx.now + mins(9)),
            (a.clone(), fx.now + mins(8)),
            (a.clone(), fx.now + mins(2)),
            (b.clone(), fx.now + mins(1)),
        ];
        let now = fx.now;
        fx.services
            .set_broken_and_recently_broken_alternative_services(
                now,
                list,
                RecentlyBrokenAlternativeServices::new(10),
            );
        assert!(fx.is_broken(&a) && fx.is_broken(&b));
        fx.fast_forward_by(mins(1));
        assert!(fx.is_broken(&a) && !fx.is_broken(&b));
        fx.fast_forward_by(mins(1));
        assert!(!fx.is_broken(&a));
        // No other entry expires later.
        fx.fast_forward_by(mins(60));
        assert_eq!(fx.expired.0, [b, a], "{has_old_entry}");
    }
}
