// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/session_api/student_heartbeat_request.{h,cc}`.
//!
//! [`StudentHeartbeatRequest`] is a `UrlFetchRequestBase` subclass in C++. Here
//! it owns the base, and the base's hooks are a private
//! [`StudentHeartbeatHooks`]. The hooks hold the request only by a `Weak`, so a
//! reply that arrives after the request was dropped does nothing, as the C++
//! `WeakPtr` does.

use std::cell::RefCell;
use std::ops::Deref;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromeos_ash_s1::boca_constants::STUDENT_HEARTBEAT_URL_TEMPLATE;
use chromium_base::task::TaskQueue;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use google_apis_common_s1::api_error_codes::ApiErrorCode;
use google_apis_common_s1::base_requests::{
    RequestSender, UrlFetchRequestBase, UrlFetchRequestHooks,
};
use google_apis_gaia_s1::gaia_id::GaiaId;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

use crate::url_template::replace_string_placeholders;

/// `StudentHeartbeatCallback`: gets `true` on success, or the error code.
pub type StudentHeartbeatCallback = Box<dyn FnOnce(Result<bool, ApiErrorCode>)>;

/// `ParseResponse`: the body is not read. The result is always success, when
/// there was no HTTP error.
fn parse_response(_json: Vec<u8>) -> bool {
    true
}

/// The hooks of the base request. They keep the callback and the request
/// data, and they hold the request only weakly.
struct StudentHeartbeatHooks {
    /// The `WeakPtr` factory of the C++ class, for the replies.
    this: Weak<StudentHeartbeatHooks>,
    /// The task queue of the sender, where the replies run.
    origin_task_runner: TaskQueue,
    session_id: String,
    gaia_id: GaiaId,
    device_id: String,
    student_group_id: String,
    url_base: RefCell<String>,
    callback: RefCell<Option<StudentHeartbeatCallback>>,
    /// The request, set once the base has been made.
    request: RefCell<Weak<UrlFetchRequestBase>>,
}

impl StudentHeartbeatHooks {
    /// `StudentHeartbeatRequest::RunCallbackOnPrematureFailure`.
    ///
    /// # Panics
    ///
    /// Panics when the callback was already taken with
    /// [`StudentHeartbeatRequest::callback`], as a null C++ `OnceCallback`
    /// cannot be run.
    fn run_callback(&self, result: Result<bool, ApiErrorCode>) {
        let callback = self.callback.borrow_mut().take();
        let Some(callback) = callback else {
            panic!("the callback of the student heartbeat request was already taken");
        };
        callback(result);
    }

    /// `StudentHeartbeatRequest::OnDataParsed`: runs the callback with success,
    /// then completes the request.
    fn on_data_parsed(&self, _success: bool) {
        self.run_callback(Ok(true));
        let request = self.request.borrow().upgrade();
        if let Some(request) = request {
            request.on_process_url_fetch_results_complete();
        }
    }
}

impl UrlFetchRequestHooks for StudentHeartbeatHooks {
    /// `StudentHeartbeatRequest::GetURL`: the template with the session id,
    /// the GAIA id, the device id and the student group id, resolved against
    /// the base URL.
    fn get_url(&self) -> GURL {
        let relative = replace_string_placeholders(
            STUDENT_HEARTBEAT_URL_TEMPLATE,
            &[
                &self.session_id,
                &self.gaia_id.to_string(),
                &self.device_id,
                &self.student_group_id,
            ],
        );
        gurl(&self.url_base.borrow()).resolve(&Url::default(), relative.as_bytes())
    }

    /// `StudentHeartbeatRequest::MapReasonToError`: the code is kept.
    fn map_reason_to_error(&self, code: ApiErrorCode, _reason: &str) -> ApiErrorCode {
        code
    }

    /// `StudentHeartbeatRequest::IsSuccessfulErrorCode`: only HTTP 200 is a
    /// success.
    fn is_successful_error_code(&self, error: ApiErrorCode) -> bool {
        error == ApiErrorCode::HTTP_SUCCESS
    }

    /// `StudentHeartbeatRequest::ProcessURLFetchResults`. A failed response is
    /// reported at once. Otherwise the body is parsed on the blocking task
    /// queue, and the reply runs on the sender's task queue.
    fn process_url_fetch_results(
        &self,
        base: &UrlFetchRequestBase,
        _response_head: Option<&URLResponseHead>,
        _response_file: PathBuf,
        response_body: Vec<u8>,
    ) {
        let error = base.get_error_code();
        match error {
            ApiErrorCode::HTTP_SUCCESS => {
                let weak_hooks = self.this.clone();
                let origin_task_runner = self.origin_task_runner.clone();
                base.blocking_task_runner().post(move || {
                    let parsed = parse_response(response_body);
                    origin_task_runner.post(move || {
                        if let Some(hooks) = weak_hooks.upgrade() {
                            hooks.on_data_parsed(parsed);
                        }
                    });
                });
            }
            _ => {
                self.run_callback(Err(error));
                base.on_process_url_fetch_results_complete();
            }
        }
    }

