// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webauthn/core/browser/passkey_change_quota_tracker.{h,cc}`.
//!
//! `PasskeyChangeQuotaTracker` keeps a client-side quota for changes to
//! `PasskeyModel` that may cause network traffic and do not need user
//! interaction. The C++ class is a process-wide singleton. Its eTLD+1 lookup
//! uses the public suffix list of the process and the IDNA support of ICU. Here
//! both are passed to [`PasskeyChangeQuotaTracker::new`], and the embedder keeps
//! the one tracker of the browser instance, in place of `GetInstance()`.

use std::collections::BTreeMap;

use chromium_base::time::TimeDelta;
use components_sync_s4::engine::cycle::commit_quota::CommitQuota;
use net_base_s1::registry_controlled_domain::{
    get_domain_and_registry_as_string_piece_for_origin, PrivateRegistryFilter, SuffixSet,
};
use net_base_s1::url_util::host_string_is_localhost;
use third_party_api::icu::Idna;
use url_parse_s1::Url;
use url_s3::origin::Origin;

/// The number of tokens that a relying party has at first, and after every
/// refill interval (`kMaxTokensPerRP`).
pub const MAX_TOKENS_PER_RP: i32 = 10;

/// The refill interval of the tokens (`kRefillInterval`): two minutes.
pub fn refill_interval() -> TimeDelta {
    TimeDelta::from_minutes(2)
}

/// Keeps a quota of changes per relying party, keyed by eTLD+1. A relying party
/// that is not in the map has not used any of its quota yet. The quota is not
/// kept after the tracker is dropped.
pub struct PasskeyChangeQuotaTracker {
    idna: Box<dyn Idna>,
    suffixes: Box<dyn SuffixSet>,
    /// The quota of each relying party, keyed by eTLD+1.
    quota_per_rp: BTreeMap<String, CommitQuota>,
}

impl PasskeyChangeQuotaTracker {
    /// Creates an empty tracker. `idna` and `suffixes` are the support that the
    /// eTLD+1 lookup needs.
    pub fn new(idna: Box<dyn Idna>, suffixes: Box<dyn SuffixSet>) -> Self {
        Self {
            idna,
            suffixes,
            quota_per_rp: BTreeMap::new(),
        }
    }

    /// Tracks a new change by `origin`. Changes from localhost are not counted,
    /// so that developers are not limited.
    pub fn track_change(&mut self, origin: &Origin) {
        // Do not limit requests to localhost, which would hurt developers.
        if is_localhost(origin) {
            return;
        }
        self.get_or_allocate_quota(origin).consume_token();
    }

    /// Returns `true` if the quota has not been exceeded yet, and `origin` may
    /// therefore make the change. Returns `false` if the change must be dropped.
    pub fn can_make_change(&mut self, origin: &Origin) -> bool {
        self.get_or_allocate_quota(origin).has_tokens_available()
    }

    /// Clears the quota of every relying party.
    pub fn reset_for_testing(&mut self) {
        self.quota_per_rp.clear();
    }

    /// Returns the quota of the relying party of `origin`, allocating it if
    /// there is none yet.
    fn get_or_allocate_quota(&mut self, origin: &Origin) -> &mut CommitQuota {
        let relying_party = {
            let deps = Url::with_idna(self.idna.as_ref());
            get_domain_and_registry_as_string_piece_for_origin(
                &deps,
                self.suffixes.as_ref(),
                origin,
                PrivateRegistryFilter::IncludePrivateRegistries,
            )
            .to_owned()
        };
        self.quota_per_rp
            .entry(relying_party)
            .or_insert_with(|| CommitQuota::new(MAX_TOKENS_PER_RP, refill_interval()))
    }
}

/// `net::HostStringIsLocalhost(origin.host())`. A host that is not UTF-8 is not
/// localhost.
fn is_localhost(origin: &Origin) -> bool {
    std::str::from_utf8(origin.host()).is_ok_and(host_string_is_localhost)
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_base_s1::registry_controlled_domain::RuleList;
    use third_party_api::icu::Idna;

    /// IDNA support for names that are all ASCII: every name is its own ASCII form.
    struct AsciiIdna;

    impl Idna for AsciiIdna {
        fn to_ascii(&self, host: &[u16]) -> Option<Vec<u16>> {
            Some(host.to_vec())
        }
    }

    fn tracker() -> PasskeyChangeQuotaTracker {
        PasskeyChangeQuotaTracker::new(Box::new(AsciiIdna), Box::new(RuleList::new(&["com"], &[])))
    }

    fn origin(scheme: &str, host: &str, port: u16) -> Origin {
        Origin::create_from_normalized_tuple(
            scheme.as_bytes().to_vec(),
            host.as_bytes().to_vec(),
            port,
        )
    }

    #[test]
    fn track_change_by_relying_party() {
        let site1 = origin("https", "google.com", 22);
        let site1_subdomain = origin("https", "accounts.google.com", 22);
        let site2 = origin("https", "example.com", 22);

        let mut tracker = tracker();
        for _ in 0..MAX_TOKENS_PER_RP {
            assert!(tracker.can_make_change(&site1));
            assert!(tracker.can_make_change(&site1_subdomain));
            tracker.track_change(&site1);
        }
        assert!(!tracker.can_make_change(&site1));
        assert!(!tracker.can_make_change(&site1_subdomain));
        assert!(tracker.can_make_change(&site2));
    }

    #[test]
    fn track_change_ignores_localhost() {
        let localhost = origin("http", "localhost", 22);

        let mut tracker = tracker();
        for _ in 0..MAX_TOKENS_PER_RP {
            tracker.track_change(&localhost);
        }
        assert!(tracker.can_make_change(&localhost));
    }

    #[test]
    fn reset_for_testing_restores_quota() {
        let site = origin("https", "google.com", 443);

        let mut tracker = tracker();
        for _ in 0..MAX_TOKENS_PER_RP {
            tracker.track_change(&site);
        }
        assert!(!tracker.can_make_change(&site));
        tracker.reset_for_testing();
        assert!(tracker.can_make_change(&site));
    }

    #[test]
    fn refill_interval_is_two_minutes() {
        assert_eq!(refill_interval(), TimeDelta::from_minutes(2));
    }
}
