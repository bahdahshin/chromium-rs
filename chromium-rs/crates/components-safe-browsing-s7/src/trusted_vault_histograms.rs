// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/trusted_vault_histograms.{h,cc}`.
//!
//! The C++ calls `base::UmaHistogram*` directly. Here each function records its
//! samples to the [`histograms`](crate::histograms) of the current thread. Enums
//! are recorded as their numeric value, booleans as 0 or 1.

use crate::histograms::histograms;
use components_metrics_s4::local_recovery_factor::LocalRecoveryFactorType;
use components_trusted_vault_s1::trusted_vault_server_constants::SecurityDomainId;
use components_trusted_vault_s2::trusted_vault_connection::TrustedVaultKeyRotationStatus;

// These values are persisted to logs. Entries should not be renumbered and
// numeric values should never be reused.

/// `TrustedVaultHintDegradedRecoverabilityChangedReasonForUMA`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum TrustedVaultHintDegradedRecoverabilityChangedReasonForUma {
    RecoveryMethodAdded = 0,
    PersistentAuthErrorResolved = 1,
    Enrolled = 2,
}

impl TrustedVaultHintDegradedRecoverabilityChangedReasonForUma {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Enrolled;
}

/// `TrustedVaultRecoveryFactorRegistrationStateForUMA`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum TrustedVaultRecoveryFactorRegistrationStateForUma {
    /// Used only on iOS.
    AlreadyRegisteredV0 = 0,
    LocalKeysAreStale = 1,
    ThrottledClientSide = 2,
    AttemptingRegistrationWithNewKeyPair = 3,
    AttemptingRegistrationWithExistingKeyPair = 4,
    /// Deprecated, replaced with more detailed
    /// `TrustedVaultRecoveryFactorRegistrationOutcomeForUMA`.
    DeprecatedAttemptingRegistrationWithPersistentAuthError = 5,
    AlreadyRegisteredV1 = 6,
    RegistrationWithConstantKeyNotSupported = 7,
}

impl TrustedVaultRecoveryFactorRegistrationStateForUma {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::RegistrationWithConstantKeyNotSupported;
}

/// `TrustedVaultRecoveryFactorRegistrationOutcomeForUMA`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum TrustedVaultRecoveryFactorRegistrationOutcomeForUma {
    Success = 0,
    AlreadyRegistered = 1,
    LocalDataObsolete = 2,
    TransientAccessTokenFetchError = 3,
    PersistentAccessTokenFetchError = 4,
    PrimaryAccountChangeAccessTokenFetchError = 5,
    NetworkError = 6,
    OtherError = 7,
    SecurityDomainCreationNotAllowed = 8,
}

impl TrustedVaultRecoveryFactorRegistrationOutcomeForUma {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::SecurityDomainCreationNotAllowed;
}

/// `TrustedVaultURLFetchReasonForUMA`. Used to provide UMA metric breakdowns.
/// Not persisted, so the values are not fixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TrustedVaultUrlFetchReasonForUma {
    Unspecified,
    RegisterDevice,
    RegisterLockScreenKnowledgeFactor,
    RegisterUnspecifiedAuthenticationFactor,
    DownloadKeys,
    /// Used only on iOS.
    DownloadIsRecoverabilityDegraded,
    DownloadSecurityDomainState,
    DownloadAuthenticationFactorsRegistrationState,
    RegisterGpmPin,
    RegisterICloudKeychain,
    RegisterGaiaPassword,
    DownloadGaiaPasswordPublicKey,
    DownloadRecoveryFactorsForKeyRotation,
    RotateSharedKey,
    ReregisterDevice,
    ListProductKeys,
    StoreProductKey,
}

/// `RecoveryKeyStoreURLFetchReasonForUMA`. Used to provide UMA metric breakdowns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RecoveryKeyStoreUrlFetchReasonForUma {
    UpdateRecoveryKeyStore,
    ListRecoveryKeyStores,
}

/// `RecoveryKeyStoreCertificatesFetchStatusForUMA`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum RecoveryKeyStoreCertificatesFetchStatusForUma {
    Success = 0,
    NetworkError = 1,
    ParseError = 2,
}

