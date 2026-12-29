// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `SSLPrivateKeyKcer`, the port of `ssl_private_key_kcer_unittest.cc`.
//!
//! The C++ tests import a real key into NSS and check the signature with the
//! public key. These tests use a fake Kcer that holds one key and returns one
//! fixed signature for that key, the data and the scheme. They check the calls
//! and the results, not the RSA arithmetic. The methods of `Kcer` that these
//! tests do not use answer `NotImplemented`.

use super::*;

use std::collections::BTreeMap;
use std::sync::Arc;

use chromeos_ash_s13::kcer::SignCallback as KcerSignCallback;
use chromeos_ash_s13::kcer::{
    Cert, CertDer, DigestWithPrefix, DoesKeyExistCallback, EllipticCurve, ExportPkcs12Callback,
    GenerateKeyCallback, GetAvailableTokensCallback, GetBrowserEnterpriseClientCertTagCallback,
    GetCertProvisioningProfileIdCallback, GetKeyInfoCallback, GetKeyPermissionsCallback,
    GetTokenInfoCallback, ImportKeyCallback, ListCertsCallback, ListKeysCallback, Pkcs11Id,
    Pkcs12Blob, Pkcs8PrivateKeyInfoDer, PublicKey, RsaModulusLength, StatusCallback,
};
use chromium_base::observers::{CallbackList, Subscription};
use chromium_base::time::Time;
use net_ssl_s1::x509_certificate::{
    CertPrincipal, CryptoBuffer, SignatureAlgorithm, X509Certificate,
};

/// `SSL_SIGN_RSA_PKCS1_SHA256`, which is the TLS value of the scheme.
const SSL_SIGN_RSA_PKCS1_SHA256: u16 = 0x0401;

/// `data_to_sign_` of the C++ fixture.
const DATA_TO_SIGN: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

/// The signature that the fake Kcer returns for `data`.
fn fake_signature(data: &[u8]) -> Signature {
    Signature([b"fake-signature:".as_slice(), data].concat())
}

#[derive(Debug)]
struct FakeBuffer(Vec<u8>);

impl CryptoBuffer for FakeBuffer {
    fn bytes(&self) -> &[u8] {
        &self.0
    }
}

/// A certificate with the given DER bytes. The code under test never reads
/// them. The C++ `SignFailure` test passes a null `X509Certificate`, which the
/// `Cert` of this port does not allow.
#[derive(Debug)]
struct FakeX509 {
    buffer: Arc<dyn CryptoBuffer>,
    buffers: Vec<Arc<dyn CryptoBuffer>>,
    principal: CertPrincipal,
}

impl FakeX509 {
    fn new(der: &[u8]) -> Self {
        let buffer: Arc<dyn CryptoBuffer> = Arc::new(FakeBuffer(der.to_vec()));
        Self {
            buffers: vec![buffer.clone()],
            buffer,
            principal: CertPrincipal::default(),
        }
    }
}

impl X509Certificate for FakeX509 {
    fn serial_number(&self) -> &[u8] {
        &[]
    }
    fn subject(&self) -> &CertPrincipal {
        &self.principal
    }
    fn issuer(&self) -> &CertPrincipal {
        &self.principal
    }
    fn valid_start(&self) -> Time {
        Time::default()
    }
    fn valid_expiry(&self) -> Time {
        Time::default()
    }
    fn signature_algorithm(&self) -> Option<SignatureAlgorithm> {
        None
    }
    fn set_valid_start_for_testing(&mut self, _time: Time) {}
    fn set_valid_expiry_for_testing(&mut self, _time: Time) {}
    fn cert_buffer(&self) -> &Arc<dyn CryptoBuffer> {
        &self.buffer
    }
    fn cert_buffers(&self) -> &[Arc<dyn CryptoBuffer>] {
        &self.buffers
    }
    fn equals_excluding_chain(&self, other: &dyn X509Certificate) -> bool {
        self.buffer.bytes() == other.cert_buffer().bytes()
    }
    fn equals_including_chain(&self, other: &dyn X509Certificate) -> bool {
        self.equals_excluding_chain(other)
    }
    fn has_expired(&self) -> bool {
        false
    }
    fn verify_name_match(&self, _hostname: &str) -> bool {
        false
    }
}

