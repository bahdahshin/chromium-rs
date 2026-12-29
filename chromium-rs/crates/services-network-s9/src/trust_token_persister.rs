// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `services/network/trust_tokens/trust_token_persister.h`: the interface
//! that stores the trust token configs, and the redemption records.
//!
//! The C++ `RepeatingCallback` matchers are `&dyn Fn` here. The configs are
//! owned values: the C++ `unique_ptr` is the value itself.

use std::collections::BTreeMap;

use chromium_base::time::Time;
use chromium_mojom::services::network::public::mojom::trust_tokens::ToplevelRedemptionRecord;
use chromium_proto::services::network::trust_tokens::proto::storage::{
    TrustTokenIssuerConfig, TrustTokenIssuerToplevelPairConfig, TrustTokenToplevelConfig,
};
use services_network_s8::trust_tokens::suitable_trust_token_origin::SuitableTrustTokenOrigin;
use url_s3::origin::Origin;

/// `PSTKeyMatcher`: whether the origin is one whose data should be deleted.
pub type PstKeyMatcher<'a> = &'a dyn Fn(&SuitableTrustTokenOrigin) -> bool;

/// `PSTTimeMatcher`: whether the time is one whose data should be deleted.
pub type PstTimeMatcher<'a> = &'a dyn Fn(&Time) -> bool;

/// `IssuerRedemptionRecordMap`: the redemption records, by issuer origin.
pub type IssuerRedemptionRecordMap = BTreeMap<Origin, Vec<ToplevelRedemptionRecord>>;

/// The store of trust token configs and redemption records.
pub trait TrustTokenPersister {
    /// `GetIssuerConfig`: the config of `issuer`, or `None`.
    fn get_issuer_config(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
    ) -> Option<TrustTokenIssuerConfig>;

    /// `GetToplevelConfig`: the config of `toplevel`, or `None`.
    fn get_toplevel_config(
        &mut self,
        toplevel: &SuitableTrustTokenOrigin,
    ) -> Option<TrustTokenToplevelConfig>;

    /// `GetIssuerToplevelPairConfig`: the config of the pair, or `None`.
    fn get_issuer_toplevel_pair_config(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
        toplevel: &SuitableTrustTokenOrigin,
    ) -> Option<TrustTokenIssuerToplevelPairConfig>;

    /// `SetIssuerConfig`.
    fn set_issuer_config(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
        config: TrustTokenIssuerConfig,
    );

    /// `SetToplevelConfig`.
    fn set_toplevel_config(
        &mut self,
        toplevel: &SuitableTrustTokenOrigin,
        config: TrustTokenToplevelConfig,
    );

    /// `SetIssuerToplevelPairConfig`.
    fn set_issuer_toplevel_pair_config(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
        toplevel: &SuitableTrustTokenOrigin,
        config: TrustTokenIssuerToplevelPairConfig,
    );

    /// `DeleteIssuerConfig`: deletes the tokens that match, and returns true if
    /// any data was deleted.
    fn delete_issuer_config(
        &mut self,
        key_matcher: PstKeyMatcher<'_>,
        time_matcher: PstTimeMatcher<'_>,
    ) -> bool;

    /// `DeleteToplevelConfig`: returns true if any data was deleted.
    fn delete_toplevel_config(&mut self, key_matcher: PstKeyMatcher<'_>) -> bool;

    /// `DeleteIssuerToplevelPairConfig`: returns true if any data was deleted.
    fn delete_issuer_toplevel_pair_config(
        &mut self,
        key_matcher: PstKeyMatcher<'_>,
        time_matcher: PstTimeMatcher<'_>,
    ) -> bool;

    /// `GetStoredTrustTokenCounts`: the number of tokens of each issuer.
    fn get_stored_trust_token_counts(&mut self) -> BTreeMap<SuitableTrustTokenOrigin, i32>;

    /// `GetRedemptionRecords`.
    fn get_redemption_records(&mut self) -> IssuerRedemptionRecordMap;

    /// `DeleteForOrigins`: deletes the data of the three kinds of config. The
    /// three deletions all run, and the result is true if any of them deleted
    /// data.
    fn delete_for_origins(
        &mut self,
        key_matcher: PstKeyMatcher<'_>,
        time_matcher: PstTimeMatcher<'_>,
    ) -> bool {
        let mut any_data_was_deleted = false;
        any_data_was_deleted |= self.delete_issuer_config(key_matcher, time_matcher);
        any_data_was_deleted |= self.delete_toplevel_config(key_matcher);
        any_data_was_deleted |= self.delete_issuer_toplevel_pair_config(key_matcher, time_matcher);
        any_data_was_deleted
    }
}