impl RecoveryKeyStoreCertificatesFetchStatusForUma {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ParseError;
}

/// `TrustedVaultDownloadKeysStatusForUMA`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum TrustedVaultDownloadKeysStatusForUma {
    Success = 0,
    /// Deprecated in favor of the more fine-grained buckets.
    DeprecatedMembershipNotFoundOrCorrupted = 1,
    NoNewKeys = 2,
    KeyProofsVerificationFailed = 3,
    AccessTokenFetchingFailure = 4,
    OtherError = 5,
    MemberNotFound = 6,
    MembershipNotFound = 7,
    MembershipCorrupted = 8,
    MembershipEmpty = 9,
    NoPrimaryAccount = 10,
    DeviceNotRegistered = 11,
    ThrottledClientSide = 12,
    CorruptedLocalDeviceRegistration = 13,
    Aborted = 14,
    NetworkError = 15,
    KeyProofVerificationNotSupported = 16,
}

impl TrustedVaultDownloadKeysStatusForUma {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::KeyProofVerificationNotSupported;
}

/// `TrustedVaultRecoverKeysOutcomeForUMA`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum TrustedVaultRecoverKeysOutcomeForUma {
    Success = 0,
    NoNewKeys = 1,
    Failure = 2,
    NoPrimaryAccount = 3,
    Aborted = 4,
}

impl TrustedVaultRecoverKeysOutcomeForUma {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::Aborted;
}

/// `TrustedVaultFileReadStatusForUMA`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum TrustedVaultFileReadStatusForUma {
    Success = 0,
    NotFound = 1,
    FileReadFailed = 2,
    Md5DigestMismatch = 3,
    FileProtoDeserializationFailed = 4,
    DataProtoDeserializationFailed = 5,
    Sha256DigestMismatch = 6,
    UnsupportedVersion = 7,
    DecryptionFailed = 8,
}

impl TrustedVaultFileReadStatusForUma {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DecryptionFailed;
}

/// `TrustedVaultFileWriteStatusForUMA`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum TrustedVaultFileWriteStatusForUma {
    Success = 0,
    EncryptionFailed = 1,
    FileWriteFailed = 2,
}

impl TrustedVaultFileWriteStatusForUma {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::FileWriteFailed;
}

/// `TrustedVaultLocalDomainsMigrationStatusForUMA`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum TrustedVaultLocalDomainsMigrationStatusForUma {
    Migrated = 0,
    NoLegacyFile = 1,
    LegacyFileEmpty = 2,
    LegacyFileReadFailed = 3,
    NewFileWriteFailed = 4,
}

impl TrustedVaultLocalDomainsMigrationStatusForUma {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NewFileWriteFailed;
}

/// `TrustedVaultRecoveryFlowEndpoint`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum TrustedVaultRecoveryFlowEndpoint {
    Desktop = 0,
    DesktopEmbedded = 1,
}

impl TrustedVaultRecoveryFlowEndpoint {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DesktopEmbedded;
}

/// `TrustedVaultStoreKeysStatusForUMA`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum TrustedVaultStoreKeysStatusForUma {
    NoPriorNonConstantKeys = 0,
    KeysUnchanged = 1,
    OverlappingKeys = 2,
    DisjointKeys = 3,
}

impl TrustedVaultStoreKeysStatusForUma {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DisjointKeys;
}

/// `TrustedVaultCanEnrollOutcomeForUMA`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum TrustedVaultCanEnrollOutcomeForUma {
    Eligible = 0,
    UnsupportedSecurityDomain = 1,
    NoPrimaryAccount = 2,
    PersistentAuthError = 3,
    AlreadyEnrolled = 4,
    NoLocalKeys = 5,
    NoEligibleGaiaPassword = 6,
    GaiaPasswordFetchFailed = 7,
}

impl TrustedVaultCanEnrollOutcomeForUma {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::GaiaPasswordFetchFailed;
}

