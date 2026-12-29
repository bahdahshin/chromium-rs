// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/trusted_vault_connection.h` and `.cc`.
//!
//! The interface of the connection to the security domain service, with its
//! result types and the callback types. The implementation (the HTTP requests)
//! is not in this file.
//!
//! Differences from the C++:
//! - `CoreAccountInfo` is in a header that no crate has. The trait takes it as
//!   the associated type [`TrustedVaultConnection::AccountInfo`].
//! - The UMA enums of `trusted_vault_histograms.h` are not in a crate either,
//!   and this file does not use them.
//! - `base::OnceCallback` is `Box<dyn FnOnce>`, and `base::RepeatingClosure` is
//!   `Box<dyn FnMut()>`.
//! - `std::string` fields that hold wrapped keys or public keys are
//!   `Vec<u8>`, because they carry binary data.
//! - `TrustedVaultConnection::Request` is the trait [`Request`].
//! - `std::unique_ptr<T>` is `Box<T>`.

use std::collections::BTreeSet;

use chromium_base::time::Time;
use chromium_proto::components::trusted_vault::proto::vault::SecurityDomainMember_MemberType;
use components_trusted_vault_s1::product_key_and_version::ProductKeyAndVersion;
use components_trusted_vault_s1::trusted_vault_key_and_version::TrustedVaultKeyAndVersion;
use components_trusted_vault_s1::trusted_vault_server_constants::SecurityDomainId;

use crate::securebox::{SecureBoxCrypto, SecureBoxPublicKey};

/// `TrustedVaultRegistrationStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustedVaultRegistrationStatus {
    RegistrationNotAttempted,
    RegistrationCancelled,
    Success,
    AlreadyRegistered,
    LocalDataObsolete,
    TransientAccessTokenFetchError,
    PersistentAccessTokenFetchError,
    PrimaryAccountChangeAccessTokenFetchError,
    NetworkError,
    SecurityDomainCreationNotAllowed,
    OtherError,
}

/// `TrustedVaultDownloadKeysStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustedVaultDownloadKeysStatus {
    Success,
    MemberNotFound,
    MembershipNotFound,
    MembershipCorrupted,
    MembershipEmpty,
    NoNewKeys,
    KeyProofsVerificationFailed,
    AccessTokenFetchingFailure,
    NetworkError,
    OtherError,
}

/// `TrustedVaultDownloadPasswordPublicKeyStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustedVaultDownloadPasswordPublicKeyStatus {
    Success,
    NoPublicKey,
    TransientAccessTokenFetchError,
    PersistentAccessTokenFetchError,
    PrimaryAccountChangeAccessTokenFetchError,
    NetworkError,
    OtherError,
}

/// `TrustedVaultDownloadProductKeysStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustedVaultDownloadProductKeysStatus {
    Success,
    KeyUnwrapFailed,
    TransientAccessTokenFetchError,
    PersistentAccessTokenFetchError,
    PrimaryAccountChangeAccessTokenFetchError,
    NetworkError,
    OtherError,
}

/// `TrustedVaultUploadProductKeyStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustedVaultUploadProductKeyStatus {
    Success,
    PreconditionFailed,
    TransientAccessTokenFetchError,
    PersistentAccessTokenFetchError,
    PrimaryAccountChangeAccessTokenFetchError,
    NetworkError,
    OtherError,
}

/// `TrustedVaultKeyRotationStatus`. The values are recorded in UMA, so they
/// must not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TrustedVaultKeyRotationStatus {
    Success = 0,
    LocalDataObsolete = 1,
    MembershipMismatch = 2,
    EmptySecurityDomain = 3,
    TransientAccessTokenFetchError = 4,
    PersistentAccessTokenFetchError = 5,
    PrimaryAccountChangeAccessTokenFetchError = 6,
    NetworkError = 7,
    KeyProofsVerificationFailed = 8,
    OtherError = 9,
}

impl TrustedVaultKeyRotationStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::OtherError;
}

/// `TrustedVaultRecoverabilityStatus`. The values are recorded in UMA, so they
/// must not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TrustedVaultRecoverabilityStatus {
    NotDegraded = 0,
    Degraded = 1,
    Error = 2,
}

impl TrustedVaultRecoverabilityStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Error;
}

/// `TrustedVaultEnrollmentStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustedVaultEnrollmentStatus {
    NotEnrolled,
    Enrolled,
    Error,
}

