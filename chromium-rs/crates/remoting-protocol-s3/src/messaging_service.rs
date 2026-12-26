// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/proto/messaging_service.h` and
//! `remoting/proto/messaging_service.cc`.
//!
//! The C++ structs are plain data. The C++ `std::variant` members become Rust
//! enums, and a `std::monostate` alternative becomes the `None` variant. The
//! `base::flat_map` becomes a `BTreeMap`, which has the same ordered keys.
//!
//! The C++ constructors and destructors of these structs are the Rust defaults,
//! except where a struct has a non-default initial value (noted below).

use std::collections::BTreeMap;

use chromium_base::time::TimeDelta;
use remoting_base_s1::authentication_method::AuthenticationMethod;

use crate::service_common::OperatingSystemInfoStruct;

/// `SignalingAddress`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SignalingAddress {
    pub jid: String,
}

/// `JabberIdStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JabberIdStruct {
    pub local_part: String,
    pub domain_part: String,
    pub resource_part: String,
}

/// `SessionDescriptionStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionDescriptionStruct {
    pub sdp_type: SdpType,
    pub sdp: String,
    pub signature: String,
}

/// `SessionDescriptionStruct::SdpType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SdpType {
    #[default]
    Unspecified = 0,
    Offer = 1,
    Answer = 2,
}

/// `IceCandidateStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IceCandidateStruct {
    pub candidate: String,
    pub sdp_mid: String,
    pub sdp_m_line_index: i32,
}

/// `TransportInfoStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TransportInfoStruct {
    pub candidates: Vec<IceCandidateStruct>,
    pub session_description: Option<SessionDescriptionStruct>,
}

/// `HostAttributesAttachmentStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostAttributesAttachmentStruct {
    pub attribute: Vec<String>,
}

/// `HostConfigAttachmentStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostConfigAttachmentStruct {
    pub settings: BTreeMap<String, String>,
}

/// `AttachmentStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttachmentStruct {
    pub host_attributes: Option<HostAttributesAttachmentStruct>,
    pub host_config: Option<HostConfigAttachmentStruct>,
}

/// `AuthenticationStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuthenticationStruct {
    pub supported_methods: Vec<AuthenticationMethod>,
    pub method: Option<AuthenticationMethod>,
    pub spake_message: String,
    pub verification_hash: String,
    pub session_authz_host_token: String,
    pub session_authz_session_token: String,
}

/// `SessionInitiateStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionInitiateStruct {
    pub initiator: JabberIdStruct,
    pub authentication: Option<AuthenticationStruct>,
}

/// `SessionAcceptStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionAcceptStruct {
    pub authentication: Option<AuthenticationStruct>,
}

/// `SessionInfoStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionInfoStruct {
    pub authentication: Option<AuthenticationStruct>,
}

/// `SessionTerminateStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionTerminateStruct {
    pub reason: SessionTerminateReason,
    pub error_code: String,
    pub error_details: String,
    pub error_location: String,
}

/// `SessionTerminateStruct::Reason`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SessionTerminateReason {
    #[default]
    Unspecified = 0,
    Success = 1,
    Decline = 2,
    Cancel = 3,
    Expired = 4,
    GeneralError = 5,
    FailedApplication = 6,
    IncompatibleParameters = 7,
    UnknownReason = 8,
}

/// The `action` variant of `JingleMessageStruct`. The `None` variant is the
/// `std::monostate` of the C++ code.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum JingleAction {
    #[default]
    None,
    SessionInitiate(SessionInitiateStruct),
    SessionAccept(SessionAcceptStruct),
    SessionInfo(SessionInfoStruct),
    TransportInfo(TransportInfoStruct),
    SessionTerminate(SessionTerminateStruct),
}

/// `JingleMessageStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JingleMessageStruct {
    pub session_id: String,
    pub action: JingleAction,
    pub attachments: Vec<AttachmentStruct>,
}

/// `JingleReplyStruct`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JingleReplyStruct;

/// `ErrorStanzaStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ErrorStanzaStruct {
    pub condition: ErrorStanzaCondition,
    pub text: String,
}