/// `TrustedVaultEnrollOutcomeForUMA`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum TrustedVaultEnrollOutcomeForUma {
    Success = 0,
    SuccessAfterRetry = 1,
    UnsupportedSecurityDomain = 2,
    NoPrimaryAccount = 3,
    PersistentAuthError = 4,
    AlreadyEnrolled = 5,
    NoLocalKeys = 6,
    AlreadyInProgress = 7,
    NoEligibleGaiaPassword = 8,
    GaiaPasswordFetchFailed = 9,
    LocalDataObsolete = 10,
    GaiaPasswordRegistrationFailed = 11,
    KeyRotationFailed = 12,
}

impl TrustedVaultEnrollOutcomeForUma {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::KeyRotationFailed;
}

/// `SecurityDomainIdOrInvalidForUma`. Defined in the `.cc` file only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum SecurityDomainIdOrInvalidForUma {
    Invalid = 0,
    ChromeSync = 1,
    Passkeys = 2,
}

/// Whether the call that records is for an off-the-record profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IsOffTheRecord {
    No,
    Yes,
}

/// `GetTrustedVaultURLFetchReasonSuffix`. The empty string is for
/// [`TrustedVaultUrlFetchReasonForUma::Unspecified`].
fn get_trusted_vault_url_fetch_reason_suffix(
    reason: TrustedVaultUrlFetchReasonForUma,
) -> &'static str {
    match reason {
        TrustedVaultUrlFetchReasonForUma::Unspecified => "",
        TrustedVaultUrlFetchReasonForUma::RegisterDevice => "RegisterDevice",
        TrustedVaultUrlFetchReasonForUma::RegisterLockScreenKnowledgeFactor => {
            "RegisterLockScreenKnowledgeFactor"
        }
        TrustedVaultUrlFetchReasonForUma::RegisterGpmPin => "RegisterGooglePasswordManagerPIN",
        TrustedVaultUrlFetchReasonForUma::RegisterUnspecifiedAuthenticationFactor => {
            "RegisterUnspecifiedAuthenticationFactor"
        }
        TrustedVaultUrlFetchReasonForUma::DownloadKeys => "DownloadKeys",
        TrustedVaultUrlFetchReasonForUma::DownloadIsRecoverabilityDegraded => {
            "DownloadIsRecoverabilityDegraded"
        }
        TrustedVaultUrlFetchReasonForUma::DownloadSecurityDomainState => {
            "DownloadSecurityDomainState"
        }
        TrustedVaultUrlFetchReasonForUma::DownloadAuthenticationFactorsRegistrationState => {
            "DownloadAuthenticationFactorsRegistrationState"
        }
        TrustedVaultUrlFetchReasonForUma::RegisterICloudKeychain => "RegisterICloudKeychain",
        TrustedVaultUrlFetchReasonForUma::RegisterGaiaPassword => "RegisterGaiaPassword",
        TrustedVaultUrlFetchReasonForUma::DownloadGaiaPasswordPublicKey => {
            "DownloadGaiaPasswordPublicKey"
        }
        TrustedVaultUrlFetchReasonForUma::DownloadRecoveryFactorsForKeyRotation => {
            "DownloadRecoveryFactorsForKeyRotation"
        }
        TrustedVaultUrlFetchReasonForUma::RotateSharedKey => "RotateSharedKey",
        TrustedVaultUrlFetchReasonForUma::ReregisterDevice => "ReregisterDevice",
        TrustedVaultUrlFetchReasonForUma::ListProductKeys => "ListProductKeys",
        TrustedVaultUrlFetchReasonForUma::StoreProductKey => "StoreProductKey",
    }
}

/// `GetRecoveryKeyStoreURLFetchReasonSuffix`.
fn get_recovery_key_store_url_fetch_reason_suffix(
    reason: RecoveryKeyStoreUrlFetchReasonForUma,
) -> &'static str {
    match reason {
        RecoveryKeyStoreUrlFetchReasonForUma::UpdateRecoveryKeyStore => "UpdateRecoveryKeyStore",
        RecoveryKeyStoreUrlFetchReasonForUma::ListRecoveryKeyStores => "ListRecoveryKeyStores",
    }
}

