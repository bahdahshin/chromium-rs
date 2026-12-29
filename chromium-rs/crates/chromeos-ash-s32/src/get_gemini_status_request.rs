// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/gemini/get_gemini_status_request.{h,cc}`.

use chromeos_ash_s1::boca_constants::{
    GEMINI_ENABLEMENT_STATE, GEMINI_STATE_DISABLED, GEMINI_STATE_ENABLED,
    GET_GEMINI_STATUS_URL_TEMPLATE,
};
use chromeos_ash_s16::boca_request::BocaRequestDelegate;
use chromeos_ash_s30::url_template::replace_string_placeholders;
use chromium_base::value::Value;
use google_apis_common_s1::api_error_codes::ApiErrorCode;
use google_apis_common_s1::base_requests::HttpRequestMethod;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};

/// `GetGeminiStatusRequest::kTrafficAnnotation`.
pub const TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag = define_network_traffic_annotation(
    StringLiteralToHash::new("ash_boca_gemini_get_gemini_status_request"),
    r#"
        semantics {
          sender: "School Tools"
          description: "Get the Gemini status for the given user."
          trigger: "User opens School Tools app."
          data: "Gaia ID to fetch status for."
          destination: GOOGLE_OWNED_SERVICE
          user_data {
            type: ACCESS_TOKEN
            type: GAIA_ID
          }
          internal {
            contacts {
              email: "cros-edu-eng@google.com"
            }
          }
          last_reviewed: "2026-05-06"
        }
        policy {
          cookies_allowed: NO
          setting: "This request cannot be stopped in settings."
          policy_exception_justification: "Not implemented."
        })"#,
);

/// `GetGeminiStatusRequest::ResponseCallback`. It gets `Some(true)` when Gemini
/// is enabled, `Some(false)` when it is disabled, and `None` when the status
/// is unknown or the request failed.
pub type ResponseCallback = Box<dyn FnOnce(Option<bool>)>;

/// `ash::boca::GetGeminiStatusRequest`: the request for the Gemini status of
/// one user. It is the delegate of a `BocaRequest`.
pub struct GetGeminiStatusRequest {
    gaia_id: String,
    /// `callback_`. It is taken when it runs, so it runs once.
    callback: Option<ResponseCallback>,
}

impl GetGeminiStatusRequest {
    /// The constructor: `gaia_id` is the user to fetch the status for.
    pub fn new(gaia_id: String, callback: ResponseCallback) -> Self {
        Self {
            gaia_id,
            callback: Some(callback),
        }
    }

    /// Runs the callback with `status`. The callback runs once.
    ///
    /// # Panics
    ///
    /// Panics if the callback has already run (`CHECK(callback_)`).
    fn run_callback(&mut self, status: Option<bool>) {
        match self.callback.take() {
            Some(callback) => callback(status),
            None => panic!("CHECK(callback_) failed"),
        }
    }
}

impl BocaRequestDelegate for GetGeminiStatusRequest {
    /// `GetRelativeUrl`: the status URL of the user.
    fn get_relative_url(&mut self) -> String {
        replace_string_placeholders(GET_GEMINI_STATUS_URL_TEMPLATE, &[&self.gaia_id])
    }

    /// `GetRequestBody`: a GET request has no body.
    fn get_request_body(&mut self) -> Option<String> {
        None
    }

    /// `OnSuccess`: reads the enablement state from the response. Anything
    /// other than the enabled or disabled state gives `None`.
    fn on_success(&mut self, response: Value) {
        assert!(self.callback.is_some(), "CHECK(callback_) failed");
        let status = response
            .as_dict()
            .and_then(|dict| dict.get(GEMINI_ENABLEMENT_STATE))
            .and_then(Value::as_str);
        let enabled = match status {
            Some(GEMINI_STATE_ENABLED) => Some(true),
            Some(GEMINI_STATE_DISABLED) => Some(false),
            _ => None,
        };
        self.run_callback(enabled);
    }

    /// `OnError`: a failed request gives `None`.
    fn on_error(&mut self, _error: ApiErrorCode) {
        assert!(self.callback.is_some(), "CHECK(callback_) failed");
        self.run_callback(None);
    }

    /// `GetRequestType`.
    fn get_request_type(&self) -> HttpRequestMethod {
        HttpRequestMethod::Get
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromeos_ash_s1::boca_constants::{GEMINI_STATE_DISABLED, GEMINI_STATE_ENABLED};
    use chromeos_ash_s16::boca_request::BocaRequestDelegate;
    use chromium_base::value::Dict;

    use super::*;

    const TEST_GAIA_ID: &str = "12345";

    /// A request whose callback records each result it gets. The callback is
    /// called once in each test, so the recorded list has one entry.
    fn request() -> (GetGeminiStatusRequest, Rc<RefCell<Vec<Option<bool>>>>) {
        let results = Rc::new(RefCell::new(Vec::new()));
        let recorded = results.clone();
        let request = GetGeminiStatusRequest::new(
            TEST_GAIA_ID.to_owned(),
            Box::new(move |result| recorded.borrow_mut().push(result)),
        );
        (request, results)
    }

    /// A response dictionary with the enablement state `state`.
    fn response_with_state(state: &str) -> Value {
        let mut dict = Dict::new();
        dict.insert(
            GEMINI_ENABLEMENT_STATE.to_owned(),
            Value::String(state.to_owned()),
        );
        Value::Dict(dict)
    }

    #[test]
    fn get_relative_url() {
        let (mut request, _) = request();
        assert_eq!(request.get_relative_url(), "v1/users/12345:getGeminiStatus");
    }

    #[test]
    fn get_request_type() {
        let (request, _) = request();
        assert_eq!(request.get_request_type(), HttpRequestMethod::Get);
    }

    #[test]
    fn get_request_body() {
        let (mut request, _) = request();
        assert_eq!(request.get_request_body(), None);
    }

    #[test]
    fn on_success_enabled() {
        let (mut request, results) = request();
        request.on_success(response_with_state(GEMINI_STATE_ENABLED));
        assert_eq!(*results.borrow(), vec![Some(true)]);
    }

    #[test]
    fn on_success_disabled() {
        let (mut request, results) = request();
        request.on_success(response_with_state(GEMINI_STATE_DISABLED));
        assert_eq!(*results.borrow(), vec![Some(false)]);
    }

    #[test]
    fn on_success_invalid_value() {
        let (mut request, results) = request();
        request.on_success(response_with_state("INVALID_STATUS_VALUE"));
        assert_eq!(*results.borrow(), vec![None]);
    }

    #[test]
    fn on_success_missing_status_key() {
        let (mut request, results) = request();
        request.on_success(Value::Dict(Dict::new()));
        assert_eq!(*results.borrow(), vec![None]);
    }

    #[test]
    fn on_success_invalid_response_structure() {
        let (mut request, results) = request();
        request.on_success(Value::String("not_a_dictionary".to_owned()));
        assert_eq!(*results.borrow(), vec![None]);
    }

    #[test]
    fn on_error() {
        let (mut request, results) = request();
        request.on_error(ApiErrorCode::HTTP_NOT_FOUND);
        assert_eq!(*results.borrow(), vec![None]);
    }
}
