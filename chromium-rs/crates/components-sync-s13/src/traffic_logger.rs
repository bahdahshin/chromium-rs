// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Logs the sync HTTP communication.
//!
//! Port of `traffic_logger.h` and `traffic_logger.cc`. The C++ code writes the
//! messages only when `DCHECK_IS_ON()` and `VLOG_IS_ON(1)` are both true. This
//! port has no `VLOG`. The caller passes whether tracing is on, and the
//! functions return the text that the C++ code would log.

use chromium_base::value::Value;
use chromium_proto::components::sync::protocol::sync::{
    ClientToServerMessage, ClientToServerResponse,
};
use components_sync_s5::proto_value_conversions::{
    client_to_server_message_to_value, client_to_server_response_to_value,
    ProtoValueConversionOptions, UniquePositionDebugString,
};

/// The text of one `DVLOG(1)` line of `LogData`: a blank line, the
/// description, the message and a newline. The message is the JSON of
/// `to_value`. Returns `None` if tracing is off, and then `to_value` is not
/// called.
///
/// The C++ code writes the message with `base::JSONWriter` and
/// `OPTIONS_PRETTY_PRINT`. `chromium-base` has no pretty printer, so the
/// message is compact JSON with sorted keys.
fn log_data(
    trace_enabled: bool,
    description: &str,
    to_value: impl FnOnce() -> Value,
) -> Option<String> {
    if !trace_enabled {
        return None;
    }
    let message = to_value().to_json();
    Some(format!("\n{description}\n{message}\n"))
}

/// `LogClientToServerMessage`. Returns the text that the C++ code logs, or
/// `None` if tracing is off.
pub fn log_client_to_server_message(
    msg: &ClientToServerMessage,
    positions: &dyn UniquePositionDebugString,
    trace_enabled: bool,
) -> Option<String> {
    log_data(
        trace_enabled,
        "******Client To Server Message******",
        || {
            client_to_server_message_to_value(
                msg,
                ProtoValueConversionOptions::default(),
                positions,
            )
        },
    )
}

/// `LogClientToServerResponse`. Returns the text that the C++ code logs, or
/// `None` if tracing is off.
pub fn log_client_to_server_response(
    response: &ClientToServerResponse,
    positions: &dyn UniquePositionDebugString,
    trace_enabled: bool,
) -> Option<String> {
    log_data(trace_enabled, "******Server Response******", || {
        client_to_server_response_to_value(
            response,
            ProtoValueConversionOptions::default(),
            positions,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The positions of these tests are never written, because the messages
    /// have none.
    struct NoPositions;

    impl UniquePositionDebugString for NoPositions {
        fn to_debug_string(
            &self,
            _proto: &chromium_proto::components::sync::protocol::unique_position::UniquePosition,
        ) -> String {
            String::new()
        }
    }

    #[test]
    fn nothing_is_logged_when_tracing_is_off() {
        let msg = ClientToServerMessage::default();
        assert_eq!(
            log_client_to_server_message(&msg, &NoPositions, false),
            None
        );
        let response = ClientToServerResponse::default();
        assert_eq!(
            log_client_to_server_response(&response, &NoPositions, false),
            None
        );
    }

    #[test]
    fn message_is_logged_with_its_description_when_tracing_is_on() {
        let msg = ClientToServerMessage::default();
        let text = log_client_to_server_message(&msg, &NoPositions, true).unwrap_or_default();
        assert!(text.starts_with("\n******Client To Server Message******\n{"));
        assert!(text.ends_with("}\n"));
    }

    #[test]
    fn response_is_logged_with_its_description_when_tracing_is_on() {
        let response = ClientToServerResponse::default();
        let text = log_client_to_server_response(&response, &NoPositions, true).unwrap_or_default();
        assert!(text.starts_with("\n******Server Response******\n{"));
        assert!(text.ends_with("}\n"));
    }
}
