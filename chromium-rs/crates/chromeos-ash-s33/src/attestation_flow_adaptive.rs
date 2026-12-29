// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/attestation/attestation_flow_adaptive.{h,cc}`.
//!
//! [`AttestationFlowAdaptive`] tries the platform-side (integrated) flow first,
//! when the type decider says it is valid, and falls back to the other flow when
//! that fails.
//!
//! The C++ class moves its proxy and factory around with raw pointers and
//! `WeakPtr` callbacks. Here the state is in one [`Inner`] that the callbacks
//! hold only by a `Weak`. A flow may answer while the factory is borrowed, as
//! a synchronous test flow does. The next step then waits in a queue, and it
//! runs once the borrow is released, so the factory is never borrowed twice.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromeos_ash_s2::attestation_constants::{
    AttestationCertificateProfile, AttestationStatus, PrivacyCaType,
};
use chromeos_ash_s24::attestation_flow_status_reporter::AttestationFlowStatusReporter;
use chromeos_ash_s29::attestation_flow::messages::KeyType;
use chromeos_ash_s29::attestation_flow::{
    AttestationFlow, CertProfileSpecificData, CertificateCallback, DataCallback, FlowEnv,
    ProxyPresenceCallback, ServerProxy,
};
use chromeos_ash_s29::attestation_flow_factory::AttestationFlowFactory;
use chromium_base::metrics::Histograms;
use components_user_manager_s1::account_id::AccountId;

use crate::attestation_flow_type_decider::{
    AttestationFlowTypeCheckCallback, AttestationFlowTypeDecider,
};

/// The type decider of the flow. The C++ class has the decider as a base
/// that tests replace, so the flow takes it as a trait.
pub trait AttestationFlowTypeDeciderInterface {
    /// `CheckType`: checks if the default (integrated) flow is valid. The
    /// callback gets `true` when it is.
    fn check_type(
        &self,
        server_proxy: &dyn ServerProxy,
        reporter: Rc<RefCell<AttestationFlowStatusReporter>>,
        callback: AttestationFlowTypeCheckCallback,
    );
}

impl AttestationFlowTypeDeciderInterface for AttestationFlowTypeDecider {
    fn check_type(
        &self,
        server_proxy: &dyn ServerProxy,
        reporter: Rc<RefCell<AttestationFlowStatusReporter>>,
        callback: AttestationFlowTypeCheckCallback,
    ) {
        AttestationFlowTypeDecider::check_type(self, server_proxy, reporter, callback);
    }
}

/// The factory of the flows: the default flow, and the fallback that takes the
/// server proxy. The C++ class is `AttestationFlowFactory`, which the tests
/// replace.
pub trait AttestationFlowFactoryInterface {
    /// `Initialize`: hands over the server proxy.
    fn initialize(&mut self, server_proxy: Box<dyn ServerProxy>);

    /// `GetDefault`: the default (integrated) flow.
    fn get_default(&mut self) -> &dyn AttestationFlow;

    /// `GetFallback`: the fallback flow. `None` when it cannot be made.
    fn get_fallback(&mut self) -> Option<&dyn AttestationFlow>;
}

impl AttestationFlowFactoryInterface for AttestationFlowFactory {
    fn initialize(&mut self, server_proxy: Box<dyn ServerProxy>) {
        AttestationFlowFactory::initialize(self, server_proxy);
    }

    fn get_default(&mut self) -> &dyn AttestationFlow {
        AttestationFlowFactory::get_default(self)
    }

    fn get_fallback(&mut self) -> Option<&dyn AttestationFlow> {
        AttestationFlowFactory::get_fallback(self)
    }
}

/// The server proxy that the object keeps, and that the factory takes. Both
/// hold the same proxy.
struct SharedServerProxy(Rc<dyn ServerProxy>);

impl ServerProxy for SharedServerProxy {
    fn send_enroll_request(&self, request: &[u8], on_response: DataCallback) {
        self.0.send_enroll_request(request, on_response);
    }

    fn send_certificate_request(&self, request: &[u8], on_response: DataCallback) {
        self.0.send_certificate_request(request, on_response);
    }

    fn get_type(&self) -> PrivacyCaType {
        self.0.get_type()
    }

    fn check_if_any_proxy_present(&self, callback: ProxyPresenceCallback) {
        self.0.check_if_any_proxy_present(callback);
    }
}

