// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/kcer/client_cert_identity_kcer.h` and
//! `client_cert_identity_kcer.cc`.
//!
//! [`ClientCertIdentityKcer`] is the identity of a client certificate that Kcer
//! holds. Its private key is acquired from Kcer, and is wrapped in an
//! [`SSLPrivateKeyKcer`].
//!
//! The C++ class derives from `net::ClientCertIdentity`, which is `Send + Sync`.
//! The Kcer handle here is an `Rc`, which is not `Send`, so the class is not an
//! implementation of that trait. Its `AcquirePrivateKey` is the inherent method
//! [`ClientCertIdentityKcer::acquire_private_key`].

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromeos_ash_s13::kcer::{CertRef, Error, Kcer, KeyInfo, PrivateKeyHandle, SigningScheme};
use chromeos_ash_s34::kcer::ssl_private_key_kcer::{NssErrorState, SSLPrivateKeyKcer};
use net_ssl_s1::x509_certificate::X509Certificate;

/// The callback of `AcquirePrivateKey`. It gets the key, or `None`.
pub type PrivateKeyCallback<P> = Box<dyn FnOnce(Option<Rc<SSLPrivateKeyKcer<P>>>)>;

/// `kcer::ClientCertIdentityKcer`.
pub struct ClientCertIdentityKcer<P: 'static> {
    /// `kcer_`: the Kcer instance that works with `cert_`.
    kcer: Weak<RefCell<dyn Kcer<KeyPermissions = P>>>,
    /// `cert_`. `None` is a null pointer.
    cert: Option<CertRef>,
    /// The X.509 certificate of `cert_`, which `ClientCertIdentity` keeps.
    x509_cert: Option<Arc<dyn X509Certificate>>,
    /// The error state of NSS, which the keys read.
    nss: Rc<dyn NssErrorState>,
    /// Dropped with the identity. The key callbacks hold a `Weak` to it, as the
    /// C++ `WeakPtrFactory` does.
    alive: Rc<()>,
}

impl<P: 'static> ClientCertIdentityKcer<P> {
    /// The constructor of the C++ class. The X.509 certificate is the one of
    /// `cert`, when there is a certificate. `nss` is the error state that the
    /// keys read.
    pub fn new(
        kcer: Weak<RefCell<dyn Kcer<KeyPermissions = P>>>,
        cert: Option<CertRef>,
        nss: Rc<dyn NssErrorState>,
    ) -> Self {
        let x509_cert = cert.as_ref().map(|cert| cert.get_x509_cert());
        Self {
            kcer,
            cert,
            x509_cert,
            nss,
            alive: Rc::new(()),
        }
    }

    /// The X.509 certificate of the identity, as `ClientCertIdentity` keeps it.
    pub fn x509_cert(&self) -> Option<&Arc<dyn X509Certificate>> {
        self.x509_cert.as_ref()
    }

    /// `AcquirePrivateKey`: gets the key from Kcer, and runs
    /// `private_key_callback` with it. The callback gets `None` when there is no
    /// Kcer or certificate, or when Kcer cannot give the key information. A
    /// callback is not run after the identity is destroyed.
    ///
    /// When Kcer answers during the call, the answer is kept until the call has
    /// returned, and the callback runs then. The Kcer is borrowed during the call,
    /// so a callback that uses the Kcer must not run inside it.
    pub fn acquire_private_key(&self, private_key_callback: PrivateKeyCallback<P>) {
        let (Some(kcer), Some(cert)) = (self.kcer.upgrade(), self.cert.clone()) else {
            private_key_callback(None);
            return;
        };
        let alive: Weak<()> = Rc::downgrade(&self.alive);
        let callback: Rc<RefCell<Option<PrivateKeyCallback<P>>>> =
            Rc::new(RefCell::new(Some(private_key_callback)));
        let answered_in_call: Rc<RefCell<Option<Result<KeyInfo, Error>>>> =
            Rc::new(RefCell::new(None));
        let in_call = Rc::new(Cell::new(true));

        let on_key_info: Box<dyn FnOnce(Result<KeyInfo, Error>)> = {
            let (alive, kcer_weak, cert, nss) = (
                alive.clone(),
                self.kcer.clone(),
                cert.clone(),
                self.nss.clone(),
            );
            let (callback, answered_in_call, in_call) =
                (callback.clone(), answered_in_call.clone(), in_call.clone());
            Box::new(move |key_info| {
                if in_call.get() {
                    *answered_in_call.borrow_mut() = Some(key_info);
                    return;
                }
                deliver_key_info(&alive, kcer_weak, cert, nss, &callback, key_info);
            })
        };
        kcer.borrow_mut()
            .get_key_info(PrivateKeyHandle::from_cert(&cert), on_key_info);
        in_call.set(false);

        let early_answer = answered_in_call.borrow_mut().take();
        if let Some(key_info) = early_answer {
            deliver_key_info(
                &alive,
                self.kcer.clone(),
                cert,
                self.nss.clone(),
                &callback,
                key_info,
            );
        }
    }
}

