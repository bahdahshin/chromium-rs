// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/platform_keys/platform_keys_service.{h,cc}`.
//!
//! The service interface [`PlatformKeysService`], its callback types, the
//! observer trait, the delegate that holds the key store, and the part of
//! [`PlatformKeysServiceImpl`] that is defined in this pair of files.
//!
//! The NSS-backed methods of [`PlatformKeysServiceImpl`] are defined in
//! `platform_keys_service_nss.cc`, which is not in any slice, so they are not
//! here. The NSS certificate database is the trait [`NssCertDatabase`].

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use chromeos_ash_s27::platform_keys::{
    HashAlgorithm, KeyAttributeType, Status, SymKeyType, TokenId,
};
use chromium_base::observers::ObserverList;
use components_feature_engagement_s1::keyed_service::KeyedService;
use content_public_s1::browser_thread::{
    check_currently_on, BrowserThreadId, BrowserThreadRuntime,
};
use net_cert_s3::client_cert_store::ClientCertStore;
use net_ssl_s1::x509_certificate::{CertificateList, X509Certificate};

/// `DeriveKeyCallback`: the key identifier of the derived key and the status.
pub type DeriveKeyCallback = Box<dyn FnOnce(Vec<u8>, Status)>;

/// `EncryptDecryptCallback`: used for both encrypting and decrypting.
pub type EncryptDecryptCallback = Box<dyn FnOnce(Vec<u8>, Status)>;

/// `GenerateKeyCallback`: the key identifier of the generated key and the status.
pub type GenerateKeyCallback = Box<dyn FnOnce(Vec<u8>, Status)>;

/// `SignCallback`: the signature and the status.
pub type SignCallback = Box<dyn FnOnce(Vec<u8>, Status)>;

/// `SelectCertificatesCallback`. `matches` is `None` if an error occurred, and
/// the list of matching certificates (maybe empty) otherwise.
pub type SelectCertificatesCallback = Box<dyn FnOnce(Option<CertificateList>, Status)>;

/// `GetCertificatesCallback`. `certs` is `None` if an error occurred.
pub type GetCertificatesCallback = Box<dyn FnOnce(Option<CertificateList>, Status)>;

/// `GetAllKeysCallback`: the DER-encoded SubjectPublicKeyInfo of each key pair.
pub type GetAllKeysCallback = Box<dyn FnOnce(Vec<Vec<u8>>, Status)>;

/// `ImportCertificateCallback`.
pub type ImportCertificateCallback = Box<dyn FnOnce(Status)>;

/// `RemoveCertificateCallback`.
pub type RemoveCertificateCallback = Box<dyn FnOnce(Status)>;

/// `RemoveKeyCallback`.
pub type RemoveKeyCallback = Box<dyn FnOnce(Status)>;

/// `GetTokensCallback`: the token ids, empty on error.
pub type GetTokensCallback = Box<dyn FnOnce(Vec<TokenId>, Status)>;

/// `GetKeyLocationsCallback`: the tokens the private key was found on.
pub type GetKeyLocationsCallback = Box<dyn FnOnce(&[TokenId], Status)>;

/// `SetAttributeForKeyCallback`.
pub type SetAttributeForKeyCallback = Box<dyn FnOnce(Status)>;

/// `GetAttributeForKeyCallback`: the attribute value, `None` if no value was
/// set or an error occurred.
pub type GetAttributeForKeyCallback = Box<dyn FnOnce(Option<Vec<u8>>, Status)>;

/// `IsKeyOnTokenCallback`: `None` if an error occurred.
pub type IsKeyOnTokenCallback = Box<dyn FnOnce(Option<bool>, Status)>;

/// `OnGotNSSCertDatabase`: called by [`PlatformKeysServiceImplDelegate::get_nss_cert_database`].
pub type OnGotNssCertDatabase = Box<dyn FnOnce(Option<&dyn NssCertDatabase>)>;

/// `PlatformKeysServiceObserver`. Notified when the service is being shut
/// down. The C++ DCHECKs any use after that call other than removing the
/// observer; this port does not check it.
pub trait PlatformKeysServiceObserver {
    /// `OnPlatformKeysServiceShutDown`: called when the service is being shut
    /// down.
    fn on_platform_keys_service_shut_down(&self);
}

