// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/carrier_lock/psm_claim_verifier_impl.{h,cc}`.
//!
//! The C++ class sends two requests to the Private Set Membership service: an
//! OPRF request, then a query request that uses the OPRF reply. The protocol
//! client (`private_membership::rlwe`) and its protocol buffers are not in the
//! source tree, and the URL loader is not ported. They are taken here as the
//! traits [`PsmRlweClient`], [`PsmClientFactory`] and [`PsmTransport`]:
//!
//! - [`PsmRlweClient`] serializes and parses the messages. The messages are
//!   `Vec<u8>` in this port, and the client reports the failures of the parse
//!   and of the create steps as the C++ code does.
//! - [`PsmTransport`] is the `SimpleURLLoader` of the C++. It sends a POST with
//!   the API key (`x-goog-api-key`) and the content type
//!   `application/x-protobuf`, it gives back the body also for HTTP error
//!   statuses (`SetAllowHttpErrorResults(true)`), and `None` on a connection
//!   error. It also gives the API key, which the C++ takes from
//!   `google_apis::GetAPIKey()`.
//!
//! The replies run later, as the URL loader callbacks do. The callbacks hold
//! the verifier by a `Weak`, so a reply that arrives after the verifier was
//! dropped does nothing.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use chromeos_ash_s10::carrier_lock_interfaces::PsmClaimVerifier;
use chromeos_ash_s2::carrier_lock_common::{Callback, Result as ClaimResult};
use chromium_base::time::TimeDelta;

/// `kMaxOprfResponseSizeBytes`: 1 MB.
pub const MAX_OPRF_RESPONSE_SIZE_BYTES: usize = 1 << 20;
/// `kMaxQueryResponseSizeBytes`: 5 MB.
pub const MAX_QUERY_RESPONSE_SIZE_BYTES: usize = 5 << 20;
/// `kRequestTimeoutSeconds`: 60 seconds.
pub const REQUEST_TIMEOUT_SECONDS: i64 = 60;
/// `kPrivateSetOprfUrl`.
pub const PRIVATE_SET_OPRF_URL: &str =
    "https://privatemembership-pa.googleapis.com/v1/membership:oprf";
/// `kPrivateSetQueryUrl`.
pub const PRIVATE_SET_QUERY_URL: &str =
    "https://privatemembership-pa.googleapis.com/v1/membership:query";

/// The failure of a step of the PSM client, which carries no detail here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PsmClientError;

/// `psm_rlwe::RlwePlaintextId`: the identifier that is sent to the service. Both
/// ids are the same string in this file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RlwePlaintextId {
    pub sensitive_id: Vec<u8>,
    pub non_sensitive_id: Vec<u8>,
}

/// `GetPsmDeviceId`: the identifier of the device, which is the manufacturer,
/// the model and the serial, joined by commas.
pub fn get_psm_device_id(serial: &str, manufacturer: &str, model: &str) -> Vec<RlwePlaintextId> {
    let psm_id = [manufacturer, model, serial].join(",").into_bytes();
    vec![RlwePlaintextId {
        sensitive_id: psm_id.clone(),
        non_sensitive_id: psm_id,
    }]
}

/// Why the create step of the query request failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreateQueryError {
    /// The OPRF reply could not be parsed (`kInvalidOprfReply`).
    ParseFailed,
    /// The query request could not be made (`kCreateQueryRequestFailed`).
    CreateFailed,
}

/// `private_membership::rlwe::PrivateMembershipRlweClient`, as the calls of
/// this file need it. The messages are serialized.
pub trait PsmRlweClient {
    /// `CreateOprfRequest`, serialized. `Err` when it failed.
    fn create_oprf_request(&self) -> std::result::Result<Vec<u8>, PsmClientError>;

    /// `ParseFromString` of the OPRF reply, then `CreateQueryRequest`. The
    /// query request is serialized.
    fn create_query_request(
        &self,
        oprf_response: &[u8],
    ) -> std::result::Result<Vec<u8>, CreateQueryError>;

    /// `ParseFromString` of the query reply, then `ProcessQueryResponse`.
    /// Returns the `is_member` flag of each membership response, or `None`
    /// when the reply could not be parsed or processed.
    fn process_query_response(&self, query_response: &[u8]) -> Option<Vec<bool>>;
}

/// `PrivateMembershipRlweClient::Create` and `CreateForTesting`.
pub trait PsmClientFactory {
    /// Creates the client for `ids`. `for_testing` selects `CreateForTesting`,
    /// which uses fixed keys and a fixed seed. `Err` when the creation failed.
    fn create_client(
        &self,
        ids: &[RlwePlaintextId],
        for_testing: bool,
    ) -> std::result::Result<Rc<dyn PsmRlweClient>, PsmClientError>;
}

/// The URL loader and the API key of the verifier.
pub trait PsmTransport {
    /// `google_apis::GetAPIKey()`.
    fn api_key(&self) -> String;

    /// `SimpleURLLoader::DownloadToString`, with the headers and options of
    /// this file. `on_done` gets the body, or `None` on a connection error.
    fn post(
        &self,
        url: &str,
        api_key: &str,
        body: Vec<u8>,
        max_response_bytes: usize,
        timeout: TimeDelta,
        on_done: Box<dyn FnOnce(Option<Vec<u8>>)>,
    );
}

/// The state that changes while a claim is checked.
#[derive(Default)]
struct State {
    /// `membership_response_.is_member()`.
    is_member: bool,
    /// `claim_callback_`: set while a claim is checked.
    claim_callback: Option<Callback>,
    /// `api_key_`.
    api_key: String,
    /// `psm_client_`.
    psm_client: Option<Rc<dyn PsmRlweClient>>,
}

