// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/spotlight/register_screen_request.{h,cc}`.
//!
//! [`RegisterScreenRequest`] is a `UrlFetchRequestBase` subclass in C++. Here
//! it owns the base, and the base's hooks are a private
//! [`RegisterScreenHooks`]. The hooks keep the callback and hold the request
//! only by a `Weak`, so a reply that arrives after the request was dropped
//! does nothing, as the C++ `WeakPtr` does.

use std::cell::RefCell;
use std::ops::Deref;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromeos_ash_s1::boca_constants::{
    CONTENT_TYPE_APPLICATION_JSON, DEVICE_ID, DEVICE_INFO, GAIA_ID, HOST_DEVICE,
    REGISTER_SCREEN_URL_TEMPLATE, SPOTLIGHT_CONNECTION_CODE, SPOTLIGHT_CONNECTION_PARAM, USER,
};
use chromium_base::task::TaskQueue;
use chromium_base::value::{Dict, Value};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use google_apis_common_s1::api_error_codes::ApiErrorCode;
use google_apis_common_s1::base_requests::{
    HttpRequestMethod, RequestSender, UrlFetchRequestBase, UrlFetchRequestHooks,
};
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

/// `RegisterScreenParam`: the fields of the register request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RegisterScreenParam {
    pub connection_code: String,
    pub student_gaia_id: String,
    pub student_device_id: String,
}

impl RegisterScreenParam {
    /// The constructor, which takes the three fields in order.
    pub fn new(
        connection_code: String,
        student_gaia_id: String,
        student_device_id: String,
    ) -> Self {
        Self {
            connection_code,
            student_gaia_id,
            student_device_id,
        }
    }
}

/// `RegisterScreenRequestCallback`: gets `true` on success, or the error code.
pub type RegisterScreenRequestCallback = Box<dyn FnOnce(Result<bool, ApiErrorCode>)>;

/// `ParseResponse`: the body is not read. The result is always success, when
/// there was no HTTP error.
fn parse_response(_json: Vec<u8>) -> bool {
    true
}

/// The hooks of the base request. They keep the callback and the parameter,
/// and they hold the request only weakly.
struct RegisterScreenHooks {
    /// The `WeakPtr` factory of the C++ class, for the replies.
    this: Weak<RegisterScreenHooks>,
    /// The task queue of the sender, where the replies run.
    origin_task_runner: TaskQueue,
    session_id: String,
    register_screen_param: RefCell<RegisterScreenParam>,
    url_base: RefCell<String>,
    callback: RefCell<Option<RegisterScreenRequestCallback>>,
    /// The request, set once the base has been made.
    request: RefCell<Weak<UrlFetchRequestBase>>,
}

impl RegisterScreenHooks {
    /// `RegisterScreenRequest::RunCallbackOnPrematureFailure`.
    ///
    /// # Panics
    ///
    /// Panics when the callback was already taken with
    /// [`RegisterScreenRequest::callback`], as a null C++ `OnceCallback` cannot
    /// be run.
    fn run_callback_on_premature_failure_impl(&self, error: ApiErrorCode) {
        let callback = self.callback.borrow_mut().take();
        let Some(callback) = callback else {
            panic!("the callback of the register screen request was already taken");
        };
        callback(Err(error));
    }

    /// `RegisterScreenRequest::OnDataParsed`: runs the callback with success,
    /// then completes the request.
    fn on_data_parsed(&self, _success: bool) {
        let callback = self.callback.borrow_mut().take();
        let Some(callback) = callback else {
            panic!("the callback of the register screen request was already taken");
        };
        callback(Ok(true));
        let request = self.request.borrow().upgrade();
        if let Some(request) = request {
            request.on_process_url_fetch_results_complete();
        }
    }
}

impl UrlFetchRequestHooks for RegisterScreenHooks {
    /// `RegisterScreenRequest::GetURL`: the template with the session id,
    /// resolved against the base URL.
    fn get_url(&self) -> GURL {
        let relative = REGISTER_SCREEN_URL_TEMPLATE.replace("$1", &self.session_id);
        gurl(&self.url_base.borrow()).resolve(&Url::default(), relative.as_bytes())
    }

    /// `RegisterScreenRequest::MapReasonToError`: the code is kept.
    fn map_reason_to_error(&self, code: ApiErrorCode, _reason: &str) -> ApiErrorCode {
        code
    }

    /// `RegisterScreenRequest::IsSuccessfulErrorCode`: only HTTP 200 is a
    /// success.
    fn is_successful_error_code(&self, error: ApiErrorCode) -> bool {
        error == ApiErrorCode::HTTP_SUCCESS
    }

