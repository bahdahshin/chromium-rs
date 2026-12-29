// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `services/network/trust_tokens/trust_token_store.h` and `.cc`: the
//! trust token state of the browser, on top of a [`TrustTokenPersister`].
//!
//! Matchers take the bytes of a key, since signing keys and host names are
//! binary data in the C++ `std::string`. The URL and registry lookups that
//! C++ makes in global state come in through [`CorsDeps`].

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use chromium_mojom::services::network::public::mojom::clear_data_filter::{
    ClearDataFilter, ClearDataFilter_Type,
};
use chromium_mojom::services::network::public::mojom::trust_tokens::TrustTokenVerificationKey;
use chromium_proto::services::network::trust_tokens::proto::public::{
    TrustToken, TrustTokenRedemptionRecord,
};
use chromium_proto::services::network::trust_tokens::proto::storage::TrustTokenIssuerToplevelPairConfig;
use net_base_s1::registry_controlled_domain::{
    get_domain_and_registry_for_origin, PrivateRegistryFilter,
};
use services_network_s3::trust_token_parameterization::{
    kTrustTokenPerIssuerTokenCapacity,
    kTrustTokenPerIssuerToplevelRedemptionFrequencyLimitInSeconds,
};
use services_network_s4::trust_token_parameterization::kTrustTokenPerToplevelMaxNumberOfAssociatedIssuers;
use services_network_s4::trust_tokens_types::{TimeToTimestamp, TimestampToTime};
use services_network_s8::trust_tokens::suitable_trust_token_origin::SuitableTrustTokenOrigin;
use url_s2::url_util::UrlFunctions;

use crate::in_memory_trust_token_persister::InMemoryTrustTokenPersister;
use crate::origin_access_entry::CorsDeps;
use crate::origin_access_list::to_mojom_origin;
use crate::trust_token_persister::{IssuerRedemptionRecordMap, TrustTokenPersister};

/// The current time. The C++ code calls `base::Time::Now()`.
pub trait TrustTokenClock {
    /// `base::Time::Now()`.
    fn now(&self) -> Time;
}

/// The system clock, `base::Time::Now()`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl TrustTokenClock for SystemClock {
    fn now(&self) -> Time {
        let micros = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|d| i64::try_from(d.as_micros()).ok())
            .unwrap_or(0);
        Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
    }
}

impl TrustTokenClock for TestClock {
    fn now(&self) -> Time {
        Clock::now(self)
    }
}

/// `TrustTokenStore::RecordExpiryDelegate`: decides whether a redemption
/// record is too old to be used.
pub trait RecordExpiryDelegate {
    /// `IsRecordExpired`.
    fn is_record_expired(
        &self,
        record: &TrustTokenRedemptionRecord,
        time_since_last_redemption: TimeDelta,
        issuer: &SuitableTrustTokenOrigin,
    ) -> bool;
}

/// The delegate that never expires a record. `NeverExpiringExpiryDelegate`.
#[derive(Clone, Copy, Debug, Default)]
pub struct NeverExpiringExpiryDelegate;

impl RecordExpiryDelegate for NeverExpiringExpiryDelegate {
    fn is_record_expired(
        &self,
        _record: &TrustTokenRedemptionRecord,
        _time_since_last_redemption: TimeDelta,
        _issuer: &SuitableTrustTokenOrigin,
    ) -> bool {
        false
    }
}

/// The trust token state of the browser.
pub struct TrustTokenStore {
    persister: Box<dyn TrustTokenPersister>,
    record_expiry_delegate: Box<dyn RecordExpiryDelegate>,
    clock: Box<dyn TrustTokenClock>,
}

impl TrustTokenStore {
    /// The constructor. The C++ `DCHECK`s the persister, which is not optional
    /// here. The clock is the system clock.
    pub fn new(
        persister: Box<dyn TrustTokenPersister>,
        expiry_delegate: Box<dyn RecordExpiryDelegate>,
    ) -> Self {
        Self::with_clock(persister, expiry_delegate, Box::new(SystemClock))
    }

