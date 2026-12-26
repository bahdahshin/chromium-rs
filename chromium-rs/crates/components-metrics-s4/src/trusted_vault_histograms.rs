//! The part of `components/trusted_vault/trusted_vault_histograms.h` that the
//! `LocalRecoveryFactor` interface uses. The other enums of that header are
//! not ported.

/// `TrustedVaultRecoveryFactorRegistrationStateForUMA`. The values are
/// persisted to logs and must not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustedVaultRecoveryFactorRegistrationStateForUma {
    /// Used only on iOS (not ported).
    AlreadyRegisteredV0 = 0,
    LocalKeysAreStale = 1,
    ThrottledClientSide = 2,
    AttemptingRegistrationWithNewKeyPair = 3,
    AttemptingRegistrationWithExistingKeyPair = 4,
    /// Deprecated, replaced with the more detailed
    /// `TrustedVaultRecoveryFactorRegistrationOutcomeForUMA`.
    DeprecatedAttemptingRegistrationWithPersistentAuthError = 5,
    AlreadyRegisteredV1 = 6,
    RegistrationWithConstantKeyNotSupported = 7,
}

/// `TrustedVaultRecoveryFactorRegistrationStateForUMA::kMaxValue`.
pub const TRUSTED_VAULT_RECOVERY_FACTOR_REGISTRATION_STATE_MAX_VALUE:
    TrustedVaultRecoveryFactorRegistrationStateForUma =
    TrustedVaultRecoveryFactorRegistrationStateForUma::RegistrationWithConstantKeyNotSupported;
