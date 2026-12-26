// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `services/network/trust_tokens/in_memory_trust_token_persister.h` and
//! `.cc`: a [`TrustTokenPersister`] that keeps everything in maps.

use std::collections::BTreeMap;

use chromium_mojom::services::network::public::mojom::trust_tokens::ToplevelRedemptionRecord;
use chromium_proto::services::network::trust_tokens::proto::storage::{
    TrustTokenIssuerConfig, TrustTokenIssuerToplevelPairConfig, TrustTokenToplevelConfig,
};
use services_network_s4::trust_tokens_types::TimestampToTime;
use services_network_s8::trust_tokens::suitable_trust_token_origin::SuitableTrustTokenOrigin;

use crate::origin_access_list::to_mojom_origin;
use crate::trust_token_persister::{
    IssuerRedemptionRecordMap, PstKeyMatcher, PstTimeMatcher, TrustTokenPersister,
};

/// An in-memory trust token persister.
#[derive(Debug, Default)]
pub struct InMemoryTrustTokenPersister {
    toplevel_configs: BTreeMap<SuitableTrustTokenOrigin, TrustTokenToplevelConfig>,
    issuer_configs: BTreeMap<SuitableTrustTokenOrigin, TrustTokenIssuerConfig>,
    issuer_toplevel_pair_configs: BTreeMap<
        (SuitableTrustTokenOrigin, SuitableTrustTokenOrigin),
        TrustTokenIssuerToplevelPairConfig,
    >,
}

impl InMemoryTrustTokenPersister {
    /// The C++ constructor. The maps start empty.
    pub fn new() -> Self {
        Self::default()
    }
}

impl TrustTokenPersister for InMemoryTrustTokenPersister {
    fn get_issuer_config(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
    ) -> Option<TrustTokenIssuerConfig> {
        self.issuer_configs.get(issuer).cloned()
    }

    fn get_toplevel_config(
        &mut self,
        toplevel: &SuitableTrustTokenOrigin,
    ) -> Option<TrustTokenToplevelConfig> {
        self.toplevel_configs.get(toplevel).cloned()
    }

    fn get_issuer_toplevel_pair_config(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
        toplevel: &SuitableTrustTokenOrigin,
    ) -> Option<TrustTokenIssuerToplevelPairConfig> {
        self.issuer_toplevel_pair_configs
            .get(&(issuer.clone(), toplevel.clone()))
            .cloned()
    }

    fn set_toplevel_config(
        &mut self,
        toplevel: &SuitableTrustTokenOrigin,
        config: TrustTokenToplevelConfig,
    ) {
        self.toplevel_configs.insert(toplevel.clone(), config);
    }

    fn set_issuer_config(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
        config: TrustTokenIssuerConfig,
    ) {
        self.issuer_configs.insert(issuer.clone(), config);
    }

    /// # Panics
    ///
    /// If the config does not have the last redemption or the penultimate
    /// redemption. The C++ `CHECK`s both, because the SQLite persister cannot
    /// serialize the config without them.
    fn set_issuer_toplevel_pair_config(
        &mut self,
        issuer: &SuitableTrustTokenOrigin,
        toplevel: &SuitableTrustTokenOrigin,
        config: TrustTokenIssuerToplevelPairConfig,
    ) {
        assert!(config.has_last_redemption());
        assert!(config.has_penultimate_redemption());
        self.issuer_toplevel_pair_configs
            .insert((issuer.clone(), toplevel.clone()), config);
    }

    fn delete_issuer_config(
        &mut self,
        key_matcher: PstKeyMatcher<'_>,
        time_matcher: PstTimeMatcher<'_>,
    ) -> bool {
        let mut keys_to_delete = Vec::new();
        let mut key_value_pairs_to_update = Vec::new();
        let mut data_deleted = false;
        for (origin, config) in &self.issuer_configs {
            if !key_matcher(origin) {
                continue;
            }
            let mut new_issuer_config = config.clone();
            // Clear all tokens first. The tokens that do not match are added
            // back.
            new_issuer_config.tokens.clear();
            for token in &config.tokens {
                // A token without a creation time is deleted.
                if let Some(creation_time) = token.creation_time.as_ref() {
                    let creation_time = TimestampToTime(creation_time);
                    if !time_matcher(&creation_time) {
                        new_issuer_config.tokens.push(token.clone());
                    }
                }
            }
            if new_issuer_config.tokens.is_empty() {
                // All tokens are deleted, or there were none to begin with.
                keys_to_delete.push(origin.clone());
                data_deleted = true;
            } else if new_issuer_config.tokens.len() != config.tokens.len() {
                // Some tokens are deleted, and at least one remains.
                key_value_pairs_to_update.push((origin.clone(), new_issuer_config));
                data_deleted = true;
            }
            // Otherwise the config is not changed.
        }
        for origin in keys_to_delete {
            self.issuer_configs.remove(&origin);
        }
        for (origin, config) in key_value_pairs_to_update {
            self.issuer_configs.insert(origin, config);
        }
        data_deleted
    }

    fn delete_toplevel_config(&mut self, key_matcher: PstKeyMatcher<'_>) -> bool {
        let keys_to_delete: Vec<SuitableTrustTokenOrigin> = self
            .toplevel_configs
            .keys()
            .filter(|origin| key_matcher(origin))
            .cloned()
            .collect();
        for origin in &keys_to_delete {
            self.toplevel_configs.remove(origin);
        }
        !keys_to_delete.is_empty()
    }

    fn delete_issuer_toplevel_pair_config(
        &mut self,
        key_matcher: PstKeyMatcher<'_>,
        time_matcher: PstTimeMatcher<'_>,
    ) -> bool {
        let mut data_deleted = false;
        let mut keys_to_delete = Vec::new();
        for (key, pair_config) in &self.issuer_toplevel_pair_configs {
            if !key_matcher(&key.0) && !key_matcher(&key.1) {
                continue;
            }
            if !pair_config.has_redemption_record() {
                // The config has no redemption record, so it is deleted.
                keys_to_delete.push(key.clone());
                data_deleted = true;
                continue;
            }
            let redemption_record = pair_config.redemption_record();
            let delete = match redemption_record.creation_time.as_ref() {
                Some(creation_time) => time_matcher(&TimestampToTime(creation_time)),
                // No creation time for the record: delete it.
                None => true,
            };
            if delete {
                keys_to_delete.push(key.clone());
                data_deleted = true;
            }
        }
        for key in &keys_to_delete {
            self.issuer_toplevel_pair_configs.remove(key);
        }
        data_deleted
    }

    fn get_stored_trust_token_counts(&mut self) -> BTreeMap<SuitableTrustTokenOrigin, i32> {
        self.issuer_configs
            .iter()
            .map(|(origin, config)| {
                (
                    origin.clone(),
                    i32::try_from(config.tokens.len()).unwrap_or(i32::MAX),
                )
            })
            .collect()
    }

    fn get_redemption_records(&mut self) -> IssuerRedemptionRecordMap {
        let mut result: IssuerRedemptionRecordMap = BTreeMap::new();
        for ((issuer, toplevel), issuer_toplevel_config) in &self.issuer_toplevel_pair_configs {
            let last_redemption = TimestampToTime(issuer_toplevel_config.last_redemption());
            let entry = ToplevelRedemptionRecord {
                toplevel_origin: to_mojom_origin(toplevel.origin()),
                last_redemption,
            };
            result
                .entry(issuer.origin().clone())
                .or_default()
                .push(entry);
        }
        result
    }
}
