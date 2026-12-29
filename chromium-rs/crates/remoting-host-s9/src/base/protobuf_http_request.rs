// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/protobuf_http_request.h` and `.cc`: a simple unary
//! request.
//!
//! The request is used as `Rc<RefCell<ProtobufHttpRequest>>`, since the
//! base logic in [`crate::base::protobuf_http_request_base`] needs that.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_proto::remoting::base::protobuf_http_client_messages::Status as ProtobufHttpStatus;
use chromium_proto::wire::Message;
use net_base_s2::net_error_list::{ERR_EMPTY_RESPONSE, ERR_INVALID_RESPONSE};
use remoting_base_s1::http_status::HttpStatus;
use remoting_base_s1::protobuf_http_request_config::ProtobufHttpRequestConfig;

use crate::base::protobuf_http_request_base::{
    handle_retry, ProtobufHttpRequestBase, ProtobufHttpRequestOps,
};

/// The largest response body that is downloaded: 512 KB.
const K_MAX_RESPONSE_SIZE_BYTES: usize = 512 * 1024;

/// Parses the bytes of a response into a message. `ParseFromString()` in C++.
pub trait ProtobufResponse {
    /// Replaces the message with the parsed `data`. Returns false if the data
    /// can't be parsed.
    fn parse_from_bytes(&mut self, data: &[u8]) -> bool;
}

impl<M: Message> ProtobufResponse for M {
    fn parse_from_bytes(&mut self, data: &[u8]) -> bool {
        match M::decode(data) {
            Ok(message) => {
                *self = message;
                true
            }
            Err(_) => false,
        }
    }
}

/// The callback that receives the status and, on success, the response.
/// `ResponseCallback<ResponseType>` in C++.
pub type ResponseCallback<R> = Box<dyn FnOnce(&HttpStatus, Option<Box<R>>)>;

/// The callback that receives only the status. The base's
/// `OnceCallback<void(const HttpStatus&)>` in C++.
type StatusCallback = Box<dyn FnOnce(&HttpStatus)>;

/// A simple unary request. `ProtobufHttpRequest` in C++.
pub struct ProtobufHttpRequest {
    base: ProtobufHttpRequestBase,
    /// The time to wait before the request is considered to have failed. Zero
    /// disables the timeout. The default is 30 seconds.
    timeout_duration: TimeDelta,
    // The response callback. It owns the response message.
    response_callback: Option<StatusCallback>,
    // The response message that the callback owns. Set until the callback runs.
    response_message: Option<Rc<RefCell<dyn ProtobufResponse>>>,
}

impl ProtobufHttpRequest {
    /// Creates a request for `config`. Validates the config, as the base does.
    pub fn new(config: Box<ProtobufHttpRequestConfig>) -> Self {
        Self {
            base: ProtobufHttpRequestBase::new(config),
            timeout_duration: TimeDelta::from_millis(30_000),
            response_callback: None,
            response_message: None,
        }
    }

    /// Sets the time to wait for the network request before considering it an
    /// error. Zero disables the timeout.
    pub fn set_timeout_duration(&mut self, timeout_duration: TimeDelta) {
        self.timeout_duration = timeout_duration;
    }

