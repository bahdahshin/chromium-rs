// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `services/network/trust_tokens/trust_token_store_unittest.cc`.
//!
//! The C++ tests read the time of a `TaskEnvironment` in `MOCK_TIME` mode. Here
//! every test uses a [`TestClock`] that is shared with the store.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use chromium_mojom::services::network::public::mojom::clear_data_filter::{
    ClearDataFilter, ClearDataFilter_Type,
};
use chromium_mojom::services::network::public::mojom::trust_tokens::TrustTokenVerificationKey;
use chromium_proto::services::network::trust_tokens::proto::public::{
    TrustToken, TrustTokenRedemptionRecord,
};
use chromium_proto::services::network::trust_tokens::proto::storage::{
    TrustTokenIssuerConfig, TrustTokenIssuerToplevelPairConfig, TrustTokenToplevelConfig,
};
use services_network_s3::trust_token_parameterization::kTrustTokenPerIssuerTokenCapacity;
use services_network_s4::trust_token_parameterization::kTrustTokenPerToplevelMaxNumberOfAssociatedIssuers;
use services_network_s4::trust_tokens_types::TimeToTimestamp;
use services_network_s8::trust_tokens::suitable_trust_token_origin::{
    IsOriginPotentiallyTrustworthy, SuitableTrustTokenOrigin,
};
use url_parse_s1::gurl;
use url_s3::origin::Origin;

use crate::in_memory_trust_token_persister::InMemoryTrustTokenPersister;
use crate::origin_access_list::to_mojom_origin;
use crate::test_util::with_deps;
use crate::trust_token_persister::{
    IssuerRedemptionRecordMap, PstKeyMatcher, PstTimeMatcher, TrustTokenPersister,
};
use crate::trust_token_store::{
    NeverExpiringExpiryDelegate, RecordExpiryDelegate, TrustTokenStore,
};

/// Every HTTP and HTTPS origin in the tests is potentially trustworthy.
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

/// The in-memory persister, shared between the store and the test. The C++
/// tests keep a raw pointer to the persister after it moved into the store.
#[derive(Clone, Default)]
struct SharedPersister(Rc<RefCell<InMemoryTrustTokenPersister>>);

impl SharedPersister {
    fn with<R>(&self, f: impl FnOnce(&mut InMemoryTrustTokenPersister) -> R) -> R {
        f(&mut self.0.borrow_mut())
    }
}

impl TrustTokenPersister for SharedPersister {
    fn get_issuer_config(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
    ) -> Option<TrustTokenIssuerConfig> {
        self.with(|p| p.get_issuer_config(issuer))
    }

    fn get_toplevel_config(
        &mut self,
        toplevel: &SuitableTrustTokenOrigin,
    ) -> Option<TrustTokenToplevelConfig> {
        self.with(|p| p.get_toplevel_config(toplevel))
    }

    fn get_issuer_toplevel_pair_config(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
        toplevel: &SuitableTrustTokenOrigin,
    ) -> Option<TrustTokenIssuerToplevelPairConfig> {
        self.with(|p| p.get_issuer_toplevel_pair_config(issuer, toplevel))
    }

    fn set_issuer_config(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
        config: TrustTokenIssuerConfig,
    ) {
        self.with(|p| p.set_issuer_config(issuer, config))
    }

    fn set_toplevel_config(
        &mut self,
        toplevel: &SuitableTrustTokenOrigin,
        config: TrustTokenToplevelConfig,
    ) {
        self.with(|p| p.set_toplevel_config(toplevel, config))
    }

    fn set_issuer_toplevel_pair_config(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
        toplevel: &SuitableTrustTokenOrigin,
        config: TrustTokenIssuerToplevelPairConfig,
    ) {
        self.with(|p| p.set_issuer_toplevel_pair_config(issuer, toplevel, config))
    }

    fn delete_issuer_config(
        &mut self,
        key_matcher: PstKeyMatcher<'_>,
        time_matcher: PstTimeMatcher<'_>,
    ) -> bool {
        self.with(|p| p.delete_issuer_config(key_matcher, time_matcher))
    }

