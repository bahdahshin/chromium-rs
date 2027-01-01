// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/stream_transport/public/transport_service.h` and
//! `transport_service.cc`.
//!
//! `TransportService` is an interface. Its implementation, and the channel,
//! the sessions and the recorders that it hands out, are in no crate. They are
//! associated types here. The protocol types of the interface (`PayloadType`,
//! `InitIngressSource`, `StartClientSessionError`) come from
//! `components-page-content-annotations-s1`. The `.cc` file only has the default
//! constructors and destructors, which Rust gives for free.

use components_feature_engagement_s1::keyed_service::KeyedService;
use components_page_content_annotations_s1::stream_transport_common::{
    InitIngressSource, PayloadType, StartClientSessionError,
};
use url_s2::gurl::GURL;

/// `stream_transport::TransportServiceConfig`: the configuration that the
/// embedder gives to the transport service.
#[derive(Clone, Debug, Default)]
pub struct TransportServiceConfig {
    /// The WatchSessions endpoint that the downstream stream connects to.
    pub watch_sessions_endpoint: GURL,
    /// The SendSessionMessage endpoint that upstream messages are POSTed to.
    pub send_session_message_endpoint: GURL,
    /// Whether to record every session's messages for
    /// chrome://browser-actuator-internals. Recording costs memory, so it is
    /// only on while that page is enabled.
    pub record_sessions: bool,
}

/// `TransportService::StartClientSessionCallback`: called with the matured
/// session, or with the error that ended the start.
pub type StartClientSessionCallback<Session> =
    Box<dyn for<'a> FnOnce(Result<&'a mut Session, StartClientSessionError>)>;

/// `stream_transport::TransportService`: the per-profile owner of the
/// transport between Chrome and the server. It is a `KeyedService`.
///
/// Session IDs are bytes, as in C++ `std::string_view`. The implementation
/// checks that they are valid UTF-8.
pub trait TransportService: KeyedService {
    /// `TransportChannel`: the downstream stream and the upstream requests.
    type Channel;
    /// `TransportSession`: one session multiplexed over the channel.
    type Session;
    /// `SessionStreamRecorderFactory`.
    type StreamRecorderFactory;
    /// `ClientSessionStartRecorder`.
    type ClientSessionStartRecorder;
    /// The message that a client-initiated session starts with,
    /// `google::protobuf::MessageLite`.
    type Message: chromium_proto::wire::Message;

    /// `GetChannel()`. Returns `None` if the channel is disabled by
    /// `kBrowserActuatorChannelEnabled`.
    fn get_channel(&mut self) -> Option<&mut Self::Channel>;

    /// `CreateSession()`: the legacy entry point that FCM push uses. Returns
    /// `None` if there is no channel, the session already exists, or the
    /// session cannot be created.
    fn create_session(
        &mut self,
        session_id: &[u8],
        ingress_source: InitIngressSource,
    ) -> Option<&mut Self::Session>;

    /// `GetSession()`: the session for `session_id`, or `None` if there is none.
    fn get_session(&mut self, session_id: &[u8]) -> Option<&mut Self::Session>;

    /// `WakeSession()`: attaches a server-initiated session synchronously.
    /// Returns the active or the new session, or `None` as described in the
    /// C++ header.
    fn wake_session(
        &mut self,
        session_id: &[u8],
        ingress_source: InitIngressSource,
    ) -> Option<&mut Self::Session>;

    /// `ReconnectSession()`: handles a server `ReconnectSession` wake for
    /// `session_id`.
    fn reconnect_session(&mut self, session_id: &[u8]);

    /// `StartClientSession()`: starts a client-initiated session
    /// asynchronously. Returns the pending session, or `None` if the start
    /// fails at once. The callback is then called with the error.
    fn start_client_session(
        &mut self,
        session_id: &[u8],
        payload_type: PayloadType,
        message: &Self::Message,
        callback: StartClientSessionCallback<Self::Session>,
    ) -> Option<&mut Self::Session>;

    /// `GetStreamRecorderFactory()`: the recorder of every session's messages,
    /// or `None` if recording is off.
    fn get_stream_recorder_factory(&mut self) -> Option<&mut Self::StreamRecorderFactory>;

    /// `GetClientSessionStartRecorder()`: the recorder of client-initiated
    /// session start attempts, or `None` if recording is off.
    fn get_client_session_start_recorder(
        &mut self,
    ) -> Option<&mut Self::ClientSessionStartRecorder>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_defaults_disable_recording_and_have_no_endpoints() {
        let config = TransportServiceConfig::default();
        assert!(!config.record_sessions);
        assert!(!config.watch_sessions_endpoint.is_valid());
        assert!(!config.send_session_message_endpoint.is_valid());
    }
}
