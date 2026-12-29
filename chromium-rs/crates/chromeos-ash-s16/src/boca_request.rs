// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/boca_request.{h,cc}`.
//!
//! The C++ `BocaRequest` is a `UrlFetchRequestBase` subclass. Here a
//! [`BocaRequest`] owns the base, and the base's hooks are a private
//! [`BocaHooks`], which keeps the delegate. The hooks hold the base only by a
//! `Weak`, so a reply that arrives after the request was dropped does nothing,
//! as a C++ `WeakPtr` does.

use std::cell::RefCell;
use std::ops::Deref;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::value::Value;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use google_apis_common_s1::api_error_codes::ApiErrorCode;
use google_apis_common_s1::base_requests::{
    parse_json, HttpRequestMethod, RequestSender, UrlFetchRequestBase, UrlFetchRequestHooks,
};
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

use crate::boca_util::get_school_tools_url;

/// The content type of the request body.
const APPLICATION_JSON: &[u8] = b"application/json";

/// `BocaRequest::Delegate`. The methods that are not `const` in C++ take
/// `&mut self`.
pub trait BocaRequestDelegate {
    /// The URL of the request, relative to the School Tools base URL.
    fn get_relative_url(&mut self) -> String;

    /// The request body in JSON. `None` means there is no body.
    fn get_request_body(&mut self) -> Option<String>;

    /// Called with the parsed response when the request succeeded.
    fn on_success(&mut self, response: Value);

    /// Called with the error when the request failed.
    fn on_error(&mut self, error: ApiErrorCode);

    /// The HTTP method of the request.
    fn get_request_type(&self) -> HttpRequestMethod;
}

/// The hooks of the base request. They keep the delegate, and they hold the
/// request only weakly.
struct BocaHooks {
    /// The `WeakPtr` factory of the C++ class, for the replies.
    this: Weak<BocaHooks>,
    /// The task queue of the sender, where the replies run.
    origin_task_runner: TaskQueue,
    delegate: RefCell<Box<dyn BocaRequestDelegate>>,
    /// The request, set once the base has been made.
    request: RefCell<Weak<UrlFetchRequestBase>>,
}

impl BocaHooks {
    /// `BocaRequest::OnDataParsed`: reports the parsed data, then completes the
    /// request.
    fn on_data_parsed(&self, response_data: Option<Value>) {
        match response_data {
            None => self
                .delegate
                .borrow_mut()
                .on_error(ApiErrorCode::PARSE_ERROR),
            Some(response) => self.delegate.borrow_mut().on_success(response),
        }
        let request = self.request.borrow().upgrade();
        if let Some(request) = request {
            request.on_process_url_fetch_results_complete();
        }
    }
}

impl UrlFetchRequestHooks for BocaHooks {
    /// `BocaRequest::GetURL`: the relative URL resolved against the School
    /// Tools base URL.
    fn get_url(&self) -> GURL {
        let relative_url = self.delegate.borrow_mut().get_relative_url();
        gurl(&get_school_tools_url()).resolve(&Url::default(), relative_url.as_bytes())
    }

    /// `BocaRequest::MapReasonToError`: the code is kept.
    fn map_reason_to_error(&self, code: ApiErrorCode, _reason: &str) -> ApiErrorCode {
        code
    }

    /// `BocaRequest::IsSuccessfulErrorCode`: only HTTP 200 is a success.
    fn is_successful_error_code(&self, error: ApiErrorCode) -> bool {
        error == ApiErrorCode::HTTP_SUCCESS
    }

    /// `BocaRequest::GetRequestType`.
    fn get_request_type(&self) -> HttpRequestMethod {
        self.delegate.borrow().get_request_type()
    }

    /// `BocaRequest::GetContentData`: the body as JSON, when there is one.
    fn get_content_data(
        &self,
        upload_content_type: &mut Vec<u8>,
        upload_content: &mut Vec<u8>,
    ) -> bool {
        let Some(request_body) = self.delegate.borrow_mut().get_request_body() else {
            return false;
        };
        *upload_content_type = APPLICATION_JSON.to_vec();
        *upload_content = request_body.into_bytes();
        true
    }

    /// `BocaRequest::ProcessURLFetchResults`. A failed response is reported at
    /// once. Otherwise the body is parsed on the blocking task queue, and the
    /// result is handled on the sender's task queue.
    fn process_url_fetch_results(
        &self,
        base: &UrlFetchRequestBase,
        _response_head: Option<&URLResponseHead>,
        _response_file: PathBuf,
        response_body: Vec<u8>,
    ) {
        let error = base.get_error_code();
        if error != ApiErrorCode::HTTP_SUCCESS {
            self.delegate.borrow_mut().on_error(error);
            base.on_process_url_fetch_results_complete();
            return;
        }
        let weak_hooks = self.this.clone();
        let origin_task_runner = self.origin_task_runner.clone();
        base.blocking_task_runner().post(move || {
            let parsed = parse_json(&response_body);
            origin_task_runner.post(move || {
                if let Some(hooks) = weak_hooks.upgrade() {
                    hooks.on_data_parsed(parsed);
                }
            });
        });
    }

    /// `BocaRequest::RunCallbackOnPrematureFailure`.
    fn run_callback_on_premature_failure(&self, _base: &UrlFetchRequestBase, code: ApiErrorCode) {
        self.delegate.borrow_mut().on_error(code);
    }
}

/// `BocaRequest`: a request to the School Tools API. It derefs to the
/// [`UrlFetchRequestBase`], which has the methods of the C++ base class, such
/// as `start`.
pub struct BocaRequest {
    base: Rc<UrlFetchRequestBase>,
    /// Keeps the hooks alive as long as the request.
    _hooks: Rc<BocaHooks>,
}

impl BocaRequest {
    /// The constructor: `sender` sends the request, and `delegate` gives its
    /// details and gets the result.
    pub fn new(sender: Rc<dyn RequestSender>, delegate: Box<dyn BocaRequestDelegate>) -> Self {
        let origin_task_runner = sender.task_runner();
        let hooks = Rc::new_cyclic(|this| BocaHooks {
            this: this.clone(),
            origin_task_runner,
            delegate: RefCell::new(delegate),
            request: RefCell::new(Weak::new()),
        });
        let base = Rc::new(UrlFetchRequestBase::new(sender, hooks.clone(), None, None));
        *hooks.request.borrow_mut() = Rc::downgrade(&base);
        Self {
            base,
            _hooks: hooks,
        }
    }
}

impl Deref for BocaRequest {
    type Target = UrlFetchRequestBase;

    fn deref(&self) -> &UrlFetchRequestBase {
        &self.base
    }
}
