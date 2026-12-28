// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/receiver/get_receiver_connection_info_request.{h,cc}`.
//!
//! The C++ class is a `BocaRequest::Delegate`. Here it implements
//! [`BocaRequestDelegate`], and is given to `BocaRequest::new`. The
//! `BocaRequestDelegate` trait has no method for the traffic annotation, so
//! [`TRAFFIC_ANNOTATION`] is only a constant here, as `kTrafficAnnotation` is.

use chromeos_ash_s16::boca_request::BocaRequestDelegate;
use chromium_base::value::{Dict, Value};
use chromium_proto::chromeos::ash::components::boca::proto::receiver::{
    ConnectionDetails, KioskReceiverConnection, UserDeviceInfo,
};
use google_apis_common_s1::api_error_codes::ApiErrorCode;
use google_apis_common_s1::base_requests::HttpRequestMethod;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};

use crate::kiosk_receiver_parser::receiver_connection_state_proto_from_json;
use chromeos_ash_s6::json_proto_converters::convert_user_identity_json_to_proto;

/// `GetReceiverConnectionInfoRequest::kTrafficAnnotation`.
pub const TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag = define_network_traffic_annotation(
    StringLiteralToHash::new("ash_boca_receiver_get_receiver_connection_info_request"),
    r#"
        semantics {
          sender: "School Tools"
          description: "Get the recent connection info to the receiver."
          trigger: "Device starts in School Tools kiosk receiver mode."
          data: "Device OAuth token for verification and receiver id."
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

/// `kRelativeUrlTemplate`.
pub const RELATIVE_URL_TEMPLATE: &str = "/v1/receivers/$1/kioskReceiver:getConnectionInfo";
/// `kConnectionIdQueryParam`.
pub const CONNECTION_ID_QUERY_PARAM: &str = "connectionId=$1";

const USER_IDENTITY_KEY: &str = "user";
const DEVICE_INFO_KEY: &str = "deviceInfo";
const DEVICE_ID_KEY: &str = "deviceId";
const CONNECTION_CODE_KEY: &str = "connectionCode";
const CONNECTION_ID_KEY: &str = "connectionId";
const RECEIVER_CONNECTION_STATE_KEY: &str = "receiverConnectionState";
const PRESENTER_KEY: &str = "presenter";
const INITIATOR_KEY: &str = "initiator";
const CONNECTION_DETAILS_KEY: &str = "connectionDetails";

/// `ConvertUserDeviceInfo`. A missing dictionary leaves the message as it is.
fn convert_user_device_info(dict: Option<&Dict>, user_device_info: &mut UserDeviceInfo) {
    let Some(dict) = dict else {
        return;
    };
    if let Some(user_identity_dict) = dict.get(USER_IDENTITY_KEY).and_then(Value::as_dict) {
        user_device_info.user_identity =
            Some(convert_user_identity_json_to_proto(user_identity_dict));
    }
    let device_info = dict.get(DEVICE_INFO_KEY).and_then(Value::as_dict);
    if let Some(device_id) = device_info
        .and_then(|info| info.get(DEVICE_ID_KEY))
        .and_then(Value::as_str)
    {
        user_device_info.device_info = Some(
            chromium_proto::chromeos::ash::components::boca::proto::session::DeviceInfo {
                device_id: device_id.to_string(),
                ..Default::default()
            },
        );
    }
}

/// `ConvertConnectionDetails`. The C++ `mutable_*` accessors create the
/// presenter and the initiator only when the dictionary is there.
fn convert_connection_details(dict: Option<&Dict>, connection_details: &mut ConnectionDetails) {
    let Some(dict) = dict else {
        return;
    };
    let mut presenter = UserDeviceInfo::default();
    convert_user_device_info(
        dict.get(PRESENTER_KEY).and_then(Value::as_dict),
        &mut presenter,
    );
    connection_details.presenter = Some(presenter);

    let mut initiator = UserDeviceInfo::default();
    convert_user_device_info(
        dict.get(INITIATOR_KEY).and_then(Value::as_dict),
        &mut initiator,
    );
    connection_details.initiator = Some(initiator);

    // The C++ looks up the string under the key `connectionCode` of a
    // dictionary that is itself under `connectionCode`. This is kept.
    let code = dict
        .get(CONNECTION_CODE_KEY)
        .and_then(Value::as_dict)
        .and_then(|code_dict| code_dict.get(CONNECTION_CODE_KEY))
        .and_then(Value::as_str);
    if let Some(code) = code {
        connection_details.connection_code = Some(
            chromium_proto::chromeos::ash::components::boca::proto::session::ConnectionParameter {
                connection_code: code.to_string(),
                ..Default::default()
            },
        );
    }
}

/// `ConvertKioskReceiverConnection`. A value without the connection id or the
/// state gives an empty connection, which the callback still receives.
fn convert_kiosk_receiver_connection(value: &Value) -> KioskReceiverConnection {
    let mut connection = KioskReceiverConnection::default();
    let Some(dict) = value.as_dict() else {
        return connection;
    };
    let connection_id = dict.get(CONNECTION_ID_KEY).and_then(Value::as_str);
    let state = dict
        .get(RECEIVER_CONNECTION_STATE_KEY)
        .and_then(Value::as_str);
    let (Some(connection_id), Some(state)) = (connection_id, state) else {
        return connection;
    };
    connection.connection_id = connection_id.to_string();
    connection.receiver_connection_state = receiver_connection_state_proto_from_json(state);
    let mut details = ConnectionDetails::default();
    convert_connection_details(
        dict.get(CONNECTION_DETAILS_KEY).and_then(Value::as_dict),
        &mut details,
    );
    connection.connection_details = Some(details);
    connection
}

/// `GetReceiverConnectionInfoRequest::ResponseCallback`: gets the connection,
/// or `None` when the request failed.
pub type ResponseCallback = Box<dyn FnOnce(Option<KioskReceiverConnection>)>;

/// `GetReceiverConnectionInfoRequest`: reads the connection of a receiver.
pub struct GetReceiverConnectionInfoRequest {
    receiver_id: String,
    connection_id: Option<String>,
    callback: Option<ResponseCallback>,
}

impl GetReceiverConnectionInfoRequest {
    /// The constructor without a connection id.
    pub fn new(receiver_id: &str, callback: ResponseCallback) -> Self {
        Self::with_connection_id(receiver_id, None, callback)
    }

    /// The constructor with an optional connection id, which goes into the
    /// query string.
    pub fn with_connection_id(
        receiver_id: &str,
        connection_id: Option<String>,
        callback: ResponseCallback,
    ) -> Self {
        Self {
            receiver_id: receiver_id.to_string(),
            connection_id,
            callback: Some(callback),
        }
    }

    fn take_callback(&mut self) -> ResponseCallback {
        match self.callback.take() {
            Some(callback) => callback,
            None => panic!("the callback of the receiver connection request was already run"),
        }
    }
}

impl BocaRequestDelegate for GetReceiverConnectionInfoRequest {
    /// `GetRelativeUrl`: the path, and the connection id as a query if it is set.
    fn get_relative_url(&mut self) -> String {
        let url = RELATIVE_URL_TEMPLATE.replace("$1", &self.receiver_id);
        let Some(connection_id) = &self.connection_id else {
            return url;
        };
        let query = CONNECTION_ID_QUERY_PARAM.replace("$1", connection_id);
        format!("{url}?{query}")
    }

    /// `GetRequestBody`: there is no body.
    fn get_request_body(&mut self) -> Option<String> {
        None
    }

    /// `OnSuccess`: the response is converted to a connection.
    fn on_success(&mut self, response: Value) {
        let callback = self.take_callback();
        callback(Some(convert_kiosk_receiver_connection(&response)));
    }

    /// `OnError`: the callback gets no connection.
    fn on_error(&mut self, _error: ApiErrorCode) {
        let callback = self.take_callback();
        callback(None);
    }

    /// `GetRequestType`.
    fn get_request_type(&self) -> HttpRequestMethod {
        HttpRequestMethod::Get
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::chromeos::ash::components::boca::proto::receiver::ReceiverConnectionState;
    use std::cell::RefCell;
    use std::rc::Rc;

    const RECEIVER_ID: &str = "receiver-id";
    const CONNECTION_ID_PAIR: &str = r#""connectionId": "connection-id","#;
    const CONNECTION_STATE_PAIR: &str = r#""receiverConnectionState": "CONNECTED","#;
    const CONNECTION_DETAILS_PAIR: &str = r#""connectionDetails": {
          "presenter": {
            "user": {
              "gaiaId": "presenter-gaia",
              "email": "presenter@email.com",
              "fullName": "Presenter Name",
              "photoUrl": "http://presenter"
            },
            "deviceInfo": {
              "deviceId": "presenter-device"
            }
          },
          "initiator": {
            "user": {
              "gaiaId": "initiator-gaia",
              "email": "initiator@email.com",
              "fullName": "Initiator Name",
              "photoUrl": "http://initiator"
            },
            "deviceInfo": {
              "deviceId": "initiator-device"
            }
          },
          "connectionCode": {
            "connectionCode": "123456"
          }
        }"#;

    type Sink = Rc<RefCell<Option<Option<KioskReceiverConnection>>>>;

    /// A request whose callback stores what it gets in the returned sink.
    fn new_request(
        receiver_id: &str,
        connection_id: Option<String>,
    ) -> (GetReceiverConnectionInfoRequest, Sink) {
        let sink: Sink = Rc::new(RefCell::new(None));
        let store = sink.clone();
        let request = GetReceiverConnectionInfoRequest::with_connection_id(
            receiver_id,
            connection_id,
            Box::new(move |response| {
                *store.borrow_mut() = Some(response);
            }),
        );
        (request, sink)
    }

    fn json(text: &str) -> Value {
        Value::from_json(text).unwrap_or_default()
    }

    fn connection_of(sink: &Sink) -> KioskReceiverConnection {
        let Some(Some(connection)) = sink.borrow().clone() else {
            panic!("the callback did not get a connection");
        };
        connection
    }

    #[test]
    fn relative_url() {
        let (mut request, _sink) = new_request(RECEIVER_ID, None);
        assert_eq!(
            request.get_relative_url(),
            "/v1/receivers/receiver-id/kioskReceiver:getConnectionInfo"
        );
    }

    #[test]
    fn relative_url_with_connection_id() {
        let (mut request, _sink) = new_request(RECEIVER_ID, Some("connection-id".to_string()));
        assert_eq!(
            request.get_relative_url(),
            "/v1/receivers/receiver-id/kioskReceiver:getConnectionInfo?connectionId=connection-id"
        );
    }

    #[test]
    fn request_body() {
        let (mut request, _sink) = new_request(RECEIVER_ID, None);
        assert_eq!(request.get_request_body(), None);
    }

    #[test]
    fn on_success() {
        let (mut request, sink) = new_request(RECEIVER_ID, None);
        let response =
            format!("{{{CONNECTION_ID_PAIR}{CONNECTION_STATE_PAIR}{CONNECTION_DETAILS_PAIR}}}");
        request.on_success(json(&response));
        let connection = connection_of(&sink);
        assert_eq!(connection.connection_id, "connection-id");
        assert_eq!(
            connection.receiver_connection_state,
            ReceiverConnectionState::CONNECTED
        );
        let details = connection.connection_details.unwrap_or_default();
        assert_eq!(
            details
                .connection_code
                .map(|code| code.connection_code)
                .as_deref(),
            Some("123456")
        );
        let presenter = details
            .presenter
            .and_then(|presenter| presenter.user_identity)
            .unwrap_or_default();
        let initiator = details
            .initiator
            .and_then(|initiator| initiator.user_identity)
            .unwrap_or_default();
        assert_eq!(presenter.gaia_id, "presenter-gaia");
        assert_eq!(presenter.email, "presenter@email.com");
        assert_eq!(presenter.full_name, "Presenter Name");
        assert_eq!(initiator.gaia_id, "initiator-gaia");
        assert_eq!(initiator.email, "initiator@email.com");
        assert_eq!(initiator.full_name, "Initiator Name");
    }

    #[test]
    fn missing_connection_id() {
        let (mut request, sink) = new_request(RECEIVER_ID, None);
        let response = format!("{{{CONNECTION_STATE_PAIR}{CONNECTION_DETAILS_PAIR}}}");
        request.on_success(json(&response));
        let connection = connection_of(&sink);
        assert!(connection.connection_details.is_none());
        assert!(connection.connection_id.is_empty());
    }

    #[test]
    fn missing_connection_state() {
        let (mut request, sink) = new_request(RECEIVER_ID, None);
        let response = format!("{{{CONNECTION_ID_PAIR}{CONNECTION_DETAILS_PAIR}}}");
        request.on_success(json(&response));
        let connection = connection_of(&sink);
        assert!(connection.connection_details.is_none());
        assert!(connection.connection_id.is_empty());
    }

    #[test]
    fn empty_response() {
        let (mut request, sink) = new_request(RECEIVER_ID, None);
        request.on_success(Value::Null);
        let connection = connection_of(&sink);
        assert!(connection.connection_details.is_none());
        assert!(connection.connection_id.is_empty());
    }

    #[test]
    fn on_error() {
        let (mut request, sink) = new_request(RECEIVER_ID, None);
        request.on_error(ApiErrorCode::HTTP_NOT_FOUND);
        assert_eq!(*sink.borrow(), Some(None));
    }
}
