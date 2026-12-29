// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/tether/message_wrapper.h` and `.cc`.
//!
//! A message sent between devices is a JSON object with a `type` number and a
//! `data` string. The data is the base-64 (URL alphabet, with padding) encoding
//! of the protocol buffer.

use chromium_base::strings::{base64url_decode, base64url_encode, Base64UrlDecodePolicy};
use chromium_base::value::{Dict, JsonOptions, Value};
use chromium_proto::chromeos::ash::components::tether::proto::tether::{
    ConnectTetheringRequest, ConnectTetheringResponse, DisconnectTetheringRequest, KeepAliveTickle,
    KeepAliveTickleResponse, MessageType, TetherAvailabilityRequest, TetherAvailabilityResponse,
};
use chromium_proto::wire::Message as WireMessage;

const JSON_TYPE_KEY: &str = "type";
const JSON_DATA_KEY: &str = "data";

/// The protocol buffer that a [`MessageWrapper`] holds. The C++ returns a
/// `google::protobuf::MessageLite*`, and the caller casts it to the class of
/// the message type. Here the class is the variant.
#[derive(Clone, Debug, PartialEq)]
pub enum WrappedProto {
    ConnectTetheringRequest(ConnectTetheringRequest),
    ConnectTetheringResponse(ConnectTetheringResponse),
    DisconnectTetheringRequest(DisconnectTetheringRequest),
    KeepAliveTickle(KeepAliveTickle),
    KeepAliveTickleResponse(KeepAliveTickleResponse),
    TetherAvailabilityRequest(TetherAvailabilityRequest),
    TetherAvailabilityResponse(TetherAvailabilityResponse),
}

impl WrappedProto {
    /// `SerializeAsString()`.
    fn serialize(&self) -> Vec<u8> {
        match self {
            WrappedProto::ConnectTetheringRequest(m) => m.encode(),
            WrappedProto::ConnectTetheringResponse(m) => m.encode(),
            WrappedProto::DisconnectTetheringRequest(m) => m.encode(),
            WrappedProto::KeepAliveTickle(m) => m.encode(),
            WrappedProto::KeepAliveTickleResponse(m) => m.encode(),
            WrappedProto::TetherAvailabilityRequest(m) => m.encode(),
            WrappedProto::TetherAvailabilityResponse(m) => m.encode(),
        }
    }
}

/// Wraps a message sent between devices.
///
/// To send a message, build a `MessageWrapper` from the message's proto, then
/// call [`MessageWrapper::to_raw_message`] and send the result. A received
/// message goes through [`MessageWrapper::from_raw_message`], and
/// [`MessageWrapper::message_type`] says what it is.
#[derive(Clone, Debug, PartialEq)]
pub struct MessageWrapper {
    message_type: MessageType,
    proto: WrappedProto,
}

impl MessageWrapper {
    /// Creates a `MessageWrapper` from a raw message received from a remote
    /// device. Returns `None` if the message is not a valid tethering message.
    ///
    /// The raw message is bytes from the network. A message that is not UTF-8
    /// is not valid JSON, so it gives `None`, as in C++.
    pub fn from_raw_message(message: &[u8]) -> Option<MessageWrapper> {
        let text = std::str::from_utf8(message).ok()?;
        let json_value = Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS)?;
        let json_dictionary = json_value.as_dict()?;

        let message_type = json_dictionary.get(JSON_TYPE_KEY).and_then(Value::as_int)?;
        let encoded_message = json_dictionary.get(JSON_DATA_KEY).and_then(Value::as_str)?;

        let decoded_message =
            base64url_decode(encoded_message, Base64UrlDecodePolicy::RequirePadding)?;

