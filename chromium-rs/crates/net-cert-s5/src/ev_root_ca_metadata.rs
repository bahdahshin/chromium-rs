// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/ev_root_ca_metadata.h` and
//! `net/cert/ev_root_ca_metadata.cc`, for Linux and ChromeOS.
//!
//! [`EVRootCAMetadata`] stores the EV policy OIDs of the root CAs that issue
//! extended-validation certificates. The C++ singleton is
//! [`EVRootCAMetadata::with_instance`], which is one per thread.
//!
//! The list of root CAs is generated code. Its type, `EVMetadata`, and the
//! trait that the generated data implements, `CompiledChromeRootStore`, are in
//! `net-cert-s4`. [`EVRootCAMetadata::from_generated_metadata`] reads that list,
//! as the C++ default constructor does.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use net_base_s2::hash_value::SHA256HashValue;
use net_cert_s4::chrome_root_store_data::{CompiledChromeRootStore, EvMetadata};

/// Encodes a dotted-number OID as DER contents (no tag or length), the way
/// `CBB_add_asn1_oid_from_text` does. It returns an empty vector on failure.
///
/// The text must have at least two arcs. The first arc is 0, 1 or 2, and the
/// second is below 40 when the first is 0 or 1. Each arc is decimal, and must
/// fit in 64 bits. The rules are written from the usual definition of this
/// encoding. They were not compared with the BoringSSL source, which is not in
/// the source tree.
fn oid_string_to_der(policy: &str) -> Vec<u8> {
    fn parse_arc(text: &str) -> Option<u64> {
        if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        text.parse::<u64>().ok()
    }

    let arcs: Option<Vec<u64>> = policy.split('.').map(parse_arc).collect();
    let Some(arcs) = arcs else {
        return Vec::new();
    };
    let [first, second, rest @ ..] = arcs.as_slice() else {
        return Vec::new();
    };
    let (first, second) = (*first, *second);
    if first > 2 || (first < 2 && second >= 40) {
        return Vec::new();
    }
    let Some(first_byte_value) = first.checked_mul(40).and_then(|v| v.checked_add(second)) else {
        return Vec::new();
    };

    let mut der = Vec::new();
    push_base128(&mut der, first_byte_value);
    for &arc in rest {
        push_base128(&mut der, arc);
    }
    der
}

/// Appends `value` in base 128, most significant group first, with the high bit
/// set on every byte but the last.
fn push_base128(out: &mut Vec<u8>, value: u64) {
    let mut groups = [0u8; 10];
    let mut len = 0;
    let mut v = value;
    loop {
        if let Some(slot) = groups.get_mut(len) {
            *slot = (v & 0x7f) as u8;
        }
        len += 1;
        v >>= 7;
        if v == 0 {
            break;
        }
    }
    for i in (0..len).rev() {
        let byte = groups.get(i).copied().unwrap_or(0);
        out.push(if i == 0 { byte } else { byte | 0x80 });
    }
}

/// `net::EVRootCAMetadata`.
#[derive(Debug)]
pub struct EVRootCAMetadata {
    ev_policy: BTreeMap<SHA256HashValue, Vec<Vec<u8>>>,
    policy_oids: BTreeSet<Vec<u8>>,
}

thread_local! {
    static INSTANCE: RefCell<Option<EVRootCAMetadata>> = const { RefCell::new(None) };
}

impl EVRootCAMetadata {
    /// `GetInstance()`: runs `f` with the singleton of this thread.
    ///
    /// The C++ singleton is made from `GetEvRootCaMetadata()` the first time it
    /// is used. Here, the first call on a thread makes the object from `store`,
    /// and later calls on that thread use the object that exists. `store` is
    /// ignored after that.
    pub fn with_instance<R>(
        store: &dyn CompiledChromeRootStore,
        f: impl FnOnce(&mut EVRootCAMetadata) -> R,
    ) -> R {
        INSTANCE.with(|instance| {
            let mut slot = instance.borrow_mut();
            let metadata = slot.get_or_insert_with(|| Self::from_generated_metadata(store));
            f(metadata)
        })
    }

    /// `EVRootCAMetadata()`, the default constructor. It reads the generated list
    /// of `store`, which is `GetEvRootCaMetadata()` in C++.
    pub fn from_generated_metadata(store: &dyn CompiledChromeRootStore) -> Self {
        Self::from_metadata_list(store.get_ev_root_ca_metadata())
    }