/// `SecurityDomainState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SecurityDomainState {
    pub enrollment_status: TrustedVaultEnrollmentStatus,
    pub recoverability_status: TrustedVaultRecoverabilityStatus,
}

impl Default for SecurityDomainState {
    fn default() -> Self {
        Self {
            enrollment_status: TrustedVaultEnrollmentStatus::Error,
            recoverability_status: TrustedVaultRecoverabilityStatus::Error,
        }
    }
}

/// `UsableRecoveryPinMetadata`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UsableRecoveryPinMetadata {
    pub wrapped_pin: Vec<u8>,
    pub expiry: Time,
}

impl UsableRecoveryPinMetadata {
    /// The constructor `UsableRecoveryPinMetadata(std::string wrapped_pin,
    /// base::Time expiry)`.
    pub fn new(wrapped_pin: Vec<u8>, expiry: Time) -> Self {
        Self {
            wrapped_pin,
            expiry,
        }
    }
}

/// `GpmPinMetadata`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GpmPinMetadata {
    pub public_key: Option<Vec<u8>>,
    pub usable_pin_metadata: Option<UsableRecoveryPinMetadata>,
}

impl GpmPinMetadata {
    /// The constructor `GpmPinMetadata(std::optional<std::string> public_key,
    /// std::optional<UsableRecoveryPinMetadata> pin_metadata)`.
    pub fn new(
        public_key: Option<Vec<u8>>,
        pin_metadata: Option<UsableRecoveryPinMetadata>,
    ) -> Self {
        Self {
            public_key,
            usable_pin_metadata: pin_metadata,
        }
    }
}

/// `MemberKeys`: a wrapped key of a member, with its version and proof.
#[derive(Debug, PartialEq, Eq)]
pub struct MemberKeys {
    pub version: i32,
    pub wrapped_key: Vec<u8>,
    pub proof: Vec<u8>,
}

impl MemberKeys {
    /// `MemberKeys(int version, std::vector<uint8_t> wrapped_key,
    /// std::vector<uint8_t> proof)`.
    pub fn new(version: i32, wrapped_key: Vec<u8>, proof: Vec<u8>) -> Self {
        Self {
            version,
            wrapped_key,
            proof,
        }
    }
}

/// `VaultMember`: a member of a security domain, with its public key and the
/// keys wrapped for it.
pub struct VaultMember<C: SecureBoxCrypto> {
    pub public_key: Option<Box<SecureBoxPublicKey<C>>>,
    pub member_keys: Vec<MemberKeys>,
}

impl<C: SecureBoxCrypto> VaultMember<C> {
    /// The constructor `VaultMember(std::unique_ptr<SecureBoxPublicKey>,
    /// std::vector<MemberKeys>)`. The member keys are sorted by version. The
    /// sort is stable, so keys with the same version keep their order (the
    /// C++ `std::ranges::sort` does not promise that).
    pub fn new(
        public_key: Option<Box<SecureBoxPublicKey<C>>>,
        mut member_keys: Vec<MemberKeys>,
    ) -> Self {
        member_keys.sort_by_key(|member_key| member_key.version);
        Self {
            public_key,
            member_keys,
        }
    }
}

/// `DownloadAuthenticationFactorsRegistrationStateResult::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AuthenticationFactorsRegistrationState {
    Error = 0,
    Empty = 1,
    Recoverable = 2,
    Irrecoverable = 3,
}

impl AuthenticationFactorsRegistrationState {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Irrecoverable;
}

/// `DownloadAuthenticationFactorsRegistrationStateResult`.
pub struct DownloadAuthenticationFactorsRegistrationStateResult<C: SecureBoxCrypto> {
    pub state: AuthenticationFactorsRegistrationState,
    pub key_version: Option<i32>,
    pub lskf_expiries: Vec<Time>,
    pub gpm_pin_metadata: Option<GpmPinMetadata>,
    pub icloud_keys: Vec<VaultMember<C>>,
}

impl<C: SecureBoxCrypto> Default for DownloadAuthenticationFactorsRegistrationStateResult<C> {
    fn default() -> Self {
        Self {
            state: AuthenticationFactorsRegistrationState::Error,
            key_version: None,
            lskf_expiries: Vec::new(),
            gpm_pin_metadata: None,
            icloud_keys: Vec::new(),
        }
    }
}

/// `LocalPhysicalDevice` (a `base::StrongAlias<monostate>`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LocalPhysicalDevice;

/// `LockScreenKnowledgeFactor` (a `base::StrongAlias<monostate>`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LockScreenKnowledgeFactor;

