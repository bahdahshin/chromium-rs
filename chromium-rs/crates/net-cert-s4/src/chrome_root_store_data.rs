// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/internal/chrome_root_store_data.h`.
//!
//! The header declares the compiled-in Chrome Root Store. Its data and
//! functions are generated into other files, which are not in this slice. So
//! this port has the types and constants, and [`CompiledChromeRootStore`] is
//! the trait that the generated data implements.

/// `net::StaticChromeRootCertConstraints`: the constraints of a root in the
/// compiled-in store. Versions are kept as strings, since `base::Version` is
/// not constexpr in C++.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StaticChromeRootCertConstraints {
    pub sct_not_after: Option<chromium_base::time::Time>,
    pub sct_all_after: Option<chromium_base::time::Time>,
    pub min_version: Option<&'static str>,
    pub max_version_exclusive: Option<&'static str>,
    pub permitted_dns_names: &'static [&'static str],
    pub serial_not_after: Option<u64>,
    pub serial_after: Option<u64>,
    pub validity_starts_not_after: Option<chromium_base::time::Time>,
    pub validity_starts_after: Option<chromium_base::time::Time>,
}

/// `net::ChromeRootCertInfo`: a root certificate of the compiled-in store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChromeRootCertInfo {
    pub root_cert_der: &'static [u8],
    pub constraints: &'static [StaticChromeRootCertConstraints],
    pub enforce_anchor_expiry: bool,
    /// True if the certificate verifier should enforce X.509 constraints
    /// encoded in the certificate.
    pub enforce_anchor_constraints: bool,
    /// If not empty, the binary representation of the Trust Anchor ID (a
    /// relative object identifier). If empty, the anchor has no Trust Anchor ID.
    pub trust_anchor_id: &'static [u8],
    pub crs_root_id: Option<i32>,
}

/// `net::EVMetadata`: the raw extended validation metadata of a root CA.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvMetadata {
    /// The SHA-256 fingerprint of the root CA certificate.
    pub fingerprint: [u8; 32],
    /// The EV policy OIDs of the root CA.
    pub policy_oids: [&'static str; EvMetadata::MAX_OIDS_PER_CA],
}

impl EvMetadata {
    /// `EVMetadata::kMaxOIDsPerCA`: the number of OIDs that can be listed per
    /// root CA. Cross-signing may need another CA's policy OID.
    pub const MAX_OIDS_PER_CA: usize = 2;
}

/// The functions of `chrome_root_store_data.h`, whose implementations are in
/// generated files. The compiled-in data is supplied by the caller.
pub trait CompiledChromeRootStore {
    /// `GetCompiledChromeRootCertList`.
    fn get_compiled_chrome_root_cert_list(&self) -> &[ChromeRootCertInfo];

    /// `GetCompiledEutlRootCertList`.
    fn get_compiled_eutl_root_cert_list(&self) -> &[&[u8]];

    /// `GetCompiledChromeRootStoreVersion`.
    fn get_compiled_chrome_root_store_version(&self) -> i64;

    /// `GetCompiledSignerSetTimestampSeconds`.
    fn get_compiled_signer_set_timestamp_seconds(&self) -> i64;

    /// `GetCompiledSignerSetProtoBytes`.
    fn get_compiled_signer_set_proto_bytes(&self) -> &[u8];

    /// `FindCompiledSignerKey`: the key whose SHA-256 hash is `sha256_hash`, if
    /// it is compiled in.
    fn find_compiled_signer_key(&self, sha256_hash: &[u8]) -> Option<&[u8]>;

    /// `GetEvRootCaMetadata`.
    fn get_ev_root_ca_metadata(&self) -> &[EvMetadata];

    /// `FindCompiledMtcCaCert`: the compiled-in MTC CA certificate for the
    /// issuer whose CA ID (a DER relative OID) is `ca_id`, if any.
    fn find_compiled_mtc_ca_cert(&self, ca_id: &[u8]) -> Option<&[u8]>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ev_metadata_holds_two_oids() {
        let metadata = EvMetadata {
            fingerprint: [0; 32],
            policy_oids: ["1.2.3", "1.2.4"],
        };
        assert_eq!(2, EvMetadata::MAX_OIDS_PER_CA);
        assert_eq!(EvMetadata::MAX_OIDS_PER_CA, metadata.policy_oids.len());
    }
}