    /// `CreateForTesting` and the constructor from a list. The list is read in
    /// order. An empty policy string ends the OIDs of a root CA, and an OID that
    /// does not decode is skipped.
    pub fn from_metadata_list(list: &[EvMetadata]) -> Self {
        let mut metadata = Self {
            ev_policy: BTreeMap::new(),
            policy_oids: BTreeSet::new(),
        };
        for ev_root in list {
            for policy in ev_root.policy_oids {
                if policy.is_empty() {
                    break;
                }
                let policy_der = oid_string_to_der(policy);
                if policy_der.is_empty() {
                    continue;
                }
                metadata
                    .ev_policy
                    .entry(ev_root.fingerprint)
                    .or_default()
                    .push(policy_der.clone());
                metadata.policy_oids.insert(policy_der);
            }
        }
        metadata
    }

    /// Returns true if `policy_oid` (DER contents) is an EV policy OID of some
    /// root CA.
    pub fn is_ev_policy_oid(&self, policy_oid: &[u8]) -> bool {
        self.policy_oids.contains(policy_oid)
    }

    /// Returns true if the root CA with the given certificate fingerprint has
    /// the EV policy OID `policy_oid` (DER contents).
    pub fn has_ev_policy_oid(&self, fingerprint: &SHA256HashValue, policy_oid: &[u8]) -> bool {
        self.ev_policy
            .get(fingerprint)
            .is_some_and(|oids| oids.iter().any(|oid| oid.as_slice() == policy_oid))
    }

    /// Adds an EV CA with the policy `policy`, a string of dotted numbers. It
    /// returns false if the fingerprint is already known, or if the policy does
    /// not encode.
    pub fn add_ev_ca(&mut self, fingerprint: &SHA256HashValue, policy: &str) -> bool {
        if self.ev_policy.contains_key(fingerprint) {
            return false;
        }
        let der_policy = oid_string_to_der(policy);
        if der_policy.is_empty() {
            return false;
        }
        self.ev_policy
            .entry(*fingerprint)
            .or_default()
            .push(der_policy.clone());
        self.policy_oids.insert(der_policy);
        true
    }

    /// Removes an EV CA that was added with `add_ev_ca`. It returns false if
    /// the fingerprint is not known.
    ///
    /// Only the first policy of the root CA is removed from the set of all
    /// policies, as in C++. Any other policy of that root CA stays in the set.
    pub fn remove_ev_ca(&mut self, fingerprint: &SHA256HashValue) -> bool {
        let Some(oids) = self.ev_policy.remove(fingerprint) else {
            return false;
        };
        // The map entry always holds at least one policy, because `add_ev_ca`
        // and `from_metadata_list` only create an entry with one.
        if let Some(first) = oids.first() {
            self.policy_oids.remove(first);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_cert_s4::chrome_root_store_data::ChromeRootCertInfo;

    const FAKE_POLICY_STR: &str = "2.16.840.1.42";
    const FAKE_POLICY: [u8; 5] = [0x60, 0x86, 0x48, 0x01, 0x2a];
    const CAB_EV_POLICY: [u8; 5] = [0x67, 0x81, 0x0c, 0x01, 0x01];
    const FAKE_FINGERPRINT: SHA256HashValue = [
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff, 0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd,
        0xee, 0xff,
    ];

    /// `ScopedTestEVPolicy` of the C++ test helpers: adds the policy, and
    /// removes it when dropped.
    struct ScopedTestEvPolicy<'a> {
        metadata: &'a mut EVRootCAMetadata,
        fingerprint: SHA256HashValue,
    }

    impl<'a> ScopedTestEvPolicy<'a> {
        fn new(
            metadata: &'a mut EVRootCAMetadata,
            fingerprint: SHA256HashValue,
            policy: &str,
        ) -> Self {
            assert!(metadata.add_ev_ca(&fingerprint, policy));
            Self {
                metadata,
                fingerprint,
            }
        }
    }

    impl Drop for ScopedTestEvPolicy<'_> {
        fn drop(&mut self) {
            assert!(self.metadata.remove_ev_ca(&self.fingerprint));
        }
    }

    #[test]
    fn add_remove() {
        // The generated list is not in this crate, so the list is empty. The
        // test only uses policies that the list does not contain.
        let mut ev_metadata = EVRootCAMetadata::from_metadata_list(&[]);
        // An unregistered/junk policy should not work.
        assert!(!ev_metadata.is_ev_policy_oid(&FAKE_POLICY));
        assert!(!ev_metadata.has_ev_policy_oid(&FAKE_FINGERPRINT, &FAKE_POLICY));
        {
            // However, this unregistered/junk policy can be temporarily
            // registered and made to work.
            let scoped =
                ScopedTestEvPolicy::new(&mut ev_metadata, FAKE_FINGERPRINT, FAKE_POLICY_STR);
            assert!(scoped.metadata.is_ev_policy_oid(&FAKE_POLICY));
            assert!(scoped
                .metadata
                .has_ev_policy_oid(&FAKE_FINGERPRINT, &FAKE_POLICY));
        }
        // It goes out of scope when the ScopedTestEVPolicy goes out of scope.
        assert!(!ev_metadata.is_ev_policy_oid(&FAKE_POLICY));
        assert!(!ev_metadata.has_ev_policy_oid(&FAKE_FINGERPRINT, &FAKE_POLICY));
    }