/// `net::NSSCertDatabase`. Its methods are in the NSS code, which is not in
/// this crate.
pub trait NssCertDatabase {}

/// `PlatformKeysService`. Functions of this service must not be called from
/// the context of an extension: use `ExtensionPlatformKeysService` for that.
/// All calls happen on the UI thread, and so do all callbacks.
pub trait PlatformKeysService: KeyedService {
    /// `AddObserver`: adds an observer that is notified when the service is
    /// shut down.
    fn add_observer(&self, observer: &Rc<dyn PlatformKeysServiceObserver>);

    /// `RemoveObserver`: removes an observer added with `add_observer`.
    fn remove_observer(&self, observer: &Rc<dyn PlatformKeysServiceObserver>);

    /// `GenerateSymKey`: generates a symmetric key with the given id.
    fn generate_sym_key(
        &self,
        token_id: TokenId,
        key_id: Vec<u8>,
        key_size: i32,
        key_type: SymKeyType,
        callback: GenerateKeyCallback,
    );

    /// `GenerateRSAKey`: generates an RSA key pair with `modulus_length_bits`.
    fn generate_rsa_key(
        &self,
        token_id: TokenId,
        modulus_length_bits: u32,
        sw_backed: bool,
        callback: GenerateKeyCallback,
    );

    /// `GenerateECKey`: generates an EC key pair with `named_curve`.
    fn generate_ec_key(
        &self,
        token_id: TokenId,
        named_curve: String,
        callback: GenerateKeyCallback,
    );

    /// `DecryptAES`: decrypts `encrypted_data` with a symmetric key.
    fn decrypt_aes(
        &self,
        token_id: TokenId,
        encrypted_data: Vec<u8>,
        key_id: Vec<u8>,
        decrypt_algorithm: String,
        init_vector: Vec<u8>,
        callback: EncryptDecryptCallback,
    );

    /// `EncryptAES`: encrypts `data` with a symmetric key.
    fn encrypt_aes(
        &self,
        token_id: TokenId,
        data: Vec<u8>,
        key_id: Vec<u8>,
        encrypt_algorithm: String,
        init_vector: Vec<u8>,
        callback: EncryptDecryptCallback,
    );

    /// `DeriveSymKey`: derives a key with SP800_108_COUNTER_KDF.
    #[allow(clippy::too_many_arguments)]
    fn derive_sym_key(
        &self,
        token_id: TokenId,
        base_key_id: Vec<u8>,
        derived_key_id: Vec<u8>,
        label: Vec<u8>,
        context: Vec<u8>,
        derived_key_type: SymKeyType,
        callback: DeriveKeyCallback,
    );

    /// `SignRsaPkcs1`: digests `data`, applies PKCS1 padding and signs it.
    fn sign_rsa_pkcs1(
        &self,
        token_id: Option<TokenId>,
        data: Vec<u8>,
        public_key_spki_der: Vec<u8>,
        hash_algorithm: HashAlgorithm,
        callback: SignCallback,
    );

    /// `SignRSAPKCS1Raw`: applies PKCS1 padding and signs `data` without
    /// digesting it.
    fn sign_rsa_pkcs1_raw(
        &self,
        token_id: Option<TokenId>,
        data: Vec<u8>,
        public_key_spki_der: Vec<u8>,
        callback: SignCallback,
    );

    /// `SignEcdsa`: digests `data` and signs it with ECDSA.
    fn sign_ecdsa(
        &self,
        token_id: Option<TokenId>,
        data: Vec<u8>,
        public_key_spki_der: Vec<u8>,
        hash_algorithm: HashAlgorithm,
        callback: SignCallback,
    );

    /// `SignWithSymKey`: signs `data` with SHA-256 HMAC and the key `key_id`.
    fn sign_with_sym_key(
        &self,
        token_id: Option<TokenId>,
        data: Vec<u8>,
        key_id: Vec<u8>,
        callback: SignCallback,
    );

    /// `SelectClientCertificates`: lists the certificates issued by one of
    /// `certificate_authorities`, or all of them if that list is empty.
    fn select_client_certificates(
        &self,
        certificate_authorities: Vec<String>,
        callback: SelectCertificatesCallback,
    );

