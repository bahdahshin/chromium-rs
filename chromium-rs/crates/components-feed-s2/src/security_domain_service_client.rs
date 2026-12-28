// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/trusted_vault/security_domain_service_client.h`.
//!
//! The C++ class is an interface with only pure virtual methods, so it is the
//! trait [`SecurityDomainServiceClient`]. The callbacks take the result as a
//! `Result`, as `base::expected` does in C++.

use chromium_base::time::TimeDelta;
use chromium_proto::components::trusted_vault::proto::vault::{
    GetCurrentGaiaPasswordEncryptionKeyDataResponse, JoinSecurityDomainsRequest,
    JoinSecurityDomainsResponse, ListProductKeysResponse, ListSecurityDomainMembersResponse,
    RotateSharedKeyRequest, RotateSharedKeyResponse, SecurityDomain, SecurityDomainMember,
    SecurityDomainMember_MemberType, StoreProductKeyRequest, StoreProductKeyResponse,
};
use components_trusted_vault_s1::trusted_vault_server_constants::SecurityDomainId;
use components_trusted_vault_s2::trusted_vault_connection::Request as TrustedVaultRequestTrait;
use components_trusted_vault_s3::trusted_vault_request::{HttpStatus, RecordFetchStatusCallback};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use std::collections::BTreeSet;

/// `SecurityDomainServiceClient::Request`, which is `TrustedVaultConnection::Request`.
pub use components_trusted_vault_s2::trusted_vault_connection::Request;

/// `SecurityDomainServiceClient::JoinSecurityDomainsResult`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct JoinSecurityDomainsResult {
    pub response: JoinSecurityDomainsResponse,
    pub already_exists: bool,
}

/// `SecurityDomainServiceClient::JoinSecurityDomainsCallback`.
pub type JoinSecurityDomainsCallback =
    Box<dyn FnOnce(Result<JoinSecurityDomainsResult, HttpStatus>)>;

/// `SecurityDomainServiceClient::GetSecurityDomainMemberCallback`.
pub type GetSecurityDomainMemberCallback =
    Box<dyn FnOnce(Result<SecurityDomainMember, HttpStatus>)>;

/// `SecurityDomainServiceClient::GetSecurityDomainCallback`.
pub type GetSecurityDomainCallback = Box<dyn FnOnce(Result<SecurityDomain, HttpStatus>)>;

/// `SecurityDomainServiceClient::ListSecurityDomainMembersPageCallback`. Returns
/// whether to go on with the next page.
pub type ListSecurityDomainMembersPageCallback =
    Box<dyn FnMut(&ListSecurityDomainMembersResponse) -> bool>;

/// `SecurityDomainServiceClient::ListSecurityDomainMembersCallback`.
pub type ListSecurityDomainMembersCallback = Box<dyn FnOnce(HttpStatus)>;

/// `SecurityDomainServiceClient::GetCurrentGaiaPasswordEncryptionKeyDataCallback`.
pub type GetCurrentGaiaPasswordEncryptionKeyDataCallback =
    Box<dyn FnOnce(Result<GetCurrentGaiaPasswordEncryptionKeyDataResponse, HttpStatus>)>;

/// `SecurityDomainServiceClient::RotateSharedKeyCallback`.
pub type RotateSharedKeyCallback = Box<dyn FnOnce(Result<RotateSharedKeyResponse, HttpStatus>)>;

/// `SecurityDomainServiceClient::ListProductKeysCallback`.
pub type ListProductKeysCallback = Box<dyn FnOnce(Result<ListProductKeysResponse, HttpStatus>)>;

/// `SecurityDomainServiceClient::StoreProductKeyCallback`.
pub type StoreProductKeyCallback = Box<dyn FnOnce(Result<StoreProductKeyResponse, HttpStatus>)>;

/// `SecurityDomainServiceClient`: the client of the security domain service.
/// Every method starts an operation and returns the [`Request`] that keeps it
/// alive. Dropping the request cancels the operation.
pub trait SecurityDomainServiceClient {
    /// `JoinSecurityDomains`.
    #[must_use]
    fn join_security_domains(
        &mut self,
        account_id: &CoreAccountId,
        security_domain: SecurityDomainId,
        request: &JoinSecurityDomainsRequest,
        max_retry_duration: TimeDelta,
        record_fetch_status_callback: RecordFetchStatusCallback,
        callback: JoinSecurityDomainsCallback,
    ) -> Box<dyn TrustedVaultRequestTrait>;

    /// `GetSecurityDomainMember`.
    #[must_use]
    fn get_security_domain_member(
        &mut self,
        account_id: &CoreAccountId,
        public_key_bytes: &[u8],
        record_fetch_status_callback: RecordFetchStatusCallback,
        callback: GetSecurityDomainMemberCallback,
    ) -> Box<dyn TrustedVaultRequestTrait>;

    /// `GetSecurityDomain`.
    #[must_use]
    fn get_security_domain(
        &mut self,
        account_id: &CoreAccountId,
        security_domain: SecurityDomainId,
        record_fetch_status_callback: RecordFetchStatusCallback,
        callback: GetSecurityDomainCallback,
    ) -> Box<dyn TrustedVaultRequestTrait>;

    /// `ListSecurityDomainMembers`.
    #[must_use]
    // Mirrors the C++ signature, which has nine parameters.
    #[allow(clippy::too_many_arguments)]
    fn list_security_domain_members(
        &mut self,
        account_id: &CoreAccountId,
        security_domain: SecurityDomainId,
        recovery_factor_filter: BTreeSet<SecurityDomainMember_MemberType>,
        force_strong_read: bool,
        max_retry_duration: TimeDelta,
        record_fetch_status_callback: RecordFetchStatusCallback,
        page_callback: ListSecurityDomainMembersPageCallback,
        completion_callback: ListSecurityDomainMembersCallback,
    ) -> Box<dyn TrustedVaultRequestTrait>;

    /// `GetCurrentGaiaPasswordEncryptionKeyData`.
    #[must_use]
    fn get_current_gaia_password_encryption_key_data(
        &mut self,
        account_id: &CoreAccountId,
        record_fetch_status_callback: RecordFetchStatusCallback,
        callback: GetCurrentGaiaPasswordEncryptionKeyDataCallback,
    ) -> Box<dyn TrustedVaultRequestTrait>;

    /// `RotateSharedKey`.
    #[must_use]
    fn rotate_shared_key(
        &mut self,
        account_id: &CoreAccountId,
        security_domain: SecurityDomainId,
        request: &RotateSharedKeyRequest,
        max_retry_duration: TimeDelta,
        record_fetch_status_callback: RecordFetchStatusCallback,
        callback: RotateSharedKeyCallback,
    ) -> Box<dyn TrustedVaultRequestTrait>;

    /// `ListProductKeys`.
    #[must_use]
    fn list_product_keys(
        &mut self,
        account_id: &CoreAccountId,
        product_name: Option<&str>,
        max_retry_duration: TimeDelta,
        record_fetch_status_callback: RecordFetchStatusCallback,
        callback: ListProductKeysCallback,
    ) -> Box<dyn TrustedVaultRequestTrait>;

    /// `StoreProductKey`.
    #[must_use]
    fn store_product_key(
        &mut self,
        account_id: &CoreAccountId,
        request: &StoreProductKeyRequest,
        record_fetch_status_callback: RecordFetchStatusCallback,
        callback: StoreProductKeyCallback,
    ) -> Box<dyn TrustedVaultRequestTrait>;
}
