// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/session_api/join_session_request.{h,cc}`.
//!
//! The request is a `UrlFetchRequestBase`. Its hooks are a private
//! [`JoinSessionHooks`], which hold the request only by a `Weak`, as the C++
//! `WeakPtr` does for the replies.

use std::cell::RefCell;
use std::ops::Deref;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromeos_ash_s1::boca_constants::{
    CONTENT_TYPE_APPLICATION_JSON, DEVICE_ID, DEVICE_INFO, EMAIL, FULL_NAME, GAIA_ID,
    JOIN_SESSION_URL_TEMPLATE, PHOTO_URL, SESSION_JOIN_CODE, STUDENT,
};
use chromeos_ash_s20::session_parser::get_session_proto_from_json;
use chromeos_ash_s30::url_template::replace_string_placeholders;
use chromium_base::feature::FeatureList;
use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, Value};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use chromium_proto::chromeos::ash::components::boca::proto::roster::UserIdentity;
use chromium_proto::chromeos::ash::components::boca::proto::session::Session;
use google_apis_common_s1::api_error_codes::ApiErrorCode;
use google_apis_common_s1::base_requests::{
    HttpRequestMethod, RequestSender, UrlFetchRequestBase, UrlFetchRequestHooks,
};
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

/// `JoinSessionCallback`: gets the joined session, or the error.
pub type JoinSessionCallback = Box<dyn FnOnce(Result<Box<Session>, ApiErrorCode>)>;

/// The state of the request that the hooks and the request both use.
struct JoinState {
    join_code: String,
    user: UserIdentity,
    device_id: String,
    /// `url_base_`. It can be replaced for tests.
    url_base: String,
    /// `callback_`. It is taken when it runs, so it runs once.
    callback: Option<JoinSessionCallback>,
}

/// The hooks of the base request.
struct JoinSessionHooks {
    /// The `WeakPtr` factory of the C++ class, for the replies.
    this: Weak<JoinSessionHooks>,
    /// The task queue of the sender, where the replies run.
    origin_task_runner: TaskQueue,
    /// The feature state that the JSON parser reads, passed in place of the
    /// global one of C++.
    features: FeatureList,
    state: RefCell<JoinState>,
    /// The request, set once the base has been made.
    request: RefCell<Weak<UrlFetchRequestBase>>,
}

impl JoinSessionHooks {
    /// Runs the callback with `result`, taking it out first so that the
    /// callback runs with no borrow held.
    ///
    /// # Panics
    ///
    /// Panics if the callback has already run (`CHECK`).
    fn run_callback(&self, result: Result<Box<Session>, ApiErrorCode>) {
        let callback = self.state.borrow_mut().callback.take();
        match callback {
            Some(callback) => callback(result),
            None => panic!("callback_ is null"),
        }
    }

    /// `OnDataParsed`: reports the parsed session, then completes the request.
    fn on_data_parsed(&self, session: Option<Box<Session>>) {
        match session {
            None => self.run_callback(Err(ApiErrorCode::PARSE_ERROR)),
            Some(session) => self.run_callback(Ok(session)),
        }
        self.complete();
    }

    /// `OnProcessURLFetchResultsComplete` of the base request, when it still
    /// lives.
    fn complete(&self) {
        let request = self.request.borrow().upgrade();
        if let Some(request) = request {
            request.on_process_url_fetch_results_complete();
        }
    }
}

impl UrlFetchRequestHooks for JoinSessionHooks {
    /// `GetURL`: the join URL of the student, resolved against the base URL.
    fn get_url(&self) -> GURL {
        let state = self.state.borrow();
        let relative_url =
            replace_string_placeholders(JOIN_SESSION_URL_TEMPLATE, &[&state.user.gaia_id]);
        gurl(&state.url_base).resolve(&Url::default(), relative_url.as_bytes())
    }

    /// `MapReasonToError`: the code is kept.
    fn map_reason_to_error(&self, code: ApiErrorCode, _reason: &str) -> ApiErrorCode {
        code
    }

    /// `IsSuccessfulErrorCode`: only HTTP 200 is a success.
    fn is_successful_error_code(&self, error: ApiErrorCode) -> bool {
        error == ApiErrorCode::HTTP_SUCCESS
    }

    /// `GetRequestType`.
    fn get_request_type(&self) -> HttpRequestMethod {
        HttpRequestMethod::Post
    }

