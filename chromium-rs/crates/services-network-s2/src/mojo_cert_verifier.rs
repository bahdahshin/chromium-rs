// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/cert_verifier/mojo_cert_verifier.{h,cc}`.
//!
//! [`MojoCertVerifier`] implements [`CertVerifier`] by sending each request over
//! the `CertVerifierService` mojom interface. The C++ typemaps between the net
//! and mojom types are written here: [`request_params_to_mojom`],
//! [`certificate_to_mojom`], the result conversion and the enum maps.
//!
//! The certificate and the SCT conversions from mojom need a certificate
//! parser and an SCT type, which the workspace does not have yet, so the
//! caller supplies them as [`MojoCertTypemaps`].
//!
//! Difference from the C++: [`Request`] must be `Send`, but the mojo bindings
//! are single-threaded. The receiver of each request is therefore kept in a
//! thread-local table, and the request holds only its key. Dropping a request
//! on another thread does not cancel it.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::{Arc, Weak};
use std::thread::{self, ThreadId};

use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::services::network::public::mojom::cert_verifier_service::{
    CertVerifierConfig as MojomCertVerifierConfig, CertVerifierRequest, CertVerifierService,
    CertVerifierServiceClient, RequestParams as MojomRequestParams, URLLoaderFactoryConnector,
};
use chromium_mojom::services::network::public::mojom::cert_verify_result::CertVerifyResult as MojomCertVerifyResult;
use chromium_mojom::services::network::public::mojom::ct_policy_status::{
    CTPolicyCompliance as MojomCtPolicyCompliance,
    CTRequirementsStatus as MojomCtRequirementsStatus,
};
use chromium_mojom::services::network::public::mojom::network_param::NetLogSource as MojomNetLogSource;
use chromium_mojom::services::network::public::mojom::signed_certificate_timestamp_and_status::SignedCertificateTimestampAndStatus as MojomSignedCertificateTimestampAndStatus;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::x509_certificate::X509Certificate as MojomX509Certificate;
use net_base_s2::net_error_list::{ERR_ABORTED, ERR_IO_PENDING};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_cert_s1::cert_verifier::{
    CertVerifier, Config, Observer, Request, RequestParams, VerifiedCertCallback,
};
use net_cert_s2::cert_status_flags::CERT_STATUS_INVALID;
use net_cert_s2::cert_verify_result::CertVerifyResult;
use net_cert_s2::ct_policy_status::CtRequirementsStatus;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log_source::NetLogSource;
use net_ssl_s1::ct_policy_status::CtPolicyCompliance;
use net_ssl_s1::signed_certificate_timestamp_and_status::SignedCertificateTimestampAndStatusList;
use net_ssl_s1::x509_certificate::X509Certificate;

/// The conversions that the C++ typemaps do for certificates and SCTs.
pub trait MojoCertTypemaps {
    /// The mojom certificate as a net certificate. `None` if it does not parse.
    fn certificate_from_mojom(
        &self,
        certificate: MojomX509Certificate,
    ) -> Option<Arc<dyn X509Certificate>>;

    /// The mojom SCTs as the net list.
    fn signed_certificate_timestamps_from_mojom(
        &self,
        scts: Vec<MojomSignedCertificateTimestampAndStatus>,
    ) -> SignedCertificateTimestampAndStatusList;
}

/// `MojoCertVerifier::ReconnectURLLoaderFactory`: called when the service asks
/// for a new URL loader factory.
pub type ReconnectURLLoaderFactory = Rc<dyn Fn(PendingReceiver<dyn URLLoaderFactory>)>;

/// The mojom form of a net certificate: the leaf, then the intermediates.
/// A certificate without buffers gives an empty leaf.
pub fn certificate_to_mojom(certificate: &dyn X509Certificate) -> MojomX509Certificate {
    let mut buffers = certificate
        .cert_buffers()
        .iter()
        .map(|buffer| buffer.bytes().to_vec());
    let cert = buffers.next().unwrap_or_default();
    MojomX509Certificate {
        cert,
        intermediates: buffers.collect(),
    }
}

/// The mojom form of `RequestParams`, which the C++ typemap writes. The
/// certificate of the default value is empty.
pub fn request_params_to_mojom(params: &RequestParams) -> MojomRequestParams {
    MojomRequestParams {
        certificate: params
            .certificate()
            .map(|certificate| certificate_to_mojom(certificate.as_ref()))
            .unwrap_or_default(),
        hostname: params.hostname().to_owned(),
        flags: params.flags(),
        ocsp_response: params.ocsp_response().to_vec(),
        sct_list: params.sct_list().to_vec(),
    }
}

/// The mojom form of a net log source.
fn net_log_source_to_mojom(source: &NetLogSource) -> MojomNetLogSource {
    MojomNetLogSource {
        source_type: source.r#type as u32,
        source_id: source.id,
        start_time: source.start_time,
    }
}

fn ct_policy_compliance_from_mojom(status: MojomCtPolicyCompliance) -> CtPolicyCompliance {
    match status {
        MojomCtPolicyCompliance::kCtPolicyCompliesViaScts => CtPolicyCompliance::CompliesViaScts,
        MojomCtPolicyCompliance::kCtPolicyNotEnoughScts => CtPolicyCompliance::NotEnoughScts,
        MojomCtPolicyCompliance::kCtPolicyNotDiverseScts => CtPolicyCompliance::NotDiverseScts,
        MojomCtPolicyCompliance::kCtPolicyBuildNotTimely => CtPolicyCompliance::BuildNotTimely,
        MojomCtPolicyCompliance::kCtPolicyComplianceDetailsNotAvailable => {
            CtPolicyCompliance::ComplianceDetailsNotAvailable
        }
    }
}

