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

use std::cell::RefCell;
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
    pub fn acquire_private_key(&self, private_key_callback: PrivateKeyCallback<P>) {
        let (Some(kcer), Some(cert)) = (self.kcer.upgrade(), self.cert.clone()) else {
            private_key_callback(None);
            return;
        };
        let weak_self: Weak<()> = Rc::downgrade(&self.alive);
        let kcer_weak = self.kcer.clone();
        let nss = self.nss.clone();
        let cert_for_key = cert.clone();
        let on_key_info: Box<dyn FnOnce(Result<KeyInfo, Error>)> = Box::new(move |key_info| {
            if weak_self.upgrade().is_none() {
                return;
            }
            on_got_key_info(kcer_weak, cert_for_key, nss, private_key_callback, key_info);
        });
        kcer.borrow_mut()
            .get_key_info(PrivateKeyHandle::from_cert(&cert), on_key_info);
    }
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
