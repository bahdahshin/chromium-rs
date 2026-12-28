// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/session_api/upload_token_request.{h,cc}`.
//!
//! [`UploadTokenRequest`] is a `UrlFetchRequestBase` subclass in C++. Here it
//! owns the base, and the base's hooks are a private [`UploadTokenHooks`]. The
//! hooks hold the request only by a `Weak`, so a reply that arrives after the
//! request was dropped does nothing, as the C++ `WeakPtr` does.

use std::cell::RefCell;
use std::ops::Deref;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromeos_ash_s1::boca_constants::{CONTENT_TYPE_APPLICATION_JSON, UPLOAD_FCM_TOKEN_TEMPLATE};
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

/// `UploadTokenCallback`: gets `true` on success, or the error code.
pub type UploadTokenCallback = Box<dyn FnOnce(Result<bool, ApiErrorCode>)>;

/// `ParseResponse`: the body is not read. The result is always success, when
/// there was no HTTP error.
fn parse_response(_json: Vec<u8>) -> bool {
    true
}

/// The hooks of the base request. They keep the callback, the token and the
/// base URL, and they hold the request only weakly.
struct UploadTokenHooks {
    /// The `WeakPtr` factory of the C++ class, for the replies.
    this: Weak<UploadTokenHooks>,
    /// The task queue of the sender, where the replies run.
    origin_task_runner: TaskQueue,
    gaia_id: GaiaId,
    token: String,
    url_base: RefCell<String>,
    callback: RefCell<Option<UploadTokenCallback>>,
    /// The request, set once the base has been made.
    request: RefCell<Weak<UrlFetchRequestBase>>,
}

impl UploadTokenHooks {
    /// `UploadTokenRequest::RunCallbackOnPrematureFailure`.
    ///
    /// # Panics
    ///
    /// Panics when the callback was already taken with
    /// [`UploadTokenRequest::callback`], as a null C++ `OnceCallback` cannot be
    /// run.
    fn run_callback_on_premature_failure_impl(&self, error: ApiErrorCode) {
        let callback = self.callback.borrow_mut().take();
        let Some(callback) = callback else {
            panic!("the callback of the upload token request was already taken");
        };
        callback(Err(error));
    }

    /// `UploadTokenRequest::OnDataParsed`: runs the callback with success, then
    /// completes the request.
    fn on_data_parsed(&self, _success: bool) {
        let callback = self.callback.borrow_mut().take();
        let Some(callback) = callback else {
            panic!("the callback of the upload token request was already taken");
        };
        callback(Ok(true));
        let request = self.request.borrow().upgrade();
        if let Some(request) = request {
            request.on_process_url_fetch_results_complete();
        }
    }
}

impl UrlFetchRequestHooks for UploadTokenHooks {
    /// `UploadTokenRequest::GetURL`: the template with the GAIA id, resolved
    /// against the base URL.
    fn get_url(&self) -> GURL {
        let relative = UPLOAD_FCM_TOKEN_TEMPLATE.replace("$1", self.gaia_id.as_str());
        gurl(&self.url_base.borrow()).resolve(&Url::default(), relative.as_bytes())
    }

    /// `UploadTokenRequest::MapReasonToError`: the code is kept.
    fn map_reason_to_error(&self, code: ApiErrorCode, _reason: &str) -> ApiErrorCode {
        code
    }

    /// `UploadTokenRequest::IsSuccessfulErrorCode`: only HTTP 200 is a success.
    fn is_successful_error_code(&self, error: ApiErrorCode) -> bool {
        error == ApiErrorCode::HTTP_SUCCESS
    }

    /// `UploadTokenRequest::GetRequestType`.
    fn get_request_type(&self) -> HttpRequestMethod {
        HttpRequestMethod::Post
    }

    /// `UploadTokenRequest::GetContentData`: the body is `{"token": ...}`.
    fn get_content_data(
        &self,
        upload_content_type: &mut Vec<u8>,
        upload_content: &mut Vec<u8>,
    ) -> bool {
        *upload_content_type = CONTENT_TYPE_APPLICATION_JSON.as_bytes().to_vec();
        let mut root = Dict::new();
        root.insert("token".to_string(), Value::from(self.token.as_str()));
        // `base::WriteJson(root).value_or("")`: the JSON writer does not fail
        // for a dictionary of strings.
        *upload_content = Value::Dict(root).to_json().into_bytes();
        true
    }

    /// `UploadTokenRequest::ProcessURLFetchResults`. A failed response is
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

    /// `UploadTokenRequest::RunCallbackOnPrematureFailure`.
    fn run_callback_on_premature_failure(&self, _base: &UrlFetchRequestBase, code: ApiErrorCode) {
        self.run_callback_on_premature_failure_impl(code);
    }
}

