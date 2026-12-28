// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/core/v2/public/logging_parameters.{h,cc}`.

use chromium_proto::components::feed::core::proto::v2::ui::LoggingParameters as ProtoLoggingParameters;
use components_feed_s1::protocol_translator::StreamModelUpdateRequest;

/// `feed::LoggingParameters`. The C++ `root_event_id` is a `std::string` that
/// holds the bytes of the proto field, so it is a `Vec<u8>` here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoggingParameters {
    /// User ID, if the user is signed-in.
    pub email: String,
    /// A unique ID for this client. Used for reliability logging.
    pub client_instance_id: String,
    /// Whether attention / interaction logging is enabled.
    pub logging_enabled: bool,
    /// Whether view actions may be recorded.
    pub view_actions_enabled: bool,
    /// EventID of the first page response.
    pub root_event_id: Vec<u8>,
}

/// `feed::MakeLoggingParameters`. The C++ reads `GetFeedConfig()` for
/// `send_signed_out_session_logs`. That value is passed in here instead.
pub fn make_logging_parameters(
    client_instance_id: &str,
    update_request: &StreamModelUpdateRequest,
    send_signed_out_session_logs: bool,
) -> LoggingParameters {
    let stream_data = &update_request.stream_data;
    let signed_in =
        stream_data.signed_in && !stream_data.email.is_empty() && !stream_data.gaia.is_empty();
    let mut logging_params = LoggingParameters {
        client_instance_id: client_instance_id.to_string(),
        root_event_id: stream_data.root_event_id.clone(),
        ..LoggingParameters::default()
    };
    logging_params.logging_enabled =
        (signed_in && stream_data.logging_enabled) || (!signed_in && send_signed_out_session_logs);
    logging_params.view_actions_enabled = logging_params.logging_enabled;
    if signed_in {
        debug_assert!(!stream_data.email.is_empty());
        debug_assert!(!stream_data.gaia.is_empty());
        // The account name is given even if logging is disabled, so that it
        // can be verified for action uploads.
        logging_params.email = stream_data.email.clone();
    }
    logging_params
}

/// `feed::FromProto`.
pub fn from_proto(proto: &ProtoLoggingParameters) -> LoggingParameters {
    LoggingParameters {
        email: proto.email.clone(),
        client_instance_id: proto.client_instance_id.clone(),
        logging_enabled: proto.logging_enabled,
        view_actions_enabled: proto.view_actions_enabled,
        root_event_id: proto.root_event_id.clone(),
    }
}

/// `feed::ToProto`. Only the fields that the C++ sets are written, so
/// `session_id` is left as it is.
pub fn to_proto(logging_parameters: &LoggingParameters, proto: &mut ProtoLoggingParameters) {
    proto.email = logging_parameters.email.clone();
    proto.client_instance_id = logging_parameters.client_instance_id.clone();
    proto.logging_enabled = logging_parameters.logging_enabled;
    proto.view_actions_enabled = logging_parameters.view_actions_enabled;
    proto.root_event_id = logging_parameters.root_event_id.clone();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_from_proto_set() {
        let params = LoggingParameters {
            email: "foo@bar.com".to_string(),
            client_instance_id: "instanceid".to_string(),
            logging_enabled: true,
            view_actions_enabled: true,
            ..LoggingParameters::default()
        };
        let mut proto = ProtoLoggingParameters::default();
        to_proto(&params, &mut proto);
        assert_eq!("foo@bar.com", proto.email);
        assert_eq!("instanceid", proto.client_instance_id);
        assert!(proto.logging_enabled);
        assert!(proto.view_actions_enabled);
        assert_eq!(params, from_proto(&proto));
    }

    #[test]
    fn to_from_proto_empty() {
        let params = LoggingParameters::default();
        let mut proto = ProtoLoggingParameters::default();
        to_proto(&params, &mut proto);
        assert_eq!("", proto.email);
        assert_eq!("", proto.client_instance_id);
        assert!(!proto.logging_enabled);
        assert!(!proto.view_actions_enabled);
        assert_eq!(params, from_proto(&proto));
    }
}