fn ct_requirements_status_from_mojom(status: MojomCtRequirementsStatus) -> CtRequirementsStatus {
    match status {
        MojomCtRequirementsStatus::kNotRequired => CtRequirementsStatus::NotRequired,
        MojomCtRequirementsStatus::kRequirementsMet => CtRequirementsStatus::RequirementsMet,
        MojomCtRequirementsStatus::kRequirementsNotMet => CtRequirementsStatus::RequirementsNotMet,
        MojomCtRequirementsStatus::kRequirementOverridden => {
            CtRequirementsStatus::RequirementOverridden
        }
        MojomCtRequirementsStatus::kRequirementOverriddenAppliesAcrossNames => {
            CtRequirementsStatus::RequirementOverriddenAppliesAcrossNames
        }
    }
}

/// The net result of a mojom `CertVerifyResult`. The certificate and the SCTs
/// go through the typemaps. `None` if there is a certificate that cannot be
/// converted.
fn result_from_mojom(
    typemaps: &dyn MojoCertTypemaps,
    result: MojomCertVerifyResult,
) -> Option<CertVerifyResult> {
    let verified_cert = match result.verified_cert {
        Some(certificate) => Some(typemaps.certificate_from_mojom(certificate)?),
        None => None,
    };
    Some(CertVerifyResult {
        verified_cert,
        cert_status: result.cert_status,
        public_key_hashes: result
            .public_key_hashes
            .into_iter()
            .map(|hash| hash.data)
            .collect(),
        is_issued_by_known_root: result.is_issued_by_known_root,
        ocsp_result: result.ocsp_result,
        scts: typemaps.signed_certificate_timestamps_from_mojom(result.scts),
        policy_compliance: ct_policy_compliance_from_mojom(result.policy_compliance),
        ct_requirement_status: ct_requirements_status_from_mojom(result.ct_requirement_status),
        crs_root_id: result.crs_root_id,
    })
}

/// The observers, as the C++ `ObserverList` keeps them. The list holds weak
/// references, and the notification takes a snapshot, so that an observer can
/// add or remove observers while it is notified.
#[derive(Default)]
struct ObserverList {
    observers: RefCell<Vec<Weak<dyn Observer>>>,
}

impl ObserverList {
    fn add(&self, observer: &Arc<dyn Observer>) {
        let weak = Arc::downgrade(observer);
        let mut observers = self.observers.borrow_mut();
        if !observers.iter().any(|known| Weak::ptr_eq(known, &weak)) {
            observers.push(weak);
        }
    }

    fn remove(&self, observer: &Arc<dyn Observer>) {
        let weak = Arc::downgrade(observer);
        self.observers
            .borrow_mut()
            .retain(|known| !Weak::ptr_eq(known, &weak));
    }

    fn snapshot(&self) -> Vec<Arc<dyn Observer>> {
        self.observers
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect()
    }
}

/// The `CertVerifierServiceClient` that the service calls back. Its
/// notifications go to the observers.
struct ClientTarget {
    observers: Rc<ObserverList>,
}

impl CertVerifierServiceClient for ClientTarget {
    fn on_cert_verifier_changed(&self) {
        for observer in self.observers.snapshot() {
            observer.on_cert_verifier_changed();
        }
    }
}

/// The `URLLoaderFactoryConnector` that the service uses to reconnect.
struct ReconnectorTarget {
    reconnector: ReconnectURLLoaderFactory,
}

impl URLLoaderFactoryConnector for ReconnectorTarget {
    fn create_url_loader_factory(&self, url_loader_factory: PendingReceiver<dyn URLLoaderFactory>) {
        (self.reconnector)(url_loader_factory);
    }
}

thread_local! {
    /// The receivers of the requests in progress on this thread. A receiver
    /// stays here until its request is dropped, which closes the pipe.
    static PENDING_REQUESTS: RefCell<BTreeMap<u64, Receiver<dyn CertVerifierRequest>>> =
        RefCell::new(BTreeMap::new());
    /// The key of the next request on this thread.
    static NEXT_REQUEST_ID: Cell<u64> = const { Cell::new(0) };
}

/// The state of one request, which its target and its disconnect handler share.
struct RequestState {
    /// The certificate being verified. The result of a disconnected request
    /// holds it.
    certificate: Option<Arc<dyn X509Certificate>>,
    /// The caller's result. The C++ code writes through a pointer, which an
    /// asynchronous completion cannot hold, so the result is shared here.
    verify_result: Rc<RefCell<CertVerifyResult>>,
    /// The C++ `completion_callback_`. It is `None` once the request has
    /// completed or been disconnected.
    completion: RefCell<Option<CompletionOnceCallback>>,
}

/// `CertVerifierRequestImpl`: the `CertVerifierRequest` that the service
/// answers.
struct RequestTarget {
    state: Rc<RequestState>,
    typemaps: Rc<dyn MojoCertTypemaps>,
}

impl CertVerifierRequest for RequestTarget {
    fn complete(&self, result: MojomCertVerifyResult, net_error: i32) {
        let Some(converted) = result_from_mojom(self.typemaps.as_ref(), result) else {
            // In C++, mojo rejects the message and closes the pipe.
            disconnect_request(&self.state);
            return;
        };
        let Some(callback) = self.state.completion.take() else {
            // The C++ code DCHECKs that it is not called twice.
            return;
        };
        *self.state.verify_result.borrow_mut() = converted;
        callback(net_error);
    }
}

