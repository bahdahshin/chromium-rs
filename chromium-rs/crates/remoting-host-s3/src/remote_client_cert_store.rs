// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/remote_client_cert_store.h` and `.cc`.
//!
//! The certificates come from the elevated daemon through a
//! `mojo::AssociatedRemote<mojom::CertificateBroker>`. Neither the associated
//! endpoints nor `mojom::CertificateBroker` nor `mojom::ClientCertificateDetails`
//! are in `chromium-mojom`. So the broker is the trait [`CertificateBroker`],
//! the details are [`ClientCertificateDetails`], and the caller supplies the
//! broker.
//!
//! `X509Certificate::IsIssuedByEncoded()` is not in any crate either, so the
//! caller supplies it as [`IsIssuedByEncoded`]. The C++ posts the request to the
//! current sequence. The port posts it to the [`TaskQueue`] that the caller gives.

use std::cmp::Ordering;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromium_base::task::TaskQueue;
use chromium_base::time::Clock;
use net_cert_s3::client_cert_identity::{
    ClientCertIdentity, ClientCertIdentityData, ClientCertIdentityList, ClientCertIdentitySorter,
    PrivateKeyCallback,
};
use net_cert_s3::client_cert_store::ClientCertStore;
use net_ssl_s1::ssl_cert_request_info::SSLCertRequestInfo;
use net_ssl_s1::x509_certificate::X509Certificate;
use net_url_request_s3::ssl_private_key::SSLPrivateKey;

use crate::remote_ssl_private_key::{RemoteSSLPrivateKey, SslPrivateKeyRemote};

/// A client certificate whose private key is in the remote process.
pub struct RemoteClientCertIdentity {
    data: ClientCertIdentityData,
    provider_name: String,
    algorithm_preferences: Vec<u16>,
    // Taken by the first `acquire_private_key()`. `None` means the remote key
    // was already acquired, or it is not valid.
    private_key: std::sync::Mutex<Option<Box<dyn SslPrivateKeyRemote>>>,
}

impl RemoteClientCertIdentity {
    /// Creates an identity for `cert`. `private_key` is `None` if the remote
    /// key is not valid.
    pub fn new(
        cert: Arc<dyn X509Certificate>,
        provider_name: String,
        algorithm_preferences: Vec<u16>,
        private_key: Option<Box<dyn SslPrivateKeyRemote>>,
    ) -> Self {
        Self {
            data: ClientCertIdentityData::new(cert),
            provider_name,
            algorithm_preferences,
            private_key: std::sync::Mutex::new(private_key),
        }
    }
}

impl ClientCertIdentity for RemoteClientCertIdentity {
    fn data(&self) -> &ClientCertIdentityData {
        &self.data
    }

    fn acquire_private_key(&self, private_key_callback: PrivateKeyCallback) {
        let taken = match self.private_key.lock() {
            Ok(mut guard) => guard.take(),
            Err(poisoned) => poisoned.into_inner().take(),
        };
        let Some(remote_key) = taken else {
            // The remote key was already acquired or is not valid.
            private_key_callback(None);
            return;
        };

        let ssl_key: Arc<dyn SSLPrivateKey> = Arc::new(RemoteSSLPrivateKey::new(
            self.provider_name.clone(),
            self.algorithm_preferences.clone(),
            remote_key,
        ));
        private_key_callback(Some(ssl_key));
    }
}

/// `mojom::ClientCertificateDetails`, one certificate that the broker returns.
#[derive(Default)]
pub struct ClientCertificateDetails {
    /// The certificate. `None` is a null pointer.
    pub certificate: Option<Arc<dyn X509Certificate>>,
    /// The name of the provider of the private key.
    pub provider_name: String,
    /// The algorithms that the private key can sign with, in order.
    pub algorithm_preferences: Vec<u16>,
    /// The private key in the remote process. `None` is an invalid pipe.
    pub private_key: Option<Box<dyn SslPrivateKeyRemote>>,
}

/// The callback that receives the certificates from the broker.
pub type GetCertificatesCallback = Box<dyn FnOnce(Vec<ClientCertificateDetails>)>;

