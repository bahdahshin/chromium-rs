// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/key_pinning_state_dynamic.h` and `.cc`: pins added at
//! run time, which are not persisted.
//!
//! The C++ class hashes host names with `crypto::hash::Sha256`. Here the hash
//! comes from a [`Digest`], which the caller supplies.

use std::collections::BTreeMap;
use std::sync::Arc;

use chromium_base::time::Time;
use net_base_s2::hash_value::{HashValueTag, HashValueVector};
use third_party_api::crypto::{Digest, HashKind};

use crate::key_pinning_state::{
    canonicalize_host, HashedHost, KeyPinningState, KeyPinningStateBase, PkpState,
};

/// `HashHost` of the anonymous namespace: the SHA-256 of the canonicalized
/// host, in wire format.
pub(crate) fn hash_host(digest: &dyn Digest, canonicalized_host: &[u8]) -> HashedHost {
    let hash = digest.hash(HashKind::Sha256, canonicalized_host);
    let mut out: HashedHost = [0; 32];
    for (out_byte, hash_byte) in out.iter_mut().zip(hash.iter()) {
        *out_byte = *hash_byte;
    }
    out
}

/// `KeyPinningStateDynamic`: pins that were added with `AddHPKP`.
pub struct KeyPinningStateDynamic {
    base: KeyPinningStateBase,
    digest: Arc<dyn Digest + Send + Sync>,
    // The `domain` of each PKPState is empty here, since the domain is the key.
    // `has_public_key_pins` is always true for these states.
    enabled_pkp_hosts: BTreeMap<HashedHost, PkpState>,
}

impl KeyPinningStateDynamic {
    /// Creates an empty state. `digest` hashes the host names.
    pub fn new(digest: Arc<dyn Digest + Send + Sync>) -> Self {
        Self {
            base: KeyPinningStateBase::default(),
            digest,
            enabled_pkp_hosts: BTreeMap::new(),
        }
    }

    /// `AddHPKP`: adds the pins of `host` as if they came from an HPKP header.
    /// Only SHA-256 hashes are used. A host with no pins has its state removed.
    pub fn add_hpkp(
        &mut self,
        host: &str,
        expiry: Time,
        include_subdomains: bool,
        hashes: &HashValueVector,
    ) {
        let canonicalized_host = canonicalize_host(host);
        if canonicalized_host.is_empty() {
            return;
        }

        let mut pkp_state = PkpState {
            expiry,
            include_subdomains,
            ..PkpState::default()
        };
        for hash in hashes {
            if hash.tag() == HashValueTag::HashValueSha256 {
                pkp_state.spki_hashes.insert(*hash.sha256hashvalue());
            }
        }

        // Only store new state when HPKP is explicitly enabled. If it is
        // disabled, remove the state of the host.
        let hashed_host = hash_host(self.digest.as_ref(), &canonicalized_host);
        if pkp_state.has_public_key_pins() {
            self.enabled_pkp_hosts.insert(hashed_host, pkp_state);
        } else {
            self.enabled_pkp_hosts.remove(&hashed_host);
        }
    }

    /// `GetPKPState` with the time given. The trait method uses `crate::time_now()`.
    pub fn get_pkp_state_at(&self, host: &str, result: &mut PkpState, current_time: Time) -> bool {
        let canonicalized_host = canonicalize_host(host);
        if canonicalized_host.is_empty() {
            return false;
        }

        // Walk the labels of the wire name, from the most specific one.
        let mut i: usize = 0;
        while let Some(&label_len) = canonicalized_host.get(i) {
            if label_len == 0 {
                break;
            }
            let Some(host_sub_chunk) = canonicalized_host.get(i..) else {
                break;
            };
            if let Some(state) = self
                .enabled_pkp_hosts
                .get(&hash_host(self.digest.as_ref(), host_sub_chunk))
            {
                // An entry that has expired is skipped.
                if current_time <= state.expiry {
                    // The most specific match is the result. A more specific
                    // entry overrides a less specific one, whether or not
                    // `include_subdomains` is set.
                    if i == 0 || state.include_subdomains {
                        *result = state.clone();
                        return true;
                    }
                    break;
                }
            }
            i += usize::from(label_len) + 1;
        }
        false
    }
}

impl KeyPinningState for KeyPinningStateDynamic {
    fn base(&self) -> &KeyPinningStateBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut KeyPinningStateBase {
        &mut self.base
    }

    fn as_dynamic_mut(&mut self) -> Option<&mut KeyPinningStateDynamic> {
        Some(self)
    }

    fn get_pkp_state(&self, host: &str, result: &mut PkpState) -> bool {
        self.get_pkp_state_at(host, result, crate::time_now())
    }
}
