// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/kcer/extra_instances.{h,cc}`.
//!
//! [`ExtraInstances`] holds the Kcer instances that the code uses without a
//! profile: an instance without tokens, the device instance, and the default
//! instance of the primary profile.
//!
//! The C++ class is a process singleton, found with `Get()`. The token type
//! `T` is chosen by the owner, and a `thread_local!` cannot be generic, so the
//! owner keeps the instance in its own `thread_local!`, of its concrete type.
//! The C++ `base::WeakPtr<Kcer>` is `Weak<Shared<T>>` here, which is the weak
//! handle of [`KcerImpl`].

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use chromeos_ash_s13::kcer::kcer_token::KcerToken;
use chromeos_ash_s18::kcer_impl::{KcerImpl, Shared, TokenHandle};
use chromium_base::task::TaskQueue;

thread_local! {
    /// The instances of `ExtraInstances::Get()`, one for each token type, of
    /// this thread. The C++ keeps one in a `NoDestructor` static.
    static INSTANCES: RefCell<HashMap<TypeId, Rc<dyn Any>>> = RefCell::new(HashMap::new());
}

/// `ExtraInstances::Get()`: the instance of this thread for the token type `T`.
/// The first call makes it, with `ui_task_runner` as the queue of the UI thread.
pub fn get<T: KcerToken + 'static>(
    ui_task_runner: &Rc<TaskQueue>,
) -> Rc<RefCell<ExtraInstances<T>>> {
    let key = TypeId::of::<T>();
    let existing = INSTANCES.with(|instances| instances.borrow().get(&key).cloned());
    if let Some(existing) = existing {
        if let Ok(instance) = existing.downcast::<RefCell<ExtraInstances<T>>>() {
            return instance;
        }
    }
    let instance = Rc::new(RefCell::new(ExtraInstances::<T>::new(
        ui_task_runner.clone(),
    )));
    INSTANCES.with(|instances| {
        instances
            .borrow_mut()
            .insert(key, instance.clone() as Rc<dyn Any>)
    });
    instance
}

/// `ExtraInstances`: the Kcer instances without a profile.
pub struct ExtraInstances<T: KcerToken + 'static> {
    /// `empty_kcer_`: a Kcer instance without any tokens.
    empty_kcer: KcerImpl<T>,
    /// `device_kcer_`: the Kcer instance with the device token.
    device_kcer: KcerImpl<T>,
    /// `default_kcer_`: the Kcer of the primary profile, unset on the login
    /// screen. It is invalidated when the profile is destroyed, as a `Weak`
    /// is.
    default_kcer: Weak<Shared<T>>,
}

impl<T: KcerToken + 'static> Drop for ExtraInstances<T> {
    /// `~ExtraInstances() = default`: the fields are dropped in their order.
    fn drop(&mut self) {}
}

