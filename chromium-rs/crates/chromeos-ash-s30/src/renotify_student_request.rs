// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/session_api/renotify_student_request.{h,cc}`.
//!
//! [`RenotifyStudentRequest`] is a `UrlFetchRequestBase` subclass in C++. Here it
//! owns the base, and the base's hooks are a private [`RenotifyStudentHooks`].
//! The hooks hold the request only by a `Weak`, so a late call after the
//! request was dropped does nothing, as the C++ `WeakPtr` does.

use std::cell::RefCell;
use std::ops::Deref;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromeos_ash_s1::boca_constants::{
    CONTENT_TYPE_APPLICATION_JSON, GAIA_ID, NOTIFY_GET_ACTIVE_SESSION, USERS,
};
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

/// `RenotifyStudentCallback`: gets `true` on success, or the error code.
pub type RenotifyStudentCallback = Box<dyn FnOnce(Result<bool, ApiErrorCode>)>;

/// The hooks of the base request. They keep the callback and the request
/// data, and they hold the request only weakly.
struct RenotifyStudentHooks {
    gaia_id: GaiaId,
    session_id: String,
    student_ids: RefCell<Vec<String>>,
    url_base: RefCell<String>,
    callback: RefCell<Option<RenotifyStudentCallback>>,
    /// The request, set once the base has been made.
    request: RefCell<Weak<UrlFetchRequestBase>>,
}

impl RenotifyStudentHooks {
    /// `RenotifyStudentRequest::RunCallbackOnPrematureFailure`.
    ///
    /// # Panics
    ///
    /// Panics when the callback was already taken with
    /// [`RenotifyStudentRequest::callback`], as a null C++ `OnceCallback` cannot
    /// be run.
    fn run_callback(&self, result: Result<bool, ApiErrorCode>) {
        let callback = self.callback.borrow_mut().take();
        let Some(callback) = callback else {
            panic!("the callback of the renotify student request was already taken");
        };
        callback(result);
    }

    /// `RenotifyStudentRequest::OnDataParsed`: runs the callback with success,
    /// then completes the request.
    fn on_data_parsed(&self) {
        self.run_callback(Ok(true));
        let request = self.request.borrow().upgrade();
        if let Some(request) = request {
            request.on_process_url_fetch_results_complete();
        }
    }
}

impl UrlFetchRequestHooks for RenotifyStudentHooks {
    /// `RenotifyStudentRequest::GetURL`: the template with the GAIA id and the
    /// session id, resolved against the base URL.
    fn get_url(&self) -> GURL {
        let relative = replace_string_placeholders(
            NOTIFY_GET_ACTIVE_SESSION,
            &[&self.gaia_id.to_string(), &self.session_id],
        );
        gurl(&self.url_base.borrow()).resolve(&Url::default(), relative.as_bytes())
    }

    /// `RenotifyStudentRequest::MapReasonToError`: the code is kept.
    fn map_reason_to_error(&self, code: ApiErrorCode, _reason: &str) -> ApiErrorCode {
        code
    }

    /// `RenotifyStudentRequest::IsSuccessfulErrorCode`: only HTTP 200 is a
    /// success.
    fn is_successful_error_code(&self, error: ApiErrorCode) -> bool {
        error == ApiErrorCode::HTTP_SUCCESS
    }

    /// `RenotifyStudentRequest::GetRequestType`.
    fn get_request_type(&self) -> HttpRequestMethod {
        HttpRequestMethod::Post
    }

    /// `RenotifyStudentRequest::GetContentData`: the body is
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

    /// `RenotifyStudentRequest::ProcessURLFetchResults`. A failed response is
    /// reported at once. A successful one completes the request at once.
    fn process_url_fetch_results(
        &self,
        base: &UrlFetchRequestBase,
        _response_head: Option<&URLResponseHead>,
        _response_file: PathBuf,
        _response_body: Vec<u8>,
    ) {
        let error = base.get_error_code();
        match error {
            // The reply is not read: the C++ code does not parse it.
            ApiErrorCode::HTTP_SUCCESS => self.on_data_parsed(),
            _ => {
                self.run_callback(Err(error));
                base.on_process_url_fetch_results_complete();
            }
        }
    }

    /// `RenotifyStudentRequest::RunCallbackOnPrematureFailure`.
    fn run_callback_on_premature_failure(&self, _base: &UrlFetchRequestBase, code: ApiErrorCode) {
        self.run_callback(Err(code));
    }
}

/// `RenotifyStudentRequest`: notifies students from a session. It derefs to the
/// [`UrlFetchRequestBase`], which has the methods of the C++ base class.
pub struct RenotifyStudentRequest {
    base: Rc<UrlFetchRequestBase>,
    /// Keeps the hooks alive as long as the request.
    hooks: Rc<RenotifyStudentHooks>,
}

impl RenotifyStudentRequest {
    /// The constructor: `sender` sends the request, `base_url` is the base of
    /// the URL, and `callback` gets the result.
    pub fn new(
        sender: Rc<dyn RequestSender>,
        base_url: String,
        gaia_id: GaiaId,
        session_id: String,
        callback: RenotifyStudentCallback,
    ) -> Self {
        let hooks = Rc::new(RenotifyStudentHooks {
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
    pub fn callback(&self) -> Option<RenotifyStudentCallback> {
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

impl Deref for RenotifyStudentRequest {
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

    fn new_request(result: &Result_) -> RenotifyStudentRequest {
        let sink = result.clone();
        let request = RenotifyStudentRequest::new(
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
    fn check_request_parts(request: &RenotifyStudentRequest, expected_body: &str) {
        assert_eq!(request.hooks.get_request_type(), HttpRequestMethod::Post);
        assert_eq!(
            request.hooks.get_url().spec(),
            b"https://example.test/v1/teachers/1/sessions/session_id/students:notifyGetActiveSession"
        );
        let mut content_type = Vec::new();
        let mut content = Vec::new();
        assert!(request
            .hooks
            .get_content_data(&mut content_type, &mut content));
        assert_eq!(content_type, b"application/json");
        assert_eq!(content, expected_body.as_bytes());
    }

    /// `RenotifyMultipleStudentAndSucceed`.
    #[test]
    fn renotify_multiple_student_and_succeed() {
        let result: Result_ = Rc::new(RefCell::new(None));
        let request = new_request(&result);
        request.set_student_ids(vec!["2".to_string(), "3".to_string()]);
        check_request_parts(
            &request,
            "{\"users\":[{\"gaiaId\":\"2\"},{\"gaiaId\":\"3\"}]}",
        );
        request.hooks.on_data_parsed();
        assert_eq!(*result.borrow(), Some(Ok(true)));
    }

    /// `RenotifyEmptyStudentListAndSucceed`.
    #[test]
    fn renotify_empty_student_list_and_succeed() {
        let result: Result_ = Rc::new(RefCell::new(None));
        let request = new_request(&result);
        check_request_parts(&request, "{\"users\":[]}");
        request.hooks.on_data_parsed();
        assert_eq!(*result.borrow(), Some(Ok(true)));
    }

    /// `RenotifyStudentAndFail`: the server answers with an internal error.
    #[test]
    fn renotify_student_and_fail() {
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