/// `mojom::CertificateBroker`, with the one call that the store makes.
pub trait CertificateBroker {
    /// Asks for the client certificates. `callback` runs once with them. An
    /// implementation drops `callback` without running it if the pipe is
    /// disconnected.
    fn get_certificates(&self, callback: GetCertificatesCallback);
}

/// Whether `cert` is issued by one of `authorities`, which are DER-encoded
/// distinguished names. This is `X509Certificate::IsIssuedByEncoded()`.
pub type IsIssuedByEncoded = Box<dyn Fn(&dyn X509Certificate, &[Vec<u8>]) -> bool>;

/// Runs the callback with an empty list if it is dropped without running.
/// This is `mojo::WrapCallbackWithDefaultInvokeIfNotRun()` for the broker.
struct DefaultInvokeIfNotRun {
    callback: Option<Box<dyn FnOnce(Vec<ClientCertificateDetails>)>>,
}

impl DefaultInvokeIfNotRun {
    /// Runs the callback with `certs`, if it has not run yet.
    fn run(&mut self, certs: Vec<ClientCertificateDetails>) {
        if let Some(callback) = self.callback.take() {
            callback(certs);
        }
    }
}

impl Drop for DefaultInvokeIfNotRun {
    fn drop(&mut self) {
        self.run(Vec::new());
    }
}

/// The state of the store. The requests keep only a weak pointer to it, so a
/// request ends when the store is destroyed, as the C++ `WeakPtr` does.
struct Inner {
    /// The broker. `None` when the C++ `AssociatedRemote` is not bound.
    broker: Option<Box<dyn CertificateBroker>>,
    /// The sequence that the C++ calls with `SequencedTaskRunner::GetCurrentDefault()`.
    task_queue: TaskQueue,
    is_issued_by_encoded: IsIssuedByEncoded,
    /// The time that the identities are sorted by.
    clock: Box<dyn Clock>,
}

/// Gets the client certificates from the remote broker, and wraps their private
/// keys so that signing happens remotely.
pub struct RemoteClientCertStore {
    inner: Rc<Inner>,
}

impl RemoteClientCertStore {
    /// Creates a store. `broker` is `None` if the broker pipe is not valid.
    pub fn new(
        broker: Option<Box<dyn CertificateBroker>>,
        task_queue: TaskQueue,
        is_issued_by_encoded: IsIssuedByEncoded,
        clock: Box<dyn Clock>,
    ) -> Self {
        Self {
            inner: Rc::new(Inner {
                broker,
                task_queue,
                is_issued_by_encoded,
                clock,
            }),
        }
    }
}

impl ClientCertStore for RemoteClientCertStore {
    fn get_client_certs(
        &self,
        cert_request_info: Arc<SSLCertRequestInfo>,
        callback: Box<dyn FnOnce(ClientCertIdentityList) + Send>,
    ) {
        if self.inner.broker.is_none() {
            callback(Vec::new());
            return;
        }

        // The C++ defers the Mojo call by one task on the current sequence. The
        // weak pointer cancels the request when the store is destroyed first.
        let weak = Rc::downgrade(&self.inner);
        self.inner.task_queue.post(move || {
            do_get_client_certs(weak, cert_request_info, callback);
        });
    }
}

/// `RemoteClientCertStore::DoGetClientCerts()`.
fn do_get_client_certs(
    weak: Weak<Inner>,
    cert_request_info: Arc<SSLCertRequestInfo>,
    callback: Box<dyn FnOnce(ClientCertIdentityList) + Send>,
) {
    let Some(inner) = weak.upgrade() else {
        // The store was destroyed, so the callback is discarded without running.
        return;
    };

    // If the pipe is disconnected, the callback gets an empty list.
    let mut guard = DefaultInvokeIfNotRun {
        callback: Some(Box::new(move |certs| {
            on_certificates_received(&weak, cert_request_info, callback, certs);
        })),
    };
    let on_certificates: GetCertificatesCallback = Box::new(move |certs| {
        guard.run(certs);
    });
    match inner.broker.as_deref() {
        Some(broker) => broker.get_certificates(on_certificates),
        // The store checks the broker before it posts, so this is not reached.
        // If it is, the callback is dropped, which gives the empty list.
        None => drop(on_certificates),
    }
}