/// `GetSecurityDomainIdOrInvalidForUma`.
fn get_security_domain_id_or_invalid_for_uma(
    security_domain: Option<SecurityDomainId>,
) -> SecurityDomainIdOrInvalidForUma {
    match security_domain {
        None => SecurityDomainIdOrInvalidForUma::Invalid,
        Some(SecurityDomainId::ChromeSync) => SecurityDomainIdOrInvalidForUma::ChromeSync,
        Some(SecurityDomainId::Passkeys) => SecurityDomainIdOrInvalidForUma::Passkeys,
    }
}

/// `RecordTrustedVaultHintDegradedRecoverabilityChangedReason`.
pub fn record_trusted_vault_hint_degraded_recoverability_changed_reason(
    security_domain_id: SecurityDomainId,
    hint_degraded_recoverability_changed_reason: TrustedVaultHintDegradedRecoverabilityChangedReasonForUma,
) {
    histograms().record(
        &format!(
            "TrustedVault.TrustedVaultHintDegradedRecoverabilityChangedReason.{}",
            get_security_domain_name_for_uma(security_domain_id)
        ),
        hint_degraded_recoverability_changed_reason as i64,
    );
}

/// `RecordTrustedVaultRecoveryFactorRegistrationState`.
pub fn record_trusted_vault_recovery_factor_registration_state(
    local_recovery_factor_type: LocalRecoveryFactorType,
    security_domain_id: SecurityDomainId,
    registration_state: TrustedVaultRecoveryFactorRegistrationStateForUma,
) {
    histograms().record(
        &format!(
            "TrustedVault.RecoveryFactorRegistrationState.{}.{}",
            get_local_recovery_factor_name_for_uma(local_recovery_factor_type),
            get_security_domain_name_for_uma(security_domain_id)
        ),
        registration_state as i64,
    );
}

/// `RecordTrustedVaultRecoveryFactorRegistrationOutcome`.
pub fn record_trusted_vault_recovery_factor_registration_outcome(
    local_recovery_factor_type: LocalRecoveryFactorType,
    security_domain_id: SecurityDomainId,
    registration_outcome: TrustedVaultRecoveryFactorRegistrationOutcomeForUma,
) {
    histograms().record(
        &format!(
            "TrustedVault.RecoveryFactorRegistrationOutcome.{}.{}",
            get_local_recovery_factor_name_for_uma(local_recovery_factor_type),
            get_security_domain_name_for_uma(security_domain_id)
        ),
        registration_outcome as i64,
    );
}

/// `RecordTrustedVaultURLFetchResponse`. Records url fetch response status
/// (combined http and net error code) for requests to security domain service.
///
/// # Panics
///
/// Panics when `net_error` is positive or `http_response_code` is negative
/// (`CHECK_LE` and `CHECK_GE`).
pub fn record_trusted_vault_url_fetch_response(
    security_domain_id: Option<SecurityDomainId>,
    reason: TrustedVaultUrlFetchReasonForUma,
    http_response_code: i32,
    net_error: i32,
) {
    assert!(net_error <= 0, "CHECK_LE(net_error, 0)");
    assert!(http_response_code >= 0, "CHECK_GE(http_response_code, 0)");

    let value = i64::from(if http_response_code == 0 {
        net_error
    } else {
        http_response_code
    });
    let reason_suffix = get_trusted_vault_url_fetch_reason_suffix(reason);
    let security_domain_name =
        security_domain_id.map_or("NoSecurityDomain", get_security_domain_name_for_uma);

    let histograms = histograms();
    let base = "TrustedVault.SecurityDomainServiceURLFetchResponse";
    histograms.record(base, value);
    histograms.record(&format!("{base}.{security_domain_name}"), value);

    if !reason_suffix.is_empty() {
        histograms.record(&format!("{base}.{reason_suffix}"), value);
        histograms.record(
            &format!("{base}.{reason_suffix}.{security_domain_name}"),
            value,
        );
    }
}