    /// `GetContentData`: the join code, the student and the device, as JSON.
    fn get_content_data(
        &self,
        upload_content_type: &mut Vec<u8>,
        upload_content: &mut Vec<u8>,
    ) -> bool {
        *upload_content_type = CONTENT_TYPE_APPLICATION_JSON.as_bytes().to_vec();
        let state = self.state.borrow();

        let mut identity = Dict::new();
        identity.insert(
            GAIA_ID.to_string(),
            Value::from(state.user.gaia_id.as_str()),
        );
        identity.insert(
            FULL_NAME.to_string(),
            Value::from(state.user.full_name.as_str()),
        );
        identity.insert(EMAIL.to_string(), Value::from(state.user.email.as_str()));
        identity.insert(
            PHOTO_URL.to_string(),
            Value::from(state.user.photo_url.as_str()),
        );

        let mut device = Dict::new();
        device.insert(DEVICE_ID.to_string(), Value::from(state.device_id.as_str()));

        let mut root = Dict::new();
        root.insert(
            SESSION_JOIN_CODE.to_string(),
            Value::from(state.join_code.as_str()),
        );
        root.insert(STUDENT.to_string(), Value::Dict(identity));
        root.insert(DEVICE_INFO.to_string(), Value::Dict(device));

        *upload_content = Value::Dict(root).to_json().into_bytes();
        true
    }

    /// `ProcessURLFetchResults`. A success is parsed on the blocking task
    /// queue, and the result is handled on the sender's task queue. Any other
    /// error is reported at once.
    fn process_url_fetch_results(
        &self,
        base: &UrlFetchRequestBase,
        _response_head: Option<&URLResponseHead>,
        _response_file: PathBuf,
        response_body: Vec<u8>,
    ) {
        let error = base.get_error_code();
        if error != ApiErrorCode::HTTP_SUCCESS {
            self.run_callback(Err(error));
            base.on_process_url_fetch_results_complete();
            return;
        }
        let weak_hooks = self.this.clone();
        let origin_task_runner = self.origin_task_runner.clone();
        let features = self.features.clone();
        base.blocking_task_runner().post(move || {
            // `GetSessionProtoFromJson(body, /*is_producer=*/false)`.
            let parsed = get_session_proto_from_json(&response_body, false, &features);
            origin_task_runner.post(move || {
                if let Some(hooks) = weak_hooks.upgrade() {
                    hooks.on_data_parsed(parsed);
                }
            });
        });
    }

    /// `RunCallbackOnPrematureFailure`.
    fn run_callback_on_premature_failure(&self, _base: &UrlFetchRequestBase, code: ApiErrorCode) {
        self.run_callback(Err(code));
    }
}

/// `ash::boca::JoinSessionRequest`: asks the School Tools server to join the
/// student to a session with a join code. It derefs to the
/// [`UrlFetchRequestBase`], which has the methods of the C++ base class.
pub struct JoinSessionRequest {
    base: Rc<UrlFetchRequestBase>,
    /// Keeps the hooks alive as long as the request.
    hooks: Rc<JoinSessionHooks>,
}

impl JoinSessionRequest {
    /// The constructor. `url_base` is the School Tools base URL, `user` the
    /// student, and `features` the feature state that parses the reply.
    pub fn new(
        sender: Rc<dyn RequestSender>,
        url_base: String,
        user: UserIdentity,
        device_id: String,
        join_code: String,
        callback: JoinSessionCallback,
        features: FeatureList,
    ) -> Self {
        let origin_task_runner = sender.task_runner();
        let hooks = Rc::new_cyclic(|this| JoinSessionHooks {
            this: this.clone(),
            origin_task_runner,
            features,
            state: RefCell::new(JoinState {
                join_code,
                user,
                device_id,
                url_base,
                callback: Some(callback),
            }),
            request: RefCell::new(Weak::new()),
        });
        let base = Rc::new(UrlFetchRequestBase::new(sender, hooks.clone(), None, None));
        *hooks.request.borrow_mut() = Rc::downgrade(&base);
        Self { base, hooks }
    }

    /// `OverrideURLForTesting`: replaces the base URL.
    pub fn override_url_for_testing(&self, url: String) {
        self.hooks.state.borrow_mut().url_base = url;
    }

    /// `callback()`: takes the callback out of the request. Returns `None`
    /// when it was already taken.
    pub fn callback(&self) -> Option<JoinSessionCallback> {
        self.hooks.state.borrow_mut().callback.take()
    }

    /// `gaia_id()`: the student. C++ returns a reference, which is a copy here.
    pub fn gaia_id(&self) -> UserIdentity {
        self.hooks.state.borrow().user.clone()
    }

    /// `device_id()`.
    pub fn device_id(&self) -> String {
        self.hooks.state.borrow().device_id.clone()
    }
}

impl Deref for JoinSessionRequest {
    type Target = UrlFetchRequestBase;
    fn deref(&self) -> &UrlFetchRequestBase {
        &self.base
    }
}

#[cfg(test)]
mod tests;