    /// The constructor with the clock that `base::Time::Now()` reads in the C++
    /// tests.
    pub fn with_clock(
        persister: Box<dyn TrustTokenPersister>,
        expiry_delegate: Box<dyn RecordExpiryDelegate>,
        clock: Box<dyn TrustTokenClock>,
    ) -> Self {
        Self {
            persister,
            record_expiry_delegate: expiry_delegate,
            clock,
        }
    }

    /// `CreateForTesting`: an in-memory persister and a delegate that never
    /// expires records, unless they are given.
    pub fn create_for_testing(
        persister: Option<Box<dyn TrustTokenPersister>>,
        expiry_delegate: Option<Box<dyn RecordExpiryDelegate>>,
    ) -> Self {
        let persister = persister.unwrap_or_else(|| Box::new(InMemoryTrustTokenPersister::new()));
        let expiry_delegate =
            expiry_delegate.unwrap_or_else(|| Box::new(NeverExpiringExpiryDelegate));
        Self::new(persister, expiry_delegate)
    }

    /// `RecordIssuance`: records that `issuer` issued tokens now.
    pub fn record_issuance(&mut self, issuer: &SuitableTrustTokenOrigin) {
        let mut config = self.persister.get_issuer_config(issuer).unwrap_or_default();
        config.last_issuance = Some(TimeToTimestamp(self.clock.now()));
        self.persister.set_issuer_config(issuer, config);
    }

    /// `TimeSinceLastIssuance`. `None` if there is no issuance, or the last
    /// issuance is in the future.
    pub fn time_since_last_issuance(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
    ) -> Option<TimeDelta> {
        let config = self.persister.get_issuer_config(issuer)?;
        let last_issuance = TimestampToTime(config.last_issuance.as_ref()?);
        let ret = self.clock.now() - last_issuance;
        if ret < TimeDelta::from_micros(0) {
            return None;
        }
        Some(ret)
    }

    /// `IsRedemptionLimitHit`: whether the penultimate redemption is within the
    /// frequency limit.
    pub fn is_redemption_limit_hit(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
        top_level: &SuitableTrustTokenOrigin,
    ) -> bool {
        let Some(config) = self
            .persister
            .get_issuer_toplevel_pair_config(issuer, top_level)
        else {
            return false;
        };
        if !config.has_last_redemption() || !config.has_penultimate_redemption() {
            return false;
        }
        let penultimate_redemption = TimestampToTime(config.penultimate_redemption());
        let ret = self.clock.now() - penultimate_redemption;
        if ret < TimeDelta::from_micros(0) {
            return false;
        }
        if ret
            > TimeDelta::from_secs(i64::from(
                kTrustTokenPerIssuerToplevelRedemptionFrequencyLimitInSeconds,
            ))
        {
            return false;
        }
        true
    }

    /// `TimeSinceLastRedemption`. `None` if there is no redemption, or the
    /// last redemption is in the future.
    pub fn time_since_last_redemption(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
        top_level: &SuitableTrustTokenOrigin,
    ) -> Option<TimeDelta> {
        let config = self
            .persister
            .get_issuer_toplevel_pair_config(issuer, top_level)?;
        if !config.has_last_redemption() {
            return None;
        }
        let last_redemption = TimestampToTime(config.last_redemption());
        let ret = self.clock.now() - last_redemption;
        if ret < TimeDelta::from_micros(0) {
            return None;
        }
        Some(ret)
    }

    /// `IsAssociated`: whether `issuer` is associated with `top_level`.
    pub fn is_associated(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
        top_level: &SuitableTrustTokenOrigin,
    ) -> bool {
        let Some(config) = self.persister.get_toplevel_config(top_level) else {
            return false;
        };
        let serialized = issuer.serialize();
        config
            .associated_issuers
            .iter()
            .any(|associated| associated.as_bytes() == serialized.as_slice())
    }

