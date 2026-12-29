// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/receiver/update_kiosk_receiver_state_request.{h,cc}`.
//!
//! The C++ class is a `BocaRequest::Delegate`. Here it implements
//! [`BocaRequestDelegate`], and is given to `BocaRequest::new` in a box.

use chromeos_ash_s16::boca_request::BocaRequestDelegate;
use chromium_base::escape::escape_all_except_unreserved;
use chromium_base::value::{Dict, Value};
use chromium_proto::chromeos::ash::components::boca::proto::receiver::ReceiverConnectionState;
use google_apis_common_s1::api_error_codes::ApiErrorCode;
use google_apis_common_s1::base_requests::HttpRequestMethod;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};

use crate::get_kiosk_receiver_request::replace_placeholders;
use chromeos_ash_s24::kiosk_receiver_parser::{
    receiver_connection_state_proto_from_json, receiver_connection_state_string_from_proto,
};

/// `UpdateKioskReceiverStateRequest::kTrafficAnnotation`.
pub const TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag = define_network_traffic_annotation(
    StringLiteralToHash::new("ash_boca_receiver_update_kiosk_receiver_state_request"),
    r#"
        semantics {
          sender: "School Tools"
          description: "Update the connection state of a kiosk receiver."
          trigger: "Connection state changes at kiosk receiver side or teacher"
                  " requests stopping the connection"
          data: "Device OAuth token for verification, receiver id, "
                "connection id and the new state."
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
          last_reviewed: "2025-09-15"
        }
        policy {
          cookies_allowed: NO
          setting: "This request cannot be stopped in settings, but will only "
                    "be sent if the device set to kiosk mode with the School "
                    "Tools receiver URL set or if the teacher requests to "
                    "stop the connection."
          policy_exception_justification: "Not implemented."
        })"#,
);

/// `UpdateKioskReceiverStateRequest::kRelativeUrlTemplate`.
pub const RELATIVE_URL_TEMPLATE: &str = "/v1/receivers/$1/connections/$2:updateState";

/// The JSON key of the state, both in the body and in the response (`kStateKey`).
const STATE_KEY: &str = "state";

/// `UpdateKioskReceiverStateRequest::ResponseCallback`: gets the new state, or
/// `None` when the response has no state or the request failed.
pub type ResponseCallback = Box<dyn FnOnce(Option<ReceiverConnectionState>)>;

/// `UpdateKioskReceiverStateRequest`: sets the connection state of a receiver.
pub struct UpdateKioskReceiverStateRequest {
    receiver_id: String,
    connection_id: String,
    connection_state: ReceiverConnectionState,
    callback: Option<ResponseCallback>,
}

impl UpdateKioskReceiverStateRequest {
    pub fn new(
        receiver_id: String,
        connection_id: String,
        connection_state: ReceiverConnectionState,
        callback: ResponseCallback,
    ) -> Self {
        Self {
            receiver_id,
            connection_id,
            connection_state,
            callback: Some(callback),
        }
    }

    /// `CHECK(callback_)`, then takes the callback so that it runs only once.
    fn take_callback(&mut self) -> ResponseCallback {
        assert!(self.callback.is_some(), "the response callback already ran");
        self.callback
            .take()
            .unwrap_or_else(|| Box::new(|_: Option<ReceiverConnectionState>| {}))
    }
}

impl BocaRequestDelegate for UpdateKioskReceiverStateRequest {
    fn get_relative_url(&mut self) -> String {
        replace_placeholders(
            RELATIVE_URL_TEMPLATE,
            &[
                &escape_all_except_unreserved(self.receiver_id.as_bytes()),
                &self.connection_id,
            ],
        )
    }

    fn get_request_body(&mut self) -> Option<String> {
        let mut request_body = Dict::new();
        request_body.insert(
            STATE_KEY.to_owned(),
            Value::String(receiver_connection_state_string_from_proto(
                self.connection_state,
            )),
        );
        Some(Value::Dict(request_body).to_json())
    }