    #[test]
    fn oid_encoding() {
        assert_eq!(oid_string_to_der(FAKE_POLICY_STR), FAKE_POLICY.to_vec());
        assert_eq!(oid_string_to_der("2.23.140.1.1"), CAB_EV_POLICY.to_vec());
        // Multi-byte arcs use base 128 with the high bit set on all but the
        // last byte: 840 = 0x86 0x48.
        assert_eq!(oid_string_to_der("1.2.840"), vec![0x2a, 0x86, 0x48]);
        assert!(oid_string_to_der("").is_empty());
        assert!(oid_string_to_der("1").is_empty());
        assert!(oid_string_to_der("3.1").is_empty());
        assert!(oid_string_to_der("1.40").is_empty());
        assert!(oid_string_to_der("1.x").is_empty());
        assert!(oid_string_to_der("1..2").is_empty());
        assert!(oid_string_to_der("1.99999999999999999999999").is_empty());
    }

    #[test]
    fn list_is_read_in_order_and_empty_string_ends_the_policies() {
        const FP: SHA256HashValue = [7; 32];
        let list = [EvMetadata {
            fingerprint: FP,
            policy_oids: ["2.23.140.1.1", ""],
        }];
        let metadata = EVRootCAMetadata::from_metadata_list(&list);
        assert!(metadata.has_ev_policy_oid(&FP, &CAB_EV_POLICY));
        assert!(metadata.is_ev_policy_oid(&CAB_EV_POLICY));
    }

    /// A compiled-in store with only the EV list. The other parts of the store
    /// are empty, because the default constructor reads only the EV list.
    struct FakeStore(Vec<EvMetadata>);

    impl CompiledChromeRootStore for FakeStore {
        fn get_compiled_chrome_root_cert_list(&self) -> &[ChromeRootCertInfo] {
            &[]
        }
        fn get_compiled_eutl_root_cert_list(&self) -> &[&[u8]] {
            &[]
        }
        fn get_compiled_chrome_root_store_version(&self) -> i64 {
            0
        }
        fn get_compiled_signer_set_timestamp_seconds(&self) -> i64 {
            0
        }
        fn get_compiled_signer_set_proto_bytes(&self) -> &[u8] {
            &[]
        }
        fn find_compiled_signer_key(&self, _sha256_hash: &[u8]) -> Option<&[u8]> {
            None
        }
        fn get_ev_root_ca_metadata(&self) -> &[EvMetadata] {
            &self.0
        }
        fn find_compiled_mtc_ca_cert(&self, _ca_id: &[u8]) -> Option<&[u8]> {
            None
        }
    }

    #[test]
    fn default_constructor_reads_the_generated_list() {
        const FP: SHA256HashValue = [9; 32];
        let store = FakeStore(vec![EvMetadata {
            fingerprint: FP,
            policy_oids: ["2.23.140.1.1", ""],
        }]);
        let metadata = EVRootCAMetadata::from_generated_metadata(&store);
        assert!(metadata.has_ev_policy_oid(&FP, &CAB_EV_POLICY));
        assert!(metadata.is_ev_policy_oid(&CAB_EV_POLICY));
        let empty = EVRootCAMetadata::from_generated_metadata(&FakeStore(Vec::new()));
        assert!(!empty.is_ev_policy_oid(&CAB_EV_POLICY));
    }

    #[test]
    fn instance_is_made_once_per_thread_from_the_first_store() {
        const FP: SHA256HashValue = [10; 32];
        let first = FakeStore(vec![EvMetadata {
            fingerprint: FP,
            policy_oids: ["2.23.140.1.1", ""],
        }]);
        let second = FakeStore(Vec::new());
        assert!(
            EVRootCAMetadata::with_instance(&first, |m| m.has_ev_policy_oid(&FP, &CAB_EV_POLICY))
        );
        // The object of this thread exists, so the second store is not read.
        assert!(
            EVRootCAMetadata::with_instance(&second, |m| m.has_ev_policy_oid(&FP, &CAB_EV_POLICY))
        );
    }

    #[test]
    fn add_fails_for_known_fingerprint_and_bad_policy() {
        let mut metadata = EVRootCAMetadata::from_metadata_list(&[]);
        assert!(!metadata.add_ev_ca(&FAKE_FINGERPRINT, "bad"));
        assert!(metadata.add_ev_ca(&FAKE_FINGERPRINT, FAKE_POLICY_STR));
        assert!(!metadata.add_ev_ca(&FAKE_FINGERPRINT, FAKE_POLICY_STR));
        assert!(!metadata.remove_ev_ca(&[1; 32]));
    }
}