/// `carrier_lock::PsmClaimVerifierImpl`.
pub struct PsmClaimVerifierImpl {
    this: Weak<PsmClaimVerifierImpl>,
    /// `url_loader_factory_`: `None` when there is none.
    transport: Option<Rc<dyn PsmTransport>>,
    client_factory: Rc<dyn PsmClientFactory>,
    /// `is_testing_`.
    testing: Cell<bool>,
    state: RefCell<State>,
}

impl PsmClaimVerifierImpl {
    /// The constructor. `transport` is `None` when the C++ url loader factory
    /// is null.
    pub fn new(
        transport: Option<Rc<dyn PsmTransport>>,
        client_factory: Rc<dyn PsmClientFactory>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            this: this.clone(),
            transport,
            client_factory,
            testing: Cell::new(false),
            state: RefCell::new(State::default()),
        })
    }

    /// `ReturnError`: runs the callback with `error`.
    fn return_error(&self, error: ClaimResult) {
        let callback = self.state.borrow_mut().claim_callback.take();
        // The callback is only taken away while a claim is checked, so it is
        // always set here.
        let Some(callback) = callback else {
            panic!("the claim callback is not set");
        };
        callback(error);
    }

    /// `ReturnSuccess`.
    fn return_success(&self) {
        self.return_error(ClaimResult::Success);
    }

    /// `SetupUrlLoader` followed by `DownloadToString`: sends `body` to `url`.
    /// Without a transport, the claim fails with `InitializationFailed`.
    fn send(
        &self,
        body: Vec<u8>,
        url: &str,
        max_response_bytes: usize,
        reply: fn(&Self, Option<Vec<u8>>),
    ) {
        let Some(transport) = self.transport.clone() else {
            self.return_error(ClaimResult::InitializationFailed);
            return;
        };
        let api_key = self.state.borrow().api_key.clone();
        let weak = self.this.clone();
        transport.post(
            url,
            &api_key,
            body,
            max_response_bytes,
            TimeDelta::from_secs(REQUEST_TIMEOUT_SECONDS),
            Box::new(move |response_body| {
                if let Some(verifier) = weak.upgrade() {
                    reply(&verifier, response_body);
                }
            }),
        );
    }

    /// `SendOprfRequest`.
    fn send_oprf_request(&self, client: Rc<dyn PsmRlweClient>) {
        let oprf_request = match client.create_oprf_request() {
            Ok(request) => request,
            Err(PsmClientError) => {
                self.return_error(ClaimResult::CreateOprfRequestFailed);
                return;
            }
        };
        self.send(
            oprf_request,
            PRIVATE_SET_OPRF_URL,
            MAX_OPRF_RESPONSE_SIZE_BYTES,
            Self::on_check_membership_oprf_done,
        );
    }

    /// `OnCheckMembershipOprfDone`.
    fn on_check_membership_oprf_done(&self, response_body: Option<Vec<u8>>) {
        let Some(response_body) = response_body else {
            self.return_error(ClaimResult::ConnectionError);
            return;
        };
        let Some(client) = self.state.borrow().psm_client.clone() else {
            panic!("the PSM client is not set");
        };
        let query_request = match client.create_query_request(&response_body) {
            Ok(request) => request,
            Err(CreateQueryError::ParseFailed) => {
                self.return_error(ClaimResult::InvalidOprfReply);
                return;
            }
            Err(CreateQueryError::CreateFailed) => {
                self.return_error(ClaimResult::CreateQueryRequestFailed);
                return;
            }
        };
        self.send(
            query_request,
            PRIVATE_SET_QUERY_URL,
            MAX_QUERY_RESPONSE_SIZE_BYTES,
            Self::on_check_membership_query_done,
        );
    }

    /// `OnCheckMembershipQueryDone`.
    fn on_check_membership_query_done(&self, response_body: Option<Vec<u8>>) {
        let Some(response_body) = response_body else {
            self.return_error(ClaimResult::ConnectionError);
            return;
        };
        let Some(client) = self.state.borrow().psm_client.clone() else {
            panic!("the PSM client is not set");
        };
        let Some(memberships) = client.process_query_response(&response_body) else {
            self.return_error(ClaimResult::InvalidQueryReply);
            return;
        };
        // The reply must have exactly one membership response.
        let [is_member] = memberships.as_slice() else {
            self.return_error(ClaimResult::InvalidResponse);
            return;
        };
        self.state.borrow_mut().is_member = *is_member;
        self.return_success();
    }
}

impl PsmClaimVerifier for PsmClaimVerifierImpl {
    fn testing_flag(&self) -> &Cell<bool> {
        &self.testing
    }

    /// `CheckPsmClaim`. Only one claim can be checked at a time; a second
    /// request gets `HandlerBusy` at once.
    fn check_psm_claim(&self, serial: &str, manufacturer: &str, model: &str, callback: Callback) {
        if self.state.borrow().claim_callback.is_some() {
            callback(ClaimResult::HandlerBusy);
            return;
        }

        let psm_rlwe_ids = get_psm_device_id(serial, manufacturer, model);
        {
            let mut state = self.state.borrow_mut();
            state.api_key = self
                .transport
                .as_ref()
                .map(|transport| transport.api_key())
                .unwrap_or_default();
            state.claim_callback = Some(callback);
        }

        match self
            .client_factory
            .create_client(&psm_rlwe_ids, self.is_testing())
        {
            Err(PsmClientError) => self.return_error(ClaimResult::CreatePsmClientFailed),
            Ok(client) => {
                self.state.borrow_mut().psm_client = Some(client.clone());
                self.send_oprf_request(client);
            }
        }
    }

    /// `GetMembership`: whether the device is a member of the carrier lock
    /// group, from the last successful claim.
    fn get_membership(&self) -> bool {
        self.state.borrow().is_member
    }
}
