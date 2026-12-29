// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/tachyon_authed_client_impl.{h,cc}`.
//!
//! [`TachyonAuthedClientImpl`] sends a request with an OAuth token. A request
//! that the server rejects for its token is sent once more, with a new token.
//!
//! The C++ `base::ThreadPool` serialization of the proto is done on the
//! calling thread here, because a `MessageLite` object is not `Send`. The
//! request is then sent in the same order as in C++, and the replies come
//! from the same callbacks.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromeos_ash_s12::tachyon_response::{Status, TachyonResponse};
use chromeos_ash_s14::tachyon_client::TachyonClient;
use chromeos_ash_s2::request_data_wrapper::RequestDataWrapper;
use chromeos_ash_s2::tachyon_authed_client::{MessageLite, TachyonAuthedClient};
use chromeos_ash_s6::token_manager::TokenManager;

/// `kMaxAuthRetries`: how many times a request is sent again after an
/// authentication failure.
const MAX_AUTH_RETRIES: i32 = 1;

/// The request as the client passes it around.
type Request = Box<RequestDataWrapper<TachyonResponse>>;

/// `TachyonAuthedClientImpl`.
///
/// The token manager is shared with the owner, as the C++ raw pointer is. The
/// manager must not run the callback of `force_fetch_token` inside that call,
/// because the client holds its borrow then.
pub struct TachyonAuthedClientImpl {
    inner: Rc<Inner>,
}

/// The state of the client. The callbacks reach it through a `Weak`
/// reference, as the C++ `WeakPtr` does.
struct Inner {
    /// `client_`.
    client: Box<dyn TachyonClient>,
    /// `oauth_token_manager_`.
    oauth_token_manager: Rc<RefCell<dyn TokenManager>>,
}

impl TachyonAuthedClientImpl {
    /// The constructor of the C++ class.
    pub fn new(
        client: Box<dyn TachyonClient>,
        oauth_token_manager: Rc<RefCell<dyn TokenManager>>,
    ) -> TachyonAuthedClientImpl {
        TachyonAuthedClientImpl {
            inner: Rc::new(Inner {
                client,
                oauth_token_manager,
            }),
        }
    }
}

impl TachyonAuthedClient<TachyonResponse> for TachyonAuthedClientImpl {
    /// `StartAuthedRequest`.
    fn start_authed_request(&mut self, request_data: Request, request_proto: Box<dyn MessageLite>) {
        let request_string = request_proto.serialize_as_string();
        Inner::on_request_serialized(&self.inner, request_data, request_string);
    }

    /// `StartAuthedRequestString`.
    fn start_authed_request_string(&mut self, request_data: Request, request_string: Vec<u8>) {
        Inner::on_request_serialized(&self.inner, request_data, request_string);
    }
}

impl Inner {
    /// `OnRequestSerialized`: the body is set, then the request is sent with
    /// a token, which is fetched first when there is none.
    fn on_request_serialized(this: &Rc<Inner>, mut request_data: Request, request_string: Vec<u8>) {
        request_data.content_data = request_string;

        let has_token = this
            .oauth_token_manager
            .borrow_mut()
            .get_token_string()
            .is_some();
        if has_token {
            Inner::start_authed_request_internal(this, request_data, true);
            return;
        }

        let weak: Weak<Inner> = Rc::downgrade(this);
        this.oauth_token_manager
            .borrow_mut()
            .force_fetch_token(Box::new(move |success: bool| {
                if let Some(inner) = weak.upgrade() {
                    Inner::start_authed_request_internal(&inner, request_data, success);
                }
            }));
    }

    /// `StartAuthedRequestInternal`.
    fn start_authed_request_internal(
        this: &Rc<Inner>,
        mut request_data: Request,
        has_oauth_token: bool,
    ) {
        if !has_oauth_token {
            Inner::respond_with_auth_error(request_data.response_cb);
            return;
        }

        let (oauth_token, oauth_version) = {
            let mut manager = this.oauth_token_manager.borrow_mut();
            (manager.get_token_string(), manager.get_fetched_version())
        };
        let Some(oauth_token) = oauth_token else {
            Inner::respond_with_auth_error(request_data.response_cb);
            return;
        };

        request_data.oauth_version = oauth_version;
        let weak: Weak<Inner> = Rc::downgrade(this);
        this.client.start_request(
            request_data,
            oauth_token,
            Box::new(move |request_data: Request| {
                if let Some(inner) = weak.upgrade() {
                    Inner::on_request_auth_failure(&inner, request_data);
                }
            }),
        );
    }

    /// `OnRequestAuthFailure`: the server rejected the token of the request.
    fn on_request_auth_failure(this: &Rc<Inner>, mut request_data: Request) {
        if request_data.oauth_retry_num >= MAX_AUTH_RETRIES {
            Inner::respond_with_auth_error(request_data.response_cb);
            return;
        }
        request_data.oauth_retry_num += 1;

        // Check for the token version to make sure it is not the same as the
        // one used in the auth failure request.
        let (has_token, fetched_version) = {
            let mut manager = this.oauth_token_manager.borrow_mut();
            (
                manager.get_token_string().is_some(),
                manager.get_fetched_version(),
            )
        };
        if has_token && request_data.oauth_version != fetched_version {
            Inner::start_authed_request_internal(this, request_data, true);
            return;
        }

        let weak: Weak<Inner> = Rc::downgrade(this);
        this.oauth_token_manager
            .borrow_mut()
            .force_fetch_token(Box::new(move |success: bool| {
                if let Some(inner) = weak.upgrade() {
                    Inner::start_authed_request_internal(&inner, request_data, success);
                }
            }));
    }

    /// Runs the response callback of the request with an auth error.
    fn respond_with_auth_error(response_cb: Box<dyn FnOnce(TachyonResponse)>) {
        response_cb(TachyonResponse::from_status(Status::AuthError));
    }
}
