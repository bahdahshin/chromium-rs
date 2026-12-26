// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Configuration of protobuf HTTP requests. Ports
//! `remoting/base/protobuf_http_request_config.{h,cc}`.

use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::time::TimeDelta;
use chromium_proto::wire::Message;
use net_base_s3::backoff_entry::Policy;
use net_http_s1::http_request_headers::{GET_METHOD, POST_METHOD};
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;

use crate::http_status::Code;

/// A protobuf message that can be serialized, as `google::protobuf::MessageLite`.
pub trait MessageLite {
    /// `SerializeAsString()`.
    fn serialize_as_string(&self) -> Vec<u8>;
}

impl<M: Message> MessageLite for M {
    fn serialize_as_string(&self) -> Vec<u8> {
        self.encode()
    }
}

/// `ProtobufHttpRequestConfig::RetryPolicy`: when and how long to retry.
#[derive(Clone, Debug, PartialEq)]
pub struct RetryPolicy {
    /// Must outlive the policy. The simple policy points at a static.
    pub backoff_policy: Option<&'static Policy>,
    /// A duration counted from the first attempt, after which the request is
    /// no longer retried.
    pub retry_timeout: TimeDelta,
    /// The error codes that trigger a retry.
    pub retriable_error_codes: BTreeSet<Code>,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            backoff_policy: None,
            retry_timeout: TimeDelta::default(),
            retriable_error_codes: BTreeSet::from([
                Code::ABORTED,
                Code::INTERNAL,
                Code::UNAVAILABLE,
                Code::NETWORK_ERROR,
            ]),
        }
    }
}

/// The backoff of `GetSimpleRetryPolicy`: 1 second, doubling, at most 30 seconds.
static SIMPLE_BACKOFF_POLICY: Policy = Policy {
    num_errors_to_ignore: 0,
    initial_delay_ms: 1000,
    multiply_factor: 2.0,
    jitter_factor: 0.5,
    maximum_backoff_ms: 30_000,
    entry_lifetime_ms: -1,
    // InformOfRequest() is called before the retry task is scheduled, so the
    // initial delay is technically used.
    always_use_initial_delay: false,
};

thread_local! {
    static SIMPLE_RETRY_POLICY: Rc<RetryPolicy> = Rc::new(RetryPolicy {
        backoff_policy: Some(&SIMPLE_BACKOFF_POLICY),
        retry_timeout: TimeDelta::from_minutes(1),
        ..RetryPolicy::default()
    });
}

/// A simple retry policy: retries for up to about one minute with exponential
/// backoff, for short operations. The policy is shared per thread.
pub fn get_simple_retry_policy() -> Rc<RetryPolicy> {
    SIMPLE_RETRY_POLICY.with(Rc::clone)
}

/// `ProtobufHttpRequestConfig`: the settings common to unary and stream requests.
/// The caller sets every field unless the field is documented otherwise.
pub struct ProtobufHttpRequestConfig {
    pub traffic_annotation: NetworkTrafficAnnotationTag,
    /// Must be present when `has_request_body` is true, and absent for GET.
    pub request_message: Option<Box<dyn MessageLite>>,
    pub path: String,
    pub authenticated: bool,
    pub provide_certificate: bool,
    pub method: String,
    /// Only needed when the request requires an API key.
    pub api_key: String,
    /// Retries when the error code is one of ABORTED, UNAVAILABLE or
    /// NETWORK_ERROR. `None` disables retries. Not supported by stream requests.
    pub retry_policy: Option<Rc<RetryPolicy>>,
}

impl ProtobufHttpRequestConfig {
    /// A configuration with the defaults: POST, authenticated, no retries.
    pub fn new(traffic_annotation: NetworkTrafficAnnotationTag) -> Self {
        Self {
            traffic_annotation,
            request_message: None,
            path: String::new(),
            authenticated: true,
            provide_certificate: false,
            method: String::from_utf8_lossy(POST_METHOD).into_owned(),
            api_key: String::new(),
            retry_policy: None,
        }
    }

    /// Checks that the fields agree with each other.
    ///
    /// # Panics
    ///
    /// Panics if the request message is absent for a request with a body, or
    /// present without one, or if the path is empty (`CHECK` in C++).
    pub fn validate(&self) {
        if self.has_request_body() {
            assert!(
                self.request_message.is_some(),
                "request message is required"
            );
        } else {
            assert!(self.request_message.is_none(), "GET request has no body");
        }
        assert!(!self.path.is_empty(), "path is required");
    }

    /// Returns true if `method` carries a serialized request body. Only GET is
    /// used as a request without one.
    pub fn has_request_body(&self) -> bool {
        self.method.as_bytes() != GET_METHOD
    }

    /// Sets `retry_policy` to `get_simple_retry_policy()`.
    pub fn use_simple_retry_policy(&mut self) {
        self.retry_policy = Some(get_simple_retry_policy());
    }
}
