// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/receiver/get_kiosk_receiver_request.{h,cc}`.
//!
//! The C++ class is a `BocaRequest::Delegate`. Here it implements
//! [`BocaRequestDelegate`], and is given to `BocaRequest::new` in a box.
//! The `BocaRequestDelegate` trait has no method for the traffic annotation, so
//! [`TRAFFIC_ANNOTATION`] is only a constant here, as `kTrafficAnnotation` is.

use chromeos_ash_s1::boca_constants::{
    GET_KIOSK_RECEIVER_URL_TEMPLATE, GET_KIOSK_RECEIVER_WITHOUT_CONNECTION_ID_URL_TEMPLATE,
    RECEIVER_CONNECTION_STATE, ROBOT_EMAIL,
};
use chromeos_ash_s16::boca_request::BocaRequestDelegate;
use chromium_base::escape::escape_all_except_unreserved;
use chromium_base::value::Value;
use chromium_proto::chromeos::ash::components::boca::proto::receiver::KioskReceiver;
use google_apis_common_s1::api_error_codes::ApiErrorCode;
use google_apis_common_s1::base_requests::HttpRequestMethod;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};

use chromeos_ash_s24::kiosk_receiver_parser::receiver_connection_state_proto_from_json;

/// `GetKioskReceiverRequest::kTrafficAnnotation`.
pub const TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag = define_network_traffic_annotation(
    StringLiteralToHash::new("ash_boca_receiver_get_kiosk_receiver_request"),
    r#"
        semantics {
          sender: "School Tools"
          description: "Get the kiosk receiver information."
          trigger: "Connection state changes at kiosk receiver side or teacher"
                  " requests starting the connection"
          data: "Kiosk receiver information and connection state."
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
        }"#,
);

/// `GetKioskReceiverRequest::ResponseCallback`: gets the receiver, or `None`
/// when the response is not a dictionary or the request failed.
pub type ResponseCallback = Box<dyn FnOnce(Option<KioskReceiver>)>;

/// `GetKioskReceiverRequest`: reads the information of a kiosk receiver.
pub struct GetKioskReceiverRequest {
    receiver_id: String,
    connection_id: Option<String>,
    callback: Option<ResponseCallback>,
}

impl GetKioskReceiverRequest {
    pub fn new(
        receiver_id: String,
        connection_id: Option<String>,
        callback: ResponseCallback,
    ) -> Self {
        Self {
            receiver_id,
            connection_id,
            callback: Some(callback),
        }
    }

    /// `CHECK(callback_)`, then takes the callback so that it runs only once.
    fn take_callback(&mut self) -> ResponseCallback {
        assert!(self.callback.is_some(), "the response callback already ran");
        self.callback
            .take()
            .unwrap_or_else(|| Box::new(|_: Option<KioskReceiver>| {}))
    }
}

impl BocaRequestDelegate for GetKioskReceiverRequest {
    fn get_relative_url(&mut self) -> String {
        let escaped_receiver_id = escape_all_except_unreserved(self.receiver_id.as_bytes());
        match &self.connection_id {
            None => replace_placeholders(
                GET_KIOSK_RECEIVER_WITHOUT_CONNECTION_ID_URL_TEMPLATE,
                &[&escaped_receiver_id],
            ),
            Some(connection_id) => replace_placeholders(
                GET_KIOSK_RECEIVER_URL_TEMPLATE,
                &[&escaped_receiver_id, connection_id],
            ),
        }
    }

    fn get_request_body(&mut self) -> Option<String> {
        None
    }

    fn on_success(&mut self, response: Value) {
        let callback = self.take_callback();
        let Some(dict) = response.as_dict() else {
            callback(None);
            return;
        };
        let mut receiver = KioskReceiver::default();
        if let Some(robot_email) = dict.get(ROBOT_EMAIL).and_then(Value::as_str) {
            receiver.robot_email = robot_email.to_owned();
        }
        if let Some(state) = dict.get(RECEIVER_CONNECTION_STATE).and_then(Value::as_str) {
            receiver.state = receiver_connection_state_proto_from_json(state);
        }
        callback(Some(receiver));
    }

    fn on_error(&mut self, _error: ApiErrorCode) {
        let callback = self.take_callback();
        callback(None);
    }

    fn get_request_type(&self) -> HttpRequestMethod {
        HttpRequestMethod::Get
    }
}