    fn delete_toplevel_config(&mut self, key_matcher: PstKeyMatcher<'_>) -> bool {
        self.with(|p| p.delete_toplevel_config(key_matcher))
    }

    fn delete_issuer_toplevel_pair_config(
        &mut self,
        key_matcher: PstKeyMatcher<'_>,
        time_matcher: PstTimeMatcher<'_>,
    ) -> bool {
        self.with(|p| p.delete_issuer_toplevel_pair_config(key_matcher, time_matcher))
    }

    fn get_stored_trust_token_counts(
        &mut self,
    ) -> std::collections::BTreeMap<SuitableTrustTokenOrigin, i32> {
        self.with(|p| p.get_stored_trust_token_counts())
    }

    fn get_redemption_records(&mut self) -> IssuerRedemptionRecordMap {
        self.with(|p| p.get_redemption_records())
    }
}

/// A store on an in-memory persister, with a clock that the test moves.
struct Fixture {
    store: TrustTokenStore,
    persister: SharedPersister,
    clock: TestClock,
}

impl Fixture {
    fn new() -> Self {
        Self::with_expiry(Box::new(NeverExpiringExpiryDelegate))
    }

    fn with_expiry(expiry: Box<dyn RecordExpiryDelegate>) -> Self {
        let persister = SharedPersister::default();
        let clock = TestClock::default();
        let store = TrustTokenStore::with_clock(
            Box::new(persister.clone()),
            expiry,
            Box::new(clock.clone()),
        );
        Self {
            store,
            persister,
            clock,
        }
    }

    fn now(&self) -> Time {
        Clock::now(&self.clock)
    }

    fn advance(&self, delta: TimeDelta) {
        self.clock.advance(delta);
    }
}

fn match_all(_key: &[u8]) -> bool {
    true
}

/// A redemption record with the body `body`.
fn record_with_body(body: &str) -> TrustTokenRedemptionRecord {
    TrustTokenRedemptionRecord {
        body: Some(body.as_bytes().to_vec()),
        ..Default::default()
    }
}

#[test]
fn records_issuances() {
    // A newly initialized store should not think it has recorded any issuances.
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    assert_eq!(f.store.time_since_last_issuance(&issuer), None);
    // Recording an issuance should give the time since the last issuance.
    f.store.record_issuance(&issuer);
    let delta = TimeDelta::from_secs(1);
    f.advance(delta);
    assert_eq!(f.store.time_since_last_issuance(&issuer), Some(delta));
}

#[test]
fn doesnt_report_missing_issuance_timestamps() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    f.persister
        .with(|p| p.set_issuer_config(&issuer, TrustTokenIssuerConfig::default()));
    assert_eq!(f.store.time_since_last_issuance(&issuer), None);
}

#[test]
fn doesnt_report_negative_time_since_last_issuance() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    let later_than_now = f.now() + TimeDelta::from_secs(1);
    let config = TrustTokenIssuerConfig {
        last_issuance: Some(TimeToTimestamp(later_than_now)),
        ..Default::default()
    };
    f.persister.with(|p| p.set_issuer_config(&issuer, config));
    assert_eq!(f.store.time_since_last_issuance(&issuer), None);
}

#[test]
fn doesnt_report_negative_time_since_last_redemption() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    let toplevel = origin("https://toplevel.com");
    let later_than_now = f.now() + TimeDelta::from_secs(1);
    let config = TrustTokenIssuerToplevelPairConfig {
        last_redemption: Some(TimeToTimestamp(later_than_now)),
        penultimate_redemption: Some(TimeToTimestamp(Time::UNIX_EPOCH)),
        ..Default::default()
    };
    f.persister
        .with(|p| p.set_issuer_toplevel_pair_config(&issuer, &toplevel, config));
    assert_eq!(f.store.time_since_last_redemption(&issuer, &toplevel), None);
}

#[test]
fn associates_toplevels_with_issuers() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    let toplevel = origin("https://toplevel.com");
    assert!(!f.store.is_associated(&issuer, &toplevel));
    assert!(f.store.set_association(&issuer, &toplevel));
    assert!(f.store.is_associated(&issuer, &toplevel));
}

