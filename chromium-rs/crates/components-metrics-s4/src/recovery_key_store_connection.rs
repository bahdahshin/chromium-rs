//! Port of `components/trusted_vault/recovery_key_store_connection.h`.
//!
//! The interface to the recovery key store service. The implementation
//! `RecoveryKeyStoreConnectionImpl` is in a file that is not in any slice, so
//! only the interface and its data types are ported here.

use chromium_base::time::Clock;
use chromium_proto::components::trusted_vault::proto::recovery_key_store::Vault;
use components_trusted_vault_s2::securebox::SecureBoxCrypto;
use components_trusted_vault_s2::trusted_vault_connection::Request;

use crate::core_account_info::CoreAccountInfo;
use crate::recovery_key_store_certificate::RecoveryKeyStoreCertificate;

/// `trusted_vault::RecoveryKeyStoreStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryKeyStoreStatus {
    Success,
    TransientAccessTokenFetchError,
    PersistentAccessTokenFetchError,
    PrimaryAccountChangeAccessTokenFetchError,
    NetworkError,
    OtherError,
}

/// `trusted_vault::RecoveryKeyStoreCertificateFetchStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryKeyStoreCertificateFetchStatus {
    /// Fetching and parsing the certificates succeeded.
    Success,
    /// An error occurred when downloading either of the XML files.
    NetworkError,
    /// The files were downloaded successfully, but failed to parse, e.g.
    /// because a certificate chain could not be built.
    ParseError,
}

/// `trusted_vault::RecoveryKeyStoreEntry`: the subset of information from the
/// recovery key store that Chrome uses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecoveryKeyStoreEntry {
    /// The identifier for the vault.
    pub vault_handle: Vec<u8>,
    /// The backend cohort public key.
    pub backend_public_key: Vec<u8>,
}

/// `RecoveryKeyStoreConnection::UpdateRecoveryKeyStoreCallback`.
pub type UpdateRecoveryKeyStoreCallback = Box<dyn FnOnce(RecoveryKeyStoreStatus)>;

/// `RecoveryKeyStoreConnection::ListRecoveryKeyStoresCallback`.
pub type ListRecoveryKeyStoresCallback =
    Box<dyn FnOnce(Result<Vec<RecoveryKeyStoreEntry>, RecoveryKeyStoreStatus>)>;

/// `RecoveryKeyStoreConnection::FetchRecoveryKeyStoreCertificatesCallback`.
pub type FetchRecoveryKeyStoreCertificatesCallback<C> =
    Box<dyn FnOnce(Result<RecoveryKeyStoreCertificate<C>, RecoveryKeyStoreCertificateFetchStatus>)>;

/// `trusted_vault::RecoveryKeyStoreConnection`.
pub trait RecoveryKeyStoreConnection<C: SecureBoxCrypto> {
    /// Updates the recovery key store for a (user, device) pair. `request`
    /// contains an identifier for the particular recovery key store to
    /// update.
    fn update_recovery_key_store(
        &mut self,
        account_info: &CoreAccountInfo,
        request: &Vault,
        callback: UpdateRecoveryKeyStoreCallback,
    ) -> Box<dyn Request>;

    /// Lists the recovery key stores for a user.
    fn list_recovery_key_stores(
        &mut self,
        account_info: &CoreAccountInfo,
        callback: ListRecoveryKeyStoresCallback,
    ) -> Box<dyn Request>;

    /// Fetches and parses the recovery key store certificates, i.e. cert.xml
    /// and cert.sig.xml files. Certificates are validated against the current
    /// time, hence tests should pass a fake `clock` so certificate validation
    /// does not break in the future.
    fn fetch_recovery_key_store_certificates(
        &mut self,
        clock: &dyn Clock,
        callback: FetchRecoveryKeyStoreCertificatesCallback<C>,
    ) -> Box<dyn Request>;
}
