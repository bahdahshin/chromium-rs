//! Tests of `attestation_client.rs`. The attestation_client_unittest is not in
//! the slice, so these tests check the port itself, with a fake D-Bus proxy.

use super::*;
use std::cell::RefCell;
use std::collections::VecDeque;

/// A message for the tests. Its encoding is the payload, except that the bytes
/// `bad-request` cannot be encoded and `bad-reply` cannot be decoded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Msg {
    payload: Vec<u8>,
    status: AttestationStatus,
    preparations: Vec<(String, bool)>,
}

impl ProtoRequest for Msg {
    fn encode(&self) -> Option<Vec<u8>> {
        (self.payload != b"bad-request").then(|| self.payload.clone())
    }
}

impl ProtoReply for Msg {
    fn decode(bytes: &[u8]) -> Option<Self> {
        (bytes != b"bad-reply").then(|| Msg {
            payload: bytes.to_vec(),
            status: AttestationStatus::STATUS_SUCCESS,
            preparations: Vec::new(),
        })
    }

    fn set_status(&mut self, status: AttestationStatus) {
        self.status = status;
    }
}

impl EnrollmentPreparationsReply for Msg {
    fn status(&self) -> AttestationStatus {
        self.status
    }

    fn enrollment_preparations(&self) -> Vec<(String, bool)> {
        self.preparations.clone()
    }
}

/// The message types of the tests.
struct Messages;

impl AttestationMessages for Messages {
    type GetKeyInfoRequest = Msg;
    type GetKeyInfoReply = Msg;
    type GetEndorsementInfoRequest = Msg;
    type GetEndorsementInfoReply = Msg;
    type GetAttestationKeyInfoRequest = Msg;
    type GetAttestationKeyInfoReply = Msg;
    type ActivateAttestationKeyRequest = Msg;
    type ActivateAttestationKeyReply = Msg;
    type CreateCertifiableKeyRequest = Msg;
    type CreateCertifiableKeyReply = Msg;
    type DecryptRequest = Msg;
    type DecryptReply = Msg;
    type SignRequest = Msg;
    type SignReply = Msg;
    type RegisterKeyWithChapsTokenRequest = Msg;
    type RegisterKeyWithChapsTokenReply = Msg;
    type GetEnrollmentPreparationsRequest = Msg;
    type GetEnrollmentPreparationsReply = Msg;
    type GetFeaturesRequest = Msg;
    type GetFeaturesReply = Msg;
    type GetStatusRequest = Msg;
    type GetStatusReply = Msg;
    type VerifyRequest = Msg;
    type VerifyReply = Msg;
    type CreateEnrollRequestRequest = Msg;
    type CreateEnrollRequestReply = Msg;
    type FinishEnrollRequest = Msg;
    type FinishEnrollReply = Msg;
    type CreateCertificateRequestRequest = Msg;
    type CreateCertificateRequestReply = Msg;
    type FinishCertificateRequestRequest = Msg;
    type FinishCertificateRequestReply = Msg;
    type EnrollRequest = Msg;
    type EnrollReply = Msg;
    type GetCertificateRequest = Msg;
    type GetCertificateReply = Msg;
    type SignEnterpriseChallengeRequest = Msg;
    type SignEnterpriseChallengeReply = Msg;
    type SignSimpleChallengeRequest = Msg;
    type SignSimpleChallengeReply = Msg;
    type SetKeyPayloadRequest = Msg;
    type SetKeyPayloadReply = Msg;
    type DeleteKeysRequest = Msg;
    type DeleteKeysReply = Msg;
    type ResetIdentityRequest = Msg;
    type ResetIdentityReply = Msg;
    type GetEnrollmentIdRequest = Msg;
    type GetEnrollmentIdReply = Msg;
    type GetCertifiedNvIndexRequest = Msg;
    type GetCertifiedNvIndexReply = Msg;
    type SignedData = Msg;
    type AcaType = u8;
    type CertificateProfile = u8;
    type KeyType = u8;
}

/// A call that the proxy received: the method, the body and the timeout.
type Call = (String, Vec<u8>, Option<TimeDelta>);
/// The reply callback of a call.
type ReplyFn = Box<dyn FnOnce(Option<Vec<u8>>)>;
/// The callback of a wait for the service.
type WaitFn = Box<dyn FnOnce(bool)>;

