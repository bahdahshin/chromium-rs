// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/receiver/register_receiver_request.{h,cc}`.

use chromeos_ash_s16::boca_request::BocaRequestDelegate;
use chromium_base::value::{Dict, Value};
use google_apis_common_s1::api_error_codes::ApiErrorCode;
use google_apis_common_s1::base_requests::HttpRequestMethod;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};

/// `RegisterReceiverRequest::kTrafficAnnotation`.
pub const TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag = define_network_traffic_annotation(
    StringLiteralToHash::new("ash_boca_receiver_register_receiver_request"),
    r#"
        semantics {
          sender: "School Tools"
          description: "Register kiosk receiver device with School Tools "
                        "server."
          trigger: "Device starts in School Tools kiosk receiver mode."
          data: "Device OAuth token for verification."
          destination: GOOGLE_OWNED_SERVICE
          user_data {
            type: ACCESS_TOKEN
            type: DEVICE_ID
          }
          internal {
            contacts {
              email: "cros-edu-eng@google.com"
            }
          }
          last_reviewed: "2025-09-09"
        }
        policy {
          cookies_allowed: NO
          setting: "This request cannot be stopped in settings, but will only "
                    "be sent if the device set to kiosk mode with the School "
                    "Tools receiver URL set."
          policy_exception_justification: "Not implemented."
        })"#,
);

/// `RegisterReceiverRequest::kUrl`.
pub const URL: &str = "/v1/kioskReceiver:register";

/// The key of the FCM token in the request body.
const FCM_TOKEN_KEY: &str = "token";
/// The key of the receiver id in the response.
const RECEIVER_ID_KEY: &str = "receiverId";

/// `RegisterReceiverRequest::ResponseCallback`. It gets the receiver id, or
/// `None` when the registration failed.
pub type ResponseCallback = Box<dyn FnOnce(Option<String>)>;

/// `ash::boca_receiver::RegisterReceiverRequest`: registers the FCM token of a
/// kiosk receiver device. It is the delegate of a `BocaRequest`.
pub struct RegisterReceiverRequest {
    fcm_token: String,
    /// `callback_`. It is taken when it runs, so it runs once.
    callback: Option<ResponseCallback>,
}

impl RegisterReceiverRequest {
    /// The constructor: `fcm_token` is the token to register.
    pub fn new(fcm_token: &str, callback: ResponseCallback) -> Self {
        Self {
            fcm_token: fcm_token.to_string(),
            callback: Some(callback),
        }
    }

    /// Runs the callback with `receiver_id`. The callback runs once.
    ///
    /// # Panics
    ///
    /// Panics if the callback has already run (`CHECK(callback_)`).
    fn run_callback(&mut self, receiver_id: Option<String>) {
        match self.callback.take() {
            Some(callback) => callback(receiver_id),
            None => panic!("CHECK(callback_) failed"),
        }
    }
}

impl BocaRequestDelegate for RegisterReceiverRequest {
    /// `GetRelativeUrl`.
    fn get_relative_url(&mut self) -> String {
        URL.to_string()
    }

    /// `GetRequestBody`: `{"token": <fcm token>}`.
    fn get_request_body(&mut self) -> Option<String> {
        let mut request = Dict::new();
        request.insert(
            FCM_TOKEN_KEY.to_string(),
            Value::String(self.fcm_token.clone()),
        );
        Some(Value::Dict(request).to_json())
    }

    /// `OnSuccess`: the receiver id of the response, when it has one.
    fn on_success(&mut self, response: Value) {
        assert!(self.callback.is_some(), "CHECK(callback_) failed");
        let receiver_id = response
            .as_dict()
            .and_then(|dict| dict.get(RECEIVER_ID_KEY))
            .and_then(Value::as_str)
            .map(str::to_string);
        self.run_callback(receiver_id);
    }

    /// `OnError`.
    fn on_error(&mut self, _error: ApiErrorCode) {
        assert!(self.callback.is_some(), "CHECK(callback_) failed");
        self.run_callback(None);
    }

    /// `GetRequestType`.
    fn get_request_type(&self) -> HttpRequestMethod {
        HttpRequestMethod::Post
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromium_base::value::{Dict, Value};

    use super::*;

    const FCM_TOKEN: &str = "fcm_token";
    const RECEIVER_ID: &str = "AB12";

    /// A request whose callback records each result it gets. The callback is
    /// called once in each test, so the recorded list has one entry.
    fn request() -> (RegisterReceiverRequest, Rc<RefCell<Vec<Option<String>>>>) {
        let results = Rc::new(RefCell::new(Vec::new()));
        let recorded = results.clone();
        let request = RegisterReceiverRequest::new(
            FCM_TOKEN,
            Box::new(move |result| recorded.borrow_mut().push(result)),
        );
        (request, results)
    }

    #[test]
    fn relative_url() {
        let (mut request, _) = request();
        assert_eq!(request.get_relative_url(), "/v1/kioskReceiver:register");
    }

    #[test]
    fn request_body() {
        let (mut request, _) = request();
        let body = request.get_request_body().expect("a request body");
        let parsed = Value::from_json(&body).expect("the body is JSON");
        let dict = parsed.as_dict().expect("the body is a dictionary");
        assert_eq!(dict.get("token").and_then(Value::as_str), Some(FCM_TOKEN));
        assert_eq!(dict.len(), 1);
    }

    #[test]
    fn on_success() {
        let (mut request, results) = request();
        let mut response = Dict::new();
        response.insert(
            "receiverId".to_string(),
            Value::String(RECEIVER_ID.to_string()),
        );
        request.on_success(Value::Dict(response));
        assert_eq!(*results.borrow(), vec![Some(RECEIVER_ID.to_string())]);
    }

    #[test]
    fn on_success_invalid_type() {
        let (mut request, results) = request();
        request.on_success(Value::String("invalid type".to_string()));
        assert_eq!(*results.borrow(), vec![None]);
    }

    #[test]
    fn on_success_receiver_id_missing() {
        let (mut request, results) = request();
        let mut response = Dict::new();
        response.insert(
            "invalid_key".to_string(),
            Value::String(RECEIVER_ID.to_string()),
        );
        request.on_success(Value::Dict(response));
        assert_eq!(*results.borrow(), vec![None]);
    }

    #[test]
    fn on_error() {
        let (mut request, results) = request();
        request.on_error(ApiErrorCode::HTTP_NOT_FOUND);
        assert_eq!(*results.borrow(), vec![None]);
    }
}