/// `RecordRecoveryKeyStoreURLFetchResponse`. Records url fetch response status
/// (combined http and net error code) for requests to vault service.
///
/// # Panics
///
/// Panics when `net_error` is positive or `http_response_code` is negative
/// (`CHECK_LE` and `CHECK_GE`).
pub fn record_recovery_key_store_url_fetch_response(
    reason: RecoveryKeyStoreUrlFetchReasonForUma,
    http_response_code: i32,
    net_error: i32,
) {
    assert!(net_error <= 0, "CHECK_LE(net_error, 0)");
    assert!(http_response_code >= 0, "CHECK_GE(http_response_code, 0)");

    let value = i64::from(if http_response_code == 0 {
        net_error
    } else {
        http_response_code
    });
    let reason_suffix = get_recovery_key_store_url_fetch_reason_suffix(reason);

    let histograms = histograms();
    let base = "TrustedVault.RecoveryKeyStoreURLFetchResponse";
    histograms.record(base, value);
    histograms.record(&format!("{base}.{reason_suffix}"), value);
}

/// `RecordRecoveryKeyStoreFetchCertificatesStatus`.
pub fn record_recovery_key_store_fetch_certificates_status(
    status: RecoveryKeyStoreCertificatesFetchStatusForUma,
) {
    histograms().record(
        "TrustedVault.RecoveryKeyStoreCertificatesFetchStatus",
        status as i64,
    );
}

/// `RecordTrustedVaultDownloadKeysStatus`. Records the outcome of trying to
/// download keys from the server.
pub fn record_trusted_vault_download_keys_status(
    local_recovery_factor_type: LocalRecoveryFactorType,
    security_domain_id: SecurityDomainId,
    status: TrustedVaultDownloadKeysStatusForUma,
) {
    histograms().record(
        &format!(
            "TrustedVault.DownloadKeysStatus.{}.{}",
            get_local_recovery_factor_name_for_uma(local_recovery_factor_type),
            get_security_domain_name_for_uma(security_domain_id)
        ),
        status as i64,
    );
}

/// The overload of `RecordTrustedVaultDownloadKeysStatus` without a factor type
/// and a security domain. It records for the physical device factor and the
/// ChromeSync domain. The header marks it for deletion.
pub fn record_trusted_vault_download_keys_status_default(
    status: TrustedVaultDownloadKeysStatusForUma,
) {
    record_trusted_vault_download_keys_status(
        LocalRecoveryFactorType::PhysicalDevice,
        SecurityDomainId::ChromeSync,
        status,
    );
}

/// `RecordTrustedVaultKeyRotationStatus`. Records the outcome of rotating the
/// shared key for `security_domain_id`.
pub fn record_trusted_vault_key_rotation_status(
    security_domain_id: SecurityDomainId,
    status: TrustedVaultKeyRotationStatus,
) {
    histograms().record(
        &format!(
            "TrustedVault.KeyRotationStatus.{}",
            get_security_domain_name_for_uma(security_domain_id)
        ),
        status as i64,
    );
}

/// `RecordTrustedVaultCanEnrollOutcome`. Records the outcome of checking
/// non-interactive enrollment eligibility for `security_domain_id`.
pub fn record_trusted_vault_can_enroll_outcome(
    security_domain_id: SecurityDomainId,
    outcome: TrustedVaultCanEnrollOutcomeForUma,
) {
    histograms().record(
        &format!(
            "TrustedVault.CanEnrollOutcome.{}",
            get_security_domain_name_for_uma(security_domain_id)
        ),
        outcome as i64,
    );
}

/// `RecordTrustedVaultEnrollOutcome`. Records the outcome of enrolling into
/// `security_domain_id`.
pub fn record_trusted_vault_enroll_outcome(
    security_domain_id: SecurityDomainId,
    outcome: TrustedVaultEnrollOutcomeForUma,
) {
    histograms().record(
        &format!(
            "TrustedVault.EnrollOutcome.{}",
            get_security_domain_name_for_uma(security_domain_id)
        ),
        outcome as i64,
    );
}

/// `RecordTrustedVaultRecoverKeysOutcome`.
pub fn record_trusted_vault_recover_keys_outcome(
    security_domain_id: SecurityDomainId,
    status: TrustedVaultRecoverKeysOutcomeForUma,
) {
    histograms().record(
        &format!(
            "TrustedVault.RecoverKeysOutcome.{}",
            get_security_domain_name_for_uma(security_domain_id)
        ),
        status as i64,
    );
}

