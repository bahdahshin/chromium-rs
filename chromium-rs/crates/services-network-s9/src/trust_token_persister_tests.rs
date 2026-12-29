// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports the in-memory instance of `TrustTokenPersisterTest` in
//! `services/network/trust_tokens/trust_token_persister_unittest.cc`.
//!
//! The C++ test is typed over three persisters. The two SQLite ones are not
//! in this slice, and their tests are not ported here.

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::services::network::trust_tokens::proto::public::{
    Timestamp, TrustToken, TrustTokenRedemptionRecord,
};
use chromium_proto::services::network::trust_tokens::proto::storage::{
    TrustTokenIssuerConfig, TrustTokenIssuerToplevelPairConfig, TrustTokenToplevelConfig,
};
use services_network_s4::trust_tokens_types::{TimeToTimestamp, TimestampToTime};
use services_network_s8::trust_tokens::suitable_trust_token_origin::{
    IsOriginPotentiallyTrustworthy, SuitableTrustTokenOrigin,
};
use url_parse_s1::gurl;
use url_s3::origin::Origin;

use crate::in_memory_trust_token_persister::InMemoryTrustTokenPersister;
use crate::origin_access_list::to_mojom_origin;
use crate::test_util::with_deps;
use crate::trust_token_persister::TrustTokenPersister;

struct AllTrustworthy;

impl IsOriginPotentiallyTrustworthy for AllTrustworthy {
    fn is_origin_potentially_trustworthy(&self, _origin: &Origin) -> bool {
        true
    }
}

/// `*SuitableTrustTokenOrigin::Create(GURL(spec))`.
fn origin(spec: &str) -> SuitableTrustTokenOrigin {
    with_deps(|deps| {
        SuitableTrustTokenOrigin::create_from_url(deps.url, &AllTrustworthy, &gurl(spec))
    })
    .expect("suitable origin")
}

fn before_begin() -> Time {
    Time::from_origin(TimeDelta::from_micros(12345))
}

fn begin_time() -> Time {
    before_begin() + TimeDelta::from_micros(1)
}

fn time_in_window() -> Time {
    begin_time() + TimeDelta::from_secs(42)
}

fn end_time() -> Time {
    time_in_window() + TimeDelta::from_secs(1)
}

fn after_end_time() -> Time {
    end_time() + TimeDelta::from_micros(1)
}

fn timestamp_from_micros(micros: i64) -> Timestamp {
    TimeToTimestamp(Time::from_origin(TimeDelta::from_micros(micros)))
}

/// `GenericKeyMatcher`: matches the one origin.
fn key_matcher_for(
    target: &SuitableTrustTokenOrigin,
) -> impl Fn(&SuitableTrustTokenOrigin) -> bool + '_ {
    move |origin| origin == target
}

/// `GenericTimeMatcher`: whether `creation_time` is inside the window.
fn in_window(begin: Time, end: Time) -> impl Fn(&Time) -> bool {
    move |creation_time| {
        let creation_delta = creation_time.since_origin();
        !(creation_delta < begin.since_origin() || creation_delta > end.since_origin())
    }
}

fn always_false_key(_origin: &SuitableTrustTokenOrigin) -> bool {
    false
}

fn always_true_key(_origin: &SuitableTrustTokenOrigin) -> bool {
    true
}

fn always_false_time(_time: &Time) -> bool {
    false
}

fn always_true_time(_time: &Time) -> bool {
    true
}

/// A redemption record with the body, verification key and lifetime of the
/// C++ tests.
fn redemption_record(creation_time: Option<Time>) -> TrustTokenRedemptionRecord {
    TrustTokenRedemptionRecord {
        body: Some(b"rr body".to_vec()),
        token_verification_key: Some(b"key".to_vec()),
        lifetime: Some(1234567),
        creation_time: creation_time.map(TimeToTimestamp),
        ..Default::default()
    }
}

#[test]
fn negative_results() {
    let mut persister = InMemoryTrustTokenPersister::new();
    let origin = origin("https://a.com/");
    assert_eq!(persister.get_issuer_config(&origin), None);
    assert_eq!(persister.get_toplevel_config(&origin), None);
    assert_eq!(
        persister.get_issuer_toplevel_pair_config(&origin, &origin),
        None
    );
}