    fn on_success(&mut self, response: Value) {
        let callback = self.take_callback();
        let state = response
            .as_dict()
            .and_then(|dict| dict.get(STATE_KEY))
            .and_then(Value::as_str);
        match state {
            Some(state) => callback(Some(receiver_connection_state_proto_from_json(state))),
            None => callback(None),
        }
    }

    fn on_error(&mut self, _error: ApiErrorCode) {
        let callback = self.take_callback();
        callback(None);
    }

    fn get_request_type(&self) -> HttpRequestMethod {
        HttpRequestMethod::Patch
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    const RECEIVER_ID: &str = "test_receiver_id";
    const CONNECTION_ID: &str = "test_connection_id";

    type Captured = Rc<RefCell<Option<Option<ReceiverConnectionState>>>>;

    fn recording(captured: &Captured) -> ResponseCallback {
        let captured = Rc::clone(captured);
        Box::new(move |state| {
            *captured.borrow_mut() = Some(state);
        })
    }

    fn connected() -> ReceiverConnectionState {
        receiver_connection_state_proto_from_json("CONNECTED")
    }

    fn request(captured: &Captured) -> UpdateKioskReceiverStateRequest {
        UpdateKioskReceiverStateRequest::new(
            RECEIVER_ID.to_owned(),
            CONNECTION_ID.to_owned(),
            connected(),
            recording(captured),
        )
    }

    #[test]
    fn get_relative_url() {
        let mut request = request(&Rc::new(RefCell::new(None)));
        assert_eq!(
            request.get_relative_url(),
            "/v1/receivers/test_receiver_id/connections/test_connection_id:updateState"
        );
    }

    #[test]
    fn get_relative_url_with_escaped_receiver_id() {
        let mut request = UpdateKioskReceiverStateRequest::new(
            "../teachers/111/sessions/222:updateConfig?".to_owned(),
            CONNECTION_ID.to_owned(),
            connected(),
            Box::new(|_| {}),
        );
        assert_eq!(
            request.get_relative_url(),
            "/v1/receivers/..%2Fteachers%2F111%2Fsessions%2F222%3AupdateConfig%3F/connections/test_connection_id:updateState"
        );
    }

    #[test]
    fn get_request_body() {
        let mut request = request(&Rc::new(RefCell::new(None)));
        let body = request.get_request_body();
        assert_eq!(body.as_deref(), Some(r#"{"state":"CONNECTED"}"#));
        let parsed = Value::from_json(body.as_deref().unwrap_or_default());
        let Some(Value::Dict(dict)) = parsed else {
            panic!("the body is not a dictionary");
        };
        assert_eq!(
            dict.get(STATE_KEY),
            Some(&Value::String("CONNECTED".to_owned()))
        );
    }

    #[test]
    fn on_success() {
        let captured = Rc::new(RefCell::new(None));
        let mut request = request(&captured);
        let mut dict = Dict::new();
        dict.insert(STATE_KEY.to_owned(), Value::String("CONNECTED".to_owned()));
        request.on_success(Value::Dict(dict));
        assert_eq!(*captured.borrow(), Some(Some(connected())));
    }

    #[test]
    fn on_success_invalid_response() {
        let captured = Rc::new(RefCell::new(None));
        let mut request = request(&captured);
        let mut dict = Dict::new();
        dict.insert(
            "wrong_key".to_owned(),
            Value::String("CONNECTED".to_owned()),
        );
        request.on_success(Value::Dict(dict));
        assert_eq!(*captured.borrow(), Some(None));
    }

    #[test]
    fn on_error() {
        let captured = Rc::new(RefCell::new(None));
        let mut request = request(&captured);
        request.on_error(ApiErrorCode::HTTP_NOT_FOUND);
        assert_eq!(*captured.borrow(), Some(None));
    }

    #[test]
    fn get_request_type() {
        let request = request(&Rc::new(RefCell::new(None)));
        assert_eq!(request.get_request_type(), HttpRequestMethod::Patch);
    }
}
