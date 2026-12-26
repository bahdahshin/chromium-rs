// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/kcer/kcer_notifier_net.h` and `.cc`.

use chromium_base::observers::{CallbackList, Subscription};
use net_cert_s2::cert_database::CertDatabaseObserver;
use std::rc::Rc;

/// `kcer::internal::KcerNotifierNet`. It observes the client certificate
/// store of `net::CertDatabase`, and passes each change to its own observers.
///
/// The database holds weak pointers to its observers, so observing ends when
/// the notifier is dropped, as the C++ `ScopedObservation` does.
#[derive(Default)]
pub struct KcerNotifierNet {
    /// `observers_`.
    observers: CallbackList<()>,
}

impl KcerNotifierNet {
    /// The constructor.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Initialize`: starts observing the notifications of
    /// `net::CertDatabase::GetInstance()`. The notifier must be in an `Rc`,
    /// and the caller keeps it alive while it observes.
    pub fn initialize(self: &Rc<Self>) {
        let observer: Rc<dyn CertDatabaseObserver> =
            Rc::clone(self) as Rc<dyn CertDatabaseObserver>;
        net_cert_s2::cert_database::get_instance().add_observer(&observer);
    }

    /// `AddObserver`: `callback` runs on every client certificate store change.
    /// The callback is removed when the returned subscription is dropped.
    pub fn add_observer(&self, callback: impl Fn(&()) + 'static) -> Subscription {
        self.observers.add(callback)
    }
}

impl CertDatabaseObserver for KcerNotifierNet {
    /// `OnClientCertStoreChanged`.
    fn on_client_cert_store_changed(&self) {
        self.observers.notify(&());
    }
}