    /// `GetCertificates`: lists the certificates with a stored private key on
    /// `token_id`.
    fn get_certificates(&self, token_id: TokenId, callback: GetCertificatesCallback);

    /// `GetAllKeys`: lists the public keys on `token_id` that have a private
    /// key on the same token.
    fn get_all_keys(&self, token_id: TokenId, callback: GetAllKeysCallback);

    /// `ImportCertificate`: imports `certificate` to `token_id`, if its key is
    /// already stored there.
    fn import_certificate(
        &self,
        token_id: TokenId,
        certificate: Arc<dyn X509Certificate>,
        callback: ImportCertificateCallback,
    );

    /// `RemoveCertificate`: removes `certificate` from `token_id`.
    fn remove_certificate(
        &self,
        token_id: TokenId,
        certificate: Arc<dyn X509Certificate>,
        callback: RemoveCertificateCallback,
    );

    /// `RemoveKey`: removes a key pair that has no matching certificate.
    fn remove_key(
        &self,
        token_id: TokenId,
        public_key_spki_der: Vec<u8>,
        callback: RemoveKeyCallback,
    );

    /// `RemoveSymKey`: removes the symmetric key with CKA_ID `key_id`.
    fn remove_sym_key(&self, token_id: TokenId, key_id: Vec<u8>, callback: RemoveKeyCallback);

    /// `GetTokens`: lists the available tokens.
    fn get_tokens(&self, callback: GetTokensCallback);

    /// `GetKeyLocations`: determines the tokens the private key of
    /// `public_key_spki_der` is stored on.
    fn get_key_locations(&self, public_key_spki_der: Vec<u8>, callback: GetKeyLocationsCallback);

    /// `SetAttributeForKey`: sets `attribute_type` of the key, only if the key
    /// is on `token_id`.
    fn set_attribute_for_key(
        &self,
        token_id: TokenId,
        public_key_spki_der: Vec<u8>,
        attribute_type: KeyAttributeType,
        attribute_value: Vec<u8>,
        callback: SetAttributeForKeyCallback,
    );

    /// `GetAttributeForKey`: gets `attribute_type` of the key, only if the key
    /// is on `token_id`.
    fn get_attribute_for_key(
        &self,
        token_id: TokenId,
        public_key_spki_der: Vec<u8>,
        attribute_type: KeyAttributeType,
        callback: GetAttributeForKeyCallback,
    );

    /// `IsKeyOnToken`: determines whether the key is on `token_id`.
    fn is_key_on_token(
        &self,
        token_id: TokenId,
        public_key_spki_der: Vec<u8>,
        callback: IsKeyOnTokenCallback,
    );

    /// `SetMapToSoftokenAttrsForTesting`: selects the attribute mapping of the
    /// softoken module (for tests) instead of the real one.
    fn set_map_to_softoken_attrs_for_testing(&self, map_to_softoken_attrs_for_testing: bool);

    /// `SetAllowAlternativeParamsForTesting`: selects the parameter formats of
    /// browser tests.
    fn set_allow_alternative_params_for_testing(&self, allow_alternative_params_for_testing: bool);
}

/// `PlatformKeysServiceImplDelegate`: the state that is shared by all
/// delegates, which the C++ base class keeps.
#[derive(Default)]
pub struct PlatformKeysServiceImplDelegateBase {
    /// Called when the underlying key or certificate store is shut down.
    on_shutdown_callback: Option<Box<dyn FnOnce()>>,
    /// True once the underlying store has been shut down.
    shut_down: bool,
}

impl PlatformKeysServiceImplDelegateBase {
    /// `PlatformKeysServiceImplDelegate::PlatformKeysServiceImplDelegate`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `SetOnShutdownCallback`. It is an error to call this twice, or after the
    /// delegate has been shut down.
    ///
    /// # Panics
    ///
    /// When the delegate is shut down, or a callback was set already.
    pub fn set_on_shutdown_callback(&mut self, on_shutdown_callback: Box<dyn FnOnce()>) {
        assert!(!self.shut_down, "SetOnShutdownCallback after shut down");
        assert!(
            self.on_shutdown_callback.is_none(),
            "SetOnShutdownCallback called twice"
        );
        self.on_shutdown_callback = Some(on_shutdown_callback);
    }

    /// `IsShutDown`.
    pub fn is_shut_down(&self) -> bool {
        self.shut_down
    }

