// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/session_api/add_students_request.{h,cc}`.
//!
//! [`AddStudentsRequest`] is a `UrlFetchRequestBase` subclass in C++. Here it
//! owns the base, and the base's hooks are a private [`AddStudentsHooks`]. The
//! hooks hold the request only by a `Weak`, so a reply that arrives after the
//! request was dropped does nothing, as the C++ `WeakPtr` does.

use std::cell::RefCell;
use std::ops::Deref;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromeos_ash_s1::boca_constants::{
    ADD_STUDENTS_URL_TEMPLATE, CONTENT_TYPE_APPLICATION_JSON, EMAIL, FULL_NAME, GAIA_ID, PHOTO_URL,
    STUDENTS, STUDENT_GROUPS, STUDENT_GROUP_ID,
};
use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, Value};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use chromium_proto::chromeos::ash::components::boca::proto::roster::UserIdentity;
use google_apis_common_s1::api_error_codes::ApiErrorCode;
use google_apis_common_s1::base_requests::{
    HttpRequestMethod, RequestSender, UrlFetchRequestBase, UrlFetchRequestHooks,
};
use google_apis_gaia_s1::gaia_id::GaiaId;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

use crate::url_template::replace_string_placeholders;

/// `AddStudentsCallback`: gets `true` on success, or the error code.
pub type AddStudentsCallback = Box<dyn FnOnce(Result<bool, ApiErrorCode>)>;

/// `ParseResponse`: the body is not read. The result is always success, when
/// there was no HTTP error.
fn parse_response(_json: Vec<u8>) -> bool {
    true
}

/// The hooks of the base request. They keep the callback and the request
/// data, and they hold the request only weakly.
struct AddStudentsHooks {
    /// The `WeakPtr` factory of the C++ class, for the replies.
    this: Weak<AddStudentsHooks>,
    /// The task queue of the sender, where the replies run.
    origin_task_runner: TaskQueue,
    gaia_id: GaiaId,
    session_id: String,
    student_group_id: RefCell<String>,
    students: RefCell<Vec<UserIdentity>>,
    url_base: RefCell<String>,
    callback: RefCell<Option<AddStudentsCallback>>,
    /// The request, set once the base has been made.
    request: RefCell<Weak<UrlFetchRequestBase>>,
}

impl AddStudentsHooks {
    /// `AddStudentsRequest::RunCallbackOnPrematureFailure`.
    ///
    /// # Panics
    ///
    /// Panics when the callback was already taken with
    /// [`AddStudentsRequest::callback`], as a null C++ `OnceCallback` cannot be
    /// run.
    fn run_callback(&self, result: Result<bool, ApiErrorCode>) {
        let callback = self.callback.borrow_mut().take();
        let Some(callback) = callback else {
            panic!("the callback of the add students request was already taken");
        };
        callback(result);
    }

    /// `AddStudentsRequest::OnDataParsed`: runs the callback with success, then
    /// completes the request.
    fn on_data_parsed(&self, _success: bool) {
        self.run_callback(Ok(true));
        let request = self.request.borrow().upgrade();
        if let Some(request) = request {
            request.on_process_url_fetch_results_complete();
        }
    }
}

impl UrlFetchRequestHooks for AddStudentsHooks {
    /// `AddStudentsRequest::GetURL`: the template with the GAIA id and the
    /// session id, resolved against the base URL.
    fn get_url(&self) -> GURL {
        let relative = replace_string_placeholders(
            ADD_STUDENTS_URL_TEMPLATE,
            &[&self.gaia_id.to_string(), &self.session_id],
        );
        gurl(&self.url_base.borrow()).resolve(&Url::default(), relative.as_bytes())
    }

    /// `AddStudentsRequest::MapReasonToError`: the code is kept.
    fn map_reason_to_error(&self, code: ApiErrorCode, _reason: &str) -> ApiErrorCode {
        code
    }

    /// `AddStudentsRequest::IsSuccessfulErrorCode`: only HTTP 200 is a success.
    fn is_successful_error_code(&self, error: ApiErrorCode) -> bool {
        error == ApiErrorCode::HTTP_SUCCESS
    }

    /// `AddStudentsRequest::GetRequestType`.
    fn get_request_type(&self) -> HttpRequestMethod {
        HttpRequestMethod::Post
    }

    /// `AddStudentsRequest::GetContentData`: the body is
    /// `{"studentGroups": [{"studentGroupId": ..., "students": [...]}]}`.
    fn get_content_data(
        &self,
        upload_content_type: &mut Vec<u8>,
        upload_content: &mut Vec<u8>,
    ) -> bool {
        *upload_content_type = CONTENT_TYPE_APPLICATION_JSON.as_bytes().to_vec();
        let mut students = Vec::new();
        for student in self.students.borrow().iter() {
            let mut item = Dict::new();
            item.insert(GAIA_ID.to_string(), Value::from(student.gaia_id.as_str()));
            item.insert(EMAIL.to_string(), Value::from(student.email.as_str()));
            item.insert(
                FULL_NAME.to_string(),
                Value::from(student.full_name.as_str()),
            );
            item.insert(
                PHOTO_URL.to_string(),
                Value::from(student.photo_url.as_str()),
            );
            students.push(Value::Dict(item));
        }
        let mut student_group = Dict::new();
        student_group.insert(
            STUDENT_GROUP_ID.to_string(),
            Value::from(self.student_group_id.borrow().as_str()),
        );
        student_group.insert(STUDENTS.to_string(), Value::List(students));
        let mut root = Dict::new();
        root.insert(
            STUDENT_GROUPS.to_string(),
            Value::List(vec![Value::Dict(student_group)]),
        );
        // `base::WriteJson(root).value_or("")`: the JSON writer does not fail
        // for a dictionary of strings.
        *upload_content = Value::Dict(root).to_json().into_bytes();
        true
    }

