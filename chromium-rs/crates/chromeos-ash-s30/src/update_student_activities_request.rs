// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/session_api/update_student_activities_request.{h,cc}`.
//!
//! [`UpdateStudentActivitiesRequest`] is a `UrlFetchRequestBase` subclass in
//! C++. Here it owns the base, and the base's hooks are a private
//! [`UpdateStudentActivitiesHooks`]. The hooks hold the request only by a
//! `Weak`, so a reply that arrives after the request was dropped does nothing,
//! as the C++ `WeakPtr` does.

use std::cell::RefCell;
use std::ops::Deref;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromeos_ash_s1::boca_constants::{
    ACTIVE_TAB, ACTIVITIES, CONTENT_TYPE_APPLICATION_JSON, INSERT_STUDENT_ACTIVITY, TITLE,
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

/// `UpdateStudentActivitiesCallback`: gets `true` on success, or the error
/// code.
pub type UpdateStudentActivitiesCallback = Box<dyn FnOnce(Result<bool, ApiErrorCode>)>;

/// `ParseResponse`: the body is not read. The result is always success, when
/// there was no HTTP error.
fn parse_response(_json: Vec<u8>) -> bool {
    true
}

/// The hooks of the base request. They keep the callback and the request
/// data, and they hold the request only weakly.
struct UpdateStudentActivitiesHooks {
    /// The `WeakPtr` factory of the C++ class, for the replies.
    this: Weak<UpdateStudentActivitiesHooks>,
    /// The task queue of the sender, where the replies run.
    origin_task_runner: TaskQueue,
    session_id: String,
    gaia_id: GaiaId,
    device_id: String,
    active_tab_title: RefCell<String>,
    url_base: RefCell<String>,
    callback: RefCell<Option<UpdateStudentActivitiesCallback>>,
    /// The request, set once the base has been made.
    request: RefCell<Weak<UrlFetchRequestBase>>,
}

impl UpdateStudentActivitiesHooks {
    /// `UpdateStudentActivitiesRequest::RunCallbackOnPrematureFailure`.
    ///
    /// # Panics
    ///
    /// Panics when the callback was already taken, as a null C++
    /// `OnceCallback` cannot be run.
    fn run_callback(&self, result: Result<bool, ApiErrorCode>) {
        let callback = self.callback.borrow_mut().take();
        let Some(callback) = callback else {
            panic!("the callback of the update student activities request was already taken");
        };
        callback(result);
    }

    /// `UpdateStudentActivitiesRequest::OnDataParsed`: runs the callback with
    /// success, then completes the request.
    fn on_data_parsed(&self, _success: bool) {
        self.run_callback(Ok(true));
        let request = self.request.borrow().upgrade();
        if let Some(request) = request {
            request.on_process_url_fetch_results_complete();
        }
    }
}

impl UrlFetchRequestHooks for UpdateStudentActivitiesHooks {
    /// `UpdateStudentActivitiesRequest::GetURL`: the template with the session
    /// id, the GAIA id and the device id, resolved against the base URL.
    fn get_url(&self) -> GURL {
        let relative = replace_string_placeholders(
            INSERT_STUDENT_ACTIVITY,
            &[&self.session_id, &self.gaia_id.to_string(), &self.device_id],
        );
        gurl(&self.url_base.borrow()).resolve(&Url::default(), relative.as_bytes())
    }

    /// `UpdateStudentActivitiesRequest::MapReasonToError`: the code is kept.
    fn map_reason_to_error(&self, code: ApiErrorCode, _reason: &str) -> ApiErrorCode {
        code
    }

    /// `UpdateStudentActivitiesRequest::IsSuccessfulErrorCode`: only HTTP 200
    /// is a success.
    fn is_successful_error_code(&self, error: ApiErrorCode) -> bool {
        error == ApiErrorCode::HTTP_SUCCESS
    }

    /// `UpdateStudentActivitiesRequest::GetRequestType`.
    fn get_request_type(&self) -> HttpRequestMethod {
        HttpRequestMethod::Post
    }

    /// `UpdateStudentActivitiesRequest::GetContentData`: the body is
    /// `{"activities": [...]}`, with one active tab when the title is not
    /// empty.
    fn get_content_data(
        &self,
        upload_content_type: &mut Vec<u8>,
        upload_content: &mut Vec<u8>,
    ) -> bool {
        *upload_content_type = CONTENT_TYPE_APPLICATION_JSON.as_bytes().to_vec();
        let mut activities = Vec::new();
        let title = self.active_tab_title.borrow().clone();
        if !title.is_empty() {
            let mut tab = Dict::new();
            tab.insert(TITLE.to_string(), Value::from(title.as_str()));
            let mut activity = Dict::new();
            activity.insert(ACTIVE_TAB.to_string(), Value::Dict(tab));
            activities.push(Value::Dict(activity));
        }
        let mut root = Dict::new();
        root.insert(ACTIVITIES.to_string(), Value::List(activities));
        // `base::WriteJson(root).value_or("")`: the JSON writer does not fail
        // for a dictionary of strings.
        *upload_content = Value::Dict(root).to_json().into_bytes();
        true
    }

    /// `UpdateStudentActivitiesRequest::ProcessURLFetchResults`. A failed
    /// response is reported at once. Otherwise the body is parsed on the
    /// blocking task queue, and the reply runs on the sender's task queue.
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

    /// `UpdateStudentActivitiesRequest::RunCallbackOnPrematureFailure`.
    fn run_callback_on_premature_failure(&self, _base: &UrlFetchRequestBase, code: ApiErrorCode) {
        self.run_callback(Err(code));
    }
}

/// `UpdateStudentActivitiesRequest`: sends the activity of a student device.
/// It derefs to the [`UrlFetchRequestBase`], which has the methods of the C++
/// base class.
pub struct UpdateStudentActivitiesRequest {
    base: Rc<UrlFetchRequestBase>,
    /// Keeps the hooks alive as long as the request.
    hooks: Rc<UpdateStudentActivitiesHooks>,
}

impl UpdateStudentActivitiesRequest {
    /// The constructor: `sender` sends the request, `base_url` is the base of
    /// the URL, and `callback` gets the result.
    pub fn new(
        sender: Rc<dyn RequestSender>,
        base_url: String,
        session_id: String,
        gaia_id: GaiaId,
        device_id: String,
        callback: UpdateStudentActivitiesCallback,
    ) -> Self {
        let origin_task_runner = sender.task_runner();
        let hooks = Rc::new_cyclic(|this| UpdateStudentActivitiesHooks {
            this: this.clone(),
            origin_task_runner,
            session_id,
            gaia_id,
            device_id,
            active_tab_title: RefCell::new(String::new()),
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

    /// `active_tab_title()`.
    pub fn active_tab_title(&self) -> String {
        self.hooks.active_tab_title.borrow().clone()
    }

    /// `set_active_tab_title()`.
    pub fn set_active_tab_title(&self, active_tab_title: String) {
        *self.hooks.active_tab_title.borrow_mut() = active_tab_title;
    }

    /// `set_callback()`: replaces the callback.
    pub fn set_callback(&self, callback: UpdateStudentActivitiesCallback) {
        *self.hooks.callback.borrow_mut() = Some(callback);
    }

    /// `callback()`: takes the callback out of the request. Returns `None`
    /// when it was taken before.
    pub fn callback(&self) -> Option<UpdateStudentActivitiesCallback> {
        self.hooks.callback.borrow_mut().take()
    }

    /// `OverrideURLForTesting`: replaces the base URL.
    pub fn override_url_for_testing(&self, url: String) {
        *self.hooks.url_base.borrow_mut() = url;
    }
}

impl Deref for UpdateStudentActivitiesRequest {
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

    fn new_request(result: &Result_) -> UpdateStudentActivitiesRequest {
        let sink = result.clone();
        let request = UpdateStudentActivitiesRequest::new(
            new_sender(),
            "https://test".to_string(),
            "session_id".to_string(),
            GaiaId::new("1".to_string()),
            "device_id".to_string(),
            Box::new(move |value| {
                *sink.borrow_mut() = Some(value);
            }),
        );
        request.override_url_for_testing("https://example.test/".to_string());
        request
    }

    fn check_request_parts(request: &UpdateStudentActivitiesRequest, expected_body: &str) {
        assert_eq!(request.hooks.get_request_type(), HttpRequestMethod::Post);
        assert_eq!(
            request.hooks.get_url().spec(),
            b"https://example.test/v1/sessions/session_id/students/1/devices/device_id/activities:insert"
        );
        let mut content_type = Vec::new();
        let mut content = Vec::new();
        assert!(request
            .hooks
            .get_content_data(&mut content_type, &mut content));
        assert_eq!(content_type, b"application/json");
        assert_eq!(content, expected_body.as_bytes());
    }

    /// `UpdateActivityAndSucceed`.
    #[test]
    fn update_activity_and_succeed() {
        let result: Result_ = Rc::new(RefCell::new(None));
        let request = new_request(&result);
        request.set_active_tab_title("google.com".to_string());
        check_request_parts(
            &request,
            "{\"activities\":[{\"activeTab\":{\"title\":\"google.com\"}}]}",
        );
        request.hooks.on_data_parsed(true);
        assert_eq!(*result.borrow(), Some(Ok(true)));
    }

    /// `UpdateEmptyActivityAndSucceed`.
    #[test]
    fn update_empty_activity_and_succeed() {
        let result: Result_ = Rc::new(RefCell::new(None));
        let request = new_request(&result);
        check_request_parts(&request, "{\"activities\":[]}");
        request.hooks.on_data_parsed(true);
        assert_eq!(*result.borrow(), Some(Ok(true)));
    }

    /// `UpdateActivityAndFail`: the server answers with an internal error.
    #[test]
    fn update_activity_and_fail() {
        let result: Result_ = Rc::new(RefCell::new(None));
        let request = new_request(&result);
        request.set_active_tab_title("google.com".to_string());
        check_request_parts(
            &request,
            "{\"activities\":[{\"activeTab\":{\"title\":\"google.com\"}}]}",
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