/// `AttestationFlowAdaptive::GetCertificateParams`: the arguments of
/// `GetCertificate` except for the callback.
#[derive(Clone)]
struct GetCertificateParams {
    certificate_profile: AttestationCertificateProfile,
    account_id: AccountId,
    request_origin: String,
    force_new_key: bool,
    key_crypto_type: KeyType,
    key_name: String,
    profile_specific_data: Option<CertProfileSpecificData>,
}

/// A step of the flow, run with the object's state. The steps run one at a
/// time, see [`schedule`].
type Job = Box<dyn FnOnce(&Rc<Inner>)>;

/// The state of the object, which the callbacks reach through a `Weak`.
struct Inner {
    /// The histograms that the status reporter writes to.
    histograms: Histograms,
    /// `server_proxy_` and `raw_server_proxy_`: the proxy, kept until the
    /// factory takes it.
    server_proxy: Rc<dyn ServerProxy>,
    /// `attestation_flow_type_decider_`.
    type_decider: Box<dyn AttestationFlowTypeDeciderInterface>,
    /// `attestation_flow_factory_`.
    factory: RefCell<Box<dyn AttestationFlowFactoryInterface>>,
    /// `is_attestation_flow_initialized_`.
    is_attestation_flow_initialized: Cell<bool>,
    /// The steps that wait until the running step is done.
    jobs: RefCell<VecDeque<Job>>,
    /// Whether a step is running in [`schedule`].
    running: Cell<bool>,
}

/// Runs `job` after the running step, if any, is done. A step that calls
/// back into the flow while the factory is borrowed therefore never nests.
fn schedule(inner: &Rc<Inner>, job: Job) {
    inner.jobs.borrow_mut().push_back(job);
    if inner.running.replace(true) {
        return;
    }
    loop {
        let next = inner.jobs.borrow_mut().pop_front();
        match next {
            Some(job) => job(inner),
            None => break,
        }
    }
    inner.running.set(false);
}

/// `AttestationFlowAdaptive`: gets a certificate with the default flow when it
/// is valid, and with the fallback flow otherwise or when the default fails.
pub struct AttestationFlowAdaptive {
    inner: Rc<Inner>,
}

impl AttestationFlowAdaptive {
    /// The constructor of the C++ class: the default decider, and the default
    /// factory, which needs `env` and the `attestation-server` switch value.
    /// The status reporter writes to `histograms`, which the C++ class reads
    /// from the global ones.
    pub fn new(
        server_proxy: Box<dyn ServerProxy>,
        histograms: Histograms,
        env: FlowEnv,
        server_switch_value: &str,
    ) -> Self {
        Self::with_parts(
            server_proxy,
            histograms,
            Box::new(AttestationFlowTypeDecider::new()),
            Box::new(AttestationFlowFactory::new(env, server_switch_value)),
        )
    }

    /// The constructor that takes the type decider and the factory, which the
    /// tests replace.
    pub fn with_parts(
        server_proxy: Box<dyn ServerProxy>,
        histograms: Histograms,
        type_decider: Box<dyn AttestationFlowTypeDeciderInterface>,
        factory: Box<dyn AttestationFlowFactoryInterface>,
    ) -> Self {
        Self {
            inner: Rc::new(Inner {
                histograms,
                server_proxy: Rc::from(server_proxy),
                type_decider,
                factory: RefCell::new(factory),
                is_attestation_flow_initialized: Cell::new(false),
                jobs: RefCell::new(VecDeque::new()),
                running: Cell::new(false),
            }),
        }
    }
}

impl AttestationFlow for AttestationFlowAdaptive {
    /// `GetCertificate`: starts with checking if the platform-side flow is a
    /// valid option.
    fn get_certificate(
        &self,
        certificate_profile: AttestationCertificateProfile,
        account_id: &AccountId,
        request_origin: &str,
        force_new_key: bool,
        key_crypto_type: KeyType,
        key_name: &str,
        profile_specific_data: Option<CertProfileSpecificData>,
        callback: CertificateCallback,
    ) {
        let params = GetCertificateParams {
            certificate_profile,
            account_id: account_id.clone(),
            request_origin: request_origin.to_owned(),
            force_new_key,
            key_crypto_type,
            key_name: key_name.to_owned(),
            profile_specific_data,
        };
        let reporter = Rc::new(RefCell::new(AttestationFlowStatusReporter::new(
            self.inner.histograms.clone(),
        )));
        let weak = Rc::downgrade(&self.inner);
        let proxy = Rc::clone(&self.inner.server_proxy);
        self.inner.type_decider.check_type(
            &*proxy,
            Rc::clone(&reporter),
            Box::new(move |is_integrated_flow_possible| {
                if let Some(inner) = weak.upgrade() {
                    on_check_attestation_flow_type(
                        &inner,
                        params,
                        reporter,
                        callback,
                        is_integrated_flow_possible,
                    );
                }
            }),
        );
    }
}

