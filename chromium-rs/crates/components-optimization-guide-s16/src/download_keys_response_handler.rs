// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/download_keys_response_handler.{h,cc}`.
//!
//! The C++ constructor, `ProcessResponse` and the helpers of the anonymous
//! namespace are all ported. The feature flag that the C++ reads from the
//! global `base::FeatureList` is passed to [`DownloadKeysResponseHandler::process_response`].

use std::collections::BTreeMap;

use chromium_base::feature::FeatureList;
use chromium_proto::components::trusted_vault::proto::vault::{
    SecurityDomainMember, SecurityDomainMember_SecurityDomainMembership,
};
use components_trusted_vault_s1::features::TRUSTED_VAULT_VALIDATE_DOWNLOADED_KEY_CHAIN;
use components_trusted_vault_s1::proto_string_bytes_conversion::proto_string_to_bytes;
use components_trusted_vault_s1::standalone_trusted_vault_server_constants::get_security_domain_path;
use components_trusted_vault_s1::trusted_vault_key_and_version::TrustedVaultKeyAndVersion;
use components_trusted_vault_s1::trusted_vault_server_constants::SecurityDomainId;
use components_trusted_vault_s2::securebox::{SecureBoxCrypto, SecureBoxKeyPair};
use components_trusted_vault_s2::trusted_vault_connection::TrustedVaultDownloadKeysStatus;
use components_trusted_vault_s2::trusted_vault_crypto::{
    decrypt_trusted_vault_wrapped_key, verify_rotation_proof,
};
use components_trusted_vault_s3::trusted_vault_request::HttpStatus;

/// `DownloadKeysResponseHandler::ProcessedResponse`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessedResponse {
    pub status: TrustedVaultDownloadKeysStatus,
    /// Contains all keys returned by the server.
    pub downloaded_keys: Vec<Vec<u8>>,
    pub last_key_version: i32,
}

impl ProcessedResponse {
    /// `ProcessedResponse(TrustedVaultDownloadKeysStatus status)`: no keys, and
    /// version 0.
    pub fn new(status: TrustedVaultDownloadKeysStatus) -> Self {
        Self {
            status,
            downloaded_keys: Vec::new(),
            last_key_version: 0,
        }
    }

    /// `ProcessedResponse(status, new_keys, last_key_version)`.
    pub fn with_keys(
        status: TrustedVaultDownloadKeysStatus,
        new_keys: Vec<Vec<u8>>,
        last_key_version: i32,
    ) -> Self {
        Self {
            status,
            downloaded_keys: new_keys,
            last_key_version,
        }
    }
}

/// `GetErrorFromHttpStatus`.
///
/// # Panics
///
/// Panics for `HttpStatus::Success`, as the C++ `NOTREACHED()` ends the process.
fn get_error_from_http_status(http_status: HttpStatus) -> TrustedVaultDownloadKeysStatus {
    match http_status {
        HttpStatus::Success => panic!("NOTREACHED: a successful status is not an error"),
        HttpStatus::NotFound => TrustedVaultDownloadKeysStatus::MemberNotFound,
        HttpStatus::TransientAccessTokenFetchError
        | HttpStatus::PersistentAccessTokenFetchError
        | HttpStatus::PrimaryAccountChangeAccessTokenFetchError => {
            TrustedVaultDownloadKeysStatus::AccessTokenFetchingFailure
        }
        HttpStatus::NetworkError => TrustedVaultDownloadKeysStatus::NetworkError,
        HttpStatus::BadRequest | HttpStatus::Conflict | HttpStatus::OtherError => {
            TrustedVaultDownloadKeysStatus::OtherError
        }
    }
}

/// `ExtractedSharedKey`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ExtractedSharedKey {
    version: i32,
    trusted_vault_key: Vec<u8>,
    rotation_proof: Vec<u8>,
}

/// `FindMembershipForSecurityDomain`.
fn find_membership_for_security_domain(
    member: &SecurityDomainMember,
    security_domain: SecurityDomainId,
) -> Option<&SecurityDomainMember_SecurityDomainMembership> {
    let path = get_security_domain_path(security_domain);
    member
        .memberships
        .iter()
        .find(|membership| membership.security_domain == path)
}