/// `ErrorStanzaStruct::Condition`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ErrorStanzaCondition {
    #[default]
    Unspecified = 0,
    BadRequest = 1,
    NotImplemented = 2,
    InvalidSid = 3,
    UnexpectedRequest = 4,
    UnsupportedInfo = 5,
}

/// `ChannelOpenStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChannelOpenStruct {
    pub channel_lifetime: Option<TimeDelta>,
    pub inactivity_timeout: Option<TimeDelta>,
    pub signaling_address: SignalingAddress,
}

/// `ChannelActiveStruct`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChannelActiveStruct;

/// The `payload` variant of `IqStanzaStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum IqPayload {
    #[default]
    None,
    JingleMessage(Box<JingleMessageStruct>),
    JingleReply(JingleReplyStruct),
    Error(ErrorStanzaStruct),
}

/// `IqStanzaStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IqStanzaStruct {
    pub id: String,
    pub sender: JabberIdStruct,
    pub receiver: JabberIdStruct,
    pub payload: IqPayload,
    pub messaging_authz_token: String,
    pub xml: String,
}

/// `PingPongStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PingPongStruct {
    /// The C++ field has no initial value. The Rust default is the unspecified type.
    pub r#type: PingPongType,
    pub rally_id: String,
    pub current_count: i32,
    pub exchange_count: i32,
    pub payload: String,
}

/// `PingPongStruct::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PingPongType {
    #[default]
    TypeUnspecified = 0,
    Ping = 1,
    Pong = 2,
}

/// `BurstStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BurstStruct {
    pub index: i32,
    pub burst_count: i32,
    pub payload: String,
}

/// `EncryptedStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EncryptedStruct {
    pub payload: String,
    pub unencrypted_payload: String,
}

/// `SimpleStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SimpleStruct {
    pub payload: String,
}

/// `ShareSessionTokenStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShareSessionTokenStruct {
    pub messaging_authz_token: String,
}

/// `OidcStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OidcStruct {
    pub redirect_uri: String,
    pub code: String,
    pub state: String,
}

/// The `test_message` variant of `SystemTestStruct`. The C++ default is the
/// first alternative, `BurstStruct`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SystemTestMessage {
    Burst(BurstStruct),
    Encrypted(EncryptedStruct),
    Oidc(OidcStruct),
    PingPong(PingPongStruct),
    Simple(SimpleStruct),
    ShareSessionToken(ShareSessionTokenStruct),
}

impl Default for SystemTestMessage {
    fn default() -> Self {
        Self::Burst(BurstStruct::default())
    }
}

/// `SystemTestStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SystemTestStruct {
    pub test_message: SystemTestMessage,
}

/// The `payload` variant of `PeerMessageStruct`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PeerPayload {
    Iq(Box<IqStanzaStruct>),
    SystemTest(SystemTestStruct),
}

impl Default for PeerPayload {
    fn default() -> Self {
        Self::Iq(Box::default())
    }
}

/// `PeerMessageStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PeerMessageStruct {
    pub message_id: String,
    pub payload: PeerPayload,
}

/// `HostSendMessageRequestStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostSendMessageRequestStruct {
    pub messaging_authz_token: String,
    pub peer_message: PeerMessageStruct,
}

/// `MachineInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MachineInfo {
    pub version: String,
    pub operating_system_info: OperatingSystemInfoStruct,
}

/// `HostSendMessageResponseStruct`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HostSendMessageResponseStruct;

/// `HostOpenChannelRequestStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostOpenChannelRequestStruct {
    pub username: String,
    pub host_public_key: String,
    pub machine_info: MachineInfo,
}

/// The `message` variant of `HostOpenChannelResponseStruct`. The C++ default is
/// the first alternative, `ChannelOpenStruct`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HostOpenChannelMessage {
    ChannelOpen(ChannelOpenStruct),
    ChannelActive(ChannelActiveStruct),
    PeerMessage(Box<PeerMessageStruct>),
}

impl Default for HostOpenChannelMessage {
    fn default() -> Self {
        Self::ChannelOpen(ChannelOpenStruct::default())
    }
}

/// `HostOpenChannelResponseStruct`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostOpenChannelResponseStruct {
    pub message: HostOpenChannelMessage,
}