/// `CertVerifierRequestImpl::DisconnectRequest`: the service went away before
/// it answered, so the request is aborted.
fn disconnect_request(state: &RequestState) {
    let Some(callback) = state.completion.take() else {
        return;
    };
    *state.verify_result.borrow_mut() = CertVerifyResult {
        verified_cert: state.certificate.clone(),
        cert_status: CERT_STATUS_INVALID,
        ..CertVerifyResult::default()
    };
    callback(ERR_ABORTED);
}

/// The `CertVerifier::Request` of a verification. Dropping it cancels the
/// request, which closes its receiver.
struct MojoRequest {
    id: u64,
    thread: ThreadId,
}

impl Request for MojoRequest {}

impl Drop for MojoRequest {
    fn drop(&mut self) {
        if thread::current().id() != self.thread {
            // The receiver is on another thread, so this cannot reach it.
            return;
        }
        // `try_with` because a request can be dropped while the thread's
        // storage is being destroyed. Then the table is gone with its receivers.
        let receiver = PENDING_REQUESTS
            .try_with(|pending| pending.borrow_mut().remove(&self.id))
            .ok()
            .flatten();
        // Dropped after the borrow ends, because closing the pipe can run code.
        drop(receiver);
    }
}

/// `MojoCertVerifier`: a `CertVerifier` that asks the `CertVerifierService`.
pub struct MojoCertVerifier {
    typemaps: Rc<dyn MojoCertTypemaps>,
    task_queue: TaskQueue,
    mojo_cert_verifier: Remote<dyn CertVerifierService>,
    /// The `client_receiver_` of C++. It receives the service's notifications.
    _client_receiver: Receiver<dyn CertVerifierServiceClient>,
    /// The `MojoReconnector` of C++, which serves the reconnection.
    _reconnector: Receiver<dyn URLLoaderFactoryConnector>,
    observers: Rc<ObserverList>,
}

impl MojoCertVerifier {
    /// `MojoCertVerifier(mojo_cert_verifier, client_receiver,
    /// url_loader_factory, reconnector)`. It asks the service to use
    /// `url_loader_factory`, and to reconnect through `reconnector` if the
    /// factory is lost.
    pub fn new(
        typemaps: Rc<dyn MojoCertTypemaps>,
        task_queue: TaskQueue,
        mojo_cert_verifier: PendingRemote<dyn CertVerifierService>,
        client_receiver: PendingReceiver<dyn CertVerifierServiceClient>,
        url_loader_factory: PendingRemote<dyn URLLoaderFactory>,
        reconnector: ReconnectURLLoaderFactory,
    ) -> Self {
        let observers = Rc::new(ObserverList::default());
        let client_receiver = client_receiver.bind(Rc::new(ClientTarget {
            observers: Rc::clone(&observers),
        }));
        let (reconnector_remote, reconnector_receiver) =
            pipe::<dyn URLLoaderFactoryConnector>(&task_queue);
        let reconnector_receiver =
            reconnector_receiver.bind(Rc::new(ReconnectorTarget { reconnector }));
        let mojo_cert_verifier = mojo_cert_verifier.bind();
        mojo_cert_verifier.call(move |service| {
            service.enable_network_access(url_loader_factory, Some(reconnector_remote));
        });
        Self {
            typemaps,
            task_queue,
            mojo_cert_verifier,
            _client_receiver: client_receiver,
            _reconnector: reconnector_receiver,
            observers,
        }
    }

    /// `FlushForTesting()`. It runs the posted tasks until none is due, so that
    /// the requests and replies that were sent before are delivered. The C++
    /// version runs only the messages of the one pipe.
    pub fn flush_for_testing(&self) {
        self.task_queue.run_until_idle();
    }
}

impl CertVerifier for MojoCertVerifier {
    /// The result that the caller reads after the completion. The request
    /// writes it, so it is shared.
    type VerifyResult = Rc<RefCell<CertVerifyResult>>;

    fn verify(
        &self,
        params: &RequestParams,
        verify_result: &mut Self::VerifyResult,
        callback: CompletionOnceCallback,
        out_req: &mut Option<Box<dyn Request>>,
        net_log: &NetLogWithSource<'_>,
    ) -> i32 {
        let (request_remote, request_receiver) = pipe::<dyn CertVerifierRequest>(&self.task_queue);
        let mojom_params = request_params_to_mojom(params);
        let source = net_log_source_to_mojom(net_log.source());
        self.mojo_cert_verifier.call(move |service| {
            service.verify(mojom_params, source, request_remote);
        });

        let state = Rc::new(RequestState {
            certificate: params.certificate().cloned(),
            verify_result: Rc::clone(verify_result),
            completion: RefCell::new(Some(callback)),
        });
        let target = Rc::new(RequestTarget {
            state: Rc::clone(&state),
            typemaps: Rc::clone(&self.typemaps),
        });
        let receiver = request_receiver.bind(target);
        receiver.set_disconnect_handler(move || disconnect_request(&state));

        let id = NEXT_REQUEST_ID.with(|next| {
            let id = next.get();
            next.set(id.wrapping_add(1));
            id
        });
        PENDING_REQUESTS.with(|pending| pending.borrow_mut().insert(id, receiver));
        let request: Box<dyn Request> = Box::new(MojoRequest {
            id,
            thread: thread::current().id(),
        });
        *out_req = Some(request);
        ERR_IO_PENDING
    }