    /// `ShutDown`: runs the shutdown callback once. Later calls do nothing.
    pub fn shut_down(&mut self) {
        if self.shut_down {
            return;
        }
        self.shut_down = true;
        if let Some(callback) = self.on_shutdown_callback.take() {
            callback();
        }
    }
}

impl Drop for PlatformKeysServiceImplDelegateBase {
    /// The C++ destructor of the delegate calls `ShutDown()`.
    fn drop(&mut self) {
        self.shut_down();
    }
}

/// `PlatformKeysServiceImplDelegate`: the key and certificate store that a
/// [`PlatformKeysServiceImpl`] uses. A concrete delegate holds a
/// [`PlatformKeysServiceImplDelegateBase`] and returns it from
/// [`base`](Self::base).
pub trait PlatformKeysServiceImplDelegate {
    /// The shared state of the delegate.
    fn base(&self) -> &PlatformKeysServiceImplDelegateBase;

    /// The shared state of the delegate, for changing it.
    fn base_mut(&mut self) -> &mut PlatformKeysServiceImplDelegateBase;

    /// `SetOnShutdownCallback`.
    fn set_on_shutdown_callback(&mut self, on_shutdown_callback: Box<dyn FnOnce()>) {
        self.base_mut()
            .set_on_shutdown_callback(on_shutdown_callback);
    }

    /// `IsShutDown`.
    fn is_shut_down(&self) -> bool {
        self.base().is_shut_down()
    }

    /// `ShutDown`: runs the shutdown callback once.
    fn shut_down(&mut self) {
        self.base_mut().shut_down();
    }

    /// `GetNSSCertDatabase`: calls `callback` with the database to use for
    /// certificate operations, on the thread that this was called on.
    fn get_nss_cert_database(&self, callback: OnGotNssCertDatabase);

    /// `CreateClientCertStore`: creates the store that lists and operates on
    /// client certificates.
    fn create_client_cert_store(&self) -> Box<dyn ClientCertStore>;
}

/// Calls the observers' `on_platform_keys_service_shut_down`, as the C++
/// `OnDelegateShutDown` does.
fn on_delegate_shut_down(observers: &ObserverList<dyn PlatformKeysServiceObserver>) {
    observers.notify(|observer| observer.on_platform_keys_service_shut_down());
}

/// `PlatformKeysServiceImpl`: the part of the service that is defined in
/// `platform_keys_service.cc`. The NSS-backed methods of the C++ class are not
/// here.
pub struct PlatformKeysServiceImpl {
    /// Dropped first. Its shutdown callback notifies the observers, which are
    /// still alive because the callback holds them.
    delegate: Box<dyn PlatformKeysServiceImplDelegate>,
    /// Observers that are notified when the service is shut down.
    observers: Rc<ObserverList<dyn PlatformKeysServiceObserver>>,
    /// Checks that the calls happen on the UI thread (`CHECK_CURRENTLY_ON`).
    runtime: Rc<dyn BrowserThreadRuntime>,
    map_to_softoken_attrs_for_testing: Cell<bool>,
    allow_alternative_params_for_testing: Cell<bool>,
}

impl PlatformKeysServiceImpl {
    /// `PlatformKeysServiceImpl(delegate)`. Sets the shutdown callback of the
    /// delegate, which notifies the observers.
    pub fn new(
        mut delegate: Box<dyn PlatformKeysServiceImplDelegate>,
        runtime: Rc<dyn BrowserThreadRuntime>,
    ) -> Self {
        let observers: Rc<ObserverList<dyn PlatformKeysServiceObserver>> =
            Rc::new(ObserverList::default());
        let observers_for_callback = Rc::clone(&observers);
        delegate.set_on_shutdown_callback(Box::new(move || {
            on_delegate_shut_down(&observers_for_callback);
        }));
        Self {
            delegate,
            observers,
            runtime,
            map_to_softoken_attrs_for_testing: Cell::new(false),
            allow_alternative_params_for_testing: Cell::new(false),
        }
    }

    /// `AddObserver`. Must be called on the UI thread.
    ///
    /// # Panics
    ///
    /// When the current thread is not the UI thread.
    pub fn add_observer(&self, observer: &Rc<dyn PlatformKeysServiceObserver>) {
        check_currently_on(&*self.runtime, BrowserThreadId::Ui);
        self.observers.add(observer);
    }

