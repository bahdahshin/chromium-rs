// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/session_api/remove_student_request.{h,cc}`.
//!
//! [`RemoveStudentRequest`] is a `UrlFetchRequestBase` subclass in C++. Here it
//! owns the base, and the base's hooks are a private [`RemoveStudentHooks`].
//! The hooks hold the request only by a `Weak`, so a reply that arrives after
//! the request was dropped does nothing, as the C++ `WeakPtr` does.

use std::cell::RefCell;
use std::ops::Deref;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromeos_ash_s1::boca_constants::{
    CONTENT_TYPE_APPLICATION_JSON, GAIA_ID, REMOVE_STUDENT_URL_TEMPLATE, USERS,
};
use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, Value};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use google_apis_common_s1::api_error_codes::ApiErrorCode;
use google_apis_common_s1::base_requests::{
    HttpRequestMethod, RequestSender, UrlFetchRequestBase, UrlFetchRequestHooks,
};
use google_apis_gaia_s1::gaia_id::GaiaId;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

use crate::url_template::replace_string_placeholders;

/// `RemoveStudentCallback`: gets `true` on success, or the error code.
pub type RemoveStudentCallback = Box<dyn FnOnce(Result<bool, ApiErrorCode>)>;

/// `ParseResponse`: the body is not read. The result is always success, when
/// there was no HTTP error.
fn parse_response(_json: Vec<u8>) -> bool {
    true
}

/// The hooks of the base request. They keep the callback and the request
/// data, and they hold the request only weakly.
struct RemoveStudentHooks {
    /// The `WeakPtr` factory of the C++ class, for the replies.
    this: Weak<RemoveStudentHooks>,
    /// The task queue of the sender, where the replies run.
    origin_task_runner: TaskQueue,
    gaia_id: GaiaId,
    session_id: String,
    student_ids: RefCell<Vec<String>>,
    url_base: RefCell<String>,
    callback: RefCell<Option<RemoveStudentCallback>>,
    /// The request, set once the base has been made.
    request: RefCell<Weak<UrlFetchRequestBase>>,
}

impl RemoveStudentHooks {
    /// `RemoveStudentRequest::RunCallbackOnPrematureFailure`.
    ///
    /// # Panics
    ///
    /// Panics when the callback was already taken with
    /// [`RemoveStudentRequest::callback`], as a null C++ `OnceCallback` cannot
    /// be run.
    fn run_callback(&self, result: Result<bool, ApiErrorCode>) {
        let callback = self.callback.borrow_mut().take();
        let Some(callback) = callback else {
            panic!("the callback of the remove student request was already taken");
        };
        callback(result);
    }

    /// `RemoveStudentRequest::OnDataParsed`: runs the callback with success,
    /// then completes the request.
    fn on_data_parsed(&self, _success: bool) {
        self.run_callback(Ok(true));
        let request = self.request.borrow().upgrade();
        if let Some(request) = request {
            request.on_process_url_fetch_results_complete();
        }
    }
}

impl UrlFetchRequestHooks for RemoveStudentHooks {
    /// `RemoveStudentRequest::GetURL`: the template with the GAIA id and the
    /// session id, resolved against the base URL.
    fn get_url(&self) -> GURL {
        let relative = replace_string_placeholders(
            REMOVE_STUDENT_URL_TEMPLATE,
            &[&self.gaia_id.to_string(), &self.session_id],
        );
        gurl(&self.url_base.borrow()).resolve(&Url::default(), relative.as_bytes())
    }

    /// `RemoveStudentRequest::MapReasonToError`: the code is kept.
    fn map_reason_to_error(&self, code: ApiErrorCode, _reason: &str) -> ApiErrorCode {
        code
    }

    /// `RemoveStudentRequest::IsSuccessfulErrorCode`: only HTTP 200 is a
    /// success.
    fn is_successful_error_code(&self, error: ApiErrorCode) -> bool {
        error == ApiErrorCode::HTTP_SUCCESS
    }

    /// `RemoveStudentRequest::GetRequestType`.
    fn get_request_type(&self) -> HttpRequestMethod {
        HttpRequestMethod::Post
    }

    /// `RemoveStudentRequest::GetContentData`: the body is
    /// `{"users": [{"gaiaId": ...}, ...]}`.
    fn get_content_data(
        &self,
        upload_content_type: &mut Vec<u8>,
        upload_content: &mut Vec<u8>,
    ) -> bool {
        *upload_content_type = CONTENT_TYPE_APPLICATION_JSON.as_bytes().to_vec();
        let users: Vec<Value> = self
            .student_ids
            .borrow()
            .iter()
            .map(|id| {
                let mut item = Dict::new();
                item.insert(GAIA_ID.to_string(), Value::from(id.as_str()));
                Value::Dict(item)
            })
            .collect();
        let mut root = Dict::new();
        root.insert(USERS.to_string(), Value::List(users));
        // `base::WriteJson(root).value_or("")`: the JSON writer does not fail
        // for a dictionary of strings.
        *upload_content = Value::Dict(root).to_json().into_bytes();
        true
    }