/// Runs the callback of `AcquirePrivateKey` with the answer of Kcer. The callback
/// is not run after the identity is destroyed, and only once.
fn deliver_key_info<P: 'static>(
    alive: &Weak<()>,
    kcer: Weak<RefCell<dyn Kcer<KeyPermissions = P>>>,
    cert: CertRef,
    nss: Rc<dyn NssErrorState>,
    callback: &RefCell<Option<PrivateKeyCallback<P>>>,
    key_info: Result<KeyInfo, Error>,
) {
    if alive.upgrade().is_none() {
        return;
    }
    let taken = callback.borrow_mut().take();
    let Some(private_key_callback) = taken else {
        return;
    };
    on_got_key_info(kcer, cert, nss, private_key_callback, key_info);
}

/// `OnGotKeyInfo`: builds the key from the key information, and runs the
/// callback. The callback gets `None` when Kcer is gone or the information is an
/// error.
fn on_got_key_info<P: 'static>(
    kcer: Weak<RefCell<dyn Kcer<KeyPermissions = P>>>,
    cert: CertRef,
    nss: Rc<dyn NssErrorState>,
    private_key_callback: PrivateKeyCallback<P>,
    key_info: Result<KeyInfo, Error>,
) {
    if kcer.upgrade().is_none() {
        private_key_callback(None);
        return;
    }
    let key_info = match key_info {
        Ok(key_info) => key_info,
        Err(_) => {
            // The C++ logs with LOG(ERROR): "Failed to acquire a private key".
            private_key_callback(None);
            return;
        }
    };
    let schemes: BTreeSet<SigningScheme> = key_info.supported_signing_schemes.into_iter().collect();
    let key = SSLPrivateKeyKcer::new(kcer, Some(cert), key_info.key_type, &schemes, nss);
    private_key_callback(Some(Rc::new(key)));
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::{BTreeMap, BTreeSet};
    use std::rc::{Rc, Weak};
    use std::sync::Arc;

    use chromeos_ash_s13::kcer::{
        CertRef, DataToSign, Error as KcerError, Kcer, KeyInfo, KeyType, PrivateKeyHandle,
        Signature, SigningScheme, Token,
    };
    use chromeos_ash_s34::kcer::ssl_private_key_kcer::{NssErrorState, SSLPrivateKeyKcer};
    use net_base_s2::net_error_list::OK;
    use net_url_request_s3::ssl_private_key::{SSLPrivateKey, SignCallback};

    use super::ClientCertIdentityKcer;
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

        fn does_private_key_exist(
            &mut self,
            key: PrivateKeyHandle,
            callback: DoesKeyExistCallback,
        ) {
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

        fn get_key_info(&mut self, key: PrivateKeyHandle, callback: GetKeyInfoCallback) {
            // The key information of an RSA key that can sign with `RsaPkcs1Sha256`.
            if self.keys.contains(&key) {
                callback(Ok(KeyInfo {
                    is_hardware_backed: false,
                    key_type: KeyType::Rsa,
                    supported_signing_schemes: vec![SigningScheme::RsaPkcs1Sha256],
                    nickname: None,
                }));
            } else {
                callback(Err(KcerError::KeyNotFound));
            }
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

    /// The identity of the test certificate, with a Kcer that holds its key.
    fn acquire(identity: &ClientCertIdentityKcer<()>) -> Option<Rc<SSLPrivateKeyKcer<()>>> {
        let result = Rc::new(RefCell::new(None));
        let called = Rc::new(Cell::new(false));
        let (result_cb, called_cb) = (result.clone(), called.clone());
        identity.acquire_private_key(Box::new(move |key| {
            called_cb.set(true);
            *result_cb.borrow_mut() = key;
        }));
        assert!(called.get(), "the callback of AcquirePrivateKey ran");
        result.take()
    }

    /// `Success`: the key is acquired, and it signs with the key of Kcer.
    #[test]
    fn success() {
        let kcer = Rc::new(RefCell::new(FakeKcer::default()));
        let cert = client_cert();
        kcer.borrow_mut()
            .add_key(PrivateKeyHandle::from_cert(&cert));
        let identity =
            ClientCertIdentityKcer::new(weak_kcer(&kcer), Some(cert.clone()), fake_nss());

        let key = acquire(&identity).expect("a private key");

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

    /// The callback of `AcquirePrivateKey` may use the Kcer. Kcer answers at
    /// once here, so the callback runs inside the call that asks for the key.
    #[test]
    fn callback_may_borrow_kcer() {
        let kcer = Rc::new(RefCell::new(FakeKcer::default()));
        let cert = client_cert();
        kcer.borrow_mut()
            .add_key(PrivateKeyHandle::from_cert(&cert));
        let identity = ClientCertIdentityKcer::new(weak_kcer(&kcer), Some(cert), fake_nss());
        let seen = Rc::new(Cell::new(0usize));
        let (kcer_cb, seen_cb) = (kcer.clone(), seen.clone());
        identity.acquire_private_key(Box::new(move |key| {
            let keys = kcer_cb.borrow().keys.len();
            seen_cb.set(keys + usize::from(key.is_some()));
        }));
        assert_eq!(seen.get(), 2);
    }

    /// `CertDoesNotExistFailure`: Kcer has no key for the certificate.
    #[test]
    fn cert_does_not_exist_failure() {
        let kcer = Rc::new(RefCell::new(FakeKcer::default()));
        // The C++ test uses the ID {1, 2, 3}, which Kcer does not hold.
        let cert: CertRef = Arc::new(Cert::new(
            Token::User,
            Pkcs11Id(vec![1, 2, 3]),
            "nickname".to_string(),
            Arc::new(FakeX509::new(b"nickname")),
        ));
        let identity = ClientCertIdentityKcer::new(weak_kcer(&kcer), Some(cert), fake_nss());
        assert!(acquire(&identity).is_none());
    }

    /// `CertIsNullFailure`: there is no certificate, although Kcer holds its key.
    #[test]
    fn cert_is_null_failure() {
        let kcer = Rc::new(RefCell::new(FakeKcer::default()));
        kcer.borrow_mut()
            .add_key(PrivateKeyHandle::from_cert(&client_cert()));
        let identity = ClientCertIdentityKcer::new(weak_kcer(&kcer), None, fake_nss());
        assert!(acquire(&identity).is_none());
    }

    /// `KcerIsNullFailure`: there is no Kcer, although the certificate is set.
    #[test]
    fn kcer_is_null_failure() {
        let kcer: Weak<RefCell<dyn Kcer<KeyPermissions = ()>>> = Weak::<RefCell<FakeKcer>>::new();
        let identity = ClientCertIdentityKcer::new(kcer, Some(client_cert()), fake_nss());
        assert!(acquire(&identity).is_none());
    }
}
