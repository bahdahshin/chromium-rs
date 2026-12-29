// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `components/trusted_vault/trusted_vault_histograms.{h,cc}` that
//! the files of this crate record: the file read and write histograms, and the
//! names of the security domains in histogram names.
//!
//! The rest of the header is in `components-metrics-s4`, or not ported.

use chromium_base::metrics::Histograms;
use components_trusted_vault_s1::trusted_vault_server_constants::SecurityDomainId;

thread_local! {
    /// The histograms of the thread, for the `UmaHistogram*` calls of this
    /// crate. Tests read them through [`histograms`].
    static HISTOGRAMS: Histograms = Histograms::default();
}

/// The histograms that this crate records to. Clones share the samples.
pub fn histograms() -> Histograms {
    HISTOGRAMS.with(Clone::clone)
}

/// `TrustedVaultFileReadStatusForUMA`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

/// `GetSecurityDomainNameForUma`. The strings are embedded in histogram names,
/// so they must not change.
pub fn get_security_domain_name_for_uma(domain: SecurityDomainId) -> &'static str {
    match domain {
        SecurityDomainId::ChromeSync => "ChromeSync",
        SecurityDomainId::Passkeys => "HwProtected",
    }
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
        i64::from(status as i32),
    );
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

/// `TrustedVaultDownloadKeysStatusForUMA`: the outcome of downloading keys
/// during a recovery. Values are stored in histograms and must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

/// `RecordTrustedVaultDownloadKeysStatus` for the local recovery factor named
/// `factor_name`, such as `"PhysicalDevice"` (`GetLocalRecoveryFactorNameForUma`).
pub fn record_trusted_vault_download_keys_status(
    factor_name: &str,
    security_domain_id: SecurityDomainId,
    status: TrustedVaultDownloadKeysStatusForUma,
) {
    let name = format!(
        "TrustedVault.DownloadKeysStatus.{}.{}",
        factor_name,
        get_security_domain_name_for_uma(security_domain_id)
    );
    histograms().record(&name, i64::from(status as i32));
}
