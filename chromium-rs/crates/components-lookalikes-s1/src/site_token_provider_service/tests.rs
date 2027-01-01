// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::time::TimeDelta;

use super::*;
use crate::features::{SITE_TOKEN_PROVIDER_ENABLED, SITE_TOKEN_REFRESH_INTERVAL};
use crate::site_token_provider::TokenUpdateCallback;
use crate::site_token_test_utils::{sign_in_event, sign_out_event, FakeIdentity};

/// A provider that records the callback and counts the fetches.
#[derive(Default)]
struct MockProvider {
    callback: RefCell<Option<TokenUpdateCallback>>,
    update_calls: Cell<u32>,
}

impl MockProvider {
    fn send(&self, tokens: Option<TokenMap>) {
        let callback = self.callback.borrow().clone();
        if let Some(callback) = callback {
            callback(tokens);
        }
    }
}

impl SiteTokenProvider for Rc<MockProvider> {
    fn set_token_update_callback(&self, callback: TokenUpdateCallback) {
        *self.callback.borrow_mut() = Some(callback);
    }

    fn update_state(&self) {
        self.update_calls.set(self.update_calls.get() + 1);
    }
}

fn tokens(entries: &[(&str, &str)]) -> Option<TokenMap> {
    Some(
        entries
            .iter()
            .map(|(domain, token)| ((*domain).to_owned(), (*token).to_owned()))
            .collect(),
    )
}

/// The features of the tests: the feature is on, with the given parameters.
fn features_with(params: &[(&str, &str)]) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&SITE_TOKEN_PROVIDER_ENABLED, true);
    for (name, value) in params {
        features.set_param(&SITE_TOKEN_PROVIDER_ENABLED, name, value);
    }
    features
}

struct Harness {
    identity: Rc<FakeIdentity>,
    mock: Rc<MockProvider>,
    queue: TaskQueue,
    service: SiteTokenProviderService<FakeIdentity>,
}

impl Harness {
    /// Creates the service, signed in or not, with the given features.
    fn new(signed_in: bool, features: FeatureList) -> Self {
        let identity = Rc::new(FakeIdentity::default());
        if signed_in {
            identity.sign_in();
        }
        let mock = Rc::new(MockProvider::default());
        let queue = TaskQueue::default();
        let service = SiteTokenProviderService::new(
            Rc::clone(&identity),
            Box::new(Rc::clone(&mock)),
            features,
            queue.clone(),
        );
        Self {
            identity,
            mock,
            queue,
            service,
        }
    }

    fn with_account() -> Self {
        Self::new(true, features_with(&[]))
    }

    fn refresh_interval(&self) -> TimeDelta {
        SITE_TOKEN_REFRESH_INTERVAL.get(&features_with(&[]))
    }

    fn fast_forward(&self, delta: TimeDelta) {
        self.queue.fast_forward_by(delta);
    }
}

#[test]
fn updates_state_on_startup_if_signed_in() {
    let harness = Harness::with_account();
    assert_eq!(harness.mock.update_calls.get(), 1);
    harness.service.shutdown();
}

#[test]
fn updates_state_on_sign_in() {
    let harness = Harness::new(false, features_with(&[]));
    assert_eq!(harness.mock.update_calls.get(), 0);
    harness.identity.sign_in();
    harness.service.on_primary_account_changed(&sign_in_event());
    assert_eq!(harness.mock.update_calls.get(), 1);
    harness.service.shutdown();
}

#[test]
fn refreshes_periodically() {
    let harness = Harness::with_account();
    harness.mock.send(tokens(&[("example.com", "token1")]));
    assert_eq!(
        harness.service.get_token_for_domain("example.com"),
        "token1"
    );

    let interval = harness.refresh_interval();
    harness.fast_forward(interval - TimeDelta::from_secs(1));
    assert_eq!(harness.mock.update_calls.get(), 1);
    harness.fast_forward(TimeDelta::from_secs(1));
    assert_eq!(harness.mock.update_calls.get(), 2);

    harness.mock.send(tokens(&[("example.com", "token2")]));
    assert_eq!(
        harness.service.get_token_for_domain("example.com"),
        "token2"
    );
    harness.fast_forward(interval - TimeDelta::from_secs(1));
    assert_eq!(harness.mock.update_calls.get(), 2);
    harness.fast_forward(TimeDelta::from_secs(1));
    assert_eq!(harness.mock.update_calls.get(), 3);

    harness.service.shutdown();
}

#[test]
fn keeps_cache_and_refresh_after_failed_fetch() {
    let harness = Harness::with_account();
    harness.mock.send(tokens(&[("example.com", "token1")]));

    harness.fast_forward(harness.refresh_interval());
    assert_eq!(harness.mock.update_calls.get(), 2);

    harness.mock.send(None);
    assert_eq!(
        harness.service.get_token_for_domain("example.com"),
        "token1"
    );

    harness.fast_forward(harness.refresh_interval());
    assert_eq!(harness.mock.update_calls.get(), 3);

    harness.service.shutdown();
}