/// A Kcer that holds the keys that were added to it. `sign` accepts only a
/// held key with `RsaPkcs1Sha256`, and returns [`fake_signature`] of the data.
/// The answers wait in `pending` until [`FakeKcer::run_pending`], as the C++
/// Kcer posts its replies.
#[derive(Default)]
struct FakeKcer {
    keys: Vec<PrivateKeyHandle>,
    sign_calls: Vec<(PrivateKeyHandle, SigningScheme, Vec<u8>)>,
    pending: Vec<(Result<Signature, KcerError>, KcerSignCallback)>,
    observers: CallbackList<()>,
}

impl FakeKcer {
    fn add_key(&mut self, key: PrivateKeyHandle) {
        self.keys.push(key);
    }

    /// Runs the answers of the `sign` calls, in the order of the calls.
    fn run_pending(&mut self) {
        for (result, callback) in std::mem::take(&mut self.pending) {
            callback(result);
        }
    }
}

impl Kcer for FakeKcer {
    type KeyPermissions = ();

    fn add_observer(&mut self, callback: Box<dyn Fn()>) -> Subscription {
        self.observers.add(move |_: &()| callback())
    }

    fn generate_rsa_key(
        &mut self,
        _token: Token,
        _modulus_length_bits: RsaModulusLength,
        _hardware_backed: bool,
        callback: GenerateKeyCallback,
    ) {
        callback(Err(KcerError::NotImplemented));
    }

    fn generate_ec_key(
        &mut self,
        _token: Token,
        _curve: EllipticCurve,
        _hardware_backed: bool,
        callback: GenerateKeyCallback,
    ) {
        callback(Err(KcerError::NotImplemented));
    }

    fn import_key(
        &mut self,
        _token: Token,
        _pkcs8_private_key_info_der: Pkcs8PrivateKeyInfoDer,
        callback: ImportKeyCallback,
    ) {
        callback(Err(KcerError::NotImplemented));
    }

    fn import_cert_from_bytes(
        &mut self,
        _token: Token,
        _cert_der: CertDer,
        callback: StatusCallback,
    ) {
        callback(Err(KcerError::NotImplemented));
    }

    fn import_x509_cert(
        &mut self,
        _token: Token,
        _cert: Arc<dyn X509Certificate>,
        callback: StatusCallback,
    ) {
        callback(Err(KcerError::NotImplemented));
    }

    fn import_pkcs12_cert(
        &mut self,
        _token: Token,
        _pkcs12_blob: Pkcs12Blob,
        _password: String,
        _hardware_backed: bool,
        _mark_as_migrated: bool,
        callback: StatusCallback,
    ) {
        callback(Err(KcerError::NotImplemented));
    }

    fn export_pkcs12_cert(&mut self, _cert: CertRef, callback: ExportPkcs12Callback) {
        callback(Err(KcerError::NotImplemented));
    }

    fn remove_key_and_certs(&mut self, _key: PrivateKeyHandle, callback: StatusCallback) {
        callback(Err(KcerError::NotImplemented));
    }

    fn remove_cert(&mut self, _cert: CertRef, callback: StatusCallback) {
        callback(Err(KcerError::NotImplemented));
    }

    fn list_keys(&mut self, _tokens: BTreeSet<Token>, callback: ListKeysCallback) {
        callback(Vec::<PublicKey>::new(), BTreeMap::new());
    }

    fn list_certs(&mut self, _tokens: BTreeSet<Token>, callback: ListCertsCallback) {
        callback(Vec::new(), BTreeMap::new());
    }

    fn does_private_key_exist(&mut self, key: PrivateKeyHandle, callback: DoesKeyExistCallback) {
        callback(Ok(self.keys.contains(&key)));
    }

