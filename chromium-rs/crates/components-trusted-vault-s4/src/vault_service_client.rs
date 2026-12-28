// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/trusted_vault/vault_service_client.h`.
//!
//! The C++ class is an abstract interface. Here it is a trait. Its
//! constructors and its destructor are not needed in Rust. `CoreAccountId`
//! and `trusted_vault_pb::Vault` are taken from their crates.

use chromium_proto::components::trusted_vault::proto::recovery_key_store::Vault;
use components_trusted_vault_s2::trusted_vault_connection::Request;
use components_trusted_vault_s3::trusted_vault_request::{HttpStatus, RecordFetchStatusCallback};
use google_apis_gaia_s1::core_account_id::CoreAccountId;

/// `VaultServiceClient::UpdateVaultCallback`.
pub type UpdateVaultCallback = Box<dyn FnOnce(HttpStatus)>;

/// `VaultServiceClient::ListVaultsCallback`. On failure, the error is a
/// non-`kSuccess` `HttpStatus`.
pub type ListVaultsCallback = Box<dyn FnOnce(Result<Vec<Vault>, HttpStatus>)>;

/// `VaultServiceClient`. Its `Request` is the `TrustedVaultConnection::Request`
/// trait object, so callers can return it directly. Dropping the request
/// cancels it.
pub trait VaultServiceClient {
    /// Updates a vault resource for `account_id` via PATCH /v1/vaults/0.
    /// `record_fetch_status_callback`, if `Some`, is invoked with the HTTP
    /// status code and net error of each underlying HTTP request.
    #[must_use]
    fn update_vault(
        &mut self,
        account_id: &CoreAccountId,
        vault: &Vault,
        record_fetch_status_callback: Option<RecordFetchStatusCallback>,
        callback: UpdateVaultCallback,
    ) -> Box<dyn Request>;

    /// Lists vaults for `account_id` via GET /v1/vaults, following pagination
    /// tokens. `record_fetch_status_callback`, if `Some`, is invoked with the
    /// HTTP status code and net error of each underlying HTTP request (once per
    /// page).
    #[must_use]
    fn list_vaults(
        &mut self,
        account_id: &CoreAccountId,
        record_fetch_status_callback: Option<RecordFetchStatusCallback>,
        callback: ListVaultsCallback,
    ) -> Box<dyn Request>;
}