        let message_type = MessageType(message_type);
        let proto = decoded_message_to_proto(message_type, &decoded_message)?;
        Some(MessageWrapper {
            message_type,
            proto,
        })
    }

    /// The wrapped proto, as `GetProto()` returns it.
    pub fn proto(&self) -> &WrappedProto {
        &self.proto
    }

    /// The type of the wrapped message, as `GetMessageType()` returns it.
    pub fn message_type(&self) -> MessageType {
        self.message_type
    }

    /// Returns the JSON string that sends this message over the wire.
    pub fn to_raw_message(&self) -> String {
        let mut json_dictionary = Dict::new();
        json_dictionary.insert(JSON_TYPE_KEY.to_string(), Value::Int(self.message_type.0));
        json_dictionary.insert(
            JSON_DATA_KEY.to_string(),
            Value::String(base64url_encode(&self.proto.serialize(), true)),
        );
        Value::Dict(json_dictionary).to_json()
    }
}

/// Parses `decoded_message` as the proto of `message_type`.
///
/// As in C++, the parse result is not checked: a message that fails to parse
/// keeps the fields that were read before the failure, and is still returned.
/// A type that is not a tethering message gives `None`.
fn decoded_message_to_proto(
    message_type: MessageType,
    decoded_message: &[u8],
) -> Option<WrappedProto> {
    fn parse<T: WireMessage>(decoded_message: &[u8]) -> T {
        let mut message = T::default();
        // ParseFromString(): the result is ignored, as in the C++.
        let _ = message.merge_partial(decoded_message);
        message
    }

    match message_type {
        MessageType::CONNECT_TETHERING_REQUEST => Some(WrappedProto::ConnectTetheringRequest(
            parse(decoded_message),
        )),
        MessageType::CONNECT_TETHERING_RESPONSE => Some(WrappedProto::ConnectTetheringResponse(
            parse(decoded_message),
        )),
        MessageType::DISCONNECT_TETHERING_REQUEST => Some(
            WrappedProto::DisconnectTetheringRequest(parse(decoded_message)),
        ),
        MessageType::KEEP_ALIVE_TICKLE => {
            Some(WrappedProto::KeepAliveTickle(parse(decoded_message)))
        }
        MessageType::KEEP_ALIVE_TICKLE_RESPONSE => Some(WrappedProto::KeepAliveTickleResponse(
            parse(decoded_message),
        )),
        MessageType::TETHER_AVAILABILITY_REQUEST => Some(WrappedProto::TetherAvailabilityRequest(
            parse(decoded_message),
        )),
        MessageType::TETHER_AVAILABILITY_RESPONSE => Some(
            WrappedProto::TetherAvailabilityResponse(parse(decoded_message)),
        ),
        _ => None,
    }
}

impl From<ConnectTetheringRequest> for MessageWrapper {
    fn from(request: ConnectTetheringRequest) -> Self {
        MessageWrapper {
            message_type: MessageType::CONNECT_TETHERING_REQUEST,
            proto: WrappedProto::ConnectTetheringRequest(request),
        }
    }
}

impl From<ConnectTetheringResponse> for MessageWrapper {
    fn from(response: ConnectTetheringResponse) -> Self {
        MessageWrapper {
            message_type: MessageType::CONNECT_TETHERING_RESPONSE,
            proto: WrappedProto::ConnectTetheringResponse(response),
        }
    }
}

impl From<DisconnectTetheringRequest> for MessageWrapper {
    fn from(request: DisconnectTetheringRequest) -> Self {
        MessageWrapper {
            message_type: MessageType::DISCONNECT_TETHERING_REQUEST,
            proto: WrappedProto::DisconnectTetheringRequest(request),
        }
    }
}

impl From<KeepAliveTickle> for MessageWrapper {
    fn from(tickle: KeepAliveTickle) -> Self {
        MessageWrapper {
            message_type: MessageType::KEEP_ALIVE_TICKLE,
            proto: WrappedProto::KeepAliveTickle(tickle),
        }
    }
}

impl From<KeepAliveTickleResponse> for MessageWrapper {
    fn from(response: KeepAliveTickleResponse) -> Self {
        MessageWrapper {
            message_type: MessageType::KEEP_ALIVE_TICKLE_RESPONSE,
            proto: WrappedProto::KeepAliveTickleResponse(response),
        }
    }
}