    /// `RemoveObserver`. Must be called on the UI thread.
    ///
    /// # Panics
    ///
    /// When the current thread is not the UI thread.
    pub fn remove_observer(&self, observer: &Rc<dyn PlatformKeysServiceObserver>) {
        check_currently_on(&*self.runtime, BrowserThreadId::Ui);
        self.observers.remove(observer);
    }

    /// `SetMapToSoftokenAttrsForTesting`.
    pub fn set_map_to_softoken_attrs_for_testing(&self, map_to_softoken_attrs_for_testing: bool) {
        self.map_to_softoken_attrs_for_testing
            .set(map_to_softoken_attrs_for_testing);
    }

    /// `IsSetMapToSoftokenAttrsForTesting`.
    pub fn is_set_map_to_softoken_attrs_for_testing(&self) -> bool {
        self.map_to_softoken_attrs_for_testing.get()
    }

    /// `SetAllowAlternativeParamsForTesting`.
    pub fn set_allow_alternative_params_for_testing(
        &self,
        allow_alternative_params_for_testing: bool,
    ) {
        self.allow_alternative_params_for_testing
            .set(allow_alternative_params_for_testing);
    }

    /// `GetAllowAlternativeParamsForTesting`. Used by the NSS methods, which
    /// are not in this crate.
    pub fn get_allow_alternative_params_for_testing(&self) -> bool {
        self.allow_alternative_params_for_testing.get()
    }

    /// The delegate of the service.
    pub fn delegate(&self) -> &dyn PlatformKeysServiceImplDelegate {
        &*self.delegate
    }
}