    /// `RemoveStudentRequest::ProcessURLFetchResults`. A failed response is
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

    /// `RemoveStudentRequest::RunCallbackOnPrematureFailure`.
    fn run_callback_on_premature_failure(&self, _base: &UrlFetchRequestBase, code: ApiErrorCode) {
        self.run_callback(Err(code));
    }
}

/// `RemoveStudentRequest`: removes students from a session. It derefs to the
/// [`UrlFetchRequestBase`], which has the methods of the C++ base class.
pub struct RemoveStudentRequest {
    base: Rc<UrlFetchRequestBase>,
    /// Keeps the hooks alive as long as the request.
    hooks: Rc<RemoveStudentHooks>,
}

impl RemoveStudentRequest {
    /// The constructor: `sender` sends the request, `base_url` is the base of
    /// the URL, and `callback` gets the result.
    pub fn new(
        sender: Rc<dyn RequestSender>,
        base_url: String,
        gaia_id: GaiaId,
        session_id: String,
        callback: RemoveStudentCallback,
    ) -> Self {
        let origin_task_runner = sender.task_runner();
        let hooks = Rc::new_cyclic(|this| RemoveStudentHooks {
            this: this.clone(),
            origin_task_runner,
            gaia_id,
            session_id,
            student_ids: RefCell::new(Vec::new()),
            url_base: RefCell::new(base_url),
            callback: RefCell::new(Some(callback)),
            request: RefCell::new(Weak::new()),
        });
        let base = Rc::new(UrlFetchRequestBase::new(sender, hooks.clone(), None, None));
        *hooks.request.borrow_mut() = Rc::downgrade(&base);
        Self { base, hooks }
    }

    /// `callback()`: takes the callback out of the request. Returns `None`
    /// when it was taken before.
    pub fn callback(&self) -> Option<RemoveStudentCallback> {
        self.hooks.callback.borrow_mut().take()
    }

    /// `gaia_id()`.
    pub fn gaia_id(&self) -> &GaiaId {
        &self.hooks.gaia_id
    }

    /// `session_id()`.
    pub fn session_id(&self) -> &str {
        &self.hooks.session_id
    }

    /// `student_ids()`.
    pub fn student_ids(&self) -> Vec<String> {
        self.hooks.student_ids.borrow().clone()
    }

    /// `set_student_ids()`.
    pub fn set_student_ids(&self, student_ids: Vec<String>) {
        *self.hooks.student_ids.borrow_mut() = student_ids;
    }

    /// `OverrideURLForTesting`: replaces the base URL.
    pub fn override_url_for_testing(&self, url: String) {
        *self.hooks.url_base.borrow_mut() = url;
    }
}

impl Deref for RemoveStudentRequest {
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

    fn new_request(result: &Result_) -> RemoveStudentRequest {
        let sink = result.clone();
        let request = RemoveStudentRequest::new(
            new_sender(),
            "https://test".to_string(),
            GaiaId::new("1".to_string()),
            "session_id".to_string(),
            Box::new(move |value| {
                *sink.borrow_mut() = Some(value);
            }),
        );
        request.override_url_for_testing("https://example.test/".to_string());
        request
    }

    /// The parts of the request that the C++ test checks on the wire.
    fn check_request_parts(request: &RemoveStudentRequest, expected_body: &str) {
        assert_eq!(request.hooks.get_request_type(), HttpRequestMethod::Post);
        assert_eq!(
            request.hooks.get_url().spec(),
            b"https://example.test/v1/teachers/1/sessions/session_id/students:remove"
        );
        let mut content_type = Vec::new();
        let mut content = Vec::new();
        assert!(request
            .hooks
            .get_content_data(&mut content_type, &mut content));
        assert_eq!(content_type, b"application/json");
        assert_eq!(content, expected_body.as_bytes());
    }

    /// `RemoveMultipleStudentAndSucceed`.
    #[test]
    fn remove_multiple_student_and_succeed() {
        let result: Result_ = Rc::new(RefCell::new(None));
        let request = new_request(&result);
        request.set_student_ids(vec!["2".to_string(), "3".to_string()]);
        check_request_parts(
            &request,
            "{\"users\":[{\"gaiaId\":\"2\"},{\"gaiaId\":\"3\"}]}",
        );
        request.hooks.on_data_parsed(true);
        assert_eq!(*result.borrow(), Some(Ok(true)));
    }

    /// `RemoveEmptyStudentListAndSucceed`.
    #[test]
    fn remove_empty_student_list_and_succeed() {
        let result: Result_ = Rc::new(RefCell::new(None));
        let request = new_request(&result);
        check_request_parts(&request, "{\"users\":[]}");
        request.hooks.on_data_parsed(true);
        assert_eq!(*result.borrow(), Some(Ok(true)));
    }

    /// `RemoveStudentAndFail`: the server answers with an internal error.
    #[test]
    fn remove_student_and_fail() {
        let result: Result_ = Rc::new(RefCell::new(None));
        let request = new_request(&result);
        check_request_parts(&request, "{\"users\":[]}");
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
