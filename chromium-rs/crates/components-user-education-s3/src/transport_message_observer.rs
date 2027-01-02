// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/stream_transport/internal/transport_message_observer.h`
//! and `transport_message_observer.cc`.
//!
//! The message types of the browser actuator are generated protocol buffers that
//! are not ported in this tree yet. The trait takes them as associated types, so that the
//! observer does not depend on them.

/// `stream_transport::DownstreamDeliveryStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownstreamDeliveryStatus {
    /// Unknown or unspecified delivery status.
    Unknown,
    /// Successfully delivered to the handler.
    Success,
    /// Failed to deliver, or dropped.
    Failure,
}

/// `stream_transport::TransportMessageObserver`: called for the messages of a
/// transport session.
pub trait TransportMessageObserver {
    /// The downstream message type, `browser_actuator::ActuatorDownstreamMessage`.
    type DownstreamMessage;

    /// The upstream message type, `browser_actuator::ActuatorUpstreamMessage`.
    type UpstreamMessage;

    /// Called right before a downstream message reaches any transport handler,
    /// or when a message is dropped (for example with `status = Failure` when the
    /// reorder buffer overflows). On the WatchSessions stream path this is once per
    /// envelope, in sequence order. On the FCM wake-up path it is once per payload,
    /// as a single-payload envelope with sequence number 0. Messages that the
    /// sequencer drops as duplicates are not reported.
    fn on_downstream_message(
        &mut self,
        session_id: &str,
        message: &Self::DownstreamMessage,
        status: DownstreamDeliveryStatus,
    );

    /// Called in two phases for each upstream message: first with
    /// `http_response_code = 0` when the message is dispatched to the transport
    /// client, and again with the HTTP status code (for example 200 or 500), or a
    /// negative error code, when the request completes.
    fn on_upstream_message(
        &mut self,
        session_id: &str,
        message: &Self::UpstreamMessage,
        http_response_code: i32,
    );

    /// Called when a pending client-initiated session start graduates into a
    /// registered stream session.
    fn on_client_session_start_graduated(&mut self, _session_id: &str) {}

    /// Called when a pending client-initiated session start aborts before
    /// registration, after any cleanup messages such as `CloseSession` have been
    /// dispatched.
    fn on_client_session_start_aborted(&mut self, _session_id: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records the calls in order.
    #[derive(Default)]
    struct Recorder {
        calls: Vec<String>,
    }

    impl TransportMessageObserver for Recorder {
        type DownstreamMessage = u32;
        type UpstreamMessage = u32;

        fn on_downstream_message(
            &mut self,
            session_id: &str,
            message: &u32,
            status: DownstreamDeliveryStatus,
        ) {
            self.calls
                .push(format!("down {session_id} {message} {status:?}"));
        }

        fn on_upstream_message(
            &mut self,
            session_id: &str,
            message: &u32,
            http_response_code: i32,
        ) {
            self.calls
                .push(format!("up {session_id} {message} {http_response_code}"));
        }
    }

    #[test]
    fn default_session_start_callbacks_do_nothing() {
        let mut recorder = Recorder::default();
        recorder.on_client_session_start_graduated("s");
        recorder.on_client_session_start_aborted("s");
        assert!(recorder.calls.is_empty());
    }

    #[test]
    fn message_callbacks_are_called() {
        let mut recorder = Recorder::default();
        recorder.on_downstream_message("s", &7, DownstreamDeliveryStatus::Success);
        recorder.on_upstream_message("s", &8, 0);
        assert_eq!(vec!["down s 7 Success", "up s 8 0"], recorder.calls);
    }
}