#[test]
fn issuer_toplevel_association_at_number_of_associations_cap() {
    let mut f = Fixture::new();
    let toplevel = origin("https://toplevel.com");
    let issuer = origin("https://issuer.com");
    let mut associated_issuers: Vec<String> = (0
        ..kTrustTokenPerToplevelMaxNumberOfAssociatedIssuers - 1)
        .map(|_| String::new())
        .collect();
    associated_issuers.push(String::from_utf8_lossy(&issuer.serialize()).into_owned());
    let config = TrustTokenToplevelConfig {
        associated_issuers,
        ..Default::default()
    };
    f.persister
        .with(|p| p.set_toplevel_config(&toplevel, config));
    assert!(f.store.is_associated(&issuer, &toplevel));
    assert!(f.store.set_association(&issuer, &toplevel));
    assert!(!f
        .store
        .set_association(&origin("https://someotherissuer.com"), &toplevel));
}

#[test]
fn adding_tokens_respects_capacity() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    let capacity = usize::try_from(kTrustTokenPerIssuerTokenCapacity).unwrap_or(0);
    f.store
        .add_tokens(&issuer, &vec![Vec::new(); capacity * 2], b"");
    assert_eq!(
        f.store.count_tokens(&issuer),
        kTrustTokenPerIssuerTokenCapacity
    );
}

#[test]
fn counts_tokens() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    assert_eq!(f.store.count_tokens(&issuer), 0);
    f.store.add_tokens(&issuer, &vec![Vec::new(); 1], b"");
    assert_eq!(f.store.count_tokens(&issuer), 1);
    f.store.add_tokens(&issuer, &vec![Vec::new(); 2], b"");
    assert_eq!(f.store.count_tokens(&issuer), 3);
}

#[test]
fn gets_all_stored_tokens() {
    let mut f = Fixture::new();
    assert!(f.store.get_stored_trust_token_counts().is_empty());
    let issuer_a = origin("https://issuer-a.com");
    f.store.add_tokens(&issuer_a, &vec![Vec::new(); 1], b"");
    let result = f.store.get_stored_trust_token_counts();
    assert_eq!(result.get(&issuer_a), Some(&1));
    let issuer_b = origin("https://issuer-b.com");
    f.store.add_tokens(&issuer_b, &vec![Vec::new(); 2], b"");
    let result = f.store.get_stored_trust_token_counts();
    assert_eq!(result.get(&issuer_b), Some(&2));
}

#[test]
fn gets_all_redemption_records_by_issuer_toplevel_pair() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    let toplevel = origin("https://toplevel.com");
    assert!(f.store.get_redemption_records().is_empty());
    let my_record = record_with_body("Look at me! I'm a redemption record!");
    f.store
        .set_redemption_record(&issuer, &toplevel, &my_record);
    let result = f.store.get_redemption_records();
    assert!(result.contains_key(issuer.origin()));
    assert_eq!(
        result[issuer.origin()][0].toplevel_origin,
        to_mojom_origin(toplevel.origin())
    );
    assert_eq!(result[issuer.origin()][0].last_redemption, f.now());
    f.advance(TimeDelta::from_secs(42));
    f.store
        .set_redemption_record(&issuer, &toplevel, &my_record);
    let result = f.store.get_redemption_records();
    assert_eq!(result[issuer.origin()][0].last_redemption, f.now());
}

#[test]
fn prunes_data_associated_with_removed_key_commitments() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    f.advance(TimeDelta::from_secs(42));
    f.store.add_tokens(
        &issuer,
        &[b"some token body".to_vec()],
        b"quite a secure key, this",
    );
    let another_commitment = TrustTokenVerificationKey {
        body: "distinct from the first key".to_owned(),
        expiry: Time::default(),
    };
    f.advance(TimeDelta::from_secs(42));
    f.store.add_tokens(
        &issuer,
        &[b"some other token body".to_vec()],
        another_commitment.body.as_bytes(),
    );
    f.store
        .prune_stale_issuer_state(&issuer, std::slice::from_ref(&another_commitment));
    let expected_token = TrustToken {
        body: Some(b"some other token body".to_vec()),
        signing_key: Some(another_commitment.body.as_bytes().to_vec()),
        creation_time: Some(TimeToTimestamp(f.now())),
        ..Default::default()
    };
    assert_eq!(
        f.store.retrieve_matching_tokens(&issuer, &match_all),
        vec![expected_token]
    );
}