    /// `StudentHeartbeatRequest::RunCallbackOnPrematureFailure`.
    fn run_callback_on_premature_failure(&self, _base: &UrlFetchRequestBase, code: ApiErrorCode) {
        self.run_callback(Err(code));
    }
}

/// `StudentHeartbeatRequest`: the heartbeat of a student device. It derefs to
/// the [`UrlFetchRequestBase`], which has the methods of the C++ base class.
pub struct StudentHeartbeatRequest {
    base: Rc<UrlFetchRequestBase>,
    /// Keeps the hooks alive as long as the request.
    hooks: Rc<StudentHeartbeatHooks>,
}

impl StudentHeartbeatRequest {
    /// The constructor: `sender` sends the request, `base_url` is the base of
    /// the URL, and `callback` gets the result.
    pub fn new(
        sender: Rc<dyn RequestSender>,
        base_url: String,
        session_id: String,
        gaia_id: GaiaId,
        device_id: String,
        student_group_id: String,
        callback: StudentHeartbeatCallback,
    ) -> Self {
        let origin_task_runner = sender.task_runner();
        let hooks = Rc::new_cyclic(|this| StudentHeartbeatHooks {
            this: this.clone(),
            origin_task_runner,
            session_id,
            gaia_id,
            device_id,
            student_group_id,
            url_base: RefCell::new(base_url),
            callback: RefCell::new(Some(callback)),
            request: RefCell::new(Weak::new()),
        });
        let base = Rc::new(UrlFetchRequestBase::new(sender, hooks.clone(), None, None));
        *hooks.request.borrow_mut() = Rc::downgrade(&base);
        Self { base, hooks }
    }

    /// `session_id()`.
    pub fn session_id(&self) -> String {
        self.hooks.session_id.clone()
    }

    /// `gaia_id()`.
    pub fn gaia_id(&self) -> &GaiaId {
        &self.hooks.gaia_id
    }

    /// `device_id()`.
    pub fn device_id(&self) -> String {
        self.hooks.device_id.clone()
    }

    /// `student_group_id()`.
    pub fn student_group_id(&self) -> String {
        self.hooks.student_group_id.clone()
    }

    /// `callback()`: takes the callback out of the request. Returns `None`
    /// when it was taken before.
    pub fn callback(&self) -> Option<StudentHeartbeatCallback> {
        self.hooks.callback.borrow_mut().take()
    }

    /// `OverrideURLForTesting`: replaces the base URL.
    pub fn override_url_for_testing(&self, url: String) {
        *self.hooks.url_base.borrow_mut() = url;
    }
}

impl Deref for StudentHeartbeatRequest {
    type Target = UrlFetchRequestBase;

    fn deref(&self) -> &UrlFetchRequestBase {
        &self.base
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::new_sender;

    type Result_ = Rc<RefCell<Option<Result<bool, ApiErrorCode>>>>;

    fn new_request(result: &Result_) -> StudentHeartbeatRequest {
        let sink = result.clone();
        let request = StudentHeartbeatRequest::new(
            new_sender(),
            "https://test".to_string(),
            "session_id".to_string(),
            GaiaId::new("1".to_string()),
            "device_id".to_string(),
            "student_group_id".to_string(),
            Box::new(move |value| {
                *sink.borrow_mut() = Some(value);
            }),
        );
        request.override_url_for_testing("https://example.test/".to_string());
        request
    }

    /// `StudentHeartbeatSucceed`: the path of the request has the query, and
    /// a parsed reply gives `true`.
    #[test]
    fn student_heartbeat_succeed() {
        let result: Result_ = Rc::new(RefCell::new(None));
        let request = new_request(&result);
        assert_eq!(
            request.hooks.get_url().spec(),
            b"https://example.test/v1/sessions/session_id/students/1/devices/device_id:heartbeat?studentGroupId=student_group_id"
        );
        request.hooks.on_data_parsed(true);
        assert_eq!(*result.borrow(), Some(Ok(true)));
    }

    /// `StudentHeartbeatFail`: the server answers with an internal error.
    #[test]
    fn student_heartbeat_fail() {
        let result: Result_ = Rc::new(RefCell::new(None));
        let request = new_request(&result);
        assert_eq!(
            request.hooks.get_url().spec(),
            b"https://example.test/v1/sessions/session_id/students/1/devices/device_id:heartbeat?studentGroupId=student_group_id"
        );
        request.hooks.run_callback_on_premature_failure(
            &request.base,
            ApiErrorCode::HTTP_INTERNAL_SERVER_ERROR,
        );
        assert_eq!(
            *result.borrow(),
            Some(Err(ApiErrorCode::HTTP_INTERNAL_SERVER_ERROR))
        );
    }
}