/// `RecordTrustedVaultStoreKeysStatus`. Records how keys supplied to an external
/// `StoreKeys()` call compare against any previously stored non-constant keys
/// for `security_domain_id`.
pub fn record_trusted_vault_store_keys_status(
    security_domain_id: SecurityDomainId,
    status: TrustedVaultStoreKeysStatusForUma,
) {
    histograms().record(
        &format!(
            "TrustedVault.StoreKeysStatus.{}",
            get_security_domain_name_for_uma(security_domain_id)
        ),
        status as i64,
    );
}

/// `RecordTrustedVaultFileReadStatusForSecurityDomain`.
pub fn record_trusted_vault_file_read_status_for_security_domain(
    security_domain_id: SecurityDomainId,
    status: TrustedVaultFileReadStatusForUma,
) {
    histograms().record(
        &format!(
            "TrustedVault.FileReadStatus.{}",
            get_security_domain_name_for_uma(security_domain_id)
        ),
        status as i64,
    );
}

/// `RecordTrustedVaultFileReadStatus`.
pub fn record_trusted_vault_file_read_status(status: TrustedVaultFileReadStatusForUma) {
    histograms().record("TrustedVault.FileReadStatus", status as i64);
}

/// `RecordTrustedVaultFileWriteSuccessForSecurityDomain`.
pub fn record_trusted_vault_file_write_success_for_security_domain(
    security_domain_id: SecurityDomainId,
    success: bool,
) {
    histograms().record(
        &format!(
            "TrustedVault.FileWriteSuccess.{}",
            get_security_domain_name_for_uma(security_domain_id)
        ),
        i64::from(success),
    );
}

/// `RecordTrustedVaultFileWriteSuccess`.
pub fn record_trusted_vault_file_write_success(success: bool) {
    histograms().record("TrustedVault.FileWriteSuccess", i64::from(success));
}

/// `RecordTrustedVaultFileWriteStatus`.
pub fn record_trusted_vault_file_write_status(status: TrustedVaultFileWriteStatusForUma) {
    histograms().record("TrustedVault.FileWriteStatus", status as i64);
}

/// `RecordTrustedVaultLocalDomainsMigrationStatus`.
pub fn record_trusted_vault_local_domains_migration_status(
    status: TrustedVaultLocalDomainsMigrationStatusForUma,
) {
    histograms().record("TrustedVault.LocalDomainsMigrationStatus", status as i64);
}

/// `RecordTrustedVaultSetEncryptionKeysForSecurityDomain`. Records a call to set
/// security domain encryption keys in the browser. `None` indicates the caller
/// attempted to set keys for a security domain with a name that was not
/// understood by this client.
pub fn record_trusted_vault_set_encryption_keys_for_security_domain(
    security_domain: Option<SecurityDomainId>,
    is_off_the_record: IsOffTheRecord,
) {
    let domain_for_uma = get_security_domain_id_or_invalid_for_uma(security_domain) as i64;
    let histograms = histograms();
    histograms.record(
        "TrustedVault.SetEncryptionKeysForSecurityDomain.AllProfiles",
        domain_for_uma,
    );
    if is_off_the_record == IsOffTheRecord::Yes {
        histograms.record(
            "TrustedVault.SetEncryptionKeysForSecurityDomain.OffTheRecordOnly",
            domain_for_uma,
        );
    }
}

/// `RecordCallToJsSetClientEncryptionKeysWithSecurityDomainToUma`. Records a call
/// to `chrome.setClientEncryptionKeys()` for the given security domain in the
/// renderer. `None` indicates the caller attempted to set keys for a security
/// domain with a name that was not understood by this client.
pub fn record_call_to_js_set_client_encryption_keys_with_security_domain_to_uma(
    security_domain: Option<SecurityDomainId>,
) {
    histograms().record(
        "TrustedVault.JavascriptSetClientEncryptionKeysForSecurityDomain",
        get_security_domain_id_or_invalid_for_uma(security_domain) as i64,
    );
}

