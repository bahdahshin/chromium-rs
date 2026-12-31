// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/instance_identity_token_getter_impl.{h,cc}`.
//!
//! [`InstanceIdentityTokenGetterImpl`] caches the instance identity token of
//! the Compute Engine service and asks for a new one when the cached token is
//! about to expire. The requests go through [`ComputeEngineIdentityClient`],
//! which [`ComputeEngineServiceClient`] implements. The tests use a fake of it.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::Value;
use remoting_base_s1::http_status::HttpStatus;
use remoting_base_s1::instance_identity_token_getter::{
    InstanceIdentityTokenGetter, TokenCallback,
};
use remoting_base_s7::compute_engine_service_client::{
    ComputeEngineServiceClient, ResponseCallback,
};
use remoting_host_s14::instance_identity_token::InstanceIdentityToken;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;

/// The requests that the getter makes on the client of the Compute Engine
/// service.
pub trait ComputeEngineIdentityClient {
    /// `GetInstanceIdentityToken(audience, callback)`: asks for the token of
    /// `audience`. `callback` runs with the response.
    fn get_instance_identity_token(&self, audience: &str, callback: ResponseCallback);
}

impl ComputeEngineIdentityClient for ComputeEngineServiceClient {
    fn get_instance_identity_token(&self, audience: &str, callback: ResponseCallback) {
        ComputeEngineServiceClient::get_instance_identity_token(self, audience, callback);
    }
}

/// The state that the requests of the client update.
struct State {
    /// The instance identity token from the last successful fetch.
    identity_token: String,
    /// The point at which the token should be refreshed.
    token_expiration_time: Time,
    /// The callbacks to run after the next fetch.
    queued_callbacks: Vec<TokenCallback>,
}

/// `InstanceIdentityTokenGetterImpl`: caches instance identity tokens for the
/// Compute Engine service requests and refreshes them as needed.
pub struct InstanceIdentityTokenGetterImpl<
    Client: ComputeEngineIdentityClient = ComputeEngineServiceClient,
> {
    /// An identifier that is embedded in the identity token.
    audience: String,
    /// Used to request an instance identity token.
    client: Client,
    /// The sequence of the getter. Its clock gives the current time.
    queue: TaskQueue,
    state: Rc<RefCell<State>>,
}

impl InstanceIdentityTokenGetterImpl<ComputeEngineServiceClient> {
    /// `InstanceIdentityTokenGetterImpl(audience, url_loader_factory)`. `queue`
    /// is the sequence that the getter and its client run on.
    pub fn new(
        audience: &str,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        queue: TaskQueue,
    ) -> Self {
        let client = ComputeEngineServiceClient::new(url_loader_factory, queue.clone());
        Self::with_client(audience, client, queue)
    }
}

impl<Client: ComputeEngineIdentityClient> InstanceIdentityTokenGetterImpl<Client> {
    /// The constructor with the client made by the caller.
    pub fn with_client(audience: &str, client: Client, queue: TaskQueue) -> Self {
        Self {
            audience: audience.to_string(),
            client,
            queue,
            state: Rc::new(RefCell::new(State {
                identity_token: String::new(),
                token_expiration_time: Time::default(),
                queued_callbacks: Vec::new(),
            })),
        }
    }
}

/// `OnTokenRetrieved()`: keeps a valid token and its expiration time, then runs
/// the queued callbacks with the token. An invalid token is not kept, and the
/// callbacks get the token that was kept before, which may be empty.
fn on_token_retrieved(state: &RefCell<State>, queue: &TaskQueue, response: &HttpStatus) {
    if response.ok() {
        let jwt = response.response_body();
        if let Some(validated_token) = InstanceIdentityToken::create(jwt.as_bytes()) {
            let now = queue.now();
            let mut state = state.borrow_mut();
            state.identity_token = jwt.to_string();
            match validated_token.payload().get("exp").and_then(Value::as_int) {
                Some(exp) => {
                    state.token_expiration_time = Time::from_time_t(i64::from(exp));
                }
                None => {
                    // The payload has no valid expiration: the token is
                    // refreshed at the next request.
                    state.token_expiration_time = now;
                }
            }
        }
    }

    let callbacks = std::mem::take(&mut state.borrow_mut().queued_callbacks);
    let token = state.borrow().identity_token.clone();
    for callback in callbacks {
        callback(&token);
    }
}

impl<Client: ComputeEngineIdentityClient> InstanceIdentityTokenGetter
    for InstanceIdentityTokenGetterImpl<Client>
{
    /// `RetrieveToken()`: calls `on_token` with the cached token, which is
    /// posted to the queue, or after the request for a new token completes.
    fn retrieve_token(&mut self, on_token: TokenCallback) {
        // Clear the token if it expires within five minutes, so that the
        // token given is still valid when it is used.
        let now = self.queue.now();
        let cached = {
            let mut state = self.state.borrow_mut();
            if state.token_expiration_time - TimeDelta::from_minutes(5) < now {
                state.identity_token.clear();
            }
            state.identity_token.clone()
        };
        if !cached.is_empty() {
            self.queue.post(move || on_token(&cached));
            return;
        }

        // Only the first caller makes a request. The others wait for its
        // response.
        let queued_count = {
            let mut state = self.state.borrow_mut();
            state.queued_callbacks.push(on_token);
            state.queued_callbacks.len()
        };
        if queued_count == 1 {
            let weak_state = Rc::downgrade(&self.state);
            let queue = self.queue.clone();
            let callback: ResponseCallback = Box::new(move |response: HttpStatus| {
                if let Some(state) = weak_state.upgrade() {
                    on_token_retrieved(&state, &queue, &response);
                }
            });
            self.client
                .get_instance_identity_token(&self.audience, callback);
        }
    }
}

#[cfg(test)]
mod tests;