    /// `RegisterScreenRequest::GetRequestType`.
    fn get_request_type(&self) -> HttpRequestMethod {
        HttpRequestMethod::Post
    }

    /// `RegisterScreenRequest::GetContentData`: the body is the connection
    /// code and the student's device, as JSON.
    fn get_content_data(
        &self,
        upload_content_type: &mut Vec<u8>,
        upload_content: &mut Vec<u8>,
    ) -> bool {
        *upload_content_type = CONTENT_TYPE_APPLICATION_JSON.as_bytes().to_vec();
        let param = self.register_screen_param.borrow();

        let mut connection_param = Dict::new();
        connection_param.insert(
            SPOTLIGHT_CONNECTION_CODE.to_string(),
            Value::from(param.connection_code.as_str()),
        );
        let mut root = Dict::new();
        root.insert(
            SPOTLIGHT_CONNECTION_PARAM.to_string(),
            Value::Dict(connection_param),
        );

        let mut host = Dict::new();
        host.insert(
            GAIA_ID.to_string(),
            Value::from(param.student_gaia_id.as_str()),
        );
        let mut host_device_info = Dict::new();
        host_device_info.insert(USER.to_string(), Value::Dict(host));

        let mut host_device = Dict::new();
        host_device.insert(
            DEVICE_ID.to_string(),
            Value::from(param.student_device_id.as_str()),
        );
        host_device_info.insert(DEVICE_INFO.to_string(), Value::Dict(host_device));
        root.insert(HOST_DEVICE.to_string(), Value::Dict(host_device_info));

        *upload_content = Value::Dict(root).to_json().into_bytes();
        true
    }

    /// `RegisterScreenRequest::ProcessURLFetchResults`. A failed response is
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
                self.run_callback_on_premature_failure_impl(error);
                base.on_process_url_fetch_results_complete();
            }
        }
    }

    /// `RegisterScreenRequest::RunCallbackOnPrematureFailure`.
    fn run_callback_on_premature_failure(&self, _base: &UrlFetchRequestBase, code: ApiErrorCode) {
        self.run_callback_on_premature_failure_impl(code);
    }
}

/// `RegisterScreenRequest`: a request to the Spotlight register-screen API.
/// It derefs to the [`UrlFetchRequestBase`], which has the methods of the C++
/// base class, such as `start`.
pub struct RegisterScreenRequest {
    base: Rc<UrlFetchRequestBase>,
    /// Keeps the hooks alive as long as the request.
    hooks: Rc<RegisterScreenHooks>,
}

impl RegisterScreenRequest {
    /// The constructor: `sender` sends the request, `session_id` fills the
    /// URL, `url_base` is the base of the URL, and `callback` gets the result.
    pub fn new(
        sender: Rc<dyn RequestSender>,
        session_id: String,
        register_screen_param: RegisterScreenParam,
        url_base: String,
        callback: RegisterScreenRequestCallback,
    ) -> Self {
        let origin_task_runner = sender.task_runner();
        let hooks = Rc::new_cyclic(|this| RegisterScreenHooks {
            this: this.clone(),
            origin_task_runner,
            session_id,
            register_screen_param: RefCell::new(register_screen_param),
            url_base: RefCell::new(url_base),
            callback: RefCell::new(Some(callback)),
            request: RefCell::new(Weak::new()),
        });
        let base = Rc::new(UrlFetchRequestBase::new(sender, hooks.clone(), None, None));
        *hooks.request.borrow_mut() = Rc::downgrade(&base);
        Self { base, hooks }
    }

    /// `session_id()`: the session id of the URL.
    pub fn session_id(&self) -> String {
        self.hooks.session_id.clone()
    }

    /// `set_register_screen_param`: replaces the parameter of the body.
    pub fn set_register_screen_param(&self, register_screen_param: RegisterScreenParam) {
        *self.hooks.register_screen_param.borrow_mut() = register_screen_param;
    }

    /// `OverrideURLForTesting`: replaces the base URL.
    pub fn override_url_for_testing(&self, url: String) {
        *self.hooks.url_base.borrow_mut() = url;
    }

    /// `callback()`: takes the callback out of the request. Returns `None`
    /// when it was taken before.
    pub fn callback(&self) -> Option<RegisterScreenRequestCallback> {
        self.hooks.callback.borrow_mut().take()
    }
}

impl Deref for RegisterScreenRequest {
    type Target = UrlFetchRequestBase;

