// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/session_authz_service_client.h` and `.cc`.
//!
//! The C++ callbacks take an `HttpStatus` and an owned response, which is
//! `Option` in the Rust callbacks: `None` where the C++ passes a null
//! `unique_ptr`. The C++ class is an interface, so it is a trait.

use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;

use chromium_base::time::{TimeDelta, TimeTicks};
use net_base_s3::backoff_entry::Policy;
use remoting_base_s1::http_status::HttpStatus;
use remoting_base_s1::protobuf_http_request_config::RetryPolicy;

use crate::session_authz_service::{
    GenerateHostTokenResponseStruct, ReauthorizeHostResponseStruct,
    VerifySessionTokenResponseStruct,
};

/// Callback for `generate_host_token`.
pub type GenerateHostTokenCallback =
    Box<dyn FnOnce(HttpStatus, Option<GenerateHostTokenResponseStruct>)>;

/// Callback for `verify_session_token`.
pub type VerifySessionTokenCallback =
    Box<dyn FnOnce(HttpStatus, Option<VerifySessionTokenResponseStruct>)>;

/// Callback for `reauthorize_host`.
pub type ReauthorizeHostCallback =
    Box<dyn FnOnce(HttpStatus, Option<ReauthorizeHostResponseStruct>)>;

/// Returns `base::TimeTicks::Now()`: the time since the first call in this
/// process, measured with the monotonic clock.
fn ticks_now() -> TimeTicks {
    static START: OnceLock<Instant> = OnceLock::new();
    let start = START.get_or_init(Instant::now);
    let micros = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
    TimeTicks::from_origin(TimeDelta::from_micros(micros))
}

/// Backoff policy for reauthorizing a host: 5 seconds initially, doubling,
/// with 50% jitter, and at most one minute between attempts.
static REAUTH_BACKOFF_POLICY: Policy = Policy {
    num_errors_to_ignore: 0,
    initial_delay_ms: 5000,
    multiply_factor: 2.0,
    jitter_factor: 0.5,
    maximum_backoff_ms: 60_000,
    // Never discard.
    entry_lifetime_ms: -1,
    // `inform_of_request()` is called before the retry task is scheduled, so
    // the initial delay is technically used.
    always_use_initial_delay: false,
};

/// Returns the retry policy for reauthorizing a host whose token expires at
/// `token_expire_time`. The retry timeout is the time left until then, less
/// 5 seconds of leeway for network latency. It may be negative.
pub fn get_reauth_retry_policy(token_expire_time: TimeTicks) -> Rc<RetryPolicy> {
    Rc::new(RetryPolicy {
        backoff_policy: Some(&REAUTH_BACKOFF_POLICY),
        // Add some leeway to account for network latencies.
        retry_timeout: token_expire_time - ticks_now() - TimeDelta::from_secs_f64(5.0),
        ..RetryPolicy::default()
    })
}

/// Client of the session authorization service.
pub trait SessionAuthzServiceClient {
    /// Asks the service for a host token for a new session.
    fn generate_host_token(&mut self, callback: GenerateHostTokenCallback);

    /// Verifies a session token. `session_token` is a view of the caller's
    /// string.
    fn verify_session_token(&mut self, session_token: &str, callback: VerifySessionTokenCallback);

    /// Reauthorizes a host for a session that expires at `token_expire_time`.
    fn reauthorize_host(
        &mut self,
        session_reauth_token: &str,
        session_id: &str,
        token_expire_time: TimeTicks,
        callback: ReauthorizeHostCallback,
    );
}