    /// `SetAssociation`. Returns false if `top_level` already has the maximum
    /// number of associated issuers.
    pub fn set_association(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
        top_level: &SuitableTrustTokenOrigin,
    ) -> bool {
        let mut config = self
            .persister
            .get_toplevel_config(top_level)
            .unwrap_or_default();
        let serialized = issuer.serialize();
        let string_issuer = String::from_utf8_lossy(&serialized).into_owned();
        debug_assert!(string_issuer.as_bytes() == serialized.as_slice());
        if config
            .associated_issuers
            .iter()
            .any(|a| a.as_bytes() == serialized.as_slice())
        {
            return true;
        }
        if config.associated_issuers.len()
            >= usize::try_from(kTrustTokenPerToplevelMaxNumberOfAssociatedIssuers).unwrap_or(0)
        {
            return false;
        }
        config.associated_issuers.push(string_issuer);
        self.persister.set_toplevel_config(top_level, config);
        true
    }

    /// `PruneStaleIssuerState`: keeps the tokens whose signing key is one of
    /// `keys`.
    pub fn prune_stale_issuer_state(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
        keys: &[TrustTokenVerificationKey],
    ) {
        debug_assert!({
            let mut unique: Vec<&str> = keys.iter().map(|key| key.body.as_str()).collect();
            unique.sort_unstable();
            unique.dedup();
            unique.len() == keys.len()
        });
        let mut config = self.persister.get_issuer_config(issuer).unwrap_or_default();
        let filtered_tokens: Vec<TrustToken> = config
            .tokens
            .iter()
            .filter(|token| {
                let signing_key = token.signing_key.as_deref().unwrap_or(b"");
                keys.iter().any(|key| key.body.as_bytes() == signing_key)
            })
            .cloned()
            .collect();
        config.tokens = filtered_tokens;
        self.persister.set_issuer_config(issuer, config);
    }

    /// `AddTokens`: adds the tokens, up to the capacity of an issuer.
    pub fn add_tokens(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
        token_bodies: &[Vec<u8>],
        issuing_key: &[u8],
    ) {
        let mut config = self.persister.get_issuer_config(issuer).unwrap_or_default();
        let capacity = usize::try_from(kTrustTokenPerIssuerTokenCapacity).unwrap_or(0);
        for body in token_bodies {
            if config.tokens.len() >= capacity {
                break;
            }
            config.tokens.push(TrustToken {
                body: Some(body.clone()),
                signing_key: Some(issuing_key.to_vec()),
                creation_time: Some(TimeToTimestamp(self.clock.now())),
                ..Default::default()
            });
        }
        self.persister.set_issuer_config(issuer, config);
    }

    /// `CountTokens`.
    pub fn count_tokens(&mut self, issuer: &SuitableTrustTokenOrigin) -> i32 {
        match self.persister.get_issuer_config(issuer) {
            Some(config) => i32::try_from(config.tokens.len()).unwrap_or(i32::MAX),
            None => 0,
        }
    }

    /// `GetStoredTrustTokenCounts`.
    pub fn get_stored_trust_token_counts(&mut self) -> BTreeMap<SuitableTrustTokenOrigin, i32> {
        self.persister.get_stored_trust_token_counts()
    }

    /// `RetrieveMatchingTokens`: the tokens whose signing key matches.
    pub fn retrieve_matching_tokens(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
        key_matcher: &dyn Fn(&[u8]) -> bool,
    ) -> Vec<TrustToken> {
        let Some(config) = self.persister.get_issuer_config(issuer) else {
            return Vec::new();
        };
        config
            .tokens
            .into_iter()
            .filter(|token| token.signing_key.as_deref().is_some_and(key_matcher))
            .collect()
    }

    /// `DeleteToken`: deletes the first token whose body is the same.
    pub fn delete_token(&mut self, issuer: &SuitableTrustTokenOrigin, to_delete: &TrustToken) {
        let Some(mut config) = self.persister.get_issuer_config(issuer) else {
            return;
        };
        if let Some(position) = config
            .tokens
            .iter()
            .position(|token| token.body() == to_delete.body())
        {
            config.tokens.remove(position);
        }
        self.persister.set_issuer_config(issuer, config);
    }