#[test]
fn adds_trust_tokens() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    f.advance(TimeDelta::from_secs(42));
    assert!(f
        .store
        .retrieve_matching_tokens(&issuer, &match_all)
        .is_empty());
    let my_key = b"abcdef";
    let expected_token = TrustToken {
        body: Some(b"some token".to_vec()),
        signing_key: Some(my_key.to_vec()),
        creation_time: Some(TimeToTimestamp(f.now())),
        ..Default::default()
    };
    f.store
        .add_tokens(&issuer, &[expected_token.body().to_vec()], my_key);
    assert_eq!(
        f.store.retrieve_matching_tokens(&issuer, &match_all),
        vec![expected_token]
    );
}

#[test]
fn retrieves_trust_tokens_respecting_nontrivial_predicate() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    f.advance(TimeDelta::from_secs(42));
    let matching_key = b"bbbbbb";
    let nonmatching_key = b"aaaaaa";
    let expected_token = TrustToken {
        body: Some(b"this one should get returned".to_vec()),
        signing_key: Some(matching_key.to_vec()),
        creation_time: Some(TimeToTimestamp(f.now())),
        ..Default::default()
    };
    f.store
        .add_tokens(&issuer, &[expected_token.body().to_vec()], matching_key);
    f.store.add_tokens(
        &issuer,
        &[b"this one should get rejected by the predicate".to_vec()],
        nonmatching_key,
    );
    let pattern: &[u8] = matching_key;
    let predicate = move |possible_match: &[u8]| possible_match == pattern;
    assert_eq!(
        f.store.retrieve_matching_tokens(&issuer, &predicate),
        vec![expected_token]
    );
}

#[test]
fn deletes_single_token() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    f.advance(TimeDelta::from_secs(42));
    let key = b"key";
    let first_token = TrustToken {
        body: Some(b"delete me!".to_vec()),
        signing_key: Some(key.to_vec()),
        creation_time: Some(TimeToTimestamp(f.now())),
        ..Default::default()
    };
    let second_token = TrustToken {
        body: Some(b"don't delete me!".to_vec()),
        signing_key: Some(key.to_vec()),
        creation_time: Some(TimeToTimestamp(f.now())),
        ..Default::default()
    };
    f.store.add_tokens(
        &issuer,
        &[first_token.body().to_vec(), second_token.body().to_vec()],
        key,
    );
    f.store.delete_token(&issuer, &first_token);
    assert_eq!(
        f.store.retrieve_matching_tokens(&issuer, &match_all),
        vec![second_token]
    );
}

#[test]
fn delete_token_for_missing_issuer() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    f.store.delete_token(&issuer, &TrustToken::default());
}

#[test]
fn sets_and_retrieves_redemption_record() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    let toplevel = origin("https://toplevel.com");
    assert_eq!(
        f.store
            .retrieve_nonstale_redemption_record(&issuer, &toplevel),
        None
    );
    f.advance(TimeDelta::from_secs(42));
    let my_record = record_with_body("Look at me! I'm a redemption record!");
    f.store
        .set_redemption_record(&issuer, &toplevel, &my_record);
    assert_eq!(
        f.store
            .retrieve_nonstale_redemption_record(&issuer, &toplevel),
        Some(my_record)
    );
    let delta = TimeDelta::from_secs(123);
    f.advance(delta);
    assert_eq!(
        f.store.time_since_last_redemption(&issuer, &toplevel),
        Some(delta)
    );
}

#[test]
fn retrieve_redemption_record_handles_config_with_no_record() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    let toplevel = origin("https://toplevel.com");
    let config = TrustTokenIssuerToplevelPairConfig {
        last_redemption: Some(TimeToTimestamp(Time::UNIX_EPOCH)),
        penultimate_redemption: Some(TimeToTimestamp(Time::UNIX_EPOCH)),
        ..Default::default()
    };
    f.persister
        .with(|p| p.set_issuer_toplevel_pair_config(&issuer, &toplevel, config));
    assert_eq!(
        f.store
            .retrieve_nonstale_redemption_record(&issuer, &toplevel),
        None
    );
}