impl<T: KcerToken + 'static> ExtraInstances<T> {
    /// The constructor of the C++ class. The empty instance is initialized
    /// without tokens, and the device instance waits for
    /// [`ExtraInstances::initialize_device_kcer`].
    ///
    /// `ui_task_runner` is the queue of the UI thread.
    pub fn new(ui_task_runner: Rc<TaskQueue>) -> Self {
        let mut empty_kcer = KcerImpl::new(ui_task_runner.clone());
        // The C++ passes a null task runner, and no token. Nothing runs on the
        // fresh queue that this creates, because the instance has no token.
        empty_kcer.initialize(Rc::new(TaskQueue::default()), Weak::new(), Weak::new());
        let device_kcer = KcerImpl::new(ui_task_runner);
        ExtraInstances {
            empty_kcer,
            device_kcer,
            default_kcer: Weak::new(),
        }
    }

    /// `GetDefaultKcer`: the default instance if it is alive, and the empty
    /// instance otherwise.
    pub fn get_default_kcer(&self) -> Weak<Shared<T>> {
        if self.default_kcer.upgrade().is_some() {
            self.default_kcer.clone()
        } else {
            self.get_empty_kcer()
        }
    }

    /// `GetEmptyKcer`: the instance without any tokens.
    pub fn get_empty_kcer(&self) -> Weak<Shared<T>> {
        self.empty_kcer.get_weak_ptr()
    }

    /// `GetDeviceKcer`: the instance with the device token.
    pub fn get_device_kcer(&self) -> Weak<Shared<T>> {
        self.device_kcer.get_weak_ptr()
    }

    /// `InitializeDeviceKcer`. The device instance can be used at once, but
    /// it completes no request until this runs. It has no user token.
    ///
    /// # Panics
    ///
    /// Panics if it is called a second time, as the `KcerImpl::initialize`
    /// `CHECK` does.
    pub fn initialize_device_kcer(
        &mut self,
        token_task_runner: Rc<TaskQueue>,
        device_token: TokenHandle<T>,
    ) {
        self.device_kcer
            .initialize(token_task_runner, Weak::new(), device_token);
    }

    /// `SetDefaultKcer`: used by the factory of Kcer instances.
    pub fn set_default_kcer(&mut self, default_kcer: Weak<Shared<T>>) {
        self.default_kcer = default_kcer;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s13::kcer::kcer_token::{
        KcerToken, TokenListCertsCallback, TokenListKeysCallback,
    };
    use chromeos_ash_s13::kcer::{
        CertDer, CertRef, DataToSign, DigestWithPrefix, DoesKeyExistCallback, EllipticCurve, Error,
        ExportPkcs12Callback, GenerateKeyCallback, GetBrowserEnterpriseClientCertTagCallback,
        GetCertProvisioningProfileIdCallback, GetKeyInfoCallback, GetKeyPermissionsCallback,
        GetTokenInfoCallback, ImportKeyCallback, Pkcs12Blob, Pkcs8PrivateKeyInfoDer,
        PrivateKeyHandle, RsaModulusLength, SignCallback, Signature, SigningScheme, StatusCallback,
        TokenInfo,
    };

    /// A token that holds a key or not, and answers the requests that the tests
    /// use. The requests that the tests do not use give `NotImplemented`.
    #[derive(Default)]
    struct FakeToken {
        has_key: bool,
    }

    impl KcerToken for FakeToken {
        type ChapsSlotId = ();
        type NssSlot = ();
        type KeyPermissions = u32;

        /// The fake is never asked for its own weak pointer, because the token
        /// is inside a `RefCell`. KcerImpl does not call this method.
        fn get_weak_ptr(&self) -> Weak<Self> {
            Weak::new()
        }

        fn generate_rsa_key(
            &mut self,
            _: RsaModulusLength,
            _: bool,
            callback: GenerateKeyCallback,
        ) {
            callback(Err(Error::NotImplemented))
        }

        fn generate_ec_key(&mut self, _: EllipticCurve, _: bool, callback: GenerateKeyCallback) {
            callback(Err(Error::NotImplemented))
        }

        fn import_key(&mut self, _: Pkcs8PrivateKeyInfoDer, callback: ImportKeyCallback) {
            callback(Err(Error::NotImplemented))
        }

        fn import_cert_from_bytes(&mut self, _: CertDer, callback: StatusCallback) {
            callback(Err(Error::NotImplemented))
        }

        fn import_pkcs12_cert(
            &mut self,
            _: Pkcs12Blob,
            _: String,
            _: bool,
            _: bool,
            callback: StatusCallback,
        ) {
            callback(Err(Error::NotImplemented))
        }

        fn export_pkcs12_cert(&mut self, _: CertRef, callback: ExportPkcs12Callback) {
            callback(Err(Error::NotImplemented))
        }

        fn remove_key_and_certs(&mut self, _: PrivateKeyHandle, callback: StatusCallback) {
            callback(Err(Error::NotImplemented))
        }

        fn remove_cert(&mut self, _: CertRef, callback: StatusCallback) {
            callback(Err(Error::NotImplemented))
        }

        fn list_keys(&mut self, callback: TokenListKeysCallback) {
            callback(Ok(Vec::new()))
        }

        fn list_certs(&mut self, callback: TokenListCertsCallback) {
            callback(Ok(Vec::new()))
        }

        fn does_private_key_exist(&mut self, _: PrivateKeyHandle, callback: DoesKeyExistCallback) {
            callback(Ok(self.has_key))
        }

        fn sign(
            &mut self,
            _: PrivateKeyHandle,
            _: SigningScheme,
            data: DataToSign,
            callback: SignCallback,
        ) {
            callback(Ok(Signature(data.0)))
        }

        fn sign_rsa_pkcs1_raw(
            &mut self,
            _: PrivateKeyHandle,
            _: DigestWithPrefix,
            callback: SignCallback,
        ) {
            callback(Err(Error::NotImplemented))
        }

        fn get_token_info(&mut self, callback: GetTokenInfoCallback) {
            callback(Ok(TokenInfo {
                pkcs11_id: 7,
                token_name: "fake".to_string(),
                module_name: "fake-module".to_string(),
            }))
        }

        fn get_key_info(&mut self, _: PrivateKeyHandle, callback: GetKeyInfoCallback) {
            callback(Err(Error::NotImplemented))
        }

        fn get_key_permissions(
            &mut self,
            _: PrivateKeyHandle,
            callback: GetKeyPermissionsCallback<Self::KeyPermissions>,
        ) {
            callback(Err(Error::NotImplemented))
        }

        fn get_cert_provisioning_profile_id(
            &mut self,
            _: PrivateKeyHandle,
            callback: GetCertProvisioningProfileIdCallback,
        ) {
            callback(Err(Error::NotImplemented))
        }

        fn get_browser_enterprise_client_cert_tag(
            &mut self,
            _: PrivateKeyHandle,
            callback: GetBrowserEnterpriseClientCertTagCallback,
        ) {
            callback(Err(Error::NotImplemented))
        }

        fn set_key_nickname(&mut self, _: PrivateKeyHandle, _: String, callback: StatusCallback) {
            callback(Err(Error::NotImplemented))
        }

        fn set_key_permissions(&mut self, _: PrivateKeyHandle, _: u32, callback: StatusCallback) {
            callback(Err(Error::NotImplemented))
        }

        fn set_cert_provisioning_profile_id(
            &mut self,
            _: PrivateKeyHandle,
            _: String,
            callback: StatusCallback,
        ) {
            callback(Err(Error::NotImplemented))
        }

        fn set_browser_enterprise_client_cert_tag(
            &mut self,
            _: PrivateKeyHandle,
            callback: StatusCallback,
        ) {
            callback(Err(Error::NotImplemented))
        }
    }

    #[test]
    fn get_returns_the_instance_of_the_thread() {
        let queue = Rc::new(TaskQueue::default());
        let first = get::<FakeToken>(&queue);
        let second = get::<FakeToken>(&queue);
        assert!(Rc::ptr_eq(&first, &second));
    }

    #[test]
    fn default_kcer_is_the_empty_kcer_until_it_is_set() {
        let queue = Rc::new(TaskQueue::default());
        let mut instances = ExtraInstances::<FakeToken>::new(queue);
        assert!(Weak::ptr_eq(
            &instances.get_default_kcer(),
            &instances.get_empty_kcer()
        ));

        let other = ExtraInstances::<FakeToken>::new(Rc::new(TaskQueue::default()));
        let device = other.get_device_kcer();
        instances.set_default_kcer(device.clone());
        assert!(Weak::ptr_eq(&instances.get_default_kcer(), &device));
    }
}