/// `UploadTokenRequest`: uploads the FCM token of a user. It derefs to the
/// [`UrlFetchRequestBase`], which has the methods of the C++ base class.
pub struct UploadTokenRequest {
    base: Rc<UrlFetchRequestBase>,
    /// Keeps the hooks alive as long as the request.
    hooks: Rc<UploadTokenHooks>,
}

impl UploadTokenRequest {
    /// The constructor: `sender` sends the request, `base_url` is the base of
    /// the URL, and `callback` gets the result.
    pub fn new(
        sender: Rc<dyn RequestSender>,
        base_url: String,
        gaia_id: GaiaId,
        token: String,
        callback: UploadTokenCallback,
    ) -> Self {
        let origin_task_runner = sender.task_runner();
        let hooks = Rc::new_cyclic(|this| UploadTokenHooks {
            this: this.clone(),
            origin_task_runner,
            gaia_id,
            token,
            url_base: RefCell::new(base_url),
            callback: RefCell::new(Some(callback)),
            request: RefCell::new(Weak::new()),
        });
        let base = Rc::new(UrlFetchRequestBase::new(sender, hooks.clone(), None, None));
        *hooks.request.borrow_mut() = Rc::downgrade(&base);
        Self { base, hooks }
    }

    /// `gaia_id()`.
    pub fn gaia_id(&self) -> &GaiaId {
        &self.hooks.gaia_id
    }

    /// `token()`.
    pub fn token(&self) -> String {
        self.hooks.token.clone()
    }

    /// `OverrideURLForTesting`: replaces the base URL.
    pub fn override_url_for_testing(&self, url: String) {
        *self.hooks.url_base.borrow_mut() = url;
    }

    /// `callback()`: takes the callback out of the request. Returns `None`
    /// when it was taken before.
    pub fn callback(&self) -> Option<UploadTokenCallback> {
        self.hooks.callback.borrow_mut().take()
    }
}

impl Deref for UploadTokenRequest {
    type Target = UrlFetchRequestBase;

    fn deref(&self) -> &UrlFetchRequestBase {
        &self.base
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A sender that runs its tasks on one queue and counts the finished
    /// requests. No request goes to a network.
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

    type Result_ = Rc<RefCell<Option<Result<bool, ApiErrorCode>>>>;

    fn new_request(sender: &Rc<FakeSender>, result: &Result_) -> UploadTokenRequest {
        let sink = result.clone();
        UploadTokenRequest::new(
            sender.clone(),
            "https://test".to_string(),
            GaiaId::new("1".to_string()),
            "token".to_string(),
            Box::new(move |value| {
                *sink.borrow_mut() = Some(value);
            }),
        )
    }

    /// The parts of the request that the C++ test checks on the wire: the
    /// method, the URL path, the content type and the body.
    fn check_request_parts(request: &UploadTokenRequest) {
        assert_eq!(request.hooks.get_request_type(), HttpRequestMethod::Post);
        assert_eq!(
            request.hooks.get_url().spec(),
            b"https://example.test/v1/users/1"
        );
        let mut content_type = Vec::new();
        let mut content = Vec::new();
        assert!(request
            .hooks
            .get_content_data(&mut content_type, &mut content));
        assert_eq!(content_type, b"application/json");
        assert_eq!(content, br#"{"token":"token"}"#);
    }

    /// `UploadTokenAndSucceed`, through the hooks: the request has the parts
    /// of the C++ test, and a parsed reply gives `true`.
    #[test]
    fn upload_token_and_succeed() {
        let sender = new_sender();
        let result: Result_ = Rc::new(RefCell::new(None));
        let request = new_request(&sender, &result);
        request.override_url_for_testing("https://example.test/".to_string());
        check_request_parts(&request);
        request.hooks.on_data_parsed(true);
        assert_eq!(*result.borrow(), Some(Ok(true)));
    }

    /// `UploadTokenAndFail`: a failed response gives its error code, and the
    /// request has the same parts.
    #[test]
    fn upload_token_and_fail() {
        let sender = new_sender();
        let result: Result_ = Rc::new(RefCell::new(None));
        let request = new_request(&sender, &result);
        request.override_url_for_testing("https://example.test/".to_string());
        check_request_parts(&request);
        request
            .hooks
            .run_callback_on_premature_failure_impl(ApiErrorCode::HTTP_INTERNAL_SERVER_ERROR);
        assert_eq!(
            *result.borrow(),
            Some(Err(ApiErrorCode::HTTP_INTERNAL_SERVER_ERROR))
        );
    }
}