#[test]
fn set_redemption_record_overwrites_existing() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    let toplevel = origin("https://toplevel.com");
    f.store.set_redemption_record(
        &issuer,
        &toplevel,
        &record_with_body("Look at me! I'm a redemption record!"),
    );
    let another_record =
        record_with_body("If all goes well, this one should overwrite |my_record|.");
    f.store
        .set_redemption_record(&issuer, &toplevel, &another_record);
    assert_eq!(
        f.store
            .retrieve_nonstale_redemption_record(&issuer, &toplevel),
        Some(another_record)
    );
    let delta = TimeDelta::from_secs(123);
    f.advance(delta);
    assert_eq!(
        f.store.time_since_last_redemption(&issuer, &toplevel),
        Some(delta)
    );
}

/// `LetterAExpiringExpiryDelegate`: a record whose body starts with `a` is expired.
struct LetterAExpiringExpiryDelegate;

impl RecordExpiryDelegate for LetterAExpiringExpiryDelegate {
    fn is_record_expired(
        &self,
        record: &TrustTokenRedemptionRecord,
        _time_since_last_redemption: TimeDelta,
        _issuer: &SuitableTrustTokenOrigin,
    ) -> bool {
        let body = record.body();
        body.len() > 1 && body.first() == Some(&b'a')
    }
}

#[test]
fn does_not_return_stale_redemption_record() {
    let mut f = Fixture::with_expiry(Box::new(LetterAExpiringExpiryDelegate));
    let issuer = origin("https://issuer.com");
    let toplevel = origin("https://toplevel.com");
    f.store.set_redemption_record(
        &issuer,
        &toplevel,
        &record_with_body("aLook at me! I'm an expired redemption record!"),
    );
    assert_eq!(
        f.store
            .retrieve_nonstale_redemption_record(&issuer, &toplevel),
        None
    );
    let delta = TimeDelta::from_secs(321);
    f.advance(delta);
    assert_eq!(
        f.store.time_since_last_redemption(&issuer, &toplevel),
        Some(delta)
    );
}

/// A filter of the given type and origins, the `mojom::ClearDataFilter::New()`
/// of the C++ tests.
fn filter(kind: ClearDataFilter_Type) -> ClearDataFilter {
    ClearDataFilter {
        r#type: kind,
        ..Default::default()
    }
}

/// Clears with a filter, and returns the result. `DELETE_MATCHES` with no
/// origins and no domains deletes nothing.
fn clear_with(f: &mut Fixture, filter: Option<ClearDataFilter>) -> bool {
    with_deps(|deps| f.store.clear_data_for_filter(deps, filter))
}

#[test]
fn empty_filter() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    f.store.add_tokens(&issuer, &[b"token".to_vec()], b"key");
    assert!(!clear_with(&mut f, Some(ClearDataFilter::default())));
    assert_ne!(f.store.count_tokens(&issuer), 0);
}

#[test]
fn empty_filter_in_keep_matches_mode() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    f.store.add_tokens(&issuer, &[b"token".to_vec()], b"key");
    assert!(clear_with(
        &mut f,
        Some(filter(ClearDataFilter_Type::KEEP_MATCHES))
    ));
    assert_eq!(f.store.count_tokens(&issuer), 0);
}

#[test]
fn clears_issuer_keyed_data() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    f.store.add_tokens(&issuer, &[b"token".to_vec()], b"key");
    let mut clear = ClearDataFilter::default();
    clear.origins.push(to_mojom_origin(issuer.origin()));
    assert!(clear_with(&mut f, Some(clear)));
    assert_eq!(f.store.count_tokens(&issuer), 0);
}

