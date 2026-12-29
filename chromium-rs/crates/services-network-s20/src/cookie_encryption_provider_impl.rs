// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/cookie_encryption_provider_impl.{h,cc}`:
//! the implementation of `network::mojom::CookieEncryptionProvider` that hands
//! out the encryptor of `OSCryptAsync`.
//!
//! The C++ class holds a raw pointer to the `OSCryptAsync`, which the caller
//! owns. Here it is an `Rc`, which the caller shares.
//!
//! The mojom callback receives the mojom `Encryptor`. The C++ typemap that turns
//! the `os_crypt_async::Encryptor` into that struct needs the keys of the
//! encryptor, and `components-services-s1` has no accessor for them. So the
//! typemap is passed in as [`EncryptorToMojom`] (see `lib.rs`).
//!
//! The receiver set holds a [`Weak`] reference to the implementation, so that
//! the object and its receivers do not form a cycle.

use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingRemote, ReceiverSet};
use chromium_mojom::components::os_crypt::r#async::common::encryptor::Encryptor as MojomEncryptor;
use chromium_mojom::services::network::public::mojom::cookie_encryption_provider::CookieEncryptionProvider;
use components_services_s1::os_crypt_async::browser::os_crypt_async::OSCryptAsync;
use components_services_s1::os_crypt_async::common::encryptor::Encryptor;

/// The typemap of `os_crypt_async::Encryptor` to the mojom `Encryptor`.
pub type EncryptorToMojom = Rc<dyn Fn(&Encryptor) -> MojomEncryptor>;

/// `CookieEncryptionProviderImpl`.
pub struct CookieEncryptionProviderImpl {
    receivers: ReceiverSet<dyn CookieEncryptionProvider>,
    os_crypt_async: Rc<OSCryptAsync>,
    encryptor_to_mojom: EncryptorToMojom,
}

impl CookieEncryptionProviderImpl {
    /// The constructor of the C++ class: the `OSCryptAsync` that gives the
    /// encryptor, and the typemap for the encryptor.
    pub fn new(os_crypt_async: Rc<OSCryptAsync>, encryptor_to_mojom: EncryptorToMojom) -> Self {
        Self {
            receivers: ReceiverSet::default(),
            os_crypt_async,
            encryptor_to_mojom,
        }
    }

    /// `BindNewRemote()`: returns a remote to this instance, and adds a receiver
    /// to `receivers_`. The receiver calls back through a [`Weak`] reference,
    /// which is the target of the pipe.
    pub fn bind_new_remote(
        self: &Rc<Self>,
        queue: &TaskQueue,
    ) -> PendingRemote<dyn CookieEncryptionProvider> {
        let (pending_remote, pending_receiver) = pipe::<dyn CookieEncryptionProvider>(queue);
        let target: Rc<dyn CookieEncryptionProvider> = Rc::new(ReceiverTarget(Rc::downgrade(self)));
        self.receivers.add(target, pending_receiver);
        pending_remote
    }
}

/// The target of the receivers: forwards to the implementation while it lives.
struct ReceiverTarget(Weak<CookieEncryptionProviderImpl>);

impl CookieEncryptionProvider for ReceiverTarget {
    fn get_encryptor(&self, callback: Box<dyn FnOnce(MojomEncryptor)>) {
        if let Some(provider) = self.0.upgrade() {
            provider.get_encryptor(callback);
        }
    }
}

impl CookieEncryptionProvider for CookieEncryptionProviderImpl {
    /// `GetEncryptor`: the `OSCryptAsync` gives the encryptor, which is passed
    /// on to the mojom callback through the typemap.
    fn get_encryptor(&self, callback: Box<dyn FnOnce(MojomEncryptor)>) {
        let encryptor_to_mojom = Rc::clone(&self.encryptor_to_mojom);
        self.os_crypt_async
            .get_instance(Box::new(move |encryptor: Arc<Encryptor>| {
                callback(encryptor_to_mojom(&encryptor));
            }));
    }
}