/// `ExtractAndSortSharedKeys`: decrypts the wrapped keys of `membership` and
/// sorts them by version. `None` when a key cannot be decrypted.
fn extract_and_sort_shared_keys<C: SecureBoxCrypto>(
    membership: &SecurityDomainMember_SecurityDomainMembership,
    member_private_key: &components_trusted_vault_s2::securebox::SecureBoxPrivateKey<C>,
) -> Option<Vec<ExtractedSharedKey>> {
    // The map is ordered by epoch, as the C++ `std::map` is.
    let mut epoch_to_extracted_key: BTreeMap<i32, ExtractedSharedKey> = BTreeMap::new();
    for shared_key in &membership.keys {
        let decrypted_key = decrypt_trusted_vault_wrapped_key(
            member_private_key,
            &proto_string_to_bytes(&shared_key.wrapped_key),
        )?;
        let entry = epoch_to_extracted_key.entry(shared_key.epoch).or_default();
        entry.version = shared_key.epoch;
        entry.trusted_vault_key = decrypted_key;
    }

    for rotation_proof in &membership.rotation_proofs {
        // A rotation proof without a shared key is ignored.
        if let Some(extracted) = epoch_to_extracted_key.get_mut(&rotation_proof.new_epoch) {
            extracted.rotation_proof = proto_string_to_bytes(&rotation_proof.rotation_proof);
        }
    }

    Some(epoch_to_extracted_key.into_values().collect())
}

/// `IsValidKeyChain`: validates the rotation proofs from the key next to the
/// last known trusted vault key.
///
/// `key_chain` must be sorted by ascending version, and its highest version
/// must be greater than the version of `last_known`.
///
/// # Panics
///
/// Panics if `key_chain` is empty, is not sorted, or does not end above
/// `last_known`, as the C++ `CHECK`s do.
fn is_valid_key_chain<C: SecureBoxCrypto>(
    key_chain: &[ExtractedSharedKey],
    last_known: &TrustedVaultKeyAndVersion,
) -> bool {
    assert!(!key_chain.is_empty());
    assert!(key_chain.windows(2).all(|w| w[0].version <= w[1].version));
    assert!(key_chain
        .last()
        .is_some_and(|key| key.version > last_known.version));

    let mut last_valid_key_version = last_known.version;
    let mut last_valid_key = last_known.key.clone();
    for next_key in key_chain {
        if next_key.version <= last_valid_key_version {
            continue;
        }
        // Computed in 64 bits, so that the increment cannot overflow.
        if i64::from(next_key.version) != i64::from(last_valid_key_version) + 1 {
            // Missing intermediate key.
            return false;
        }
        if !verify_rotation_proof::<C>(
            &next_key.trusted_vault_key,
            &last_valid_key,
            &next_key.rotation_proof,
        ) {
            // The rotation proof is not valid.
            return false;
        }
        last_valid_key_version = next_key.version;
        last_valid_key = next_key.trusted_vault_key.clone();
    }
    true
}

/// `DownloadKeysResponseHandler`: extracts and validates the trusted vault
/// keys for one security domain from a `GetSecurityDomainMember` response.
pub struct DownloadKeysResponseHandler<C: SecureBoxCrypto> {
    security_domain: SecurityDomainId,
    known_trusted_vault_keys: Vec<TrustedVaultKeyAndVersion>,
    device_key_pair: SecureBoxKeyPair<C>,
}

impl<C: SecureBoxCrypto> DownloadKeysResponseHandler<C> {
    /// `DownloadKeysResponseHandler(security_domain, known_trusted_vault_keys,
    /// device_key_pair)`. `known_trusted_vault_keys` must be non-empty, with
    /// strictly ascending and contiguous versions.
    ///
    /// # Panics
    ///
    /// Panics if `known_trusted_vault_keys` is empty, as the C++ `CHECK` does.
    pub fn new(
        security_domain: SecurityDomainId,
        known_trusted_vault_keys: Vec<TrustedVaultKeyAndVersion>,
        device_key_pair: SecureBoxKeyPair<C>,
    ) -> Self {
        assert!(!known_trusted_vault_keys.is_empty());
        Self {
            security_domain,
            known_trusted_vault_keys,
            device_key_pair,
        }
    }