#[test]
fn clears_toplevel_keyed_data() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    let toplevel = origin("https://toplevel.com");
    assert!(f.store.set_association(&issuer, &toplevel));
    let mut clear = ClearDataFilter::default();
    clear.origins.push(to_mojom_origin(toplevel.origin()));
    assert!(clear_with(&mut f, Some(clear)));
    assert!(!f.store.is_associated(&issuer, &toplevel));
}

#[test]
fn clears_issuer_toplevel_pair_keyed_data() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    let toplevel = origin("https://toplevel.com");
    f.store
        .set_redemption_record(&issuer, &toplevel, &TrustTokenRedemptionRecord::default());
    let mut clear = ClearDataFilter::default();
    clear.origins.push(to_mojom_origin(issuer.origin()));
    assert!(clear_with(&mut f, Some(clear)));
    assert_eq!(
        f.store
            .retrieve_nonstale_redemption_record(&issuer, &toplevel),
        None
    );

    f.store
        .set_redemption_record(&issuer, &toplevel, &TrustTokenRedemptionRecord::default());
    let mut clear = ClearDataFilter::default();
    clear.origins.push(to_mojom_origin(toplevel.origin()));
    assert!(clear_with(&mut f, Some(clear)));
    assert_eq!(
        f.store
            .retrieve_nonstale_redemption_record(&issuer, &toplevel),
        None
    );
}

#[test]
fn clear_data_can_filter_by_domain() {
    let mut f = Fixture::new();
    let issuer = origin("https://arbitrary.https.subdomain.of.issuer.com");
    f.store.add_tokens(&issuer, &[b"token".to_vec()], b"key");
    let mut clear = ClearDataFilter::default();
    clear.domains.push("issuer.com".to_owned());
    assert!(clear_with(&mut f, Some(clear)));
    assert_eq!(f.store.count_tokens(&issuer), 0);
}

#[test]
fn removes_data_for_inverted_filters() {
    let mut f = Fixture::new();
    let issuer = origin("https://www.issuer.com");
    let toplevel = origin("https://www.toplevel.com");
    f.store.add_tokens(&issuer, &[b"token".to_vec()], b"key");
    f.store
        .set_redemption_record(&issuer, &toplevel, &TrustTokenRedemptionRecord::default());
    let mut clear = filter(ClearDataFilter_Type::KEEP_MATCHES);
    clear.origins.push(to_mojom_origin(issuer.origin()));
    assert!(clear_with(&mut f, Some(clear)));
    assert_ne!(f.store.count_tokens(&issuer), 0);
    assert_eq!(
        f.store
            .retrieve_nonstale_redemption_record(&issuer, &toplevel),
        None
    );
}

#[test]
fn removes_data_for_null_filter() {
    let mut f = Fixture::new();
    let issuer = origin("https://www.issuer.com");
    let toplevel = origin("https://www.toplevel.com");
    f.store.add_tokens(&issuer, &[b"token".to_vec()], b"key");
    assert!(f.store.set_association(&issuer, &toplevel));
    f.store
        .set_redemption_record(&issuer, &toplevel, &TrustTokenRedemptionRecord::default());
    assert!(clear_with(&mut f, None));
    assert_eq!(f.store.count_tokens(&issuer), 0);
    assert!(!f.store.is_associated(&issuer, &toplevel));
    assert_eq!(
        f.store
            .retrieve_nonstale_redemption_record(&issuer, &toplevel),
        None
    );
}

#[test]
fn removes_trust_tokens_by_issuer() {
    let mut f = Fixture::new();
    let issuer = origin("https://www.issuer.com");
    f.store.add_tokens(&issuer, &[b"token".to_vec()], b"key");
    assert_ne!(f.store.count_tokens(&issuer), 0);
    assert!(f.store.delete_stored_trust_tokens(&issuer));
    assert_eq!(f.store.count_tokens(&issuer), 0);
}

#[test]
fn remove_returns_false_when_no_trust_tokens_are_deleted() {
    let mut f = Fixture::new();
    let issuer = origin("https://www.issuer.com");
    assert_eq!(f.store.count_tokens(&issuer), 0);
    assert!(!f.store.delete_stored_trust_tokens(&issuer));
}