/// `RemoteClientCertStore::OnCertificatesReceived()`.
fn on_certificates_received(
    weak: &Weak<Inner>,
    cert_request_info: Arc<SSLCertRequestInfo>,
    callback: Box<dyn FnOnce(ClientCertIdentityList) + Send>,
    certs: Vec<ClientCertificateDetails>,
) {
    let Some(inner) = weak.upgrade() else {
        // The store was destroyed, so the callback is discarded without running.
        return;
    };

    let mut identities: ClientCertIdentityList = Vec::new();
    for details in certs {
        let (Some(certificate), Some(private_key)) = (details.certificate, details.private_key)
        else {
            continue;
        };

        // Keep only the certificates that the server's authorities issued.
        if !cert_request_info.cert_authorities.is_empty()
            && !(inner.is_issued_by_encoded)(
                certificate.as_ref(),
                &cert_request_info.cert_authorities,
            )
        {
            continue;
        }

        identities.push(Box::new(RemoteClientCertIdentity::new(
            certificate,
            details.provider_name,
            details.algorithm_preferences,
            Some(private_key),
        )));
    }

    let sorter = ClientCertIdentitySorter::new(inner.clock.as_ref());
    identities.sort_by(|a, b| {
        if sorter.less(a.as_ref(), b.as_ref()) {
            Ordering::Less
        } else if sorter.less(b.as_ref(), a.as_ref()) {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    });
    callback(identities);
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{TestClock, Time};
    use net_base_s2::net_error_list::OK;
    use net_ssl_s1::x509_certificate::{CertPrincipal, CryptoBuffer, SignatureAlgorithm};
    use std::cell::RefCell;
    use std::sync::Mutex;

    const TEST_ALGORITHM: u16 = 0x0403; // ecdsa_secp256r1_sha256
    const TEST_SIGNATURE: [u8; 5] = [1, 2, 3, 4, 5];
    const MATCHING_AUTHORITY: &[u8] = b"matching_authority";

    /// A buffer that holds bytes, for the fake certificates.
    #[derive(Debug)]
    struct FakeBuffer(Vec<u8>);

    impl CryptoBuffer for FakeBuffer {
        fn bytes(&self) -> &[u8] {
            &self.0
        }
    }

    /// A certificate with the fields that the store and the tests use. The C++
    /// tests load `ok_cert.pem`, which needs X.509 parsing that is not ported.
    /// So the bytes are the common name.
    #[derive(Debug)]
    struct FakeCert {
        subject: CertPrincipal,
        buffer: Arc<dyn CryptoBuffer>,
        buffers: Vec<Arc<dyn CryptoBuffer>>,
    }

    impl FakeCert {
        fn with_name(common_name: &str) -> Arc<dyn X509Certificate> {
            let buffer: Arc<dyn CryptoBuffer> =
                Arc::new(FakeBuffer(common_name.as_bytes().to_vec()));
            Arc::new(Self {
                subject: CertPrincipal {
                    common_name: common_name.to_string(),
                    ..CertPrincipal::default()
                },
                buffers: vec![Arc::clone(&buffer)],
                buffer,
            })
        }
    }

    impl X509Certificate for FakeCert {
        fn serial_number(&self) -> &[u8] {
            &[1]
        }
        fn subject(&self) -> &CertPrincipal {
            &self.subject
        }
        fn issuer(&self) -> &CertPrincipal {
            &self.subject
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

    /// The remote private key. Signing returns `TEST_SIGNATURE`.
    struct FakeKeyRemote;

    impl SslPrivateKeyRemote for FakeKeyRemote {
        fn is_bound(&self) -> bool {
            true
        }

        fn is_connected(&self) -> bool {
            true
        }

        fn sign(&self, _algorithm: u16, _input: Vec<u8>, callback: Box<dyn FnOnce(i32, Vec<u8>)>) {
            callback(OK, TEST_SIGNATURE.to_vec());
        }
    }

    /// A certificate that the fake broker returns: the certificate, the
    /// provider name and the algorithm preferences.
    type CertEntry = (Arc<dyn X509Certificate>, String, Vec<u16>);

    fn test_cert_entry() -> CertEntry {
        (
            FakeCert::with_name("test_cert"),
            "TestProvider".to_owned(),
            vec![TEST_ALGORITHM],
        )
    }

    fn make_details(entry: &CertEntry) -> ClientCertificateDetails {
        ClientCertificateDetails {
            certificate: Some(Arc::clone(&entry.0)),
            provider_name: entry.1.clone(),
            algorithm_preferences: entry.2.clone(),
            private_key: Some(Box::new(FakeKeyRemote)),
        }
    }

    /// What the fake broker does, and what it has seen.
    #[derive(Default)]
    struct BrokerState {
        certs: Vec<CertEntry>,
        call_count: usize,
        // Drops the callback without running it, as a disconnected pipe does.
        drop_callbacks: bool,
        // Keeps the callback, so that the test can run it later.
        hold_callbacks: bool,
        held: Option<GetCertificatesCallback>,
    }

    /// The fake broker. The test keeps the state, which the store does not own.
    struct FakeBroker {
        state: Rc<RefCell<BrokerState>>,
    }

    impl CertificateBroker for FakeBroker {
        fn get_certificates(&self, callback: GetCertificatesCallback) {
            let mut state = self.state.borrow_mut();
            state.call_count += 1;
            if state.hold_callbacks {
                state.held = Some(callback);
                return;
            }
            if state.drop_callbacks {
                drop(state);
                drop(callback);
                return;
            }
            let details: Vec<ClientCertificateDetails> =
                state.certs.iter().map(make_details).collect();
            drop(state);
            callback(details);
        }
    }

    fn fake_broker(state: &Rc<RefCell<BrokerState>>) -> Option<Box<dyn CertificateBroker>> {
        Some(Box::new(FakeBroker {
            state: Rc::clone(state),
        }))
    }

    /// The issuer check of the tests. Only `MATCHING_AUTHORITY` matches.
    fn matching_only(_cert: &dyn X509Certificate, authorities: &[Vec<u8>]) -> bool {
        authorities
            .iter()
            .any(|a| a.as_slice() == MATCHING_AUTHORITY)
    }

    fn make_store(
        broker: Option<Box<dyn CertificateBroker>>,
        queue: &TaskQueue,
    ) -> RemoteClientCertStore {
        RemoteClientCertStore::new(
            broker,
            queue.clone(),
            Box::new(matching_only),
            Box::new(TestClock::default()),
        )
    }

    /// A slot that a callback fills in, as the C++ `TestFuture` does.
    type Slot<T> = Arc<Mutex<Option<T>>>;

    fn slot<T>() -> Slot<T> {
        Arc::new(Mutex::new(None))
    }

    fn take_slot<T>(slot: &Slot<T>) -> Option<T> {
        slot.lock().ok().and_then(|mut guard| guard.take())
    }

    /// A callback that stores the identities in `slot`.
    fn store_identities(
        slot: &Slot<ClientCertIdentityList>,
    ) -> Box<dyn FnOnce(ClientCertIdentityList) + Send> {
        let slot = Arc::clone(slot);
        Box::new(move |certs| {
            if let Ok(mut guard) = slot.lock() {
                *guard = Some(certs);
            }
        })
    }

    fn request_info() -> Arc<SSLCertRequestInfo> {
        Arc::new(SSLCertRequestInfo::default())
    }

    fn request_for(authorities: Vec<Vec<u8>>) -> Arc<SSLCertRequestInfo> {
        Arc::new(SSLCertRequestInfo {
            cert_authorities: authorities,
            ..SSLCertRequestInfo::default()
        })
    }

    #[test]
    fn get_client_certs_success() {
        let state = Rc::new(RefCell::new(BrokerState::default()));
        state.borrow_mut().certs.push(test_cert_entry());
        let queue = TaskQueue::default();
        let store = make_store(fake_broker(&state), &queue);

        let result = slot();
        store.get_client_certs(request_info(), store_identities(&result));
        queue.run_until_idle();

        assert_eq!(1, state.borrow().call_count);
        let certs = take_slot(&result).unwrap_or_default();
        assert_eq!(1, certs.len());
        let test_cert = FakeCert::with_name("test_cert");
        assert!(certs[0]
            .certificate()
            .equals_excluding_chain(test_cert.as_ref()));
    }

    #[test]
    fn acquire_private_key_and_sign() {
        let state = Rc::new(RefCell::new(BrokerState::default()));
        state.borrow_mut().certs.push(test_cert_entry());
        let queue = TaskQueue::default();
        let store = make_store(fake_broker(&state), &queue);

        let result = slot();
        store.get_client_certs(request_info(), store_identities(&result));
        queue.run_until_idle();
        let certs = take_slot(&result).unwrap_or_default();
        assert_eq!(1, certs.len());

        // The key is not `Send`, so the checks run inside the callback. Only
        // the results, which are `Send`, leave it.
        let acquired: Slot<(String, Vec<u16>)> = slot();
        let signed: Slot<(i32, Vec<u8>)> = slot();
        let acquired_for_callback = Arc::clone(&acquired);
        let signed_for_callback = Arc::clone(&signed);
        certs[0].acquire_private_key(Box::new(move |key| {
            let Some(key) = key else {
                return;
            };
            if let Ok(mut guard) = acquired_for_callback.lock() {
                *guard = Some((key.get_provider_name(), key.get_algorithm_preferences()));
            }
            key.sign(
                TEST_ALGORITHM,
                b"hello",
                Box::new(move |error, signature| {
                    if let Ok(mut guard) = signed_for_callback.lock() {
                        *guard = Some((error, signature.to_vec()));
                    }
                }),
            );
        }));

        assert_eq!(
            Some(("TestProvider".to_owned(), vec![TEST_ALGORITHM])),
            take_slot(&acquired)
        );
        assert_eq!(Some((OK, TEST_SIGNATURE.to_vec())), take_slot(&signed));
    }

    #[test]
    fn disconnected_broker_returns_empty() {
        let state = Rc::new(RefCell::new(BrokerState::default()));
        state.borrow_mut().certs.push(test_cert_entry());
        state.borrow_mut().drop_callbacks = true;
        let queue = TaskQueue::default();
        let store = make_store(fake_broker(&state), &queue);

        let result = slot();
        store.get_client_certs(request_info(), store_identities(&result));
        queue.run_until_idle();

        assert!(take_slot(&result).is_some_and(|certs| certs.is_empty()));
    }

    #[test]
    fn authority_filtering() {
        let state = Rc::new(RefCell::new(BrokerState::default()));
        state.borrow_mut().certs.push(test_cert_entry());
        let queue = TaskQueue::default();
        let store = make_store(fake_broker(&state), &queue);

        // A request with an authority that the certificate does not match.
        let info = request_for(vec![b"non_matching_authority".to_vec()]);
        let result = slot();
        store.get_client_certs(info, store_identities(&result));
        queue.run_until_idle();

        assert!(take_slot(&result).is_some_and(|certs| certs.is_empty()));
    }

    #[test]
    fn matching_authority_keeps_certificate() {
        let state = Rc::new(RefCell::new(BrokerState::default()));
        state.borrow_mut().certs.push(test_cert_entry());
        let queue = TaskQueue::default();
        let store = make_store(fake_broker(&state), &queue);

        let info = request_for(vec![MATCHING_AUTHORITY.to_vec()]);
        let result = slot();
        store.get_client_certs(info, store_identities(&result));
        queue.run_until_idle();

        assert_eq!(1, take_slot(&result).map_or(0, |certs| certs.len()));
    }

    #[test]
    fn invalid_broker_returns_empty() {
        let queue = TaskQueue::default();
        let store = make_store(None, &queue);

        let result = slot();
        store.get_client_certs(request_info(), store_identities(&result));

        assert!(take_slot(&result).is_some_and(|certs| certs.is_empty()));
    }

    #[test]
    fn concurrent_requests() {
        let state = Rc::new(RefCell::new(BrokerState::default()));
        state.borrow_mut().certs.push(test_cert_entry());
        let queue = TaskQueue::default();
        let store = make_store(fake_broker(&state), &queue);

        let first = slot();
        let second = slot();
        store.get_client_certs(request_info(), store_identities(&first));
        store.get_client_certs(request_info(), store_identities(&second));
        queue.run_until_idle();

        assert_eq!(1, take_slot(&first).map_or(0, |certs| certs.len()));
        assert_eq!(1, take_slot(&second).map_or(0, |certs| certs.len()));
    }

    #[test]
    fn delete_store_before_deferred_call_cancels_request() {
        let state = Rc::new(RefCell::new(BrokerState::default()));
        state.borrow_mut().certs.push(test_cert_entry());
        let queue = TaskQueue::default();
        let store = make_store(fake_broker(&state), &queue);

        let result = slot();
        store.get_client_certs(request_info(), store_identities(&result));
        drop(store);
        queue.run_until_idle();

        assert_eq!(0, state.borrow().call_count);
        assert!(take_slot(&result).is_none());
    }

    #[test]
    fn delete_store_while_request_in_flight_does_not_crash() {
        let state = Rc::new(RefCell::new(BrokerState::default()));
        state.borrow_mut().certs.push(test_cert_entry());
        state.borrow_mut().hold_callbacks = true;
        let queue = TaskQueue::default();
        let store = make_store(fake_broker(&state), &queue);

        let result = slot();
        store.get_client_certs(request_info(), store_identities(&result));
        queue.run_until_idle();
        assert_eq!(1, state.borrow().call_count);

        // Deleting the store while the broker has the request in flight.
        drop(store);
        let held = state.borrow_mut().held.take();
        let details: Vec<ClientCertificateDetails> =
            state.borrow().certs.iter().map(make_details).collect();
        if let Some(held) = held {
            held(details);
        }
        queue.run_until_idle();

        assert!(take_slot(&result).is_none());
    }

    /// What one attempt of the thread test sees: the number of identities and
    /// whether the first one has the test certificate, if the callback ran; and
    /// the number of broker calls so far.
    type AttemptOutcome = (Option<(usize, bool)>, usize);

    #[test]
    fn immediate_get_client_certs_on_another_thread() {
        // The C++ test calls GetClientCerts() on the thread of an IPC channel,
        // with a broker from an associated interface of that channel. This
        // crate has no channel, so the other thread makes the broker itself.
        // The store, its task queue and the broker are all made on that thread,
        // since they are not `Send`.
        let handle = std::thread::spawn(|| -> Vec<AttemptOutcome> {
            let state = Rc::new(RefCell::new(BrokerState::default()));
            state.borrow_mut().certs.push(test_cert_entry());
            let mut outcomes = Vec::new();
            for _attempt in 0..2 {
                let queue = TaskQueue::default();
                let store = make_store(fake_broker(&state), &queue);

                let (sender, receiver) = std::sync::mpsc::channel::<(usize, bool)>();
                store.get_client_certs(
                    request_info(),
                    Box::new(move |certs: ClientCertIdentityList| {
                        let expected = FakeCert::with_name("test_cert");
                        let matches = certs.first().is_some_and(|cert| {
                            cert.certificate().equals_excluding_chain(expected.as_ref())
                        });
                        // The receiver is alive until the attempt ends.
                        let _ = sender.send((certs.len(), matches));
                    }),
                );
                queue.run_until_idle();
                let calls = state.borrow().call_count;
                // The store is destroyed on the same thread, as in the C++.
                drop(store);
                outcomes.push((receiver.try_recv().ok(), calls));
            }
            outcomes
        });

        let outcomes = handle.join().unwrap_or_default();
        assert_eq!(2, outcomes.len());
        for (attempt, (received, calls)) in outcomes.iter().enumerate() {
            assert_eq!(attempt + 1, *calls);
            assert_eq!(Some((1, true)), *received);
        }
    }
}