/// `OnCheckAttestationFlowType`.
fn on_check_attestation_flow_type(
    inner: &Rc<Inner>,
    params: GetCertificateParams,
    reporter: Rc<RefCell<AttestationFlowStatusReporter>>,
    callback: CertificateCallback,
    is_integrated_flow_possible: bool,
) {
    // The C++ logs a warning when the integrated flow is skipped.
    start_get_certificate(
        inner,
        params,
        reporter,
        callback,
        is_integrated_flow_possible,
    );
}

/// `StartGetCertificate`: starts the default flow when it is valid, and the
/// fallback flow otherwise.
fn start_get_certificate(
    inner: &Rc<Inner>,
    params: GetCertificateParams,
    reporter: Rc<RefCell<AttestationFlowStatusReporter>>,
    callback: CertificateCallback,
    is_default_flow_valid: bool,
) {
    let weak = Rc::downgrade(inner);
    schedule(
        inner,
        Box::new(move |inner: &Rc<Inner>| {
            initialize_attestation_flow_factory(inner);
            let mut factory = inner.factory.borrow_mut();
            if !is_default_flow_valid {
                let Some(fallback) = factory.get_fallback() else {
                    panic!("the fallback attestation flow is missing");
                };
                // The C++ binds this callback with the WeakPtr too, so it does
                // not run once the object is gone.
                let fallback_weak = weak.clone();
                fallback.get_certificate(
                    params.certificate_profile,
                    &params.account_id,
                    &params.request_origin,
                    params.force_new_key,
                    params.key_crypto_type,
                    &params.key_name,
                    params.profile_specific_data.clone(),
                    Box::new(move |status, pem_certificate_chain| {
                        if fallback_weak.upgrade().is_some() {
                            on_get_certificate_with_fallback_flow(
                                reporter,
                                callback,
                                status,
                                pem_certificate_chain,
                            );
                        }
                    }),
                );
                return;
            }
            let default_flow = factory.get_default();
            let retry_params = params.clone();
            default_flow.get_certificate(
                params.certificate_profile,
                &params.account_id,
                &params.request_origin,
                params.force_new_key,
                params.key_crypto_type,
                &params.key_name,
                params.profile_specific_data.clone(),
                Box::new(move |status, pem_certificate_chain| {
                    if let Some(inner) = weak.upgrade() {
                        on_get_certificate_with_default_flow(
                            &inner,
                            retry_params,
                            reporter,
                            callback,
                            status,
                            pem_certificate_chain,
                        );
                    }
                }),
            );
        }),
    );
}

/// `InitializeAttestationFlowFactory`: hands the server proxy to the factory,
/// once. The flag is set first, as in the C++.
fn initialize_attestation_flow_factory(inner: &Rc<Inner>) {
    if inner.is_attestation_flow_initialized.replace(true) {
        return;
    }
    let proxy = SharedServerProxy(Rc::clone(&inner.server_proxy));
    inner.factory.borrow_mut().initialize(Box::new(proxy));
}

/// `OnGetCertificateWithDefaultFlow`: runs `callback` if the flow succeeded,
/// otherwise tries the fallback.
fn on_get_certificate_with_default_flow(
    inner: &Rc<Inner>,
    params: GetCertificateParams,
    reporter: Rc<RefCell<AttestationFlowStatusReporter>>,
    callback: CertificateCallback,
    status: AttestationStatus,
    pem_certificate_chain: String,
) {
    let success = status == AttestationStatus::Success;
    reporter.borrow_mut().on_default_flow_status(success);
    if success {
        callback(status, pem_certificate_chain);
        return;
    }
    // The C++ logs a warning with the status.
    start_get_certificate(inner, params, reporter, callback, false);
}

/// `OnGetCertificateWithFallbackFlow`: reports the fallback result to the
/// caller.
fn on_get_certificate_with_fallback_flow(
    reporter: Rc<RefCell<AttestationFlowStatusReporter>>,
    callback: CertificateCallback,
    status: AttestationStatus,
    pem_certificate_chain: String,
) {
    reporter
        .borrow_mut()
        .on_fallback_flow_status(status == AttestationStatus::Success);
    callback(status, pem_certificate_chain);
}