    fn sign(
        &mut self,
        key: PrivateKeyHandle,
        signing_scheme: SigningScheme,
        data: DataToSign,
        callback: KcerSignCallback,
    ) {
        let result = if !self.keys.contains(&key) {
            Err(KcerError::KeyNotFound)
        } else if signing_scheme != SigningScheme::RsaPkcs1Sha256 {
            Err(KcerError::KeyDoesNotSupportSigningScheme)
        } else {
            Ok(fake_signature(&data.0))
        };
        self.sign_calls.push((key, signing_scheme, data.0));
        self.pending.push((result, callback));
    }

    fn sign_rsa_pkcs1_raw(
        &mut self,
        _key: PrivateKeyHandle,
        _digest_with_prefix: DigestWithPrefix,
        callback: KcerSignCallback,
    ) {
        callback(Err(KcerError::NotImplemented));
    }

    fn get_available_tokens(&mut self, callback: GetAvailableTokensCallback) {
        callback(BTreeSet::new());
    }

    fn get_token_info(&mut self, _token: Token, callback: GetTokenInfoCallback) {
        callback(Err(KcerError::NotImplemented));
    }

    fn get_key_info(&mut self, _key: PrivateKeyHandle, callback: GetKeyInfoCallback) {
        callback(Err(KcerError::NotImplemented));
    }

    fn get_key_permissions(
        &mut self,
        _key: PrivateKeyHandle,
        callback: GetKeyPermissionsCallback<Self::KeyPermissions>,
    ) {
        callback(Err(KcerError::NotImplemented));
    }

    fn get_cert_provisioning_profile_id(
        &mut self,
        _key: PrivateKeyHandle,
        callback: GetCertProvisioningProfileIdCallback,
    ) {
        callback(Err(KcerError::NotImplemented));
    }

    fn get_browser_enterprise_client_cert_tag(
        &mut self,
        _key: PrivateKeyHandle,
        callback: GetBrowserEnterpriseClientCertTagCallback,
    ) {
        callback(Err(KcerError::NotImplemented));
    }

    fn set_key_nickname(
        &mut self,
        _key: PrivateKeyHandle,
        _nickname: String,
        callback: StatusCallback,
    ) {
        callback(Err(KcerError::NotImplemented));
    }

    fn set_key_permissions(
        &mut self,
        _key: PrivateKeyHandle,
        _key_permissions: Self::KeyPermissions,
        callback: StatusCallback,
    ) {
        callback(Err(KcerError::NotImplemented));
    }

    fn set_cert_provisioning_profile_id(
        &mut self,
        _key: PrivateKeyHandle,
        _profile_id: String,
        callback: StatusCallback,
    ) {
        callback(Err(KcerError::NotImplemented));
    }

    fn set_browser_enterprise_client_cert_tag(
        &mut self,
        _key: PrivateKeyHandle,
        callback: StatusCallback,
    ) {
        callback(Err(KcerError::NotImplemented));
    }
}

/// The certificate that the C++ fixture imports as `client_1.pem`.
fn client_cert() -> CertRef {
    Arc::new(Cert::new(
        Token::User,
        Pkcs11Id(vec![1, 2, 3, 4]),
        "client_1".to_string(),
        Arc::new(FakeX509::new(b"client_1")),
    ))
}

type Outcome = Rc<RefCell<Option<(i32, Vec<u8>)>>>;

/// The callback of `Sign`. It stores the error and the signature.
fn sign_callback(outcome: &Outcome) -> SignCallback {
    let outcome = outcome.clone();
    Box::new(move |error, signature: &[u8]| {
        *outcome.borrow_mut() = Some((error, signature.to_vec()));
    })
}

/// A `Weak` to the fake Kcer, as the key holds it.
fn weak_kcer(kcer: &Rc<RefCell<FakeKcer>>) -> Weak<RefCell<dyn Kcer<KeyPermissions = ()>>> {
    let dyn_kcer: Rc<RefCell<dyn Kcer<KeyPermissions = ()>>> = kcer.clone();
    Rc::downgrade(&dyn_kcer)
}

fn supported_rsa_sha256() -> BTreeSet<SigningScheme> {
    BTreeSet::from([SigningScheme::RsaPkcs1Sha256])
}

/// An NSS error state with no error set and no names, as `PR_GetError` returns
/// 0 when nothing failed.
struct FakeNss;

