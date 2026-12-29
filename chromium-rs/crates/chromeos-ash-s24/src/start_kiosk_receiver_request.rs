// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/receiver/start_kiosk_receiver_request.{h,cc}`.
//!
//! The C++ class is a `BocaRequest::Delegate`. Here it implements
//! [`BocaRequestDelegate`]. The `BocaRequestDelegate` trait has no method for
//! the traffic annotation, so [`TRAFFIC_ANNOTATION`] is only a constant here,
//! as `kTrafficAnnotation` is.

use chromeos_ash_s1::boca_constants::{
    CONNECTION, CONNECTION_CODE, CONNECTION_ID, DEVICE, DEVICE_ID, EMAIL, FULL_NAME, GAIA_ID,
    INITIATOR, PHOTO_URL, PRESENTER, SESSION_ID, START_KIOSK_RECEIVER_URL_TEMPLATE, USER,
};
use chromeos_ash_s16::boca_request::BocaRequestDelegate;
use chromium_base::escape::escape_all_except_unreserved;
use chromium_base::value::{Dict, Value};
use chromium_proto::chromeos::ash::components::boca::proto::roster::UserIdentity;
use google_apis_common_s1::api_error_codes::ApiErrorCode;
use google_apis_common_s1::base_requests::HttpRequestMethod;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};