/// `RunCallBackIfCallableElseRunCleanUp`: runs `callback` if it is still set,
/// else runs `cleanup` if that is set. A `None` stands for a cancelled callback.
pub fn run_callback_if_callable_else_run_clean_up(
    callback: Option<Box<dyn FnOnce()>>,
    cleanup: Option<Box<dyn FnOnce()>>,
) {
    if let Some(callback) = callback {
        callback();
        return;
    }
    if let Some(cleanup) = cleanup {
        cleanup();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A delegate that has no key store, for tests.
    #[derive(Default)]
    struct TestDelegate {
        base: PlatformKeysServiceImplDelegateBase,
    }

    impl PlatformKeysServiceImplDelegate for TestDelegate {
        fn base(&self) -> &PlatformKeysServiceImplDelegateBase {
            &self.base
        }

        fn base_mut(&mut self) -> &mut PlatformKeysServiceImplDelegateBase {
            &mut self.base
        }

        fn get_nss_cert_database(&self, callback: OnGotNssCertDatabase) {
            callback(None);
        }

        fn create_client_cert_store(&self) -> Box<dyn ClientCertStore> {
            unreachable!("not used by these tests")
        }
    }

    /// A browser thread runtime that says the current thread is the UI thread.
    struct UiThread;

    impl BrowserThreadRuntime for UiThread {
        fn is_thread_initialized(&self, _identifier: BrowserThreadId) -> bool {
            true
        }

        fn currently_on(&self, identifier: BrowserThreadId) -> bool {
            identifier == BrowserThreadId::Ui
        }

        fn get_current_thread_identifier(&self) -> Option<BrowserThreadId> {
            Some(BrowserThreadId::Ui)
        }

        fn delete_soon(&self, _identifier: BrowserThreadId, _task: Box<dyn FnOnce()>) -> bool {
            false
        }

        fn run_all_pending_tasks_on_thread_for_testing(&self, _identifier: BrowserThreadId) {}
    }

    /// An observer that records its calls.
    struct RecordingObserver {
        calls: Rc<RefCell<Vec<&'static str>>>,
    }

    impl PlatformKeysServiceObserver for RecordingObserver {
        fn on_platform_keys_service_shut_down(&self) {
            self.calls.borrow_mut().push("shut down");
        }
    }

    fn new_service() -> PlatformKeysServiceImpl {
        PlatformKeysServiceImpl::new(Box::new(TestDelegate::default()), Rc::new(UiThread))
    }

    #[test]
    fn delegate_base_runs_shutdown_callback_once() {
        let calls = Rc::new(RefCell::new(0));
        let calls_in_callback = Rc::clone(&calls);
        let mut base = PlatformKeysServiceImplDelegateBase::new();
        assert!(!base.is_shut_down());
        base.set_on_shutdown_callback(Box::new(move || {
            *calls_in_callback.borrow_mut() += 1;
        }));
        base.shut_down();
        assert!(base.is_shut_down());
        base.shut_down();
        assert_eq!(*calls.borrow(), 1);
    }

    #[test]
    fn dropping_delegate_runs_shutdown_callback() {
        let calls = Rc::new(RefCell::new(0));
        let calls_in_callback = Rc::clone(&calls);
        {
            let mut base = PlatformKeysServiceImplDelegateBase::new();
            base.set_on_shutdown_callback(Box::new(move || {
                *calls_in_callback.borrow_mut() += 1;
            }));
        }
        assert_eq!(*calls.borrow(), 1);
    }

    #[test]
    #[should_panic(expected = "called twice")]
    fn setting_shutdown_callback_twice_panics() {
        let mut base = PlatformKeysServiceImplDelegateBase::new();
        base.set_on_shutdown_callback(Box::new(|| {}));
        base.set_on_shutdown_callback(Box::new(|| {}));
    }

    #[test]
    #[should_panic(expected = "after shut down")]
    fn setting_shutdown_callback_after_shut_down_panics() {
        let mut base = PlatformKeysServiceImplDelegateBase::new();
        base.shut_down();
        base.set_on_shutdown_callback(Box::new(|| {}));
    }

    #[test]
    fn observers_are_notified_when_the_delegate_shuts_down() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let mut service = new_service();
        let observer: Rc<dyn PlatformKeysServiceObserver> = Rc::new(RecordingObserver {
            calls: Rc::clone(&calls),
        });
        service.add_observer(&observer);
        service.delegate.shut_down();
        assert_eq!(*calls.borrow(), vec!["shut down"]);
    }

    #[test]
    fn removed_observer_is_not_notified() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let mut service = new_service();
        let observer: Rc<dyn PlatformKeysServiceObserver> = Rc::new(RecordingObserver {
            calls: Rc::clone(&calls),
        });
        service.add_observer(&observer);
        service.remove_observer(&observer);
        service.delegate.shut_down();
        assert!(calls.borrow().is_empty());
    }

    #[test]
    fn dropping_service_notifies_observers() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let observer: Rc<dyn PlatformKeysServiceObserver> = Rc::new(RecordingObserver {
            calls: Rc::clone(&calls),
        });
        {
            let service = new_service();
            service.add_observer(&observer);
        }
        assert_eq!(*calls.borrow(), vec!["shut down"]);
    }

    #[test]
    fn testing_flags_round_trip() {
        let service = new_service();
        assert!(!service.is_set_map_to_softoken_attrs_for_testing());
        service.set_map_to_softoken_attrs_for_testing(true);
        assert!(service.is_set_map_to_softoken_attrs_for_testing());
        assert!(!service.get_allow_alternative_params_for_testing());
        service.set_allow_alternative_params_for_testing(true);
        assert!(service.get_allow_alternative_params_for_testing());
    }

    #[test]
    fn run_callback_runs_callback_before_cleanup() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let calls_a = Rc::clone(&calls);
        let calls_b = Rc::clone(&calls);
        run_callback_if_callable_else_run_clean_up(
            Some(Box::new(move || calls_a.borrow_mut().push("callback"))),
            Some(Box::new(move || calls_b.borrow_mut().push("cleanup"))),
        );
        assert_eq!(*calls.borrow(), vec!["callback"]);
    }

    #[test]
    fn run_callback_runs_cleanup_when_callback_is_cancelled() {
        let calls = Rc::new(RefCell::new(Vec::new()));
        let calls_b = Rc::clone(&calls);
        run_callback_if_callable_else_run_clean_up(
            None,
            Some(Box::new(move || calls_b.borrow_mut().push("cleanup"))),
        );
        assert_eq!(*calls.borrow(), vec!["cleanup"]);
    }

    #[test]
    fn run_callback_with_both_cancelled_does_nothing() {
        run_callback_if_callable_else_run_clean_up(None, None);
    }
}