    /// Sets the response callback. `ResponseType` is a protobuf message type.
    ///
    /// The response is `None` unless the status is OK.
    pub fn set_response_callback<R: Message + 'static>(&mut self, callback: ResponseCallback<R>) {
        let response = Rc::new(RefCell::new(R::default()));
        let response_for_callback = response.clone();
        self.response_message = Some(response);
        self.response_callback = Some(Box::new(move |status: &HttpStatus| {
            // The message is shared only with `response_message`, which is
            // cleared before the callback runs.
            let response = Rc::try_unwrap(response_for_callback)
                .ok()
                .map(RefCell::into_inner);
            let response = if status.ok() {
                response.map(Box::new)
            } else {
                None
            };
            callback(status, response);
        }));
    }

    /// Parses `response_body` into the response message.
    fn parse_response(this: &Rc<RefCell<Self>>, response_body: Option<Vec<u8>>) -> HttpStatus {
        let Some(response_body) = response_body else {
            // The C++ logs an error here.
            return HttpStatus::from_net_error(ERR_EMPTY_RESPONSE);
        };
        let response_message = this.borrow().response_message.clone();
        let Some(response_message) = response_message else {
            // Without a message to write to, the request fails.
            return HttpStatus::from_net_error(ERR_INVALID_RESPONSE);
        };
        if !response_message
            .borrow_mut()
            .parse_from_bytes(&response_body)
        {
            // The C++ logs an error here.
            return HttpStatus::from_net_error(ERR_INVALID_RESPONSE);
        }
        HttpStatus::ok_instance().clone()
    }

    /// Called with the body of the response, or `None` if there is none.
    fn on_response(this: &Rc<RefCell<Self>>, response_body: Option<Vec<u8>>) {
        let url_loader_status = this.borrow().base.get_url_loader_status();
        if url_loader_status.ok() {
            let status = Self::parse_response(this, response_body);
            run_response_callback(this, status, true);
            return;
        }

        // Parse the status from the response. The body is text in the status
        // message, so invalid UTF-8 is replaced. The C++ keeps the bytes.
        let api_error = response_body.as_deref().and_then(|bytes| {
            let api_status = ProtobufHttpStatus::decode(bytes).ok()?;
            if api_status.code <= 0 {
                return None;
            }
            let body = String::from_utf8_lossy(bytes);
            Some(HttpStatus::from_protobuf_status_with_body(
                &api_status,
                body.as_ref(),
            ))
        });
        match api_error {
            Some(actual_status) => {
                if !handle_retry(this, actual_status.error_code()) {
                    run_response_callback(this, actual_status, true);
                }
            }
            None => {
                // Fall back to the status of the URL loader.
                if !handle_retry(this, url_loader_status.error_code()) {
                    run_response_callback(this, url_loader_status, true);
                }
            }
        }
    }
}

/// `RunResponseCallback()`. Takes the invalidator and the callback out before
/// running them, since the callback may drop the request.
fn run_response_callback(
    this: &Rc<RefCell<ProtobufHttpRequest>>,
    status: HttpStatus,
    run_invalidator: bool,
) {
    let (invalidator, callback) = {
        let mut request = this.borrow_mut();
        let invalidator = if run_invalidator {
            request.base.invalidator.take()
        } else {
            None
        };
        // Drop the unowned reference before the callback destroys the message.
        request.response_message = None;
        (invalidator, request.response_callback.take())
    };
    if let Some(callback) = callback {
        callback(&status);
    }
    // Nothing of the request is accessed here: the callback may have deleted it.
    if let Some(invalidator) = invalidator {
        invalidator();
    }
}

impl ProtobufHttpRequestOps for ProtobufHttpRequest {
    fn base(&self) -> &ProtobufHttpRequestBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut ProtobufHttpRequestBase {
        &mut self.base
    }

    fn on_auth_failed(this: &Rc<RefCell<Self>>, status: &HttpStatus) {
        // The invalidator is not set yet, since the request was never started.
        run_response_callback(this, status.clone(), false);
    }

    fn start_request_internal(
        this: &Rc<RefCell<Self>>,
        loader_factory: Option<Rc<dyn URLLoaderFactory>>,
    ) {
        // The loader is cloned so that no borrow is held while it downloads.
        let url_loader = this.borrow().base.url_loader.clone();
        let Some(url_loader) = url_loader else {
            debug_assert!(false, "StartRequestInternal called without a URL loader");
            return;
        };
        // The callback holds a `Weak`: it does nothing once the request is gone.
        let weak = Rc::downgrade(this);
        url_loader.download_to_string(
            loader_factory,
            Box::new(move |response_body| {
                if let Some(this) = weak.upgrade() {
                    ProtobufHttpRequest::on_response(&this, response_body);
                }
            }),
            K_MAX_RESPONSE_SIZE_BYTES,
        );
    }

    fn get_request_timeout_duration(&self) -> TimeDelta {
        self.timeout_duration
    }
}