/// `GetLocalRecoveryFactorNameForUma`. Returns a recovery factor name suitable
/// for using in histograms. The strings are embedded in histogram names and so
/// should not be changed.
///
/// The `kICloudKeychain` value is only compiled on macOS, and it is not in the
/// Rust [`LocalRecoveryFactorType`], so only `PhysicalDevice` is named here.
pub fn get_local_recovery_factor_name_for_uma(
    local_recovery_factor_type: LocalRecoveryFactorType,
) -> &'static str {
    match local_recovery_factor_type {
        LocalRecoveryFactorType::PhysicalDevice => "PhysicalDevice",
    }
}

/// `GetSecurityDomainNameForUma`. Returns a security domain name suitable for
/// using in histograms. The strings are embedded in histogram names and so
/// should not be changed.
pub fn get_security_domain_name_for_uma(domain: SecurityDomainId) -> &'static str {
    match domain {
        SecurityDomainId::ChromeSync => "ChromeSync",
        SecurityDomainId::Passkeys => "HwProtected",
    }
}

/// `RecordTrustedVaultRecoveryFlowTriggeredEndpoint`.
pub fn record_trusted_vault_recovery_flow_triggered_endpoint(
    endpoint: TrustedVaultRecoveryFlowEndpoint,
) {
    histograms().record(
        "TrustedVault.RecoveryFlowTriggeredEndpoint",
        endpoint as i64,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn security_domain_names_for_uma() {
        assert_eq!(
            get_security_domain_name_for_uma(SecurityDomainId::ChromeSync),
            "ChromeSync"
        );
        assert_eq!(
            get_security_domain_name_for_uma(SecurityDomainId::Passkeys),
            "HwProtected"
        );
        assert_eq!(
            get_local_recovery_factor_name_for_uma(LocalRecoveryFactorType::PhysicalDevice),
            "PhysicalDevice"
        );
    }

    #[test]
    fn url_fetch_response_records_four_names_for_a_reason() {
        let histograms = histograms();
        record_trusted_vault_url_fetch_response(
            Some(SecurityDomainId::ChromeSync),
            TrustedVaultUrlFetchReasonForUma::DownloadKeys,
            200,
            0,
        );
        let base = "TrustedVault.SecurityDomainServiceURLFetchResponse";
        assert_eq!(histograms.samples(base), vec![200]);
        assert_eq!(histograms.samples(&format!("{base}.ChromeSync")), vec![200]);
        assert_eq!(
            histograms.samples(&format!("{base}.DownloadKeys")),
            vec![200]
        );
        assert_eq!(
            histograms.samples(&format!("{base}.DownloadKeys.ChromeSync")),
            vec![200]
        );
    }

    #[test]
    fn url_fetch_response_uses_net_error_without_http_code() {
        let histograms = histograms();
        record_trusted_vault_url_fetch_response(
            None,
            TrustedVaultUrlFetchReasonForUma::Unspecified,
            0,
            -105,
        );
        let base = "TrustedVault.SecurityDomainServiceURLFetchResponse";
        assert_eq!(histograms.samples(base), vec![-105]);
        assert_eq!(
            histograms.samples(&format!("{base}.NoSecurityDomain")),
            vec![-105]
        );
        assert_eq!(histograms.total(&format!("{base}.DownloadKeys")), 0);
    }

    #[test]
    #[should_panic(expected = "CHECK_LE")]
    fn url_fetch_response_with_positive_net_error_panics() {
        record_trusted_vault_url_fetch_response(
            None,
            TrustedVaultUrlFetchReasonForUma::Unspecified,
            0,
            1,
        );
    }

    #[test]
    #[should_panic(expected = "CHECK_GE")]
    fn recovery_key_store_fetch_response_with_negative_http_code_panics() {
        record_recovery_key_store_url_fetch_response(
            RecoveryKeyStoreUrlFetchReasonForUma::ListRecoveryKeyStores,
            -1,
            0,
        );
    }

    #[test]
    fn recovery_key_store_fetch_response_records_reason_name() {
        let histograms = histograms();
        record_recovery_key_store_url_fetch_response(
            RecoveryKeyStoreUrlFetchReasonForUma::UpdateRecoveryKeyStore,
            503,
            0,
        );
        assert_eq!(
            histograms.samples("TrustedVault.RecoveryKeyStoreURLFetchResponse"),
            vec![503]
        );
        assert_eq!(
            histograms
                .samples("TrustedVault.RecoveryKeyStoreURLFetchResponse.UpdateRecoveryKeyStore"),
            vec![503]
        );
    }

    #[test]
    fn download_keys_status_default_is_physical_device_chrome_sync() {
        let histograms = histograms();
        record_trusted_vault_download_keys_status_default(
            TrustedVaultDownloadKeysStatusForUma::NoNewKeys,
        );
        assert_eq!(
            histograms.samples("TrustedVault.DownloadKeysStatus.PhysicalDevice.ChromeSync"),
            vec![2]
        );
    }

    #[test]
    fn download_keys_status_names_factor_and_domain() {
        let histograms = histograms();
        record_trusted_vault_download_keys_status(
            LocalRecoveryFactorType::PhysicalDevice,
            SecurityDomainId::Passkeys,
            TrustedVaultDownloadKeysStatusForUma::NetworkError,
        );
        assert_eq!(
            histograms.samples("TrustedVault.DownloadKeysStatus.PhysicalDevice.HwProtected"),
            vec![15]
        );
    }

    #[test]
    fn set_encryption_keys_off_the_record_records_both() {
        let histograms = histograms();
        record_trusted_vault_set_encryption_keys_for_security_domain(
            Some(SecurityDomainId::Passkeys),
            IsOffTheRecord::Yes,
        );
        assert_eq!(
            histograms.samples("TrustedVault.SetEncryptionKeysForSecurityDomain.AllProfiles"),
            vec![2]
        );
        assert_eq!(
            histograms.samples("TrustedVault.SetEncryptionKeysForSecurityDomain.OffTheRecordOnly"),
            vec![2]
        );
    }

    #[test]
    fn set_encryption_keys_for_unknown_domain_is_invalid() {
        let histograms = histograms();
        record_trusted_vault_set_encryption_keys_for_security_domain(None, IsOffTheRecord::No);
        record_call_to_js_set_client_encryption_keys_with_security_domain_to_uma(None);
        assert_eq!(
            histograms.samples("TrustedVault.SetEncryptionKeysForSecurityDomain.AllProfiles"),
            vec![0]
        );
        assert_eq!(
            histograms.total("TrustedVault.SetEncryptionKeysForSecurityDomain.OffTheRecordOnly"),
            0
        );
        assert_eq!(
            histograms.samples("TrustedVault.JavascriptSetClientEncryptionKeysForSecurityDomain"),
            vec![0]
        );
    }

    #[test]
    fn file_write_success_is_boolean() {
        let histograms = histograms();
        record_trusted_vault_file_write_success(true);
        record_trusted_vault_file_write_success_for_security_domain(
            SecurityDomainId::ChromeSync,
            false,
        );
        assert_eq!(histograms.samples("TrustedVault.FileWriteSuccess"), vec![1]);
        assert_eq!(
            histograms.samples("TrustedVault.FileWriteSuccess.ChromeSync"),
            vec![0]
        );
    }

    #[test]
    fn key_rotation_status_uses_the_enum_value() {
        let histograms = histograms();
        record_trusted_vault_key_rotation_status(
            SecurityDomainId::ChromeSync,
            TrustedVaultKeyRotationStatus::NetworkError,
        );
        assert_eq!(
            histograms.samples("TrustedVault.KeyRotationStatus.ChromeSync"),
            vec![7]
        );
    }

    #[test]
    fn max_values_match_the_last_entries() {
        assert_eq!(TrustedVaultDownloadKeysStatusForUma::MAX_VALUE as i64, 16);
        assert_eq!(TrustedVaultEnrollOutcomeForUma::MAX_VALUE as i64, 12);
        assert_eq!(TrustedVaultFileReadStatusForUma::MAX_VALUE as i64, 8);
    }
}