/// `StartKioskReceiverRequest::kTrafficAnnotation`.
pub const TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag = define_network_traffic_annotation(
    StringLiteralToHash::new("ash_boca_receiver_start_kiosk_receiver_request"),
    r#"
        semantics {
          sender: "School Tools"
          description: "Start the kiosk receiver."
          trigger: "Teacher requests starting the connection"
          data: "Connection state, and the identity (Gaia ID, email, full "
                "name, photo URL) and device id of the connection initiator "
                "and presenter."
          destination: GOOGLE_OWNED_SERVICE
          user_data {
            type: ACCESS_TOKEN
            type: GAIA_ID
            type: EMAIL
            type: NAME
            type: IMAGE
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

/// `ResponseCallback`: gets the connection id, or `None`.
pub type ResponseCallback = Box<dyn FnOnce(Option<String>)>;

/// `getUserDeviceInfoDict`: the user and the device of a participant.
fn get_user_device_info_dict(user: &UserIdentity, device_id: &str) -> Dict {
    let mut user_info = Dict::new();
    user_info.insert(GAIA_ID.to_string(), Value::from(user.gaia_id.as_str()));
    user_info.insert(EMAIL.to_string(), Value::from(user.email.as_str()));
    user_info.insert(FULL_NAME.to_string(), Value::from(user.full_name.as_str()));
    user_info.insert(PHOTO_URL.to_string(), Value::from(user.photo_url.as_str()));

    let mut device_info = Dict::new();
    device_info.insert(DEVICE_ID.to_string(), Value::from(device_id));

    let mut user_device_info = Dict::new();
    user_device_info.insert(USER.to_string(), Value::Dict(user_info));
    user_device_info.insert(DEVICE.to_string(), Value::Dict(device_info));
    user_device_info
}

/// `StartKioskReceiverRequest`: starts a kiosk receiver, and gets the
/// connection id of the new connection.
pub struct StartKioskReceiverRequest {
    receiver_id: String,
    initiator: UserIdentity,
    presenter: UserIdentity,
    initiator_device_id: String,
    presenter_device_id: String,
    connection_code: Option<String>,
    session_id: Option<String>,
    callback: Option<ResponseCallback>,
}

impl StartKioskReceiverRequest {
    /// The constructor, which takes the fields in the order of the C++ header.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        receiver_id: String,
        initiator: UserIdentity,
        presenter: UserIdentity,
        initiator_device_id: String,
        presenter_device_id: String,
        connection_code: Option<String>,
        session_id: Option<String>,
        callback: ResponseCallback,
    ) -> Self {
        Self {
            receiver_id,
            initiator,
            presenter,
            initiator_device_id,
            presenter_device_id,
            connection_code,
            session_id,
            callback: Some(callback),
        }
    }

    fn take_callback(&mut self) -> ResponseCallback {
        match self.callback.take() {
            Some(callback) => callback,
            None => panic!("the callback of the start kiosk receiver request was already run"),
        }
    }
}

impl BocaRequestDelegate for StartKioskReceiverRequest {
    /// `GetRelativeUrl`: the receiver id is escaped.
    fn get_relative_url(&mut self) -> String {
        let escaped = escape_all_except_unreserved(self.receiver_id.as_bytes());
        START_KIOSK_RECEIVER_URL_TEMPLATE.replace("$1", &escaped)
    }

    /// `GetRequestBody`: the connection details as JSON. The keys are sorted,
    /// as in the C++ dictionary.
    fn get_request_body(&mut self) -> Option<String> {
        let mut request = Dict::new();
        let mut connection_details = Dict::new();
        if let Some(connection_code) = &self.connection_code {
            let mut code = Dict::new();
            code.insert(
                CONNECTION_CODE.to_string(),
                Value::from(connection_code.as_str()),
            );
            connection_details.insert(CONNECTION_CODE.to_string(), Value::Dict(code));
        }
        let initiator = get_user_device_info_dict(&self.initiator, &self.initiator_device_id);
        let presenter = get_user_device_info_dict(&self.presenter, &self.presenter_device_id);
        connection_details.insert(INITIATOR.to_string(), Value::Dict(initiator));
        connection_details.insert(PRESENTER.to_string(), Value::Dict(presenter));
        request.insert(CONNECTION.to_string(), Value::Dict(connection_details));
        if let Some(session_id) = &self.session_id {
            request.insert(SESSION_ID.to_string(), Value::from(session_id.as_str()));
        }
        Some(Value::Dict(request).to_json())
    }

    /// `OnSuccess`: the connection id, if the response is a dictionary with one.
    fn on_success(&mut self, response: Value) {
        let callback = self.take_callback();
        let connection_id = response
            .as_dict()
            .and_then(|dict| dict.get(CONNECTION_ID))
            .and_then(Value::as_str)
            .map(str::to_string);
        callback(connection_id);
    }

    /// `OnError`: the callback gets no connection id.
    fn on_error(&mut self, _error: ApiErrorCode) {
        let callback = self.take_callback();
        callback(None);
    }

    /// `GetRequestType`.
    fn get_request_type(&self) -> HttpRequestMethod {
        HttpRequestMethod::Post
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    const RECEIVER_ID: &str = "receiver_id";
    const SESSION_ID_VALUE: &str = "session_id";
    const CONNECTION_CODE_VALUE: &str = "connection_code";
    const INITIATOR_DEVICE_ID: &str = "init_device_id";
    const INITIATOR_GAIA_ID: &str = "init_gaia";
    const INITIATOR_EMAIL: &str = "init_email@google.com";
    const INITIATOR_FULL_NAME: &str = "init_full_name";
    const INITIATOR_PHOTO_URL: &str = "init_photo_url";
    const PRESENTER_DEVICE_ID: &str = "pres_device_id";
    const PRESENTER_GAIA_ID: &str = "pres_gaia";
    const PRESENTER_EMAIL: &str = "pres_email@google.com";
    const PRESENTER_FULL_NAME: &str = "pres_full_name";
    const PRESENTER_PHOTO_URL: &str = "pres_photo_url";

    fn identity(gaia_id: &str, email: &str, full_name: &str, photo_url: &str) -> UserIdentity {
        UserIdentity {
            gaia_id: gaia_id.to_string(),
            email: email.to_string(),
            full_name: full_name.to_string(),
            photo_url: photo_url.to_string(),
            ..Default::default()
        }
    }

    fn new_request(
        receiver_id: &str,
        initiator: UserIdentity,
        presenter: UserIdentity,
        callback: ResponseCallback,
    ) -> StartKioskReceiverRequest {
        StartKioskReceiverRequest::new(
            receiver_id.to_string(),
            initiator,
            presenter,
            INITIATOR_DEVICE_ID.to_string(),
            PRESENTER_DEVICE_ID.to_string(),
            Some(CONNECTION_CODE_VALUE.to_string()),
            Some(SESSION_ID_VALUE.to_string()),
            callback,
        )
    }

    /// Returns `dict[key]` as a dictionary, or fails the test.
    fn dict<'a>(dict: &'a Dict, key: &str) -> &'a Dict {
        dict.get(key)
            .and_then(Value::as_dict)
            .unwrap_or_else(|| panic!("the key {key} is not a dictionary"))
    }

    fn string<'a>(dict: &'a Dict, key: &str) -> &'a str {
        dict.get(key)
            .and_then(Value::as_str)
            .unwrap_or_else(|| panic!("the key {key} is not a string"))
    }

    #[test]
    fn relative_url() {
        let mut request = new_request(
            RECEIVER_ID,
            UserIdentity::default(),
            UserIdentity::default(),
            Box::new(|_| {}),
        );
        assert_eq!(
            request.get_relative_url(),
            "/v1/receivers/receiver_id:start"
        );
    }

    #[test]
    fn relative_url_with_escaped_receiver_id() {
        let mut request = new_request(
            "../teachers/111/sessions/222:updateConfig?",
            UserIdentity::default(),
            UserIdentity::default(),
            Box::new(|_| {}),
        );
        assert_eq!(
            request.get_relative_url(),
            "/v1/receivers/..%2Fteachers%2F111%2Fsessions%2F222%3AupdateConfig%3F:start"
        );
    }

    #[test]
    fn get_request_body() {
        let initiator = identity(
            INITIATOR_GAIA_ID,
            INITIATOR_EMAIL,
            INITIATOR_FULL_NAME,
            INITIATOR_PHOTO_URL,
        );
        let presenter = identity(
            PRESENTER_GAIA_ID,
            PRESENTER_EMAIL,
            PRESENTER_FULL_NAME,
            PRESENTER_PHOTO_URL,
        );
        let mut request = new_request(RECEIVER_ID, initiator, presenter, Box::new(|_| {}));
        let body = request.get_request_body().unwrap_or_default();
        let parsed = Value::from_json(&body).unwrap_or_default();
        let root = parsed
            .as_dict()
            .unwrap_or_else(|| panic!("the body is not a dictionary"));
        assert_eq!(string(root, SESSION_ID), SESSION_ID_VALUE);
        let details = dict(root, CONNECTION);
        assert_eq!(
            string(dict(details, CONNECTION_CODE), CONNECTION_CODE),
            CONNECTION_CODE_VALUE
        );

        let initiator_dict = dict(details, INITIATOR);
        let initiator_user = dict(initiator_dict, USER);
        assert_eq!(string(initiator_user, GAIA_ID), INITIATOR_GAIA_ID);
        assert_eq!(string(initiator_user, EMAIL), INITIATOR_EMAIL);
        assert_eq!(string(initiator_user, FULL_NAME), INITIATOR_FULL_NAME);
        assert_eq!(string(initiator_user, PHOTO_URL), INITIATOR_PHOTO_URL);
        assert_eq!(
            string(dict(initiator_dict, DEVICE), DEVICE_ID),
            INITIATOR_DEVICE_ID
        );

        let presenter_dict = dict(details, PRESENTER);
        let presenter_user = dict(presenter_dict, USER);
        assert_eq!(string(presenter_user, GAIA_ID), PRESENTER_GAIA_ID);
        assert_eq!(string(presenter_user, EMAIL), PRESENTER_EMAIL);
        assert_eq!(string(presenter_user, FULL_NAME), PRESENTER_FULL_NAME);
        assert_eq!(string(presenter_user, PHOTO_URL), PRESENTER_PHOTO_URL);
        assert_eq!(
            string(dict(presenter_dict, DEVICE), DEVICE_ID),
            PRESENTER_DEVICE_ID
        );
    }

    #[test]
    fn on_success() {
        let sink: Rc<RefCell<Option<Option<String>>>> = Rc::new(RefCell::new(None));
        let store = sink.clone();
        let mut request = new_request(
            RECEIVER_ID,
            UserIdentity::default(),
            UserIdentity::default(),
            Box::new(move |response| {
                *store.borrow_mut() = Some(response);
            }),
        );
        let mut response = Dict::new();
        response.insert(CONNECTION_ID.to_string(), Value::from("connection_id"));
        request.on_success(Value::Dict(response));
        assert_eq!(*sink.borrow(), Some(Some("connection_id".to_string())));
    }

    #[test]
    fn on_error() {
        let sink: Rc<RefCell<Option<Option<String>>>> = Rc::new(RefCell::new(None));
        let store = sink.clone();
        let mut request = new_request(
            RECEIVER_ID,
            UserIdentity::default(),
            UserIdentity::default(),
            Box::new(move |response| {
                *store.borrow_mut() = Some(response);
            }),
        );
        request.on_error(ApiErrorCode::HTTP_NOT_FOUND);
        assert_eq!(*sink.borrow(), Some(None));
    }
}