/// A proxy that keeps the calls, and runs the replies and tasks when the test asks.
#[derive(Default)]
struct FakeProxy {
    calls: RefCell<Vec<Call>>,
    replies: RefCell<VecDeque<ReplyFn>>,
    posted: RefCell<VecDeque<Box<dyn FnOnce()>>>,
    waits: RefCell<Vec<WaitFn>>,
}

impl AttestationProxy for FakeProxy {
    fn call_method(
        &self,
        method_name: &str,
        body: Vec<u8>,
        timeout: Option<TimeDelta>,
        reply: Box<dyn FnOnce(Option<Vec<u8>>)>,
    ) {
        self.calls
            .borrow_mut()
            .push((method_name.to_string(), body, timeout));
        self.replies.borrow_mut().push_back(reply);
    }

    fn wait_for_service_to_be_available(&self, callback: Box<dyn FnOnce(bool)>) {
        self.waits.borrow_mut().push(callback);
    }

    fn post_task(&self, task: Box<dyn FnOnce()>) {
        self.posted.borrow_mut().push_back(task);
    }
}

impl FakeProxy {
    /// Completes the oldest call with `response`.
    fn complete(&self, response: Option<Vec<u8>>) {
        let reply = self
            .replies
            .borrow_mut()
            .pop_front()
            .expect("a call is pending");
        reply(response);
    }

    /// Runs the posted tasks until none is left.
    fn run_posted(&self) {
        loop {
            let task = self.posted.borrow_mut().pop_front();
            match task {
                Some(task) => task(),
                None => break,
            }
        }
    }
}

type Output<T> = Rc<RefCell<Option<T>>>;

fn client_on(proxy: &Rc<FakeProxy>) -> AttestationClientImpl<Messages, Rc<FakeProxy>> {
    AttestationClientImpl::new(proxy.clone())
}

fn message(payload: &[u8]) -> Msg {
    Msg {
        payload: payload.to_vec(),
        ..Msg::default()
    }
}

#[test]
fn call_sends_body_with_default_timeout_and_returns_decoded_reply() {
    let proxy = Rc::new(FakeProxy::default());
    let client = client_on(&proxy);
    let out: Output<Msg> = Rc::new(RefCell::new(None));
    let writer = out.clone();
    client.get_key_info(
        &message(b"request"),
        Box::new(move |reply| *writer.borrow_mut() = Some(reply)),
    );
    assert_eq!(
        proxy.calls.borrow().clone(),
        vec![(method::GET_KEY_INFO.to_string(), b"request".to_vec(), None)]
    );
    proxy.complete(Some(b"reply".to_vec()));
    let reply = out.borrow_mut().take().expect("the reply");
    assert_eq!(reply.payload, b"reply".to_vec());
    assert_eq!(reply.status, AttestationStatus::STATUS_SUCCESS);
}

#[test]
fn failed_call_gives_dbus_error_status() {
    let proxy = Rc::new(FakeProxy::default());
    let client = client_on(&proxy);
    let out: Output<Msg> = Rc::new(RefCell::new(None));
    let writer = out.clone();
    client.get_features(
        &message(b"request"),
        Box::new(move |reply| *writer.borrow_mut() = Some(reply)),
    );
    proxy.complete(None);
    let reply = out.borrow_mut().take().expect("the reply");
    assert_eq!(reply.status, AttestationStatus::STATUS_DBUS_ERROR);
    assert!(reply.payload.is_empty());
}

#[test]
fn undecodable_response_gives_dbus_error_status() {
    let proxy = Rc::new(FakeProxy::default());
    let client = client_on(&proxy);
    let out: Output<Msg> = Rc::new(RefCell::new(None));
    let writer = out.clone();
    client.get_status(
        &message(b"request"),
        Box::new(move |reply| *writer.borrow_mut() = Some(reply)),
    );
    proxy.complete(Some(b"bad-reply".to_vec()));
    let reply = out.borrow_mut().take().expect("the reply");
    assert_eq!(reply.status, AttestationStatus::STATUS_DBUS_ERROR);
}