impl From<TetherAvailabilityRequest> for MessageWrapper {
    fn from(request: TetherAvailabilityRequest) -> Self {
        MessageWrapper {
            message_type: MessageType::TETHER_AVAILABILITY_REQUEST,
            proto: WrappedProto::TetherAvailabilityRequest(request),
        }
    }
}

impl From<TetherAvailabilityResponse> for MessageWrapper {
    fn from(response: TetherAvailabilityResponse) -> Self {
        MessageWrapper {
            message_type: MessageType::TETHER_AVAILABILITY_RESPONSE,
            proto: WrappedProto::TetherAvailabilityResponse(response),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::chromeos::ash::components::tether::proto::tether::{
        ConnectTetheringResponse_ResponseCode, DeviceStatus,
        TetherAvailabilityResponse_ResponseCode, WifiStatus, WifiStatus_StatusCode,
    };

    // proto_test_util::CreateDeviceStatusWithFakeFields().
    fn create_device_status_with_fake_fields() -> DeviceStatus {
        DeviceStatus {
            battery_percentage: Some(75),
            cell_provider: Some("Google Fi".to_string()),
            connection_strength: Some(4),
            wifi_status: Some(WifiStatus {
                status_code: Some(WifiStatus_StatusCode::CONNECTED),
                ssid: Some("WifiSsid".to_string()),
                unknown_fields: Vec::new(),
            }),
            ..Default::default()
        }
    }

    fn create_tether_availability_response() -> TetherAvailabilityResponse {
        TetherAvailabilityResponse {
            response_code: Some(TetherAvailabilityResponse_ResponseCode::TETHER_AVAILABLE),
            device_status: Some(create_device_status_with_fake_fields()),
            ..Default::default()
        }
    }

    fn verify_proto_conversion(
        proto: &WrappedProto,
        wrapper: &MessageWrapper,
        expected_message_type: MessageType,
    ) {
        let raw_message = wrapper.to_raw_message();
        assert!(!raw_message.is_empty());
        let wrapper_from_raw_message = MessageWrapper::from_raw_message(raw_message.as_bytes())
            .unwrap_or_else(|| {
                panic!("the raw message must parse: {raw_message}");
            });
        assert_eq!(
            expected_message_type,
            wrapper_from_raw_message.message_type()
        );
        assert_eq!(
            proto.serialize(),
            wrapper_from_raw_message.proto().serialize()
        );
    }

    #[test]
    fn test_to_and_from_raw_message_connect_tethering_request() {
        let request = ConnectTetheringRequest::default();
        let wrapper = MessageWrapper::from(request.clone());
        verify_proto_conversion(
            &WrappedProto::ConnectTetheringRequest(request),
            &wrapper,
            MessageType::CONNECT_TETHERING_REQUEST,
        );
    }

    #[test]
    fn test_to_and_from_raw_message_connect_tethering_response() {
        let response = ConnectTetheringResponse {
            ssid: Some("Instant Tethering 123456".to_string()),
            password: Some("password".to_string()),
            response_code: Some(ConnectTetheringResponse_ResponseCode::SUCCESS),
            device_status: Some(create_device_status_with_fake_fields()),
            ..Default::default()
        };
        let wrapper = MessageWrapper::from(response.clone());
        verify_proto_conversion(
            &WrappedProto::ConnectTetheringResponse(response),
            &wrapper,
            MessageType::CONNECT_TETHERING_RESPONSE,
        );
    }

    #[test]
    fn test_to_and_from_raw_message_disconnect_tethering_request() {
        let request = DisconnectTetheringRequest::default();
        let wrapper = MessageWrapper::from(request.clone());
        verify_proto_conversion(
            &WrappedProto::DisconnectTetheringRequest(request),
            &wrapper,
            MessageType::DISCONNECT_TETHERING_REQUEST,
        );
    }

    #[test]
    fn test_to_and_from_raw_message_keep_alive_tickle() {
        let tickle = KeepAliveTickle::default();
        let wrapper = MessageWrapper::from(tickle.clone());
        verify_proto_conversion(
            &WrappedProto::KeepAliveTickle(tickle),
            &wrapper,
            MessageType::KEEP_ALIVE_TICKLE,
        );
    }

    #[test]
    fn test_to_and_from_raw_message_keep_alive_tickle_response() {
        let response = KeepAliveTickleResponse::default();
        let wrapper = MessageWrapper::from(response.clone());
        verify_proto_conversion(
            &WrappedProto::KeepAliveTickleResponse(response),
            &wrapper,
            MessageType::KEEP_ALIVE_TICKLE_RESPONSE,
        );
    }

    #[test]
    fn test_to_and_from_raw_message_tether_availability_request() {
        let request = TetherAvailabilityRequest::default();
        let wrapper = MessageWrapper::from(request.clone());
        verify_proto_conversion(
            &WrappedProto::TetherAvailabilityRequest(request),
            &wrapper,
            MessageType::TETHER_AVAILABILITY_REQUEST,
        );
    }

    #[test]
    fn test_to_and_from_raw_message_tether_availability_response() {
        let response = create_tether_availability_response();
        let wrapper = MessageWrapper::from(response.clone());
        verify_proto_conversion(
            &WrappedProto::TetherAvailabilityResponse(response),
            &wrapper,
            MessageType::TETHER_AVAILABILITY_RESPONSE,
        );
    }

    #[test]
    fn test_handle_invalid_json() {
        assert!(MessageWrapper::from_raw_message(b"not JSON").is_none());
    }

    #[test]
    fn test_handle_json_without_type() {
        let encoded_message = base64url_encode(&ConnectTetheringRequest::default().encode(), true);
        let raw = format!("{{\"data\": \"{encoded_message}\"}}");
        assert!(MessageWrapper::from_raw_message(raw.as_bytes()).is_none());
    }

    #[test]
    fn test_handle_json_without_data() {
        assert!(MessageWrapper::from_raw_message(b"{\"type\":1}").is_none());
    }

    #[test]
    fn test_handle_json_without_type_or_data() {
        assert!(MessageWrapper::from_raw_message(b"{}").is_none());
    }

    #[test]
    fn test_handle_data_not_encoded_with_base64() {
        // The serialized bytes are put in the JSON string as they are.
        let response = create_tether_availability_response();
        let mut raw = format!(
            "{{\"type\":{},\"data\":\"",
            MessageType::CONNECT_TETHERING_REQUEST.0
        )
        .into_bytes();
        raw.extend_from_slice(&response.encode());
        raw.extend_from_slice(b"\"}");
        assert!(MessageWrapper::from_raw_message(&raw).is_none());
    }

    #[test]
    fn test_from_raw_message_string_literal() {
        // Type 2 is TETHER_AVAILABILITY_RESPONSE, and the data supplied is
        // CreateTetherAvailabilityResponse() encoded in base-64.
        let raw_message = b"{\"type\":2,\"data\":\"CAESHQhLEglHb29nbGUgRmkYBCIMCAESCFdpZmlTc2lk\"}";
        let wrapper = MessageWrapper::from_raw_message(raw_message).unwrap_or_else(|| {
            panic!("the raw message must parse");
        });
        assert_eq!(
            MessageType::TETHER_AVAILABILITY_RESPONSE,
            wrapper.message_type()
        );
        assert_eq!(
            create_tether_availability_response().encode(),
            wrapper.proto().serialize()
        );
    }

    #[test]
    fn test_from_raw_message_extra_json_key_value_pair() {
        let response = create_tether_availability_response();
        let response_string_base64 = base64url_encode(&response.encode(), true);
        let raw = format!(
            "{{\"type\":{},\"data\":\"{}\",\"extraKey\":\"extraValue\"}}",
            MessageType::TETHER_AVAILABILITY_RESPONSE.0,
            response_string_base64
        );
        let wrapper = MessageWrapper::from_raw_message(raw.as_bytes()).unwrap_or_else(|| {
            panic!("the raw message must parse");
        });
        assert_eq!(
            MessageType::TETHER_AVAILABILITY_RESPONSE,
            wrapper.message_type()
        );
        assert_eq!(response.encode(), wrapper.proto().serialize());
    }
}