    fn verify_2qwac_binding(
        &self,
        binding: &str,
        hostname: &str,
        tls_cert: &Arc<dyn X509Certificate>,
        callback: VerifiedCertCallback,
        net_log: &NetLogWithSource<'_>,
    ) {
        let binding = binding.to_owned();
        let hostname = hostname.to_owned();
        let tls_certificate = certificate_to_mojom(tls_cert.as_ref());
        let source = net_log_source_to_mojom(net_log.source());
        let typemaps = Rc::clone(&self.typemaps);
        self.mojo_cert_verifier.call(move |service| {
            service.verify2_qwac_binding(
                binding,
                hostname,
                tls_certificate,
                source,
                Box::new(move |certificate: Option<MojomX509Certificate>| {
                    callback(
                        certificate
                            .and_then(|certificate| typemaps.certificate_from_mojom(certificate)),
                    );
                }),
            );
        });
    }

    fn set_config(&self, config: &Config) {
        let mojom_config = MojomCertVerifierConfig {
            enable_rev_checking: config.enable_rev_checking,
            require_rev_checking_local_anchors: config.require_rev_checking_local_anchors,
        };
        self.mojo_cert_verifier.call(move |service| {
            service.set_config(mojom_config);
        });
    }

    fn add_observer(&self, observer: &Arc<dyn Observer>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Arc<dyn Observer>) {
        self.observers.remove(observer);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

    use chromium_base::time::Time;
    use chromium_mojom::services::network::public::mojom::cert_verify_result::CertVerifyResult as MojomResult;
    use chromium_mojom::services::network::public::mojom::ct_policy_status::{
        CTPolicyCompliance as MojomPolicy, CTRequirementsStatus as MojomRequirements,
    };
    use chromium_mojom::services::network::public::mojom::hash_value::SHA256HashValue as MojomHash;
    use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory as UrlLoaderFactoryTrait;
    use net_base_s2::net_error_list::ERR_CERT_INVALID;
    use net_cert_s2::cert_status_flags::{
        CERT_STATUS_AUTHORITY_INVALID, CERT_STATUS_COMMON_NAME_INVALID,
    };
    use net_log_s1::net_log::NetLog;
    use net_log_s1::net_log_source_type::NetLogSourceType;
    use net_ssl_s1::x509_certificate::{CertPrincipal, CryptoBuffer, SignatureAlgorithm};
    use third_party_api::crypto::{Digest, HashKind};

    use super::*;

    /// The expected error of the responses of the tests.
    const EXPECTED_NET_ERROR: i32 = ERR_CERT_INVALID;
    /// The expected certificate status of the responses of the tests.
    const EXPECTED_CERT_STATUS: u32 = CERT_STATUS_INVALID;

    #[derive(Debug)]
    struct FakeBuffer(Vec<u8>);

    impl CryptoBuffer for FakeBuffer {
        fn bytes(&self) -> &[u8] {
            &self.0
        }
    }

    /// A certificate that holds only its buffers. No X.509 parser is in the
    /// workspace. The tests check the bytes that cross the mojom boundary.
    #[derive(Debug)]
    struct FakeCert {
        buffers: Vec<Arc<dyn CryptoBuffer>>,
        principal: CertPrincipal,
    }

    impl FakeCert {
        fn create(leaf: &[u8], intermediates: &[&[u8]]) -> Arc<dyn X509Certificate> {
            let buffers = std::iter::once(leaf)
                .chain(intermediates.iter().copied())
                .map(|bytes| Arc::new(FakeBuffer(bytes.to_vec())) as Arc<dyn CryptoBuffer>)
                .collect();
            Arc::new(Self {
                buffers,
                principal: CertPrincipal::default(),
            })
        }
    }

    impl X509Certificate for FakeCert {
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
            Time::UNIX_EPOCH
        }
        fn valid_expiry(&self) -> Time {
            Time::UNIX_EPOCH
        }
        fn signature_algorithm(&self) -> Option<SignatureAlgorithm> {
            None
        }
        fn set_valid_start_for_testing(&mut self, _time: Time) {}
        fn set_valid_expiry_for_testing(&mut self, _time: Time) {}
        fn cert_buffer(&self) -> &Arc<dyn CryptoBuffer> {
            &self.buffers[0]
        }
        fn cert_buffers(&self) -> &[Arc<dyn CryptoBuffer>] {
            &self.buffers
        }
        fn equals_excluding_chain(&self, other: &dyn X509Certificate) -> bool {
            self.cert_buffer().bytes() == other.cert_buffer().bytes()
        }
        fn equals_including_chain(&self, other: &dyn X509Certificate) -> bool {
            self.cert_buffers()
                .iter()
                .map(|buffer| buffer.bytes())
                .eq(other.cert_buffers().iter().map(|buffer| buffer.bytes()))
        }
        fn has_expired(&self) -> bool {
            false
        }
        fn verify_name_match(&self, _hostname: &str) -> bool {
            true
        }
    }

    /// A digest whose hash is the input. Equal keys mean equal inputs, which is
    /// all the tests need from the SHA-256 of the request key.
    struct IdentityDigest;