/// `GaiaPassword` (a `base::StrongAlias<monostate>`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GaiaPassword;

/// `ICloudKeychain` (a `base::StrongAlias<monostate>`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ICloudKeychain;

/// `UnspecifiedAuthenticationFactorType` (a `base::StrongAlias<int>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnspecifiedAuthenticationFactorType(pub i32);

/// `AuthenticationFactorTypeAndRegistrationParams`: the `std::variant` of the
/// factor types, each with its parameters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuthenticationFactorTypeAndRegistrationParams {
    LocalPhysicalDevice(LocalPhysicalDevice),
    LockScreenKnowledgeFactor(LockScreenKnowledgeFactor),
    UnspecifiedAuthenticationFactorType(UnspecifiedAuthenticationFactorType),
    GpmPinMetadata(GpmPinMetadata),
    ICloudKeychain(ICloudKeychain),
    GaiaPassword(GaiaPassword),
}

/// `MemberKeysSource`: either the keys of the domain, or the member keys of
/// a member.
pub enum MemberKeysSource {
    TrustedVaultKeys(Vec<TrustedVaultKeyAndVersion>),
    MemberKeys(MemberKeys),
}

/// `TrustedVaultConnection::RegisterAuthenticationFactorCallback`.
pub type RegisterAuthenticationFactorCallback =
    Box<dyn FnOnce(TrustedVaultRegistrationStatus, /*key_version=*/ i32)>;
/// `TrustedVaultConnection::DownloadNewKeysCallback`.
pub type DownloadNewKeysCallback = Box<
    dyn FnOnce(
        TrustedVaultDownloadKeysStatus,
        &[Vec<u8>], /*keys*/
        /*last_key_version=*/ i32,
    ),
>;
/// `TrustedVaultConnection::DownloadSecurityDomainStateCallback`.
pub type DownloadSecurityDomainStateCallback = Box<dyn FnOnce(SecurityDomainState)>;
/// `TrustedVaultConnection::DownloadAuthenticationFactorsRegistrationStateCallback`.
pub type DownloadAuthenticationFactorsRegistrationStateCallback<C> =
    Box<dyn FnOnce(DownloadAuthenticationFactorsRegistrationStateResult<C>)>;
/// `TrustedVaultConnection::DownloadGaiaPasswordPublicKeyCallback`.
pub type DownloadGaiaPasswordPublicKeyCallback =
    Box<dyn FnOnce(TrustedVaultDownloadPasswordPublicKeyStatus, &[u8])>;
/// `TrustedVaultConnection::RotateSharedKeyCallback`.
pub type RotateSharedKeyCallback =
    Box<dyn FnOnce(TrustedVaultKeyRotationStatus, /*new_key_version=*/ i32)>;
/// `TrustedVaultConnection::DownloadProductKeysCallback`.
pub type DownloadProductKeysCallback =
    Box<dyn FnOnce(TrustedVaultDownloadProductKeysStatus, Vec<ProductKeyAndVersion>)>;
/// `TrustedVaultConnection::UploadProductKeyCallback`.
pub type UploadProductKeyCallback =
    Box<dyn FnOnce(TrustedVaultUploadProductKeyStatus, Option<ProductKeyAndVersion>)>;

/// `TrustedVaultConnection::Request`: an operation in progress. Dropping it
/// cancels the operation.
pub trait Request {}

/// `TrustedVaultConnection`: the connection to the security domain service.
///
/// Every method that starts an operation returns a [`Request`] that keeps it
/// alive. The C++ methods are `[[nodiscard]]` and so are these.
pub trait TrustedVaultConnection<C: SecureBoxCrypto> {
    /// `CoreAccountInfo`, which the caller chooses.
    type AccountInfo;

    /// `RegisterAuthenticationFactor`.
    #[must_use]
    fn register_authentication_factor(
        &mut self,
        account_info: &Self::AccountInfo,
        security_domain: SecurityDomainId,
        member_keys_source: &MemberKeysSource,
        authentication_factor_public_key: &SecureBoxPublicKey<C>,
        authentication_factor_type_and_registration_params: AuthenticationFactorTypeAndRegistrationParams,
        callback: RegisterAuthenticationFactorCallback,
    ) -> Box<dyn Request>;

    /// `RegisterLocalDeviceWithoutKeys`.
    #[must_use]
    fn register_local_device_without_keys(
        &mut self,
        account_info: &Self::AccountInfo,
        security_domain: SecurityDomainId,
        device_public_key: &SecureBoxPublicKey<C>,
        callback: RegisterAuthenticationFactorCallback,
    ) -> Box<dyn Request>;