    /// `ProcessResponse`: extracts and validates the trusted vault keys from
    /// `response`. `feature_list` is the `base::FeatureList` that the C++ reads
    /// for `kTrustedVaultValidateDownloadedKeyChain`.
    ///
    /// # Panics
    ///
    /// Panics if `response` is an error with `HttpStatus::Success`, as the C++
    /// `NOTREACHED()` in `GetErrorFromHttpStatus` does.
    pub fn process_response(
        &self,
        feature_list: &FeatureList,
        response: &Result<SecurityDomainMember, HttpStatus>,
    ) -> ProcessedResponse {
        let member = match response {
            Ok(member) => member,
            Err(http_status) => {
                return ProcessedResponse::new(get_error_from_http_status(*http_status));
            }
        };

        let Some(membership) = find_membership_for_security_domain(member, self.security_domain)
        else {
            // The member is not in this security domain.
            return ProcessedResponse::new(TrustedVaultDownloadKeysStatus::MembershipNotFound);
        };

        let Some(extracted_keys) =
            extract_and_sort_shared_keys(membership, self.device_key_pair.private_key())
        else {
            // The member appears corrupt, as its keys could not be decrypted.
            return ProcessedResponse::new(TrustedVaultDownloadKeysStatus::MembershipCorrupted);
        };

        if extracted_keys.is_empty() {
            // The member has no keys, which is treated as a corrupt state.
            return ProcessedResponse::new(TrustedVaultDownloadKeysStatus::MembershipEmpty);
        }

        // Non-empty and the constructor checked that the known keys are not.
        let Some(last_known_key) = self.known_trusted_vault_keys.last() else {
            return ProcessedResponse::new(TrustedVaultDownloadKeysStatus::OtherError);
        };
        let Some(newest_extracted) = extracted_keys.last() else {
            return ProcessedResponse::new(TrustedVaultDownloadKeysStatus::MembershipEmpty);
        };

        if newest_extracted.version < last_known_key.version {
            // The membership appears corrupt, as its keys have a lower version than
            // the last currently trusted one.
            return ProcessedResponse::new(TrustedVaultDownloadKeysStatus::MembershipCorrupted);
        }

        if feature_list.is_enabled(&TRUSTED_VAULT_VALIDATE_DOWNLOADED_KEY_CHAIN) {
            let Some(min_known_version) = self.known_trusted_vault_keys.first().map(|k| k.version)
            else {
                return ProcessedResponse::new(TrustedVaultDownloadKeysStatus::OtherError);
            };
            let oldest_extracted_version = extracted_keys.first().map_or(i32::MIN, |k| k.version);
            // Keys older than the oldest locally known key cannot be authenticated
            // locally, so the response is rejected.
            if oldest_extracted_version < min_known_version {
                return ProcessedResponse::new(TrustedVaultDownloadKeysStatus::MembershipCorrupted);
            }

            // All returned keys must have strictly ascending, contiguous versions.
            // The epochs are untrusted, so the comparison is done in 64 bits.
            for pair in extracted_keys.windows(2) {
                if i64::from(pair[1].version) - 1 != i64::from(pair[0].version) {
                    return ProcessedResponse::new(
                        TrustedVaultDownloadKeysStatus::MembershipCorrupted,
                    );
                }
            }

            // Every returned key with a version in
            // [min_known_version, last_known_key.version] must match the local bytes.
            for key in &extracted_keys {
                if key.version > last_known_key.version {
                    break;
                }
                let known_index = i64::from(key.version) - i64::from(min_known_version);
                let known_key = usize::try_from(known_index)
                    .ok()
                    .and_then(|index| self.known_trusted_vault_keys.get(index));
                // The known keys have contiguous versions, so the index is in range.
                // A key that is not found counts as a mismatch.
                if known_key.map(|k| k.key.as_slice()) != Some(key.trusted_vault_key.as_slice()) {
                    // The membership appears corrupt, as a returned key within the locally
                    // known version range does not match the locally stored key bytes.
                    return ProcessedResponse::new(
                        TrustedVaultDownloadKeysStatus::MembershipCorrupted,
                    );
                }
            }
        } else if let Some(matching) = extracted_keys
            .iter()
            .find(|key| key.version == last_known_key.version)
        {
            if matching.trusted_vault_key != last_known_key.key {
                // The key with the version of the last trusted vault key does not match
                // the bytes of that key.
                return ProcessedResponse::new(TrustedVaultDownloadKeysStatus::MembershipCorrupted);
            }
        }

        if newest_extracted.version > last_known_key.version
            && !is_valid_key_chain::<C>(&extracted_keys, last_known_key)
        {
            // The new keys failed the rotation proof verification.
            return ProcessedResponse::new(
                TrustedVaultDownloadKeysStatus::KeyProofsVerificationFailed,
            );
        }

        let trusted_vault_keys: Vec<Vec<u8>> = extracted_keys
            .iter()
            .map(|key| key.trusted_vault_key.clone())
            .collect();
        let status = if newest_extracted.version == last_known_key.version {
            TrustedVaultDownloadKeysStatus::NoNewKeys
        } else {
            TrustedVaultDownloadKeysStatus::Success
        };
        ProcessedResponse::with_keys(status, trusted_vault_keys, newest_extracted.version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FakeSecureBoxCrypto as Crypto;
    use chromium_proto::components::trusted_vault::proto::vault::{RotationProof, SharedMemberKey};
    use components_trusted_vault_s2::securebox::SecureBoxPublicKey;
    use components_trusted_vault_s2::trusted_vault_crypto::{
        compute_rotation_proof, compute_trusted_vault_wrapped_key,
    };

    const ENCODED_PRIVATE_KEY: [u8; 32] = [
        0x49, 0xe0, 0x52, 0x29, 0x3c, 0x29, 0xb5, 0xa5, 0x0b, 0x00, 0x13, 0xee, 0xc9, 0xd0, 0x30,
        0xac, 0x2a, 0xd7, 0x0a, 0x42, 0xfe, 0x09, 0x3b, 0xe0, 0x84, 0x26, 0x46, 0x47, 0xcb, 0x04,
        0xe1, 0x6f,
    ];

    const KNOWN_VERSION: i32 = 5;
    const OLDER_KNOWN_KEY: [u8; 4] = [1, 2, 3, 3];
    const KNOWN_KEY: [u8; 4] = [1, 2, 3, 4];
    const KEY1: [u8; 4] = [1, 2, 3, 5];
    const KEY2: [u8; 4] = [1, 2, 3, 6];
    const KEY3: [u8; 4] = [1, 2, 3, 7];

    fn make_test_key_pair() -> SecureBoxKeyPair<Crypto> {
        SecureBoxKeyPair::<Crypto>::create_by_private_key_import(&ENCODED_PRIVATE_KEY)
            .expect("the test private key imports")
    }

    fn known(key: &[u8], version: i32) -> TrustedVaultKeyAndVersion {
        TrustedVaultKeyAndVersion::new(key.to_vec(), version)
    }

    fn handler_with(
        domain: SecurityDomainId,
        keys: Vec<TrustedVaultKeyAndVersion>,
    ) -> DownloadKeysResponseHandler<Crypto> {
        DownloadKeysResponseHandler::new(domain, keys, make_test_key_pair())
    }

    fn default_handler() -> DownloadKeysResponseHandler<Crypto> {
        handler_with(
            SecurityDomainId::ChromeSync,
            vec![known(&KNOWN_KEY, KNOWN_VERSION)],
        )
    }

    fn multi_key_handler() -> DownloadKeysResponseHandler<Crypto> {
        handler_with(
            SecurityDomainId::ChromeSync,
            vec![
                known(&OLDER_KNOWN_KEY, KNOWN_VERSION - 1),
                known(&KNOWN_KEY, KNOWN_VERSION),
            ],
        )
    }

    /// `AddSecurityDomainMembership`. An empty signing key adds no rotation proof.
    fn add_security_domain_membership(
        security_domain_path: &str,
        member_public_key: &SecureBoxPublicKey<Crypto>,
        trusted_vault_keys: &[Vec<u8>],
        trusted_vault_keys_versions: &[i32],
        signing_keys: &[Vec<u8>],
        member: &mut SecurityDomainMember,
    ) {
        assert_eq!(trusted_vault_keys.len(), trusted_vault_keys_versions.len());
        assert_eq!(trusted_vault_keys.len(), signing_keys.len());
        let mut membership = SecurityDomainMember_SecurityDomainMembership {
            security_domain: security_domain_path.to_owned(),
            ..Default::default()
        };
        for i in 0..trusted_vault_keys.len() {
            membership.keys.push(SharedMemberKey {
                epoch: trusted_vault_keys_versions[i],
                wrapped_key: compute_trusted_vault_wrapped_key::<Crypto>(
                    member_public_key,
                    &trusted_vault_keys[i],
                ),
                ..Default::default()
            });
            if !signing_keys[i].is_empty() {
                membership.rotation_proofs.push(RotationProof {
                    new_epoch: trusted_vault_keys_versions[i],
                    rotation_proof: compute_rotation_proof::<Crypto>(
                        &trusted_vault_keys[i],
                        &signing_keys[i],
                    ),
                    ..Default::default()
                });
            }
        }
        member.memberships.push(membership);
    }

    fn sync_path() -> String {
        get_security_domain_path(SecurityDomainId::ChromeSync)
    }

    fn process_successful_response(
        handler: &DownloadKeysResponseHandler<Crypto>,
        feature_list: &FeatureList,
        trusted_vault_keys: &[Vec<u8>],
        trusted_vault_keys_versions: &[i32],
        signing_keys: &[Vec<u8>],
    ) -> ProcessedResponse {
        let mut member = SecurityDomainMember::default();
        add_security_domain_membership(
            &sync_path(),
            make_test_key_pair().public_key(),
            trusted_vault_keys,
            trusted_vault_keys_versions,
            signing_keys,
            &mut member,
        );
        handler.process_response(feature_list, &Ok(member))
    }

    fn bytes(list: &[&[u8]]) -> Vec<Vec<u8>> {
        list.iter().map(|k| k.to_vec()).collect()
    }

    fn status_of(
        handler: &DownloadKeysResponseHandler<Crypto>,
        response: Result<SecurityDomainMember, HttpStatus>,
    ) -> TrustedVaultDownloadKeysStatus {
        handler
            .process_response(&FeatureList::default(), &response)
            .status
    }

    #[test]
    fn should_handle_http_errors() {
        let handler = default_handler();
        let features = FeatureList::default();
        let status = |http| handler.process_response(&features, &Err(http)).status;
        assert_eq!(
            status(HttpStatus::NotFound),
            TrustedVaultDownloadKeysStatus::MemberNotFound
        );
        assert_eq!(
            status(HttpStatus::BadRequest),
            TrustedVaultDownloadKeysStatus::OtherError
        );
        assert_eq!(
            status(HttpStatus::Conflict),
            TrustedVaultDownloadKeysStatus::OtherError
        );
        assert_eq!(
            status(HttpStatus::NetworkError),
            TrustedVaultDownloadKeysStatus::NetworkError
        );
        assert_eq!(
            status(HttpStatus::OtherError),
            TrustedVaultDownloadKeysStatus::OtherError
        );
        assert_eq!(
            status(HttpStatus::PersistentAccessTokenFetchError),
            TrustedVaultDownloadKeysStatus::AccessTokenFetchingFailure
        );
        assert_eq!(
            status(HttpStatus::TransientAccessTokenFetchError),
            TrustedVaultDownloadKeysStatus::AccessTokenFetchingFailure
        );
        assert_eq!(
            status(HttpStatus::PrimaryAccountChangeAccessTokenFetchError),
            TrustedVaultDownloadKeysStatus::AccessTokenFetchingFailure
        );
    }

    #[test]
    fn should_handle_single_key_rotation() {
        let response = process_successful_response(
            &default_handler(),
            &FeatureList::default(),
            &bytes(&[&KNOWN_KEY, &KEY1]),
            &[KNOWN_VERSION, KNOWN_VERSION + 1],
            &bytes(&[&[], &KNOWN_KEY]),
        );
        assert_eq!(response.status, TrustedVaultDownloadKeysStatus::Success);
        assert_eq!(response.downloaded_keys, bytes(&[&KNOWN_KEY, &KEY1]));
        assert_eq!(response.last_key_version, KNOWN_VERSION + 1);
    }

    #[test]
    fn should_handle_multiple_key_rotations() {
        let response = process_successful_response(
            &default_handler(),
            &FeatureList::default(),
            &bytes(&[&KNOWN_KEY, &KEY1, &KEY2]),
            &[KNOWN_VERSION, KNOWN_VERSION + 1, KNOWN_VERSION + 2],
            &bytes(&[&[], &KNOWN_KEY, &KEY1]),
        );
        assert_eq!(response.status, TrustedVaultDownloadKeysStatus::Success);
        assert_eq!(response.downloaded_keys, bytes(&[&KNOWN_KEY, &KEY1, &KEY2]));
        assert_eq!(response.last_key_version, KNOWN_VERSION + 2);
    }

    #[test]
    fn should_handle_absence_of_known_key_when_key_chain_is_recoverable() {
        let response = process_successful_response(
            &default_handler(),
            &FeatureList::default(),
            &bytes(&[&KEY1, &KEY2]),
            &[KNOWN_VERSION + 1, KNOWN_VERSION + 2],
            &bytes(&[&KNOWN_KEY, &KEY1]),
        );
        assert_eq!(response.status, TrustedVaultDownloadKeysStatus::Success);
        assert_eq!(response.downloaded_keys, bytes(&[&KEY1, &KEY2]));
        assert_eq!(response.last_key_version, KNOWN_VERSION + 2);
    }

    #[test]
    fn should_handle_absence_of_known_key_when_key_chain_is_not_recoverable() {
        let response = process_successful_response(
            &default_handler(),
            &FeatureList::default(),
            &bytes(&[&KEY2, &KEY3]),
            &[KNOWN_VERSION + 2, KNOWN_VERSION + 3],
            &bytes(&[&KEY1, &KEY2]),
        );
        assert_eq!(
            response.status,
            TrustedVaultDownloadKeysStatus::KeyProofsVerificationFailed
        );
        assert!(response.downloaded_keys.is_empty());
    }

    #[test]
    fn should_handle_undecryptable_key() {
        let mut member = SecurityDomainMember::default();
        add_security_domain_membership(
            &sync_path(),
            make_test_key_pair().public_key(),
            &bytes(&[&KNOWN_KEY, &KEY1]),
            &[KNOWN_VERSION, KNOWN_VERSION + 1],
            &bytes(&[&[], &KNOWN_KEY]),
            &mut member,
        );
        // Corrupt the wrapped key of KEY1.
        member.memberships[0].keys[1].wrapped_key = b"undecryptable_key".to_vec();
        assert_eq!(
            status_of(&default_handler(), Ok(member)),
            TrustedVaultDownloadKeysStatus::MembershipCorrupted
        );
    }

    #[test]
    fn should_handle_invalid_key_proof_on_single_key_rotation() {
        let response = process_successful_response(
            &default_handler(),
            &FeatureList::default(),
            &bytes(&[&KNOWN_KEY, &KEY1]),
            &[KNOWN_VERSION, KNOWN_VERSION + 1],
            &bytes(&[&[], &KEY2]),
        );
        assert_eq!(
            response.status,
            TrustedVaultDownloadKeysStatus::KeyProofsVerificationFailed
        );
        assert!(response.downloaded_keys.is_empty());
    }

    #[test]
    fn should_handle_invalid_key_proof_on_multiple_key_rotations() {
        let response = process_successful_response(
            &default_handler(),
            &FeatureList::default(),
            &bytes(&[&KNOWN_KEY, &KEY1, &KEY2]),
            &[KNOWN_VERSION, KNOWN_VERSION + 1, KNOWN_VERSION + 2],
            &bytes(&[&[], &KEY2, &KEY1]),
        );
        assert_eq!(
            response.status,
            TrustedVaultDownloadKeysStatus::KeyProofsVerificationFailed
        );
        assert!(response.downloaded_keys.is_empty());
    }

    #[test]
    fn should_handle_absence_of_new_keys() {
        let response = process_successful_response(
            &default_handler(),
            &FeatureList::default(),
            &bytes(&[&KNOWN_KEY]),
            &[KNOWN_VERSION],
            &bytes(&[&[]]),
        );
        assert_eq!(response.status, TrustedVaultDownloadKeysStatus::NoNewKeys);
        assert_eq!(response.downloaded_keys, bytes(&[&KNOWN_KEY]));
    }

    #[test]
    fn should_handle_absence_of_memberships() {
        assert_eq!(
            status_of(&default_handler(), Ok(SecurityDomainMember::default())),
            TrustedVaultDownloadKeysStatus::MembershipNotFound
        );
    }

    #[test]
    fn should_handle_absence_of_sync_membership() {
        let mut member = SecurityDomainMember::default();
        add_security_domain_membership(
            "other_domain",
            make_test_key_pair().public_key(),
            &bytes(&[&KEY1]),
            &[KNOWN_VERSION + 1],
            &bytes(&[&KNOWN_KEY]),
            &mut member,
        );
        assert_eq!(
            status_of(&default_handler(), Ok(member)),
            TrustedVaultDownloadKeysStatus::MembershipNotFound
        );
    }

    #[test]
    fn should_handle_empty_membership() {
        let mut member = SecurityDomainMember::default();
        add_security_domain_membership(
            &sync_path(),
            make_test_key_pair().public_key(),
            &[],
            &[],
            &[],
            &mut member,
        );
        assert_eq!(
            status_of(&default_handler(), Ok(member)),
            TrustedVaultDownloadKeysStatus::MembershipEmpty
        );
    }

    #[test]
    fn should_handle_all_security_domains() {
        for security_domain in [SecurityDomainId::ChromeSync, SecurityDomainId::Passkeys] {
            let mut member = SecurityDomainMember::default();
            add_security_domain_membership(
                &get_security_domain_path(security_domain),
                make_test_key_pair().public_key(),
                &bytes(&[&KEY1]),
                &[KNOWN_VERSION + 1],
                &bytes(&[&KNOWN_KEY]),
                &mut member,
            );
            let handler = handler_with(security_domain, vec![known(&KNOWN_KEY, KNOWN_VERSION)]);
            let response = handler.process_response(&FeatureList::default(), &Ok(member));
            assert_eq!(response.status, TrustedVaultDownloadKeysStatus::Success);
            assert_eq!(response.downloaded_keys, bytes(&[&KEY1]));
            assert_eq!(response.last_key_version, KNOWN_VERSION + 1);
        }
    }

    #[test]
    fn should_handle_multiple_security_domains() {
        let mut member = SecurityDomainMember::default();
        add_security_domain_membership(
            "other_domain",
            make_test_key_pair().public_key(),
            &bytes(&[&KEY1]),
            &[KNOWN_VERSION + 1],
            &bytes(&[&[]]),
            &mut member,
        );
        // The sync membership has the correct rotation proof.
        add_security_domain_membership(
            &sync_path(),
            make_test_key_pair().public_key(),
            &bytes(&[&KEY1]),
            &[KNOWN_VERSION + 1],
            &bytes(&[&KNOWN_KEY]),
            &mut member,
        );
        let response = default_handler().process_response(&FeatureList::default(), &Ok(member));
        assert_eq!(response.status, TrustedVaultDownloadKeysStatus::Success);
        assert_eq!(response.downloaded_keys, bytes(&[&KEY1]));
        assert_eq!(response.last_key_version, KNOWN_VERSION + 1);
    }

    #[test]
    fn should_handle_same_version_with_different_key() {
        let different = [9u8, 9, 9, 9];
        let response = process_successful_response(
            &default_handler(),
            &FeatureList::default(),
            &bytes(&[&different]),
            &[KNOWN_VERSION],
            &bytes(&[&[]]),
        );
        assert_eq!(
            response.status,
            TrustedVaultDownloadKeysStatus::MembershipCorrupted
        );
        assert!(response.downloaded_keys.is_empty());
    }

    #[test]
    fn should_handle_version_regression() {
        let lower = [9u8, 9, 9, 9];
        let response = process_successful_response(
            &default_handler(),
            &FeatureList::default(),
            &bytes(&[&lower]),
            &[KNOWN_VERSION - 1],
            &bytes(&[&[]]),
        );
        assert_eq!(
            response.status,
            TrustedVaultDownloadKeysStatus::MembershipCorrupted
        );
        assert!(response.downloaded_keys.is_empty());
    }

    #[test]
    fn should_handle_rotations_to_new_keys() {
        let response = process_successful_response(
            &default_handler(),
            &FeatureList::default(),
            &bytes(&[&KEY1, &KEY2]),
            &[KNOWN_VERSION + 1, KNOWN_VERSION + 2],
            &bytes(&[&KNOWN_KEY, &KEY1]),
        );
        assert_eq!(response.status, TrustedVaultDownloadKeysStatus::Success);
        assert_eq!(response.downloaded_keys, bytes(&[&KEY1, &KEY2]));
        assert_eq!(response.last_key_version, KNOWN_VERSION + 2);
    }

    #[test]
    fn should_handle_multiple_known_keys_without_new_keys() {
        let response = process_successful_response(
            &multi_key_handler(),
            &FeatureList::default(),
            &bytes(&[&OLDER_KNOWN_KEY, &KNOWN_KEY]),
            &[KNOWN_VERSION - 1, KNOWN_VERSION],
            &bytes(&[&[], &OLDER_KNOWN_KEY]),
        );
        assert_eq!(response.status, TrustedVaultDownloadKeysStatus::NoNewKeys);
        assert_eq!(
            response.downloaded_keys,
            bytes(&[&OLDER_KNOWN_KEY, &KNOWN_KEY])
        );
        assert_eq!(response.last_key_version, KNOWN_VERSION);
    }

    #[test]
    fn should_handle_multiple_known_keys_with_rotation() {
        let response = process_successful_response(
            &multi_key_handler(),
            &FeatureList::default(),
            &bytes(&[&OLDER_KNOWN_KEY, &KNOWN_KEY, &KEY1]),
            &[KNOWN_VERSION - 1, KNOWN_VERSION, KNOWN_VERSION + 1],
            &bytes(&[&[], &OLDER_KNOWN_KEY, &KNOWN_KEY]),
        );
        assert_eq!(response.status, TrustedVaultDownloadKeysStatus::Success);
        assert_eq!(
            response.downloaded_keys,
            bytes(&[&OLDER_KNOWN_KEY, &KNOWN_KEY, &KEY1])
        );
        assert_eq!(response.last_key_version, KNOWN_VERSION + 1);
    }

    #[test]
    fn should_handle_multiple_known_keys_when_server_pruned_oldest_known_key() {
        let response = process_successful_response(
            &multi_key_handler(),
            &FeatureList::default(),
            &bytes(&[&KNOWN_KEY, &KEY1]),
            &[KNOWN_VERSION, KNOWN_VERSION + 1],
            &bytes(&[&[], &KNOWN_KEY]),
        );
        assert_eq!(response.status, TrustedVaultDownloadKeysStatus::Success);
        assert_eq!(response.downloaded_keys, bytes(&[&KNOWN_KEY, &KEY1]));
        assert_eq!(response.last_key_version, KNOWN_VERSION + 1);
    }

    #[test]
    fn should_reject_tampered_lower_version_known_key() {
        let tampered = [9u8, 9, 9, 9];
        let response = process_successful_response(
            &multi_key_handler(),
            &FeatureList::default(),
            &bytes(&[&tampered, &KNOWN_KEY]),
            &[KNOWN_VERSION - 1, KNOWN_VERSION],
            &bytes(&[&[], &[]]),
        );
        assert_eq!(
            response.status,
            TrustedVaultDownloadKeysStatus::MembershipCorrupted
        );
        assert!(response.downloaded_keys.is_empty());
    }

    #[test]
    fn should_reject_key_older_than_min_known_when_no_new_keys() {
        let injected = [9u8, 9, 9, 9];
        let response = process_successful_response(
            &default_handler(),
            &FeatureList::default(),
            &bytes(&[&injected, &KNOWN_KEY]),
            &[KNOWN_VERSION - 1, KNOWN_VERSION],
            &bytes(&[&[], &[]]),
        );
        assert_eq!(
            response.status,
            TrustedVaultDownloadKeysStatus::MembershipCorrupted
        );
        assert!(response.downloaded_keys.is_empty());
    }

    #[test]
    fn should_reject_key_older_than_min_known_on_key_rotation() {
        let injected = [9u8, 9, 9, 9];
        let response = process_successful_response(
            &default_handler(),
            &FeatureList::default(),
            &bytes(&[&injected, &KNOWN_KEY, &KEY1]),
            &[KNOWN_VERSION - 1, KNOWN_VERSION, KNOWN_VERSION + 1],
            &bytes(&[&[], &[], &KNOWN_KEY]),
        );
        assert_eq!(
            response.status,
            TrustedVaultDownloadKeysStatus::MembershipCorrupted
        );
        assert!(response.downloaded_keys.is_empty());
    }

    #[test]
    fn should_reject_non_contiguous_versions_within_known_range() {
        let key3 = [1u8, 2, 3, 2];
        let handler = handler_with(
            SecurityDomainId::ChromeSync,
            vec![
                known(&key3, KNOWN_VERSION - 2),
                known(&OLDER_KNOWN_KEY, KNOWN_VERSION - 1),
                known(&KNOWN_KEY, KNOWN_VERSION),
            ],
        );
        let response = process_successful_response(
            &handler,
            &FeatureList::default(),
            &bytes(&[&key3, &KNOWN_KEY]),
            &[KNOWN_VERSION - 2, KNOWN_VERSION],
            &bytes(&[&[], &[]]),
        );
        assert_eq!(
            response.status,
            TrustedVaultDownloadKeysStatus::MembershipCorrupted
        );
        assert!(response.downloaded_keys.is_empty());
    }

    #[test]
    fn should_use_legacy_behavior_when_validation_feature_disabled() {
        let mut features = FeatureList::default();
        features.set_enabled(&TRUSTED_VAULT_VALIDATE_DOWNLOADED_KEY_CHAIN, false);
        let unverified = [9u8, 9, 9, 9];

        let older_than_min = process_successful_response(
            &default_handler(),
            &features,
            &bytes(&[&unverified, &KNOWN_KEY]),
            &[KNOWN_VERSION - 1, KNOWN_VERSION],
            &bytes(&[&[], &[]]),
        );
        assert_eq!(
            older_than_min.status,
            TrustedVaultDownloadKeysStatus::NoNewKeys
        );
        assert_eq!(
            older_than_min.downloaded_keys,
            bytes(&[&unverified, &KNOWN_KEY])
        );
        assert_eq!(older_than_min.last_key_version, KNOWN_VERSION);

        let tampered_lower = process_successful_response(
            &multi_key_handler(),
            &features,
            &bytes(&[&unverified, &KNOWN_KEY]),
            &[KNOWN_VERSION - 1, KNOWN_VERSION],
            &bytes(&[&[], &[]]),
        );
        assert_eq!(
            tampered_lower.status,
            TrustedVaultDownloadKeysStatus::NoNewKeys
        );
        assert_eq!(
            tampered_lower.downloaded_keys,
            bytes(&[&unverified, &KNOWN_KEY])
        );
        assert_eq!(tampered_lower.last_key_version, KNOWN_VERSION);
    }
}