    impl Digest for IdentityDigest {
        fn hash(&self, _kind: HashKind, data: &[u8]) -> Vec<u8> {
            data.to_vec()
        }
        fn hmac(&self, _kind: HashKind, _key: &[u8], _data: &[u8]) -> Vec<u8> {
            unreachable!("RequestParams hashes with SHA-256 only")
        }
        fn hkdf(
            &self,
            _kind: HashKind,
            _secret: &[u8],
            _salt: &[u8],
            _info: &[u8],
            _len: usize,
        ) -> Vec<u8> {
            unreachable!("RequestParams hashes with SHA-256 only")
        }
    }

    struct FakeTypemaps;

    impl MojoCertTypemaps for FakeTypemaps {
        fn certificate_from_mojom(
            &self,
            certificate: MojomX509Certificate,
        ) -> Option<Arc<dyn X509Certificate>> {
            let intermediates: Vec<&[u8]> = certificate
                .intermediates
                .iter()
                .map(Vec::as_slice)
                .collect();
            // An empty certificate stands for one that cannot be parsed.
            if certificate.cert.is_empty() {
                return None;
            }
            Some(FakeCert::create(&certificate.cert, &intermediates))
        }

        fn signed_certificate_timestamps_from_mojom(
            &self,
            scts: Vec<MojomSignedCertificateTimestampAndStatus>,
        ) -> SignedCertificateTimestampAndStatusList {
            assert!(scts.is_empty(), "the tests use no SCTs");
            Vec::new()
        }
    }

    #[test]
    fn unreadable_certificate_aborts_the_request() {
        let error = Rc::new(Cell::new(0));
        let error_out = Rc::clone(&error);
        let verify_result = Rc::new(RefCell::new(CertVerifyResult::default()));
        let target = RequestTarget {
            state: Rc::new(RequestState {
                certificate: Some(test_cert()),
                verify_result: Rc::clone(&verify_result),
                completion: RefCell::new(Some(Box::new(move |result| error_out.set(result)))),
            }),
            typemaps: Rc::new(FakeTypemaps),
        };
        let mut result = result_to_mojom(&CertVerifyResult::default());
        result.verified_cert = Some(MojomX509Certificate::default());
        // The service says that the certificate is valid.
        target.complete(result, 0);
        assert_eq!(error.get(), ERR_ABORTED);
        assert_eq!(verify_result.borrow().cert_status, CERT_STATUS_INVALID);
    }

    fn test_cert() -> Arc<dyn X509Certificate> {
        FakeCert::create(b"ok_cert", &[])
    }

    fn hash(first_byte: u8) -> net_base_s2::hash_value::SHA256HashValue {
        let mut data = [0u8; 32];
        data[0] = first_byte;
        data
    }

    fn dummy_params() -> RequestParams {
        RequestParams::new(&IdentityDigest, test_cert(), "example.com", 0, &[], &[])
    }

    fn policy_to_mojom(status: CtPolicyCompliance) -> MojomPolicy {
        match status {
            CtPolicyCompliance::CompliesViaScts => MojomPolicy::kCtPolicyCompliesViaScts,
            CtPolicyCompliance::NotEnoughScts => MojomPolicy::kCtPolicyNotEnoughScts,
            CtPolicyCompliance::NotDiverseScts => MojomPolicy::kCtPolicyNotDiverseScts,
            CtPolicyCompliance::BuildNotTimely => MojomPolicy::kCtPolicyBuildNotTimely,
            CtPolicyCompliance::ComplianceDetailsNotAvailable => {
                MojomPolicy::kCtPolicyComplianceDetailsNotAvailable
            }
        }
    }

    fn requirements_to_mojom(status: CtRequirementsStatus) -> MojomRequirements {
        match status {
            CtRequirementsStatus::NotRequired => MojomRequirements::kNotRequired,
            CtRequirementsStatus::RequirementsMet => MojomRequirements::kRequirementsMet,
            CtRequirementsStatus::RequirementsNotMet => MojomRequirements::kRequirementsNotMet,
            CtRequirementsStatus::RequirementOverridden => {
                MojomRequirements::kRequirementOverridden
            }
            CtRequirementsStatus::RequirementOverriddenAppliesAcrossNames => {
                MojomRequirements::kRequirementOverriddenAppliesAcrossNames
            }
        }
    }

    /// The mojom result of a net result, as the service sends it. The tests
    /// use no SCTs, so the list is empty.
    fn result_to_mojom(result: &CertVerifyResult) -> MojomResult {
        assert!(result.scts.is_empty(), "the tests use no SCTs");
        MojomResult {
            verified_cert: result
                .verified_cert
                .as_ref()
                .map(|certificate| certificate_to_mojom(certificate.as_ref())),
            cert_status: result.cert_status,
            public_key_hashes: result
                .public_key_hashes
                .iter()
                .map(|hash| MojomHash { data: *hash })
                .collect(),
            is_issued_by_known_root: result.is_issued_by_known_root,
            ocsp_result: result.ocsp_result.clone(),
            scts: Vec::new(),
            policy_compliance: policy_to_mojom(result.policy_compliance),
            ct_requirement_status: requirements_to_mojom(result.ct_requirement_status),
            crs_root_id: result.crs_root_id,
        }
    }

    fn net_source_from_mojom(source: MojomNetLogSource) -> Option<NetLogSource> {
        let source_type = NetLogSourceType::ALL
            .iter()
            .copied()
            .find(|candidate| *candidate as u32 == source.source_type)?;
        Some(NetLogSource::with_start_time(
            source_type,
            source.source_id,
            source.start_time,
        ))
    }

