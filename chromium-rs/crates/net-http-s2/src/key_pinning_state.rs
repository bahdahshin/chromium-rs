// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/key_pinning_state.h` and `.cc`: the public key pinning
//! state of a host, and the checks of a certificate's keys against it.
//!
//! `KeyPinningState` is a base class in C++ that subclasses implement with
//! `GetPKPState`. Here it is a trait with default methods. The field that the
//! C++ base class keeps is [`KeyPinningStateBase`], which each implementation
//! holds.

use std::collections::HashSet;

use chromium_base::time::Time;
use net_base_s2::hash_value::SHA256HashValue;

use crate::dns_names_util::dotted_name_to_network;
use crate::key_pinning_state_dynamic::KeyPinningStateDynamic;

/// `KeyPinningState::HashedHost`: the SHA-256 of a canonicalized host name.
pub type HashedHost = [u8; 32];

/// `KeyPinningState::PKPState`: the pinning state of a host, for dynamic pins
/// and for static pins.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PkpState {
    /// The absolute time (UTC) when the `spki_hashes` expire.
    pub expiry: Time,
    /// Optional. Hashes of pinned SubjectPublicKeyInfos.
    pub spki_hashes: HashSet<SHA256HashValue>,
    /// Optional. Hashes of static known-bad SubjectPublicKeyInfos, which must
    /// not intersect with the SPKIs of the TLS server's certificate chain.
    pub bad_spki_hashes: HashSet<SHA256HashValue>,
    /// Whether subdomains are subject to this policy state.
    pub include_subdomains: bool,
}

/// True if any hash of `b` is in `a`.
fn hashes_intersect(a: &HashSet<SHA256HashValue>, b: &[SHA256HashValue]) -> bool {
    b.iter().any(|hash| a.contains(hash))
}

impl PkpState {
    /// True if `hashes` is acceptable: none of them is a bad hash, and either
    /// there are no `spki_hashes` or one of them is in `hashes`. An empty
    /// `hashes` is never acceptable.
    pub fn check_public_key_pins(&self, hashes: &[SHA256HashValue]) -> bool {
        // By the time this is called in production, `hashes` is not empty, but
        // tests can use an empty list, so it is checked.
        if hashes.is_empty() {
            return false;
        }
        if hashes_intersect(&self.bad_spki_hashes, hashes) {
            return false;
        }
        // With no pins, any valid chain is acceptable.
        if self.spki_hashes.is_empty() {
            return true;
        }
        hashes_intersect(&self.spki_hashes, hashes)
    }

    /// True if there are `spki_hashes` or `bad_spki_hashes`.
    pub fn has_public_key_pins(&self) -> bool {
        !self.spki_hashes.is_empty() || !self.bad_spki_hashes.is_empty()
    }
}

/// `KeyPinningState::PKPStatus`: the result of a pinning check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PkpStatus {
    /// Pinning was enabled and the necessary pins were not present.
    Violated,
    /// Pinning was not enabled, or the certificate satisfied the pins.
    Ok,
    /// Pinning was enabled and the certificate did not satisfy the pins, but
    /// the violation was ignored because of a local trust anchor.
    Bypassed,
}

/// The fields of the C++ `KeyPinningState` base class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyPinningStateBase {
    /// True if pinning bypass is enabled for local trust anchors. It is true
    /// unless Cronet turns it off.
    enable_pkp_bypass_for_local_trust_anchors: bool,
}

impl Default for KeyPinningStateBase {
    fn default() -> Self {
        Self {
            enable_pkp_bypass_for_local_trust_anchors: true,
        }
    }
}

/// `KeyPinningState`: the pins that apply to a host.
pub trait KeyPinningState: Send + Sync {
    /// The base class fields.
    fn base(&self) -> &KeyPinningStateBase;

    /// The base class fields, mutably.
    fn base_mut(&mut self) -> &mut KeyPinningStateBase;

    /// Sets `pkp_result` and returns true iff `host` has HPKP state. If several
    /// entries match `host`, the most specific one decides.
    fn get_pkp_state(&self, host: &str, pkp_result: &mut PkpState) -> bool;

    /// The state as a [`KeyPinningStateDynamic`], if it is one. A Cronet build in
    /// C++ always has that class, and calls `AddHPKP` on it.
    fn as_dynamic_mut(&mut self) -> Option<&mut KeyPinningStateDynamic> {
        None
    }

    /// Whether pinning is bypassed for local trust anchors.
    fn enable_pkp_bypass_for_local_trust_anchors(&self) -> bool {
        self.base().enable_pkp_bypass_for_local_trust_anchors
    }

    /// `SetEnablePublicKeyPinningBypassForLocalTrustAnchors`. Cronet uses this
    /// only, and it must not be used anywhere else.
    fn set_enable_public_key_pinning_bypass_for_local_trust_anchors(&mut self, value: bool) {
        self.base_mut().enable_pkp_bypass_for_local_trust_anchors = value;
    }

    /// `CheckPublicKeyPins`: checks `host` against its pins. The result is
    /// `Ok` if the host has no pins.
    fn check_public_key_pins(
        &self,
        host: &str,
        is_issued_by_known_root: bool,
        public_key_hashes: &[SHA256HashValue],
    ) -> PkpStatus {
        // Pin validation is done only if the host has pins.
        if !self.has_public_key_pins(host) {
            return PkpStatus::Ok;
        }
        self.check_public_key_pins_impl(host, is_issued_by_known_root, public_key_hashes)
    }

    /// `HasPublicKeyPins`: true if `host` has pinned SPKI hashes, directly or
    /// through an `include_subdomains` rule.
    fn has_public_key_pins(&self, host: &str) -> bool {
        let mut pkp_state = PkpState::default();
        self.get_pkp_state(host, &mut pkp_state) && pkp_state.has_public_key_pins()
    }

    /// `CheckPublicKeyPinsImpl`. The C++ DCHECKs that `host` has state. Here
    /// missing state is an empty `PkpState`, which rejects every hash.
    fn check_public_key_pins_impl(
        &self,
        host: &str,
        is_issued_by_known_root: bool,
        hashes: &[SHA256HashValue],
    ) -> PkpStatus {
        let mut pkp_state = PkpState::default();
        // The result is not checked: see above.
        let _found_state = self.get_pkp_state(host, &mut pkp_state);
        if pkp_state.check_public_key_pins(hashes) {
            return PkpStatus::Ok;
        }
        // Violations are not reported for certificates that chain to local roots.
        if !is_issued_by_known_root && self.enable_pkp_bypass_for_local_trust_anchors() {
            return PkpStatus::Bypassed;
        }
        PkpStatus::Violated
    }
}

/// `KeyPinningState::CanonicalizeHost`: the wire format of `host`, lowercased,
/// or an empty vector if it is not a valid hostname.
///
/// The host has been through IDN processing already, so it is only lowercased
/// and checked for characters that are not allowed.
pub fn canonicalize_host(host: &str) -> Vec<u8> {
    let lowered_host = host.to_ascii_lowercase();
    dotted_name_to_network(&lowered_host, true).unwrap_or_default()
}

/// `KeyPinningStateDummy`: never enforces pinning.
#[derive(Clone, Debug, Default)]
pub struct KeyPinningStateDummy {
    base: KeyPinningStateBase,
}

impl KeyPinningState for KeyPinningStateDummy {
    fn base(&self) -> &KeyPinningStateBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut KeyPinningStateBase {
        &mut self.base
    }

    fn get_pkp_state(&self, _host: &str, _pkp_result: &mut PkpState) -> bool {
        false
    }
}