#[test]
fn removes_trust_tokens_by_issuer_and_keeps_others() {
    let mut f = Fixture::new();
    let issuer_foo = origin("https://www.issuer-foo.com");
    let issuer_bar = origin("https://www.issuer-bar.com");
    f.store
        .add_tokens(&issuer_foo, &[b"token".to_vec()], b"key");
    f.store
        .add_tokens(&issuer_bar, &[b"token".to_vec()], b"key");
    assert!(f.store.delete_stored_trust_tokens(&issuer_foo));
    assert_eq!(f.store.count_tokens(&issuer_foo), 0);
    assert_ne!(f.store.count_tokens(&issuer_bar), 0);
}

#[test]
fn redemption_limit() {
    let mut f = Fixture::new();
    let issuer = origin("https://issuer.com");
    let top_level = origin("https://toplevel.com");
    assert!(!f.store.is_redemption_limit_hit(&issuer, &top_level));
    f.advance(TimeDelta::from_days(123));
    f.store
        .set_redemption_record(&issuer, &top_level, &TrustTokenRedemptionRecord::default());
    assert!(!f.store.is_redemption_limit_hit(&issuer, &top_level));
    let second_redemption_delta = TimeDelta::from_secs(321);
    f.advance(second_redemption_delta);
    f.store
        .set_redemption_record(&issuer, &top_level, &TrustTokenRedemptionRecord::default());
    let limit = TimeDelta::from_secs(i64::from(
        services_network_s3::trust_token_parameterization::kTrustTokenPerIssuerToplevelRedemptionFrequencyLimitInSeconds,
    ));
    let not_enough_time = limit - second_redemption_delta;
    f.advance(not_enough_time);
    assert!(f.store.is_redemption_limit_hit(&issuer, &top_level));
    f.advance(TimeDelta::from_secs(1));
    assert!(!f.store.is_redemption_limit_hit(&issuer, &top_level));
}

#[test]
fn clear_data_for_predicate() {
    let mut f = Fixture::new();
    let issuer1 = origin("https://issuerone.com");
    let issuer2 = origin("https://issuertwo.com");
    let issuer3 = origin("https://issuerthree.com");
    let toplevel1 = origin("https://toplevelone.com");
    let toplevel2 = origin("https://topleveltwo.com");
    f.store.add_tokens(
        &issuer1,
        &[b"issuer1-token-one".to_vec(), b"issuer1-token-two".to_vec()],
        b"key",
    );
    f.store
        .add_tokens(&issuer2, &[b"issuer2-token".to_vec()], b"key");
    f.store.add_tokens(
        &issuer3,
        &[b"issuer3-token-one".to_vec(), b"issuer3-token-two".to_vec()],
        b"key",
    );
    assert!(f.store.set_association(&issuer1, &toplevel2));
    f.store
        .set_redemption_record(&issuer1, &toplevel2, &TrustTokenRedemptionRecord::default());
    assert!(f.store.set_association(&issuer3, &toplevel1));
    f.store
        .set_redemption_record(&issuer3, &toplevel1, &TrustTokenRedemptionRecord::default());
    assert!(f.store.set_association(&issuer3, &toplevel2));
    f.store
        .set_redemption_record(&issuer3, &toplevel2, &TrustTokenRedemptionRecord::default());
    let predicate = |origin: &[u8]| {
        origin == b"issuerone.com" || origin == b"issuertwo.com" || origin == b"toplevelone.com"
    };
    assert!(f.store.clear_data_for_predicate(&predicate));
    assert_eq!(f.store.count_tokens(&issuer1), 0);
    assert_eq!(f.store.count_tokens(&issuer2), 0);
    assert_eq!(f.store.count_tokens(&issuer3), 2);
    assert_eq!(
        f.store
            .retrieve_nonstale_redemption_record(&issuer1, &toplevel1),
        None
    );
    assert_eq!(
        f.store
            .retrieve_nonstale_redemption_record(&issuer3, &toplevel1),
        None
    );
    assert!(f
        .store
        .retrieve_nonstale_redemption_record(&issuer3, &toplevel2)
        .is_some());
    assert!(!f.store.clear_data_for_predicate(&predicate));
}