    /// The `DummyCVService` of the test. It records the requests and their
    /// sources, and the configuration and the reconnector that it gets.
    struct DummyCvService {
        typemaps: FakeTypemaps,
        received_requests:
            RefCell<BTreeMap<RequestParams, Option<Remote<dyn CertVerifierRequest>>>>,
        received_netlogsources: RefCell<BTreeMap<RequestParams, NetLogSource>>,
        config: RefCell<MojomCertVerifierConfig>,
        reconnector: RefCell<Option<Remote<dyn URLLoaderFactoryConnector>>>,
    }

    impl CertVerifierService for DummyCvService {
        fn enable_network_access(
            &self,
            _url_loader_factory: PendingRemote<dyn UrlLoaderFactoryTrait>,
            reconnector: Option<PendingRemote<dyn URLLoaderFactoryConnector>>,
        ) {
            *self.reconnector.borrow_mut() = reconnector.map(PendingRemote::bind);
        }

        fn verify(
            &self,
            params: MojomRequestParams,
            net_log_source: MojomNetLogSource,
            cert_verifier_request: PendingRemote<dyn CertVerifierRequest>,
        ) {
            let certificate = self
                .typemaps
                .certificate_from_mojom(params.certificate)
                .expect("the test certificate parses");
            let key = RequestParams::new(
                &IdentityDigest,
                certificate,
                &params.hostname,
                params.flags,
                &params.ocsp_response,
                &params.sct_list,
            );
            assert!(
                !self.received_requests.borrow().contains_key(&key),
                "the same request was sent twice"
            );
            let source = net_source_from_mojom(net_log_source).expect("the source type is known");
            self.received_netlogsources
                .borrow_mut()
                .insert(key.clone(), source);
            self.received_requests
                .borrow_mut()
                .insert(key, Some(cert_verifier_request.bind()));
        }

        fn verify2_qwac_binding(
            &self,
            _binding: String,
            _hostname: String,
            _tls_certificate: MojomX509Certificate,
            _net_log_source: MojomNetLogSource,
            _callback: Box<dyn FnOnce(Option<MojomX509Certificate>)>,
        ) {
            panic!("Verify2QwacBinding is not expected in these tests");
        }

        fn set_config(&self, config: MojomCertVerifierConfig) {
            *self.config.borrow_mut() = config;
        }
    }

    /// `CertVerifierObserverWaiter`: records the notification.
    #[derive(Default)]
    struct ChangedObserver {
        changed: AtomicBool,
    }

    impl Observer for ChangedObserver {
        fn on_cert_verifier_changed(&self) {
            self.changed.store(true, Ordering::SeqCst);
        }
    }

    /// The fixture of `MojoCertVerifierTest`.
    struct Fixture {
        queue: TaskQueue,
        service: Rc<DummyCvService>,
        service_receiver: Option<Receiver<dyn CertVerifierService>>,
        client: Remote<dyn CertVerifierServiceClient>,
        verifier: MojoCertVerifier,
        reconnect_cb: Rc<RefCell<Option<ReconnectURLLoaderFactory>>>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let service = Rc::new(DummyCvService {
                typemaps: FakeTypemaps,
                received_requests: RefCell::new(BTreeMap::new()),
                received_netlogsources: RefCell::new(BTreeMap::new()),
                config: RefCell::new(MojomCertVerifierConfig::default()),
                reconnector: RefCell::new(None),
            });
            let (service_remote, service_pending_receiver) =
                pipe::<dyn CertVerifierService>(&queue);
            let service_receiver =
                service_pending_receiver.bind(Rc::clone(&service) as Rc<dyn CertVerifierService>);
            let (client_remote, client_receiver) = pipe::<dyn CertVerifierServiceClient>(&queue);
            let client = client_remote.bind();
            // The factory is bound but never connected, as in the C++ test.
            let (url_loader_factory, _) = pipe::<dyn UrlLoaderFactoryTrait>(&queue);
            let reconnect_cb: Rc<RefCell<Option<ReconnectURLLoaderFactory>>> =
                Rc::new(RefCell::new(None));
            let reconnect_cb_for_verifier = Rc::clone(&reconnect_cb);
            let reconnector: ReconnectURLLoaderFactory = Rc::new(move |receiver| {
                let callback = reconnect_cb_for_verifier.borrow().clone();
                if let Some(callback) = callback {
                    callback(receiver);
                }
            });
            let verifier = MojoCertVerifier::new(
                Rc::new(FakeTypemaps),
                queue.clone(),
                service_remote,
                client_receiver,
                url_loader_factory,
                reconnector,
            );
            // Any mojom requests in the constructor run here.
            verifier.flush_for_testing();
            Self {
                queue,
                service,
                service_receiver: Some(service_receiver),
                client,
                verifier,
                reconnect_cb,
            }
        }

        fn run_until_idle(&self) {
            self.queue.run_until_idle();
        }

        fn respond_with_result(
            &self,
            params: &RequestParams,
            result: &CertVerifyResult,
            net_error: i32,
        ) {
            let mojom_result = result_to_mojom(result);
            let received = self.service.received_requests.borrow();
            let remote = received
                .get(params)
                .and_then(Option::as_ref)
                .expect("the request was received");
            remote.call(move |request| request.complete(mojom_result, net_error));
        }

        fn respond(&self, params: &RequestParams) {
            let result = CertVerifyResult {
                cert_status: EXPECTED_CERT_STATUS,
                ..CertVerifyResult::default()
            };
            self.respond_with_result(params, &result, EXPECTED_NET_ERROR);
        }

