//! Port of `components/trusted_vault/local_recovery_factor.h`.
//!
//! The interface of a local recovery factor. The C++ `base::OnceCallback`s
//! become boxed `FnOnce`s. The `LocalRecoveryFactor` enum values are
//! `RecoveryStatus` and `LocalRecoveryFactorType`.

use components_trusted_vault_s1::trusted_vault_server_constants::SecurityDomainId;
use components_trusted_vault_s2::trusted_vault_connection::TrustedVaultRegistrationStatus;

use crate::trusted_vault_histograms::TrustedVaultRecoveryFactorRegistrationStateForUma;

/// `LocalRecoveryFactorType`. The `kICloudKeychain` value exists only on macOS
/// and is not ported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalRecoveryFactorType {
    PhysicalDevice,
}

/// `LocalRecoveryFactor::RecoveryStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryStatus {
    /// Keys were successfully recovered.
    Success,
    /// Failed to recover keys.
    Failure,
    /// Keys were successfully recovered and verified, but no new keys exist.
    NoNewKeys,
    /// The security domain was confirmed to have been reset or corrupted on
    /// the server, so local domain state should be cleared.
    SecurityDomainReset,
}

/// `LocalRecoveryFactor::AttemptRecoveryCallback`.
pub type AttemptRecoveryCallback =
    Box<dyn FnOnce(SecurityDomainId, RecoveryStatus, &[Vec<u8>], i32)>;

/// `LocalRecoveryFactor::RegisterCallback`.
pub type RegisterCallback =
    Box<dyn FnOnce(SecurityDomainId, TrustedVaultRegistrationStatus, i32, bool)>;

/// `trusted_vault::LocalRecoveryFactor`. Implementations are used on the same
/// sequence as the `StandaloneTrustedVaultBackend`. The methods that are not
/// `const` in C++ take `&mut self`.
pub trait LocalRecoveryFactor {
    /// Returns the type of this local recovery factor.
    fn get_recovery_factor_type(&self) -> LocalRecoveryFactorType;

    /// Attempts a key recovery.
    fn attempt_recovery(
        &mut self,
        security_domain_id: SecurityDomainId,
        cb: AttemptRecoveryCallback,
    );

    /// Returns whether the recovery factor is marked as registered.
    fn is_registered(&mut self, security_domain_id: SecurityDomainId) -> bool;

    /// Marks the recovery factor as not registered, which makes it eligible
    /// for future registration attempts.
    fn mark_as_not_registered(&mut self, security_domain_id: SecurityDomainId);

    /// Attempts to register the recovery factor in case it's not yet
    /// registered and currently available local data is sufficient to do it.
    /// Returns an enum representing the registration state, intended to be
    /// used for metric recording. `cb` is guaranteed to be invoked.
    fn maybe_register(
        &mut self,
        security_domain_id: SecurityDomainId,
        cb: RegisterCallback,
    ) -> TrustedVaultRecoveryFactorRegistrationStateForUma;

    /// Cancels any ongoing registration attempt for `security_domain_id`. If
    /// a registration attempt was in progress, its callback is invoked with
    /// `TrustedVaultRegistrationStatus::RegistrationCancelled`.
    fn cancel_ongoing_registrations(&mut self, security_domain_id: SecurityDomainId);
}