#[test]
fn stores_issuer_configs() {
    let mut persister = InMemoryTrustTokenPersister::new();
    let config = TrustTokenIssuerConfig {
        tokens: vec![TrustToken {
            body: Some(b"token token token".to_vec()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let origin = origin("https://a.com/");
    persister.set_issuer_config(&origin, config.clone());
    assert_eq!(persister.get_issuer_config(&origin), Some(config));
}

#[test]
fn stores_toplevel_configs() {
    let mut persister = InMemoryTrustTokenPersister::new();
    let config = TrustTokenToplevelConfig {
        associated_issuers: vec!["an issuer".to_owned()],
        ..Default::default()
    };
    let origin = origin("https://a.com/");
    persister.set_toplevel_config(&origin, config.clone());
    assert_eq!(persister.get_toplevel_config(&origin), Some(config));
}

#[test]
fn stores_issuer_toplevel_pair_configs() {
    let mut persister = InMemoryTrustTokenPersister::new();
    let config = TrustTokenIssuerToplevelPairConfig {
        penultimate_redemption: Some(timestamp_from_micros(100)),
        last_redemption: Some(timestamp_from_micros(200)),
        ..Default::default()
    };
    let toplevel = origin("https://a.com/");
    let issuer = origin("https://issuer.com/");
    persister.set_issuer_toplevel_pair_config(&issuer, &toplevel, config.clone());
    assert_eq!(
        persister.get_issuer_toplevel_pair_config(&issuer, &toplevel),
        Some(config)
    );
}

#[test]
fn call_delete_on_empty_persister() {
    let mut persister = InMemoryTrustTokenPersister::new();
    assert!(!persister.delete_for_origins(&always_true_key, &always_true_time));
}

#[test]
fn deletes_issuer_toplevel_keyed_data_no_rr() {
    let mut persister = InMemoryTrustTokenPersister::new();
    let pair_config = TrustTokenIssuerToplevelPairConfig {
        penultimate_redemption: Some(timestamp_from_micros(100)),
        last_redemption: Some(timestamp_from_micros(200)),
        ..Default::default()
    };
    let toplevel = origin("https://a.com/");
    let issuer = origin("https://issuer.com/");
    persister.set_issuer_toplevel_pair_config(&issuer, &toplevel, pair_config);
    assert!(persister.delete_for_origins(&key_matcher_for(&issuer), &always_false_time));
    assert_eq!(
        persister.get_issuer_toplevel_pair_config(&issuer, &toplevel),
        None
    );
}

#[test]
fn deletes_issuer_toplevel_keyed_data_has_rr_no_creation_time() {
    let mut persister = InMemoryTrustTokenPersister::new();
    let pair_config = TrustTokenIssuerToplevelPairConfig {
        penultimate_redemption: Some(timestamp_from_micros(100)),
        last_redemption: Some(timestamp_from_micros(200)),
        redemption_record: Some(redemption_record(None)),
        ..Default::default()
    };
    let toplevel = origin("https://a.com/");
    let issuer = origin("https://issuer.com/");
    persister.set_issuer_toplevel_pair_config(&issuer, &toplevel, pair_config);
    assert!(persister
        .get_issuer_toplevel_pair_config(&issuer, &toplevel)
        .is_some());
    assert!(!persister.delete_for_origins(&always_false_key, &always_true_time));
    assert!(persister
        .get_issuer_toplevel_pair_config(&issuer, &toplevel)
        .is_some());
    assert!(persister.delete_for_origins(&key_matcher_for(&toplevel), &always_false_time));
    assert_eq!(
        persister.get_issuer_toplevel_pair_config(&issuer, &toplevel),
        None
    );
}

#[test]
fn deletes_issuer_toplevel_keyed_data_has_rr_has_creation_time_no_match() {
    let mut persister = InMemoryTrustTokenPersister::new();
    let mut pair_config = TrustTokenIssuerToplevelPairConfig {
        penultimate_redemption: Some(timestamp_from_micros(100)),
        last_redemption: Some(timestamp_from_micros(100)),
        redemption_record: Some(redemption_record(Some(before_begin()))),
        ..Default::default()
    };
    let toplevel = origin("https://a.com/");
    let issuer = origin("https://issuer.com/");
    persister.set_issuer_toplevel_pair_config(&issuer, &toplevel, pair_config.clone());
    assert!(persister
        .get_issuer_toplevel_pair_config(&issuer, &toplevel)
        .is_some());
    let window = in_window(begin_time(), end_time());
    assert!(!persister.delete_for_origins(&key_matcher_for(&issuer), &window));
    assert!(persister
        .get_issuer_toplevel_pair_config(&issuer, &toplevel)
        .is_some());
    if let Some(rr) = pair_config.redemption_record.as_mut() {
        rr.creation_time = Some(TimeToTimestamp(after_end_time()));
    }
    assert!(!persister.delete_for_origins(&key_matcher_for(&issuer), &window));
    assert!(persister
        .get_issuer_toplevel_pair_config(&issuer, &toplevel)
        .is_some());
}

#[test]
fn deletes_issuer_toplevel_keyed_data_has_rr_has_creation_time_matches() {
    let mut persister = InMemoryTrustTokenPersister::new();
    let pair_config = TrustTokenIssuerToplevelPairConfig {
        penultimate_redemption: Some(timestamp_from_micros(100)),
        last_redemption: Some(timestamp_from_micros(200)),
        redemption_record: Some(redemption_record(Some(time_in_window()))),
        ..Default::default()
    };
    let toplevel = origin("https://a.com/");
    let issuer = origin("https://issuer.com/");
    persister.set_issuer_toplevel_pair_config(&issuer, &toplevel, pair_config);
    assert!(persister
        .get_issuer_toplevel_pair_config(&issuer, &toplevel)
        .is_some());
    assert!(persister.delete_for_origins(
        &key_matcher_for(&toplevel),
        &in_window(begin_time(), end_time())
    ));
    assert_eq!(
        persister.get_issuer_toplevel_pair_config(&issuer, &toplevel),
        None
    );
}

#[test]
fn deletes_issuer_keyed_data_key_no_tokens() {
    let mut persister = InMemoryTrustTokenPersister::new();
    let issuer = origin("https://issuer.com/");
    persister.set_issuer_config(&issuer, TrustTokenIssuerConfig::default());
    assert!(persister.get_issuer_config(&issuer).is_some());
    assert!(!persister.delete_for_origins(&always_false_key, &always_true_time));
    assert!(persister.get_issuer_config(&issuer).is_some());
    assert!(persister.delete_for_origins(&key_matcher_for(&issuer), &always_false_time));
    assert_eq!(persister.get_issuer_config(&issuer), None);
}

#[test]
fn deletes_issuer_keyed_data_key_has_token_no_creation_time() {
    let mut persister = InMemoryTrustTokenPersister::new();
    let config = TrustTokenIssuerConfig {
        tokens: vec![TrustToken {
            signing_key: Some(b"key".to_vec()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let issuer = origin("https://issuer.com/");
    persister.set_issuer_config(&issuer, config);
    assert!(persister.get_issuer_config(&issuer).is_some());
    assert!(persister.delete_for_origins(&key_matcher_for(&issuer), &always_false_time));
    assert_eq!(persister.get_issuer_config(&issuer), None);
}

#[test]
fn deletes_issuer_keyed_data_key_has_token_with_creation_time() {
    let mut persister = InMemoryTrustTokenPersister::new();
    let token = |time: Time| TrustToken {
        signing_key: Some(b"key".to_vec()),
        creation_time: Some(TimeToTimestamp(time)),
        ..Default::default()
    };
    let config = TrustTokenIssuerConfig {
        tokens: vec![token(before_begin())],
        ..Default::default()
    };
    let issuer = origin("https://issuer.com/");
    persister.set_issuer_config(&issuer, config);
    assert!(persister.get_issuer_config(&issuer).is_some());
    let window = in_window(begin_time(), end_time());
    assert!(!persister.delete_for_origins(&key_matcher_for(&issuer), &window));
    assert!(persister.get_issuer_config(&issuer).is_some());
    let config = TrustTokenIssuerConfig {
        tokens: vec![token(time_in_window())],
        ..Default::default()
    };
    persister.set_issuer_config(&issuer, config);
    assert!(persister.delete_for_origins(&key_matcher_for(&issuer), &window));
    assert_eq!(persister.get_issuer_config(&issuer), None);
}

#[test]
fn deletes_toplevel_keyed_data() {
    let mut persister = InMemoryTrustTokenPersister::new();
    let toplevel_config = TrustTokenToplevelConfig {
        associated_issuers: vec!["some issuer".to_owned()],
        ..Default::default()
    };
    let toplevel = origin("https://a.com/");
    persister.set_toplevel_config(&toplevel, toplevel_config);
    assert!(persister.get_toplevel_config(&toplevel).is_some());
    assert!(!persister.delete_for_origins(&always_false_key, &always_true_time));
    assert!(persister.delete_for_origins(&key_matcher_for(&toplevel), &always_false_time));
    assert_eq!(persister.get_toplevel_config(&toplevel), None);
}

/// The three tokens of `RetrievesAvailableTrustTokens`, with `key`.
fn token_with_time(body: &str, time: Time) -> TrustToken {
    TrustToken {
        body: Some(body.as_bytes().to_vec()),
        signing_key: Some(b"key".to_vec()),
        creation_time: Some(TimeToTimestamp(time)),
        ..Default::default()
    }
}

#[test]
fn retrieves_available_trust_tokens() {
    let mut persister = InMemoryTrustTokenPersister::new();
    assert!(persister.get_stored_trust_token_counts().is_empty());
    let my_token = TrustToken {
        body: Some(b"token token token".to_vec()),
        creation_time: Some(TimeToTimestamp(time_in_window())),
        ..Default::default()
    };
    let config = TrustTokenIssuerConfig {
        tokens: vec![my_token],
        ..Default::default()
    };
    let origin = origin("https://a.com/");
    persister.set_issuer_config(&origin, config);
    let result = persister.get_stored_trust_token_counts();
    assert_eq!(result.len(), 1);
    assert_eq!(result.iter().next(), Some((&origin, &1)));
}

#[test]
fn retrieves_redemption_records_by_issuer_toplevel_pair() {
    let mut persister = InMemoryTrustTokenPersister::new();
    let toplevel_a = origin("https://a.com/");
    let toplevel_b = origin("https://b.com/");
    let issuer_a = origin("https://issuer_a.com/");
    let issuer_b = origin("https://issuer_b.com/");
    assert!(persister.get_redemption_records().is_empty());
    let last_redemption = timestamp_from_micros(200);
    let config = TrustTokenIssuerToplevelPairConfig {
        penultimate_redemption: Some(timestamp_from_micros(100)),
        last_redemption: Some(last_redemption.clone()),
        redemption_record: Some(redemption_record(Some(before_begin()))),
        ..Default::default()
    };
    persister.set_issuer_toplevel_pair_config(&issuer_a, &toplevel_a, config.clone());
    let result = persister.get_redemption_records();
    assert_eq!(result.len(), 1);
    assert!(result.contains_key(issuer_a.origin()));
    assert_eq!(
        result[issuer_a.origin()][0].toplevel_origin,
        to_mojom_origin(toplevel_a.origin())
    );
    assert_eq!(
        result[issuer_a.origin()][0].last_redemption,
        TimestampToTime(&last_redemption)
    );

    persister.set_issuer_toplevel_pair_config(&issuer_b, &toplevel_b, config.clone());
    let result = persister.get_redemption_records();
    assert_eq!(result.len(), 2);
    assert!(result.contains_key(issuer_b.origin()));
    assert_eq!(
        result[issuer_b.origin()][0].toplevel_origin,
        to_mojom_origin(toplevel_b.origin())
    );
    assert_eq!(
        result[issuer_b.origin()][0].last_redemption,
        TimestampToTime(&last_redemption)
    );

    persister.set_issuer_toplevel_pair_config(&issuer_a, &toplevel_b, config);
    let result = persister.get_redemption_records();
    assert_eq!(result.len(), 2);
    assert_eq!(result[issuer_a.origin()].len(), 2);
}

#[test]
fn some_tokens_are_out_of_time_window() {
    let mut persister = InMemoryTrustTokenPersister::new();
    let mut before = token_with_time("before begin time", before_begin());
    before.signing_key = Some(b"key".to_vec());
    let config = TrustTokenIssuerConfig {
        tokens: vec![
            before,
            token_with_time("between begin and end time", time_in_window()),
            token_with_time("after end", after_end_time()),
        ],
        ..Default::default()
    };
    let issuer = origin("https://issuer.com/");
    persister.set_issuer_config(&issuer, config);
    assert!(persister.delete_for_origins(
        &key_matcher_for(&issuer),
        &in_window(begin_time(), end_time())
    ));
    let remaining = persister.get_issuer_config(&issuer).expect("config");
    assert_eq!(remaining.tokens.len(), 2);
    assert_eq!(remaining.tokens[0].body(), b"before begin time");
    assert_eq!(remaining.tokens[1].body(), b"after end");
}

#[test]
fn all_tokens_are_within_time_window() {
    let mut persister = InMemoryTrustTokenPersister::new();
    let mut tokens = Vec::new();
    for i in 0..5 {
        tokens.push(token_with_time(
            "token towards begin time",
            begin_time() + TimeDelta::from_micros(i),
        ));
        tokens.push(token_with_time(
            "token towards end time",
            end_time() - TimeDelta::from_micros(i),
        ));
    }
    let issuer = origin("https://issuer.com/");
    persister.set_issuer_config(
        &issuer,
        TrustTokenIssuerConfig {
            tokens,
            ..Default::default()
        },
    );
    assert!(persister.delete_for_origins(
        &key_matcher_for(&issuer),
        &in_window(begin_time(), end_time())
    ));
    assert_eq!(persister.get_issuer_config(&issuer), None);
}

#[test]
fn all_tokens_are_out_of_time_window() {
    let mut persister = InMemoryTrustTokenPersister::new();
    let config = TrustTokenIssuerConfig {
        tokens: vec![
            token_with_time("before begin time", before_begin()),
            token_with_time("after end", after_end_time()),
        ],
        ..Default::default()
    };
    let issuer = origin("https://issuer.com/");
    persister.set_issuer_config(&issuer, config);
    assert!(!persister.delete_for_origins(
        &key_matcher_for(&issuer),
        &in_window(begin_time(), end_time())
    ));
    let remaining = persister.get_issuer_config(&issuer).expect("config");
    assert_eq!(remaining.tokens.len(), 2);
    assert_eq!(remaining.tokens[0].body(), b"before begin time");
    assert_eq!(remaining.tokens[1].body(), b"after end");
}

#[test]
fn do_not_delete_out_of_time_window_redemption_record() {
    let mut persister = InMemoryTrustTokenPersister::new();
    let config = TrustTokenIssuerToplevelPairConfig {
        penultimate_redemption: Some(timestamp_from_micros(100)),
        last_redemption: Some(timestamp_from_micros(200)),
        redemption_record: Some(redemption_record(Some(before_begin()))),
        ..Default::default()
    };
    let toplevel = origin("https://a.com/");
    let issuer = origin("https://issuer.com/");
    persister.set_issuer_toplevel_pair_config(&issuer, &toplevel, config.clone());
    let window = in_window(begin_time(), end_time());
    assert!(!persister.delete_for_origins(&key_matcher_for(&issuer), &window));
    assert_eq!(
        persister.get_issuer_toplevel_pair_config(&issuer, &toplevel),
        Some(config.clone())
    );
    // The copy with a creation time after the window is not stored, so the
    // stored config is unchanged.
    let mut changed = config.clone();
    if let Some(rr) = changed.redemption_record.as_mut() {
        rr.creation_time = Some(TimeToTimestamp(after_end_time()));
    }
    assert!(!persister.delete_for_origins(&key_matcher_for(&toplevel), &window));
    assert_eq!(
        persister.get_issuer_toplevel_pair_config(&issuer, &toplevel),
        Some(config)
    );
}