        fn did_request_disconnect(&self, params: &RequestParams) -> bool {
            let received = self.service.received_requests.borrow();
            match received.get(params) {
                None => panic!("the request was not received"),
                Some(remote) => remote.as_ref().is_none_or(|remote| !remote.is_connected()),
            }
        }

        fn disconnect_request(&self, params: &RequestParams) {
            let remote = self
                .service
                .received_requests
                .borrow_mut()
                .get_mut(params)
                .and_then(Option::take);
            assert!(remote.is_some(), "the request was received");
            // Dropped after the borrow ends, because closing can run code.
            drop(remote);
        }

        fn simulate_cv_service_disconnect(&mut self) {
            self.service_receiver = None;
        }

        fn expect_received_netlogsource(&self, params: &RequestParams, source: &NetLogSource) {
            let received = self.service.received_netlogsources.borrow();
            let received = received.get(params).expect("the source was received");
            assert_eq!(received.r#type, source.r#type);
            assert_eq!(received.id, source.id);
            assert_eq!(received.start_time, source.start_time);
        }

        fn simulate_client_on_cert_verifier_changed(&self) {
            self.client.call(|client| client.on_cert_verifier_changed());
        }

        fn set_reconnect_cb(&self, callback: ReconnectURLLoaderFactory) {
            *self.reconnect_cb.borrow_mut() = Some(callback);
        }
    }

    /// The completion of a verification. It records the net error.
    fn recording_callback() -> (Rc<Cell<Option<i32>>>, CompletionOnceCallback) {
        let recorded = Rc::new(Cell::new(None));
        let recorded_for_callback = Rc::clone(&recorded);
        let callback: CompletionOnceCallback = Box::new(move |net_error| {
            recorded_for_callback.set(Some(net_error));
        });
        (recorded, callback)
    }

    #[test]
    fn basic_verify() {
        let fx = Fixture::new();
        let params = dummy_params();
        let net_log_object = NetLog::new();
        let net_log =
            NetLogWithSource::make(Some(&net_log_object), NetLogSourceType::CertVerifierJob);
        let result = Rc::new(RefCell::new(CertVerifyResult::default()));
        let (recorded, callback) = recording_callback();
        let mut request: Option<Box<dyn Request>> = None;

        let mut shared_result = Rc::clone(&result);
        let net_error = fx.verifier.verify(
            &params,
            &mut shared_result,
            callback,
            &mut request,
            &net_log,
        );
        assert_eq!(net_error, ERR_IO_PENDING);

        // Handle the mojom request.
        fx.run_until_idle();

        let sent_result = CertVerifyResult {
            cert_status: CERT_STATUS_AUTHORITY_INVALID | CERT_STATUS_COMMON_NAME_INVALID,
            public_key_hashes: vec![hash(2), hash(1), hash(3)],
            ..CertVerifyResult::default()
        };
        let sent_net_error = CERT_STATUS_AUTHORITY_INVALID as i32;
        fx.respond_with_result(&params, &sent_result, sent_net_error);
        fx.run_until_idle();

        assert_eq!(recorded.get(), Some(sent_net_error));
        assert_eq!(result.borrow().cert_status, sent_result.cert_status);
        assert_eq!(
            result.borrow().public_key_hashes,
            sent_result.public_key_hashes
        );
        fx.expect_received_netlogsource(&params, net_log.source());
        drop(request);
    }

    /// Like `basic_verify`, but with a different NetLogSourceType, to check that
    /// it is passed through.
    #[test]
    fn basic_verify_other_net_log_source_type() {
        let fx = Fixture::new();
        let params = dummy_params();
        let net_log_object = NetLog::new();
        let net_log = NetLogWithSource::make(Some(&net_log_object), NetLogSourceType::Socket);
        let result = Rc::new(RefCell::new(CertVerifyResult::default()));
        let (recorded, callback) = recording_callback();
        let mut request: Option<Box<dyn Request>> = None;

        let mut shared_result = Rc::clone(&result);
        let net_error = fx.verifier.verify(
            &params,
            &mut shared_result,
            callback,
            &mut request,
            &net_log,
        );
        assert_eq!(net_error, ERR_IO_PENDING);
        fx.run_until_idle();

        fx.respond(&params);
        fx.run_until_idle();

        assert_eq!(recorded.get(), Some(EXPECTED_NET_ERROR));
        assert_eq!(result.borrow().cert_status, EXPECTED_CERT_STATUS);
        fx.expect_received_netlogsource(&params, net_log.source());
        drop(request);
    }

    /// Like `basic_verify`, but the request is disconnected right after the
    /// response. The disconnection must not be handled as a second result.
    #[test]
    fn basic_verify_and_request_disconnection() {
        let fx = Fixture::new();
        let params = dummy_params();
        let net_log_object = NetLog::new();
        let net_log =
            NetLogWithSource::make(Some(&net_log_object), NetLogSourceType::CertVerifierJob);
        let result = Rc::new(RefCell::new(CertVerifyResult::default()));
        let (recorded, callback) = recording_callback();
        let mut request: Option<Box<dyn Request>> = None;

        let mut shared_result = Rc::clone(&result);
        let net_error = fx.verifier.verify(
            &params,
            &mut shared_result,
            callback,
            &mut request,
            &net_log,
        );
        assert_eq!(net_error, ERR_IO_PENDING);
        fx.run_until_idle();

        fx.respond(&params);
        // Disconnect the request right after responding to it.
        fx.disconnect_request(&params);
        fx.run_until_idle();

        assert_eq!(recorded.get(), Some(EXPECTED_NET_ERROR));
        assert_eq!(result.borrow().cert_status, EXPECTED_CERT_STATUS);
        fx.expect_received_netlogsource(&params, net_log.source());
        drop(request);
    }

