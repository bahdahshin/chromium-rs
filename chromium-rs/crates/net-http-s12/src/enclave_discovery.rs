// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/enclave/enclave_discovery.{h,cc}`: the discovery that
//! creates an [`EnclaveAuthenticator`] for each credential request of the UI.
//!
//! The C++ `base::SequencedTaskRunner::GetCurrentDefault()` is the task queue
//! that [`EnclaveAuthenticatorDiscovery::new`] takes. `Start()` posts to it.
//!
//! The C++ `EnclaveAuthenticator` reads its protocol, compression and identity
//! from globals and the feature list. The port takes them as the
//! [`EnclaveDeps`] that the discovery makes for each authenticator, and the
//! random source of the authenticator's ID.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chrome_installer_s1::device::fido::enclave::types::CredentialRequest;
use chrome_installer_s1::device::fido::fido_discovery_base::{
    EventStream, FidoDiscovery, FidoDiscoveryBase,
};
use chromium_base::task::TaskQueue;
use device_bluetooth_s8::enclave_authenticator::{EnclaveAuthenticator, EnclaveDeps};
use device_fido_s1::fido_transport_protocol::FidoTransportProtocol;
use device_fido_s1::network_context_factory::NetworkContextFactory;
use third_party_api::crypto::SecureRandom;

/// `EnclaveAuthenticatorDiscovery`: a discovery of the cloud-based
/// authenticator, which creates one [`EnclaveAuthenticator`] per request of the
/// UI.
pub struct EnclaveAuthenticatorDiscovery {
    base: FidoDiscoveryBase<EnclaveAuthenticator>,
    /// `authenticators_`: the authenticators that the discovery created.
    authenticators: RefCell<Vec<Rc<EnclaveAuthenticator>>>,
    /// `ui_request_stream_`: kept so that the requests keep arriving.
    ui_request_stream: EventStream<Box<CredentialRequest>>,
    /// `network_context_factory_`.
    network_context_factory: NetworkContextFactory,
    /// Makes the dependencies of each new authenticator.
    make_deps: Rc<dyn Fn() -> EnclaveDeps>,
    /// The random source of the authenticators' IDs.
    rng: Rc<dyn SecureRandom>,
    /// The sequence of the discovery: `Start()` posts to it.
    queue: TaskQueue,
    weak_self: Weak<EnclaveAuthenticatorDiscovery>,
}

impl EnclaveAuthenticatorDiscovery {
    /// `EnclaveAuthenticatorDiscovery(ui_request_stream, network_context_factory)`.
    /// It connects to the request stream, so that each request makes an
    /// authenticator.
    pub fn new(
        ui_request_stream: EventStream<Box<CredentialRequest>>,
        network_context_factory: NetworkContextFactory,
        make_deps: Rc<dyn Fn() -> EnclaveDeps>,
        rng: Rc<dyn SecureRandom>,
        queue: TaskQueue,
    ) -> Rc<EnclaveAuthenticatorDiscovery> {
        let discovery = Rc::new_cyclic(|weak| EnclaveAuthenticatorDiscovery {
            base: FidoDiscoveryBase::new(FidoTransportProtocol::Internal),
            authenticators: RefCell::new(Vec::new()),
            ui_request_stream,
            network_context_factory,
            make_deps,
            rng,
            queue,
            weak_self: weak.clone(),
        });
        let weak = Rc::downgrade(&discovery);
        discovery.ui_request_stream.connect(Rc::new(move |request| {
            if let Some(discovery) = weak.upgrade() {
                discovery.on_ui_request(request);
            }
        }));
        discovery
    }

    /// `OnUIRequest(request)`: makes an authenticator for the request, and tells
    /// the observer that it was added.
    fn on_ui_request(&self, request: Box<CredentialRequest>) {
        let authenticator = Rc::new(EnclaveAuthenticator::new(
            request,
            Rc::clone(&self.network_context_factory),
            (self.make_deps)(),
            &*self.rng,
        ));
        self.authenticators
            .borrow_mut()
            .push(Rc::clone(&authenticator));
        if let Some(observer) = self.base.observer() {
            observer.authenticator_added(self, authenticator);
        }
    }

    /// `StartDiscovery()`: tells the observer that the discovery started. It
    /// has no authenticators yet.
    fn start_discovery(&self) {
        if let Some(observer) = self.base.observer() {
            observer.discovery_started(self, true, Vec::new());
        }
    }
}

impl FidoDiscovery<EnclaveAuthenticator> for EnclaveAuthenticatorDiscovery {
    fn base(&self) -> &FidoDiscoveryBase<EnclaveAuthenticator> {
        &self.base
    }

    /// `Start()`: posts `StartDiscovery()` to the task queue of the discovery.
    fn start(&self) {
        let weak = self.weak_self.clone();
        let _ = self.queue.post(move || {
            if let Some(discovery) = weak.upgrade() {
                discovery.start_discovery();
            }
        });
    }
}