/// `base::ReplaceStringPlaceholders` (non-strict mode, the one the C++ uses):
/// `$1` to `$9` give the substitution, or nothing when there is none. A run of
/// `$` after a `$` gives one `$` fewer than the run has. A `$` at the end of the
/// text is dropped. A `$` followed by any other character drops both characters.
pub(crate) fn replace_placeholders(template: &str, substitutions: &[&str]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '$' {
            out.push(c);
            continue;
        }
        // A `$` at the end of the text is dropped.
        let Some(next) = chars.next() else {
            break;
        };
        if next == '$' {
            // The first `$` of the run is escaped by the second; each further one
            // adds a `$`, as the C++ loop does.
            out.push('$');
            while chars.peek() == Some(&'$') {
                chars.next();
                out.push('$');
            }
        } else if let Some(digit) = next.to_digit(10).filter(|d| (1..=9).contains(d)) {
            if let Some(sub) = substitutions.get(digit as usize - 1) {
                out.push_str(sub);
            }
        }
        // Any other character after `$` is dropped with the `$`.
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromeos_ash_s1::boca_constants::RECEIVER_CONNECTION_STATE as STATE_KEY;
    use chromium_base::value::Dict;
    use std::cell::RefCell;
    use std::rc::Rc;

    const RECEIVER_ID: &str = "receiver_id";
    const CONNECTION_ID: &str = "connection_id";
    const ROBOT: &str = "robot@email.com";
    const STATE: &str = "START_REQUESTED";

    type Captured = Rc<RefCell<Option<Option<KioskReceiver>>>>;

    /// A callback that records what it gets, and whether it ran.
    fn recording(captured: &Captured) -> ResponseCallback {
        let captured = Rc::clone(captured);
        Box::new(move |receiver| {
            *captured.borrow_mut() = Some(receiver);
        })
    }

    fn new_captured() -> Captured {
        Rc::new(RefCell::new(None))
    }

    #[test]
    fn relative_url_with_connection_id() {
        let mut request = GetKioskReceiverRequest::new(
            RECEIVER_ID.to_owned(),
            Some(CONNECTION_ID.to_owned()),
            Box::new(|_| {}),
        );
        assert_eq!(
            request.get_relative_url(),
            "/v1/receivers/receiver_id?connectionId=connection_id"
        );
    }

    #[test]
    fn relative_url_without_connection_id() {
        let mut request =
            GetKioskReceiverRequest::new(RECEIVER_ID.to_owned(), None, Box::new(|_| {}));
        assert_eq!(request.get_relative_url(), "/v1/receivers/receiver_id");
    }

    #[test]
    fn relative_url_with_escaped_receiver_id() {
        let mut request = GetKioskReceiverRequest::new(
            "../teachers/111/sessions/222:updateConfig?".to_owned(),
            None,
            Box::new(|_| {}),
        );
        assert_eq!(
            request.get_relative_url(),
            "/v1/receivers/..%2Fteachers%2F111%2Fsessions%2F222%3AupdateConfig%3F"
        );
    }

    #[test]
    fn on_success() {
        let captured = new_captured();
        let mut request = GetKioskReceiverRequest::new(
            RECEIVER_ID.to_owned(),
            Some(CONNECTION_ID.to_owned()),
            recording(&captured),
        );
        let mut dict = Dict::new();
        dict.insert(ROBOT_EMAIL.to_owned(), Value::String(ROBOT.to_owned()));
        dict.insert(STATE_KEY.to_owned(), Value::String(STATE.to_owned()));
        request.on_success(Value::Dict(dict));
        let response = captured.borrow_mut().take();
        let Some(Some(receiver)) = response else {
            panic!("the callback did not get a receiver");
        };
        assert_eq!(receiver.robot_email, ROBOT);
        assert_eq!(
            receiver.state,
            receiver_connection_state_proto_from_json(STATE)
        );
    }

    #[test]
    fn placeholders_follow_the_non_strict_rules() {
        assert_eq!(
            replace_placeholders("a/$1/b?c=$2", &["x", "y"]),
            "a/x/b?c=y"
        );
        // A placeholder without a substitution gives nothing.
        assert_eq!(replace_placeholders("a/$3/b", &["x"]), "a//b");
        // `$$` gives `$`, and a longer run gives one `$` fewer than it has.
        assert_eq!(replace_placeholders("$$1", &["x"]), "$1");
        assert_eq!(replace_placeholders("$$$1", &["x"]), "$$1");
        // A `$` followed by another character drops both, and a final `$` is dropped.
        assert_eq!(replace_placeholders("a$xb", &["x"]), "ab");
        assert_eq!(replace_placeholders("a$0b", &["x"]), "ab");
        assert_eq!(replace_placeholders("a$", &["x"]), "a");
    }

    #[test]
    fn on_error() {
        let captured = new_captured();
        let mut request = GetKioskReceiverRequest::new(
            RECEIVER_ID.to_owned(),
            Some(CONNECTION_ID.to_owned()),
            recording(&captured),
        );
        request.on_error(ApiErrorCode::HTTP_NOT_FOUND);
        assert_eq!(*captured.borrow(), Some(None));
    }
}