    /// `AddStudentsRequest::ProcessURLFetchResults`. A failed response is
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

    /// `AddStudentsRequest::RunCallbackOnPrematureFailure`.
    fn run_callback_on_premature_failure(&self, _base: &UrlFetchRequestBase, code: ApiErrorCode) {
        self.run_callback(Err(code));
    }
}

/// `AddStudentsRequest`: adds students to a session. It derefs to the
/// [`UrlFetchRequestBase`], which has the methods of the C++ base class.
pub struct AddStudentsRequest {
    base: Rc<UrlFetchRequestBase>,
    /// Keeps the hooks alive as long as the request.
    hooks: Rc<AddStudentsHooks>,
}

impl AddStudentsRequest {
    /// The constructor: `sender` sends the request, `base_url` is the base of
    /// the URL, and `callback` gets the result.
    pub fn new(
        sender: Rc<dyn RequestSender>,
        base_url: String,
        gaia_id: GaiaId,
        session_id: String,
        callback: AddStudentsCallback,
    ) -> Self {
        let origin_task_runner = sender.task_runner();
        let hooks = Rc::new_cyclic(|this| AddStudentsHooks {
            this: this.clone(),
            origin_task_runner,
            gaia_id,
            session_id,
            student_group_id: RefCell::new(String::new()),
            students: RefCell::new(Vec::new()),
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
    pub fn callback(&self) -> Option<AddStudentsCallback> {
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

    /// `student_group_id()`.
    pub fn student_group_id(&self) -> String {
        self.hooks.student_group_id.borrow().clone()
    }

    /// `students()`.
    pub fn students(&self) -> Vec<UserIdentity> {
        self.hooks.students.borrow().clone()
    }

    /// `set_student_group_id()`.
    pub fn set_student_group_id(&self, student_group_id: String) {
        *self.hooks.student_group_id.borrow_mut() = student_group_id;
    }

    /// `set_students()`.
    pub fn set_students(&self, students: Vec<UserIdentity>) {
        *self.hooks.students.borrow_mut() = students;
    }

    /// `OverrideURLForTesting`: replaces the base URL.
    pub fn override_url_for_testing(&self, url: String) {
        *self.hooks.url_base.borrow_mut() = url;
    }
}

impl Deref for AddStudentsRequest {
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

    fn new_request(result: &Result_) -> AddStudentsRequest {
        let sender = new_sender();
        let sink = result.clone();
        let request = AddStudentsRequest::new(
            sender,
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

    /// The parts of the request that the C++ test checks on the wire: the
    /// method, the URL path, the content type and the body.
    fn check_request_parts(request: &AddStudentsRequest, expected_body: &str) {
        assert_eq!(request.hooks.get_request_type(), HttpRequestMethod::Post);
        assert_eq!(
            request.hooks.get_url().spec(),
            b"https://example.test/v1/teachers/1/sessions/session_id/students:add"
        );
        let mut content_type = Vec::new();
        let mut content = Vec::new();
        assert!(request
            .hooks
            .get_content_data(&mut content_type, &mut content));
        assert_eq!(content_type, b"application/json");
        assert_eq!(content, expected_body.as_bytes());
    }

    fn student(gaia_id: &str, email: &str, full_name: &str) -> UserIdentity {
        UserIdentity {
            gaia_id: gaia_id.to_string(),
            email: email.to_string(),
            full_name: full_name.to_string(),
            photo_url: "data:image/123".to_string(),
            ..Default::default()
        }
    }

    /// `AddMultipleStudentAndSucceed`.
    #[test]
    fn add_multiple_student_and_succeed() {
        let result: Result_ = Rc::new(RefCell::new(None));
        let request = new_request(&result);
        request.set_students(vec![
            student("2", "cat@gmail.com", "cat"),
            student("3", "dog@gmail.com", "dog"),
        ]);
        request.set_student_group_id("groupid".to_string());
        check_request_parts(
            &request,
            "{\"studentGroups\":[{\"studentGroupId\":\"groupid\",\"students\":[{\"email\":\"cat@gmail.com\",\"fullName\":\"cat\",\"gaiaId\":\"2\",\"photoUrl\":\"data:image/123\"},{\"email\":\"dog@gmail.com\",\"fullName\":\"dog\",\"gaiaId\":\"3\",\"photoUrl\":\"data:image/123\"}]}]}",
        );
        request.hooks.on_data_parsed(true);
        assert_eq!(*result.borrow(), Some(Ok(true)));
    }

    /// `AddEmptyStudentListAndSucceed`.
    #[test]
    fn add_empty_student_list_and_succeed() {
        let result: Result_ = Rc::new(RefCell::new(None));
        let request = new_request(&result);
        check_request_parts(
            &request,
            "{\"studentGroups\":[{\"studentGroupId\":\"\",\"students\":[]}]}",
        );
        request.hooks.on_data_parsed(true);
        assert_eq!(*result.borrow(), Some(Ok(true)));
    }

    /// `AddStudentsAndFail`: the server answers with an internal error.
    #[test]
    fn add_students_and_fail() {
        let result: Result_ = Rc::new(RefCell::new(None));
        let request = new_request(&result);
        check_request_parts(
            &request,
            "{\"studentGroups\":[{\"studentGroupId\":\"\",\"students\":[]}]}",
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
