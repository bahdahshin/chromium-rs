// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/kcer/kcer_token.h` and `.cc`.
//!
//! `KcerToken` is the interface of one token (user or device). The C++ class
//! has `CreateWithoutNss` and `CreateForNss`, which make `KcerTokenImpl` and
//! `KcerTokenImplNss`. Those classes, and the chaps clients and the NSS slot
//! type that the interface names, are not in this tree, so the factories are
//! not ported. The interface takes the chaps slot id and the NSS slot as
//! associated types, and `chaps::KeyPermissions` as [`KcerToken::KeyPermissions`].

use std::rc::Weak;

use super::{
    CertDer, CertRef, DataToSign, DigestWithPrefix, DoesKeyExistCallback, EllipticCurve, Error,
    ExportPkcs12Callback, GenerateKeyCallback, GetBrowserEnterpriseClientCertTagCallback,
    GetCertProvisioningProfileIdCallback, GetKeyInfoCallback, GetKeyPermissionsCallback,
    GetTokenInfoCallback, ImportKeyCallback, Pkcs12Blob, Pkcs8PrivateKeyInfoDer, PrivateKeyHandle,
    PublicKey, RsaModulusLength, SignCallback, SigningScheme, StatusCallback,
};

/// `KcerToken::TokenListKeysCallback`.
pub type TokenListKeysCallback = Box<dyn FnOnce(Result<Vec<PublicKey>, Error>)>;
/// `KcerToken::TokenListCertsCallback`.
pub type TokenListCertsCallback = Box<dyn FnOnce(Result<Vec<CertRef>, Error>)>;

/// `kcer::internal::KcerToken`.
pub trait KcerToken {
    /// `SessionChapsClient::SlotId`, the chaps slot of the token.
    type ChapsSlotId;
    /// `crypto::ScopedPK11Slot`, the NSS slot of the token.
    type NssSlot;
    /// `chaps::KeyPermissions`, a message that is not in this tree.
    type KeyPermissions;

    /// `KcerToken::GetWeakPtr`. An implementation keeps itself in an `Rc`, so
    /// the weak pointer can be upgraded.
    fn get_weak_ptr(&self) -> Weak<Self>
    where
        Self: Sized;

    /// `KcerToken::InitializeWithoutNss`. Does nothing by default, as in C++.
    fn initialize_without_nss(&mut self, _pkcs11_slot_id: Self::ChapsSlotId) {}

    /// `KcerToken::InitializeForNss`. Does nothing by default, as in C++.
    fn initialize_for_nss(&mut self, _nss_slot: Self::NssSlot) {}

    /// `KcerToken::GenerateRsaKey`.
    fn generate_rsa_key(
        &mut self,
        modulus_length_bits: RsaModulusLength,
        hardware_backed: bool,
        callback: GenerateKeyCallback,
    );

    /// `KcerToken::GenerateEcKey`.
    fn generate_ec_key(
        &mut self,
        curve: EllipticCurve,
        hardware_backed: bool,
        callback: GenerateKeyCallback,
    );

    /// `KcerToken::ImportKey`.
    fn import_key(
        &mut self,
        pkcs8_private_key_info_der: Pkcs8PrivateKeyInfoDer,
        callback: ImportKeyCallback,
    );

    /// `KcerToken::ImportCertFromBytes`.
    fn import_cert_from_bytes(&mut self, cert_der: CertDer, callback: StatusCallback);

    /// `KcerToken::ImportPkcs12Cert`.
    fn import_pkcs12_cert(
        &mut self,
        pkcs12_blob: Pkcs12Blob,
        password: String,
        hardware_backed: bool,
        mark_as_migrated: bool,
        callback: StatusCallback,
    );

    /// `KcerToken::ExportPkcs12Cert`.
    fn export_pkcs12_cert(&mut self, cert: CertRef, callback: ExportPkcs12Callback);

    /// `KcerToken::RemoveKeyAndCerts`.
    fn remove_key_and_certs(&mut self, key: PrivateKeyHandle, callback: StatusCallback);

    /// `KcerToken::RemoveCert`.
    fn remove_cert(&mut self, cert: CertRef, callback: StatusCallback);

    /// `KcerToken::ListKeys`.
    fn list_keys(&mut self, callback: TokenListKeysCallback);

    /// `KcerToken::ListCerts`.
    fn list_certs(&mut self, callback: TokenListCertsCallback);

    /// `KcerToken::DoesPrivateKeyExist`.
    fn does_private_key_exist(&mut self, key: PrivateKeyHandle, callback: DoesKeyExistCallback);

    /// `KcerToken::Sign`.
    fn sign(
        &mut self,
        key: PrivateKeyHandle,
        signing_scheme: SigningScheme,
        data: DataToSign,
        callback: SignCallback,
    );

    /// `KcerToken::SignRsaPkcs1Raw`.
    fn sign_rsa_pkcs1_raw(
        &mut self,
        key: PrivateKeyHandle,
        digest_with_prefix: DigestWithPrefix,
        callback: SignCallback,
    );

    /// `KcerToken::GetTokenInfo`.
    fn get_token_info(&mut self, callback: GetTokenInfoCallback);

    /// `KcerToken::GetKeyInfo`.
    fn get_key_info(&mut self, key: PrivateKeyHandle, callback: GetKeyInfoCallback);

    /// `KcerToken::GetKeyPermissions`.
    fn get_key_permissions(
        &mut self,
        key: PrivateKeyHandle,
        callback: GetKeyPermissionsCallback<Self::KeyPermissions>,
    );

    /// `KcerToken::GetCertProvisioningProfileId`.
    fn get_cert_provisioning_profile_id(
        &mut self,
        key: PrivateKeyHandle,
        callback: GetCertProvisioningProfileIdCallback,
    );

    /// `KcerToken::GetBrowserEnterpriseClientCertTag`.
    fn get_browser_enterprise_client_cert_tag(
        &mut self,
        key: PrivateKeyHandle,
        callback: GetBrowserEnterpriseClientCertTagCallback,
    );

    /// `KcerToken::SetKeyNickname`.
    fn set_key_nickname(
        &mut self,
        key: PrivateKeyHandle,
        nickname: String,
        callback: StatusCallback,
    );

    /// `KcerToken::SetKeyPermissions`.
    fn set_key_permissions(
        &mut self,
        key: PrivateKeyHandle,
        key_permissions: Self::KeyPermissions,
        callback: StatusCallback,
    );

    /// `KcerToken::SetCertProvisioningProfileId`.
    fn set_cert_provisioning_profile_id(
        &mut self,
        key: PrivateKeyHandle,
        profile_id: String,
        callback: StatusCallback,
    );

    /// `KcerToken::SetBrowserEnterpriseClientCertTag`.
    fn set_browser_enterprise_client_cert_tag(
        &mut self,
        key: PrivateKeyHandle,
        callback: StatusCallback,
    );
}