    #[test]
    fn cv_request_deletion_causes_disconnect() {
        let fx = Fixture::new();
        let params = dummy_params();
        let net_log_object = NetLog::new();
        let net_log =
            NetLogWithSource::make(Some(&net_log_object), NetLogSourceType::CertVerifierJob);
        let result = Rc::new(RefCell::new(CertVerifyResult::default()));
        // Never called, because the request is cancelled on the verifier side.
        let verify_cb: CompletionOnceCallback =
            Box::new(|_net_error| panic!("the callback must not run after cancellation"));
        let mut request: Option<Box<dyn Request>> = None;

        let mut shared_result = Rc::clone(&result);
        let net_error = fx.verifier.verify(
            &params,
            &mut shared_result,
            verify_cb,
            &mut request,
            &net_log,
        );
        assert_eq!(net_error, ERR_IO_PENDING);

        // Dropping the request cancels it, which disconnects the mojom request.
        drop(request.take());
        fx.run_until_idle();

        assert!(fx.did_request_disconnect(&params));
        fx.expect_received_netlogsource(&params, net_log.source());
    }

    #[test]
    fn handles_mojom_cv_request_disconnection_as_cancellation() {
        let fx = Fixture::new();
        let params = dummy_params();
        let net_log_object = NetLog::new();
        let net_log =
            NetLogWithSource::make(Some(&net_log_object), NetLogSourceType::CertVerifierJob);
        let result = Rc::new(RefCell::new(CertVerifyResult::default()));
        let (recorded, callback) = recording_callback();
        let mut request: Option<Box<dyn Request>> = None;

        let mut shared_result = Rc::clone(&result);
        let net_error = fx.verifier.verify(
            &params,
            &mut shared_result,
            callback,
            &mut request,
            &net_log,
        );
        assert_eq!(net_error, ERR_IO_PENDING);
        fx.run_until_idle();

        fx.disconnect_request(&params);
        fx.run_until_idle();

        // The request is aborted when it is cancelled on the service side.
        assert_eq!(recorded.get(), Some(ERR_ABORTED));
        assert_eq!(result.borrow().cert_status, EXPECTED_CERT_STATUS);
        fx.expect_received_netlogsource(&params, net_log.source());
        drop(request);
    }

    #[test]
    fn ignores_cv_service_disconnection() {
        let mut fx = Fixture::new();
        let params = dummy_params();
        let net_log_object = NetLog::new();
        let net_log =
            NetLogWithSource::make(Some(&net_log_object), NetLogSourceType::CertVerifierJob);
        let result = Rc::new(RefCell::new(CertVerifyResult::default()));
        let (recorded, callback) = recording_callback();
        let mut request: Option<Box<dyn Request>> = None;

        let mut shared_result = Rc::clone(&result);
        let net_error = fx.verifier.verify(
            &params,
            &mut shared_result,
            callback,
            &mut request,
            &net_log,
        );
        assert_eq!(net_error, ERR_IO_PENDING);
        fx.run_until_idle();

        fx.simulate_cv_service_disconnect();
        fx.respond(&params);
        fx.run_until_idle();

        assert_eq!(recorded.get(), Some(EXPECTED_NET_ERROR));
        assert_eq!(result.borrow().cert_status, EXPECTED_CERT_STATUS);
        fx.expect_received_netlogsource(&params, net_log.source());
        drop(request);
    }

    #[test]
    fn sends_config() {
        let fx = Fixture::new();
        assert!(
            !fx.service
                .config
                .borrow()
                .require_rev_checking_local_anchors
        );

        let config = Config {
            require_rev_checking_local_anchors: true,
            ..Config::default()
        };
        fx.verifier.set_config(&config);
        fx.run_until_idle();

        assert!(
            fx.service
                .config
                .borrow()
                .require_rev_checking_local_anchors
        );
    }

    #[test]
    fn reconnector_calls_cb() {
        let fx = Fixture::new();
        let called = Rc::new(Cell::new(false));
        let called_for_callback = Rc::clone(&called);
        fx.set_reconnect_cb(Rc::new(move |_receiver| {
            called_for_callback.set(true);
        }));

        // Simulate the remote service reconnecting after a disconnection. This
        // calls the callback given to the verifier on construction.
        let (_factory_remote, factory_receiver) = pipe::<dyn UrlLoaderFactoryTrait>(&fx.queue);
        {
            let reconnector = fx.service.reconnector.borrow();
            let reconnector = reconnector.as_ref().expect("the reconnector was sent");
            reconnector.call(move |connector| {
                connector.create_url_loader_factory(factory_receiver);
            });
        }
        fx.run_until_idle();

        assert!(called.get());
    }

    /// A notification from the service reaches the observers.
    #[test]
    fn client_on_cert_verifier_changed_is_proxied_to_observers() {
        let fx = Fixture::new();
        let watcher = Arc::new(ChangedObserver::default());
        let observer: Arc<dyn Observer> = Arc::clone(&watcher) as Arc<dyn Observer>;
        fx.verifier.add_observer(&observer);
        fx.simulate_client_on_cert_verifier_changed();
        fx.run_until_idle();
        fx.verifier.remove_observer(&observer);

        assert!(watcher.changed.load(Ordering::SeqCst));
    }
}