    /// `ReregisterLocalDevice`.
    #[must_use]
    fn reregister_local_device(
        &mut self,
        account_info: &Self::AccountInfo,
        security_domain: SecurityDomainId,
        trusted_vault_keys: &[TrustedVaultKeyAndVersion],
        device_public_key: &SecureBoxPublicKey<C>,
        callback: RegisterAuthenticationFactorCallback,
    ) -> Box<dyn Request>;

    /// `DownloadNewKeys`. Takes the device key pair, which the request owns.
    #[must_use]
    fn download_new_keys(
        &mut self,
        account_info: &Self::AccountInfo,
        security_domain: SecurityDomainId,
        known_trusted_vault_keys: &[TrustedVaultKeyAndVersion],
        device_key_pair: Box<crate::securebox::SecureBoxKeyPair<C>>,
        callback: DownloadNewKeysCallback,
    ) -> Box<dyn Request>;

    /// `DownloadSecurityDomainState`.
    #[must_use]
    fn download_security_domain_state(
        &mut self,
        account_info: &Self::AccountInfo,
        security_domain: SecurityDomainId,
        callback: DownloadSecurityDomainStateCallback,
    ) -> Box<dyn Request>;

    /// `DownloadGaiaPasswordPublicKey`.
    #[must_use]
    fn download_gaia_password_public_key(
        &mut self,
        account_info: &Self::AccountInfo,
        callback: DownloadGaiaPasswordPublicKeyCallback,
    ) -> Box<dyn Request>;

    /// `RotateSharedKey`.
    #[must_use]
    fn rotate_shared_key(
        &mut self,
        account_info: &Self::AccountInfo,
        security_domain: SecurityDomainId,
        last_trusted_vault_key_and_version: &TrustedVaultKeyAndVersion,
        new_trusted_vault_key: &[u8],
        callback: RotateSharedKeyCallback,
    ) -> Box<dyn Request>;

    /// `DownloadAuthenticationFactorsRegistrationState`, without a filter. The
    /// `keep_alive_callback` runs while the request is in progress.
    #[must_use]
    fn download_authentication_factors_registration_state(
        &mut self,
        account_info: &Self::AccountInfo,
        security_domain: SecurityDomainId,
        callback: DownloadAuthenticationFactorsRegistrationStateCallback<C>,
        keep_alive_callback: Box<dyn FnMut()>,
    ) -> Box<dyn Request>;

    /// `DownloadAuthenticationFactorsRegistrationState`, with a filter of the
    /// member types to download.
    #[must_use]
    fn download_authentication_factors_registration_state_filtered(
        &mut self,
        account_info: &Self::AccountInfo,
        security_domain: SecurityDomainId,
        recovery_factor_filter: BTreeSet<SecurityDomainMember_MemberType>,
        force_strong_read: bool,
        callback: DownloadAuthenticationFactorsRegistrationStateCallback<C>,
        keep_alive_callback: Box<dyn FnMut()>,
    ) -> Box<dyn Request>;

    /// `DownloadProductKeys`.
    #[must_use]
    fn download_product_keys(
        &mut self,
        account_info: &Self::AccountInfo,
        product_name: &str,
        domain_keys: &[TrustedVaultKeyAndVersion],
        callback: DownloadProductKeysCallback,
    ) -> Box<dyn Request>;

    /// `UploadProductKey`.
    #[must_use]
    fn upload_product_key(
        &mut self,
        account_info: &Self::AccountInfo,
        product_name: &str,
        wrapping_domain_key: &TrustedVaultKeyAndVersion,
        product_key: &[u8],
        callback: UploadProductKeyCallback,
    ) -> Box<dyn Request>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::FakeCrypto;

    #[test]
    fn vault_member_sorts_member_keys_by_version() {
        let member_keys = vec![
            MemberKeys::new(102, vec![3], vec![30]),
            MemberKeys::new(100, vec![1], vec![10]),
            MemberKeys::new(101, vec![2], vec![20]),
        ];

        let member = VaultMember::<FakeCrypto>::new(None, member_keys);

        let versions: Vec<(i32, Vec<u8>, Vec<u8>)> = member
            .member_keys
            .into_iter()
            .map(|keys| (keys.version, keys.wrapped_key, keys.proof))
            .collect();
        assert_eq!(
            versions,
            vec![
                (100, vec![1], vec![10]),
                (101, vec![2], vec![20]),
                (102, vec![3], vec![30]),
            ]
        );
    }
}