    /// `SetRedemptionRecord`: records a redemption, and moves the last
    /// redemption to the penultimate one.
    pub fn set_redemption_record(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
        top_level: &SuitableTrustTokenOrigin,
        record: &TrustTokenRedemptionRecord,
    ) {
        let mut config = match self
            .persister
            .get_issuer_toplevel_pair_config(issuer, top_level)
        {
            Some(config) => config,
            None => TrustTokenIssuerToplevelPairConfig {
                last_redemption: Some(TimeToTimestamp(Time::UNIX_EPOCH)),
                ..Default::default()
            },
        };
        config.redemption_record = Some(record.clone());
        config.penultimate_redemption = config.last_redemption.clone();
        config.last_redemption = Some(TimeToTimestamp(self.clock.now()));
        self.persister
            .set_issuer_toplevel_pair_config(issuer, top_level, config);
    }

    /// `GetRedemptionRecords`.
    pub fn get_redemption_records(&mut self) -> IssuerRedemptionRecordMap {
        self.persister.get_redemption_records()
    }

    /// `RetrieveNonstaleRedemptionRecord`: the redemption record, unless the
    /// record delegate says it has expired.
    pub fn retrieve_nonstale_redemption_record(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
        top_level: &SuitableTrustTokenOrigin,
    ) -> Option<TrustTokenRedemptionRecord> {
        let config = self
            .persister
            .get_issuer_toplevel_pair_config(issuer, top_level)?;
        let record = config.redemption_record.clone()?;
        let time_since_last_redemption = self
            .time_since_last_redemption(issuer, top_level)
            .unwrap_or_else(|| TimeDelta::from_secs(0));
        if self.record_expiry_delegate.is_record_expired(
            &record,
            time_since_last_redemption,
            issuer,
        ) {
            return None;
        }
        Some(record)
    }

    /// `ClearDataForFilter`: deletes the data that the filter selects. A null
    /// filter selects all data. The registry lookups use `deps`.
    pub fn clear_data_for_filter<D: UrlFunctions>(
        &mut self,
        deps: &CorsDeps<'_, D>,
        filter: Option<ClearDataFilter>,
    ) -> bool {
        let windows_epoch = Time::from_origin(TimeDelta::from_micros(0));
        let beginning_of_time = windows_epoch;
        let end_of_time = self.clock.now();
        let Some(filter) = filter else {
            return self.persister.delete_for_origins(&|_| true, &|_| true);
        };
        let key_matcher = |storage_key: &SuitableTrustTokenOrigin| -> bool {
            let origin = storage_key.origin();
            let mut is_match = filter.origins.contains(&to_mojom_origin(origin));
            if !is_match {
                let etld1_for_origin = get_domain_and_registry_for_origin(
                    deps.url,
                    deps.suffixes,
                    origin,
                    PrivateRegistryFilter::IncludePrivateRegistries,
                );
                is_match = filter.domains.contains(&etld1_for_origin);
            }
            match filter.r#type {
                ClearDataFilter_Type::KEEP_MATCHES => !is_match,
                ClearDataFilter_Type::DELETE_MATCHES => is_match,
            }
        };
        let begin_delta = beginning_of_time.since_origin();
        let end_delta = end_of_time.since_origin();
        let time_matcher = |creation_time: &Time| -> bool {
            let creation_delta = creation_time.since_origin();
            !(creation_delta < begin_delta || creation_delta > end_delta)
        };
        self.persister
            .delete_for_origins(&key_matcher, &time_matcher)
    }

    /// `ClearDataForPredicate`: deletes the data of the origins whose host
    /// matches `predicate`, at any time.
    pub fn clear_data_for_predicate(&mut self, predicate: &dyn Fn(&[u8]) -> bool) -> bool {
        let key_matcher = |storage_key: &SuitableTrustTokenOrigin| -> bool {
            predicate(storage_key.origin().host())
        };
        self.persister.delete_for_origins(&key_matcher, &|_| true)
    }

    /// `DeleteStoredTrustTokens`: deletes the tokens of `issuer`. Returns true
    /// if there were any.
    pub fn delete_stored_trust_tokens(&mut self, issuer: &SuitableTrustTokenOrigin) -> bool {
        let Some(mut issuer_config) = self.persister.get_issuer_config(issuer) else {
            return false;
        };
        let had_stored_tokens = !issuer_config.tokens.is_empty();
        issuer_config.tokens.clear();
        self.persister.set_issuer_config(issuer, issuer_config);
        had_stored_tokens
    }
}