impl NssErrorState for FakeNss {
    fn pr_get_error(&self) -> i32 {
        0
    }

    fn pr_error_to_name(&self, _code: i32) -> Option<String> {
        None
    }
}

fn fake_nss() -> Rc<dyn NssErrorState> {
    Rc::new(FakeNss)
}

// Test that SSLPrivateKeyKcer can successfully sign data.
#[test]
fn sign_success() {
    let kcer = Rc::new(RefCell::new(FakeKcer::default()));
    let cert = client_cert();
    kcer.borrow_mut()
        .add_key(PrivateKeyHandle::from_cert(&cert));

    let key = SSLPrivateKeyKcer::new(
        weak_kcer(&kcer),
        Some(cert.clone()),
        KeyType::Rsa,
        &supported_rsa_sha256(),
        fake_nss(),
    );

    let outcome = Rc::new(RefCell::new(None));
    key.sign(
        SSL_SIGN_RSA_PKCS1_SHA256,
        &DATA_TO_SIGN,
        sign_callback(&outcome),
    );
    kcer.borrow_mut().run_pending();

    assert_eq!(
        *outcome.borrow(),
        Some((OK, fake_signature(&DATA_TO_SIGN).0))
    );
    assert_eq!(
        kcer.borrow().sign_calls,
        vec![(
            PrivateKeyHandle::from_cert(&cert),
            SigningScheme::RsaPkcs1Sha256,
            DATA_TO_SIGN.to_vec()
        )]
    );
}

// Test that SSLPrivateKeyKcerTest correctly fails to sign data when Kcer
// fails to find the cert.
#[test]
fn sign_failure() {
    let kcer = Rc::new(RefCell::new(FakeKcer::default()));
    let cert: CertRef = Arc::new(Cert::new(
        Token::User,
        Pkcs11Id(vec![1, 2, 3]),
        "nickname".to_string(),
        Arc::new(FakeX509::new(b"nickname")),
    ));
    let key = SSLPrivateKeyKcer::new(
        weak_kcer(&kcer),
        Some(cert),
        KeyType::Rsa,
        &supported_rsa_sha256(),
        fake_nss(),
    );

    let outcome = Rc::new(RefCell::new(None));
    key.sign(
        SSL_SIGN_RSA_PKCS1_SHA256,
        &DATA_TO_SIGN,
        sign_callback(&outcome),
    );
    kcer.borrow_mut().run_pending();

    assert_eq!(
        *outcome.borrow(),
        Some((ERR_SSL_CLIENT_AUTH_SIGNATURE_FAILED, Vec::new()))
    );
}

// Test that SSLPrivateKeyKcerTest correctly fails to sign data when the
// cert is null.
#[test]
fn cert_is_null_failure() {
    let kcer = Rc::new(RefCell::new(FakeKcer::default()));
    let key = SSLPrivateKeyKcer::new(
        weak_kcer(&kcer),
        None,
        KeyType::Rsa,
        &supported_rsa_sha256(),
        fake_nss(),
    );

    let outcome = Rc::new(RefCell::new(None));
    key.sign(
        SSL_SIGN_RSA_PKCS1_SHA256,
        &DATA_TO_SIGN,
        sign_callback(&outcome),
    );

    assert_eq!(*outcome.borrow(), Some((ERR_UNEXPECTED, Vec::new())));
    assert!(kcer.borrow().sign_calls.is_empty());
}

// Test that SSLPrivateKeyKcerTest correctly fails to sign data when the
// Kcer is null.
#[test]
fn kcer_is_null_failure() {
    let cert = client_cert();
    let key = SSLPrivateKeyKcer::new(
        Weak::<RefCell<FakeKcer>>::new(),
        Some(cert),
        KeyType::Rsa,
        &supported_rsa_sha256(),
        fake_nss(),
    );

    let outcome = Rc::new(RefCell::new(None));
    key.sign(
        SSL_SIGN_RSA_PKCS1_SHA256,
        &DATA_TO_SIGN,
        sign_callback(&outcome),
    );

    assert_eq!(*outcome.borrow(), Some((ERR_CONTEXT_SHUT_DOWN, Vec::new())));
}