    fn deref(&self) -> &UrlFetchRequestBase {
        &self.base
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_network::{header_value, install_environment, FakeNetwork, NetworkSender};
    use google_apis_common_s1::base_requests::{
        AuthenticatedRequestInterface, UrlFetchRequestBase,
    };
    use std::cell::Cell;

    /// The user agent of the C++ tests.
    const TEST_USER_AGENT: &str = "test-user-agent";

    /// The body that the C++ test expects.
    const CONTENT: &str = r#"{"connectionParam":{"connectionCode":"123456"},"hostDevice":{"deviceInfo":{"deviceId":"d1"},"user":{"gaiaId":"1"}}}"#;

    /// The result that the callback of a request stores.
    type ResultSlot = Rc<RefCell<Option<Result<bool, ApiErrorCode>>>>;

    fn result_slot() -> (ResultSlot, RegisterScreenRequestCallback) {
        let result: ResultSlot = Rc::new(RefCell::new(None));
        let sink = result.clone();
        (
            result,
            Box::new(move |value| {
                *sink.borrow_mut() = Some(value);
            }),
        )
    }

    /// Starts the request of the C++ test, as `StartRequestWithAuthRetry` does
    /// with a `DummyAuthService`: the access token is "dummy". The base URL is
    /// replaced, as `OverrideURLForTesting` does.
    fn start_request_on_network(
        queue: &TaskQueue,
        network: &Rc<FakeNetwork>,
        callback: RegisterScreenRequestCallback,
    ) -> RegisterScreenRequest {
        install_environment(queue);
        let sender = Rc::new(NetworkSender::new(queue, network));
        let request = RegisterScreenRequest::new(
            sender,
            "session_id".to_string(),
            RegisterScreenParam::new("123456".into(), "1".into(), "d1".into()),
            "https://test".to_string(),
            callback,
        );
        request.override_url_for_testing("https://example.test/".to_string());
        request.start(
            "dummy",
            TEST_USER_AGENT,
            Rc::new(|_: &dyn AuthenticatedRequestInterface| {}),
        );
        request
    }

    /// `InitRegisterScreenRequestSucceed`: the POST goes to the register URL
    /// with the JSON body of the C++ test, and the 200 answer is a success.
    #[test]
    fn init_register_screen_request_succeed() {
        let queue = TaskQueue::default();
        let network = Rc::new(FakeNetwork::default());
        let (result, callback) = result_slot();
        let _request = start_request_on_network(&queue, &network, callback);
        queue.run_until_idle();

        assert_eq!(network.num_pending(), 1);
        let Some(sent) = network.recorded_request(0) else {
            panic!("the request reached the network");
        };
        assert_eq!(sent.method, "POST");
        assert_eq!(
            sent.url,
            "https://example.test/v1/sessions/session_id/viewScreen:register"
        );
        assert_eq!(
            header_value(&sent.headers, "Content-Type"),
            Some(&b"application/json"[..])
        );
        assert_eq!(sent.body.as_deref(), Some(CONTENT.as_bytes()));

        assert!(network.simulate_response(&sent.url, 0, 200, b""));
        queue.run_until_idle();
        assert_eq!(*result.borrow(), Some(Ok(true)));
    }

    /// `InitRegisterScreenAndFail`: the same request, answered with HTTP 500,
    /// gives the error code of the answer.
    #[test]
    fn init_register_screen_and_fail() {
        let queue = TaskQueue::default();
        let network = Rc::new(FakeNetwork::default());
        let (result, callback) = result_slot();
        let _request = start_request_on_network(&queue, &network, callback);
        queue.run_until_idle();

        let Some(sent) = network.recorded_request(0) else {
            panic!("the request reached the network");
        };
        assert_eq!(sent.method, "POST");
        assert_eq!(
            sent.url,
            "https://example.test/v1/sessions/session_id/viewScreen:register"
        );
        assert_eq!(
            header_value(&sent.headers, "Content-Type"),
            Some(&b"application/json"[..])
        );
        assert_eq!(sent.body.as_deref(), Some(CONTENT.as_bytes()));

        assert!(network.simulate_response(&sent.url, 0, 500, b""));
        queue.run_until_idle();
        assert_eq!(
            *result.borrow(),
            Some(Err(ApiErrorCode::HTTP_INTERNAL_SERVER_ERROR))
        );
    }

    /// A sender that runs its tasks on one queue and counts the finished
    /// requests.
    struct FakeSender {
        queue: TaskQueue,
        finished: Cell<usize>,
    }

    impl RequestSender for FakeSender {
        fn get_traffic_annotation_tag(
            &self,
        ) -> chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag{
            chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag {
                unique_id_hash_code: 0,
            }
        }

        fn url_loader_factory(
            &self,
        ) -> Option<Rc<dyn chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory>>
        {
            None
        }

        fn task_runner(&self) -> TaskQueue {
            self.queue.clone()
        }

        fn blocking_task_runner(&self) -> TaskQueue {
            self.queue.clone()
        }

        fn request_finished(&self, _request: &UrlFetchRequestBase) {
            self.finished.set(self.finished.get() + 1);
        }
    }

    fn new_sender() -> Rc<FakeSender> {
        Rc::new(FakeSender {
            queue: TaskQueue::default(),
            finished: Cell::new(0),
        })
    }

    fn new_request(
        sender: &Rc<FakeSender>,
        callback: RegisterScreenRequestCallback,
    ) -> RegisterScreenRequest {
        RegisterScreenRequest::new(
            sender.clone(),
            "session_id".to_string(),
            RegisterScreenParam::new("123456".into(), "1".into(), "d1".into()),
            "https://test".to_string(),
            callback,
        )
    }

    /// `InitRegisterScreenRequestSucceed`, through the hooks: the method, the
    /// URL and the body are the ones of the C++ test.
    #[test]
    fn init_register_screen_request_request_parts() {
        let sender = new_sender();
        let request = new_request(&sender, Box::new(|_| {}));
        request.override_url_for_testing("https://example.test/".to_string());
        assert_eq!(request.session_id(), "session_id");
        assert_eq!(request.hooks.get_request_type(), HttpRequestMethod::Post);
        assert_eq!(
            request.hooks.get_url().spec(),
            b"https://example.test/v1/sessions/session_id/viewScreen:register"
        );
        let mut content_type = Vec::new();
        let mut content = Vec::new();
        assert!(request
            .hooks
            .get_content_data(&mut content_type, &mut content));
        assert_eq!(content_type, b"application/json");
        assert_eq!(
            content,
            br#"{"connectionParam":{"connectionCode":"123456"},"hostDevice":{"deviceInfo":{"deviceId":"d1"},"user":{"gaiaId":"1"}}}"#
        );
    }

    /// `InitRegisterScreenAndFail`: a failed response reports its code, and
    /// the other code paths are the same.
    #[test]
    fn failed_response_reports_the_error_code() {
        let sender = new_sender();
        let result: Rc<RefCell<Option<Result<bool, ApiErrorCode>>>> = Rc::new(RefCell::new(None));
        let sink = result.clone();
        let request = new_request(
            &sender,
            Box::new(move |value| {
                *sink.borrow_mut() = Some(value);
            }),
        );
        request
            .hooks
            .run_callback_on_premature_failure_impl(ApiErrorCode::HTTP_INTERNAL_SERVER_ERROR);
        assert_eq!(
            *result.borrow(),
            Some(Err(ApiErrorCode::HTTP_INTERNAL_SERVER_ERROR))
        );
    }

    #[test]
    fn success_runs_the_callback_with_true() {
        let sender = new_sender();
        let result: Rc<RefCell<Option<Result<bool, ApiErrorCode>>>> = Rc::new(RefCell::new(None));
        let sink = result.clone();
        let request = new_request(
            &sender,
            Box::new(move |value| {
                *sink.borrow_mut() = Some(value);
            }),
        );
        request.hooks.on_data_parsed(true);
        assert_eq!(*result.borrow(), Some(Ok(true)));
    }

    #[test]
    fn callback_can_be_taken_once() {
        let sender = new_sender();
        let request = new_request(&sender, Box::new(|_| {}));
        assert!(request.callback().is_some());
        assert!(request.callback().is_none());
    }

    #[test]
    fn set_register_screen_param_replaces_the_body() {
        let sender = new_sender();
        let request = new_request(&sender, Box::new(|_| {}));
        request.set_register_screen_param(RegisterScreenParam::new(
            "9".into(),
            "2".into(),
            "d2".into(),
        ));
        let mut content_type = Vec::new();
        let mut content = Vec::new();
        assert!(request
            .hooks
            .get_content_data(&mut content_type, &mut content));
        assert_eq!(
            content,
            br#"{"connectionParam":{"connectionCode":"9"},"hostDevice":{"deviceInfo":{"deviceId":"d2"},"user":{"gaiaId":"2"}}}"#
        );
    }
}