/// A request that cannot be encoded is not sent. Its reply is posted, and it has the
/// invalid parameter status.
#[test]
fn unencodable_request_is_posted_with_invalid_parameter() {
    let proxy = Rc::new(FakeProxy::default());
    let client = client_on(&proxy);
    let out: Output<Msg> = Rc::new(RefCell::new(None));
    let writer = out.clone();
    client.verify(
        &message(b"bad-request"),
        Box::new(move |reply| *writer.borrow_mut() = Some(reply)),
    );
    assert!(proxy.calls.borrow().is_empty());
    assert!(out.borrow().is_none(), "the reply is posted, not run here");
    proxy.run_posted();
    let reply = out.borrow_mut().take().expect("the reply");
    assert_eq!(reply.status, AttestationStatus::STATUS_INVALID_PARAMETER);
}

#[test]
fn get_certificate_waits_80_seconds() {
    let proxy = Rc::new(FakeProxy::default());
    let client = client_on(&proxy);
    client.get_certificate(&message(b"request"), Box::new(|_| {}));
    assert_eq!(proxy.calls.borrow()[0].2, Some(TimeDelta::from_secs(80)));
}

/// A reply that arrives after the client is dropped does not run its callback.
#[test]
fn reply_after_client_is_dropped_is_not_run() {
    let proxy = Rc::new(FakeProxy::default());
    let out: Output<Msg> = Rc::new(RefCell::new(None));
    let writer = out.clone();
    {
        let client = client_on(&proxy);
        client.get_key_info(
            &message(b"request"),
            Box::new(move |reply| *writer.borrow_mut() = Some(reply)),
        );
    }
    proxy.complete(Some(b"reply".to_vec()));
    assert!(out.borrow().is_none());
}

#[test]
fn wait_for_service_is_forwarded_to_the_proxy() {
    let proxy = Rc::new(FakeProxy::default());
    let client = client_on(&proxy);
    let out: Output<bool> = Rc::new(RefCell::new(None));
    let writer = out.clone();
    client.wait_for_service_to_be_available(Box::new(move |ok| *writer.borrow_mut() = Some(ok)));
    let callback = proxy.waits.borrow_mut().pop().expect("a wait");
    callback(true);
    assert_eq!(*out.borrow(), Some(true));
}

#[test]
fn real_client_has_no_test_interface() {
    let proxy = Rc::new(FakeProxy::default());
    let mut client = client_on(&proxy);
    assert!(client.get_test_interface().is_none());
}

#[test]
fn parse_proto_of_nothing_is_none() {
    assert!(parse_proto::<Msg>(None).is_none());
}

#[test]
fn is_attestation_prepared_needs_success_and_one_prepared_key() {
    let prepared = Msg {
        status: AttestationStatus::STATUS_SUCCESS,
        preparations: vec![("a".to_string(), false), ("b".to_string(), true)],
        ..Msg::default()
    };
    assert!(is_attestation_prepared(&prepared));

    let none_prepared = Msg {
        preparations: vec![("a".to_string(), false)],
        ..prepared.clone()
    };
    assert!(!is_attestation_prepared(&none_prepared));

    let failed = Msg {
        status: AttestationStatus::STATUS_DBUS_ERROR,
        ..prepared
    };
    assert!(!is_attestation_prepared(&failed));
}

#[test]
fn verified_access_server_type_from_switch() {
    assert_eq!(get_verified_access_server_type(""), VaType::DefaultVa);
    assert_eq!(
        get_verified_access_server_type("default"),
        VaType::DefaultVa
    );
    assert_eq!(get_verified_access_server_type("test"), VaType::TestVa);
    assert_eq!(get_verified_access_server_type("other"), VaType::DefaultVa);
}

#[test]
fn slot_holds_one_client_until_shutdown() {
    let mut slot = AttestationClientSlot::new();
    assert!(slot.get().is_none());
    slot.initialize(7u32);
    assert_eq!(slot.get(), Some(&7));
    *slot.get_mut().expect("set") = 8;
    assert_eq!(slot.get(), Some(&8));
    slot.shutdown();
    assert!(slot.get().is_none());
}

#[test]
#[should_panic(expected = "already set")]
fn slot_initialize_twice_panics() {
    let mut slot = AttestationClientSlot::new();
    slot.initialize(1u32);
    slot.initialize(2u32);
}

#[test]
#[should_panic(expected = "no attestation client")]
fn slot_shutdown_when_empty_panics() {
    let mut slot: AttestationClientSlot<u32> = AttestationClientSlot::new();
    slot.shutdown();
}