#[test]
fn clears_cache_on_empty_successful_fetch() {
    let harness = Harness::with_account();
    harness.mock.send(tokens(&[("example.com", "token1")]));
    harness.mock.send(Some(TokenMap::new()));
    assert!(harness
        .service
        .get_token_for_domain("example.com")
        .is_empty());
    harness.service.shutdown();
}

#[test]
fn does_not_schedule_timer_when_interval_is_zero() {
    let harness = Harness::new(
        true,
        features_with(&[("site_token_refresh_interval", "0s")]),
    );
    harness.mock.send(tokens(&[("example.com", "token1")]));

    harness.fast_forward(TimeDelta::from_days(14));
    assert_eq!(harness.mock.update_calls.get(), 1);

    harness.service.shutdown();
}

#[test]
fn is_domain_allowlisted() {
    let service = Harness::new(
        false,
        features_with(&[("site_token_allowlist", "example.com,www.test.com")]),
    );
    let allowlisted = &service.service;
    assert!(allowlisted.is_domain_allowlisted("example.com"));
    assert!(allowlisted.is_domain_allowlisted("www.example.com"));
    assert!(allowlisted.is_domain_allowlisted("test.com"));
    assert!(allowlisted.is_domain_allowlisted("www.test.com"));
    assert!(!allowlisted.is_domain_allowlisted("other.com"));
    assert!(!allowlisted.is_domain_allowlisted("sub.example.com"));
    assert!(allowlisted.has_allowlisted_domains());
    service.service.shutdown();
}

#[test]
fn empty_allowlist() {
    let harness = Harness::new(false, features_with(&[("site_token_allowlist", "")]));
    assert!(!harness.service.is_domain_allowlisted("example.com"));
    assert!(!harness.service.has_allowlisted_domains());
    harness.service.shutdown();
}

#[test]
fn returns_tokens_for_matching_domains_only() {
    let cases = [
        ("site1.com", "token-site-1"),
        ("site3.com", "token-site-3"),
        ("www.site1.com", "token-site-1"),
        ("www.site3.com", "token-site-3"),
        ("site2.com", "token-site-2"),
        ("secondary.site1.com", ""),
        ("google.com", ""),
    ];
    for (query_domain, expected_token) in cases {
        let harness = Harness::with_account();
        harness.mock.send(tokens(&[
            ("www.site1.com", "token-site-1"),
            ("site2.com", "token-site-2"),
            ("site3.com", "token-site-3"),
        ]));
        assert_eq!(
            harness.service.get_token_for_domain(query_domain),
            expected_token,
            "{query_domain}"
        );
        harness.service.shutdown();
    }
}

#[test]
fn sign_out_clears_cache_and_stops_refresh() {
    let harness = Harness::with_account();
    harness.mock.send(tokens(&[("example.com", "token1")]));
    assert_eq!(
        harness.service.get_token_for_domain("example.com"),
        "token1"
    );

    harness.identity.sign_out();
    harness
        .service
        .on_primary_account_changed(&sign_out_event());
    assert!(harness
        .service
        .get_token_for_domain("example.com")
        .is_empty());

    harness.fast_forward(harness.refresh_interval());
    assert_eq!(harness.mock.update_calls.get(), 1);

    harness.service.shutdown();
}

#[test]
fn in_flight_token_update_ignored_if_signed_out() {
    let harness = Harness::with_account();
    harness.identity.sign_out();
    harness
        .service
        .on_primary_account_changed(&sign_out_event());

    harness.mock.send(tokens(&[("example.com", "token_stale")]));
    assert!(harness
        .service
        .get_token_for_domain("example.com")
        .is_empty());

    harness.fast_forward(harness.refresh_interval());
    assert_eq!(harness.mock.update_calls.get(), 1);

    harness.service.shutdown();
}

#[test]
fn caches_tokens_after_sign_out_and_sign_in() {
    let harness = Harness::with_account();
    let weak_service = harness.service.get_weak_ptr();

    harness.identity.sign_out();
    harness
        .service
        .on_primary_account_changed(&sign_out_event());

    harness.identity.sign_in();
    harness.service.on_primary_account_changed(&sign_in_event());
    assert_eq!(harness.mock.update_calls.get(), 2);

    harness.mock.send(tokens(&[("example.com", "token1")]));
    assert_eq!(
        harness.service.get_token_for_domain("example.com"),
        "token1"
    );

    // The header client holds a weak pointer to the service.
    assert!(weak_service.upgrade().is_some());

    harness.fast_forward(harness.refresh_interval());
    assert_eq!(harness.mock.update_calls.get(), 3);

    harness.service.shutdown();
}
