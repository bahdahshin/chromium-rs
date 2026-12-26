// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/jingle_data_structures.h` and `.cc`.
//!
//! The data structures of the Jingle messages, the action names, and the
//! defaults of the C++ classes. The XML and the FTL proto conversions that
//! `ToSerializedXml` and `ToFtlIqStanza` call are in
//! `jingle_message_xml_converter.h` and `jingle_message_proto_converter.h`,
//! which have no Rust version. They are taken as the trait
//! [`JingleMessageConverter`], which the caller supplies. The class
//! `ContentDescription` of `content_description.h` is taken as the trait
//! [`ContentDescription`], with the one method that this file calls, `Clone`.
//! `webrtc::Candidate` has no Rust version, so [`NamedCandidate`] takes its
//! type as a parameter `C`.
//!
//! The `std::variant` of the payload is [`Payload`]. The `std::monostate` of it
//! is [`Payload::Unset`].

use std::collections::BTreeMap;

use chromium_proto::remoting::proto::ftl::v1::xmpp::IqStanza;
use remoting_base_s1::authentication_method::AuthenticationMethod;
use remoting_base_s1::errors::ErrorCode;
use remoting_base_s1::name_value_map::{value_to_name, NameMapElement};
use remoting_signaling_4::signaling_address::SignalingAddress;

/// `ContentDescription`, the class of `content_description.h`, as far as the
/// Jingle message calls it: its `Clone()`.
pub trait ContentDescription {
    /// `ContentDescription::Clone()`: a new, independent copy.
    fn clone_description(&self) -> Box<dyn ContentDescription>;
    /// `ContentDescription::authentication()`: the authentication of the
    /// `<description>` element.
    fn authentication(&self) -> &JingleAuthentication;
}

/// The functions of `jingle_message_xml_converter.h` and
/// `jingle_message_proto_converter.h` that the messages call. The XML is the
/// serialized text of the C++ `XmlElement`, which the C++ `Str()` returns.
pub trait JingleMessageConverter<C> {
    /// `JingleMessageToXml(message)->Str()`.
    fn jingle_message_to_xml(&self, message: &JingleMessage<C>) -> String;
    /// `JingleMessageReplyToXml(reply)->Str()`.
    fn jingle_message_reply_to_xml(&self, reply: &JingleMessageReply) -> String;
    /// `JingleMessageToProto(message)`.
    fn jingle_message_to_proto(&self, message: &JingleMessage<C>) -> IqStanza;
    /// `JingleMessageReplyToProto(reply)`.
    fn jingle_message_reply_to_proto(&self, reply: &JingleMessageReply) -> IqStanza;
}

/// `JabberId`: the fields of a JabberId, as in RFC 7622.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JabberId {
    /// The user or machine, for example a username or a UUID.
    pub local_part: String,
    /// The domain of the service that handles the message.
    pub domain_part: String,
    /// The registration ID of a machine or a browser tab.
    pub resource_part: String,
}

/// `SessionDescription`: a WebRTC session description (SDP).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionDescription {
    /// The WebRTC SDP type.
    pub r#type: SessionDescriptionType,
    /// A serialized string representation of the SDP.
    pub sdp: String,
    /// Raw HMAC bytes of the SDP description, for validation.
    pub signature: Vec<u8>,
}

/// `SessionDescription::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SessionDescriptionType {
    #[default]
    Unspecified = 0,
    Offer = 1,
    Answer = 2,
}

/// `JingleAuthentication`: the authentication payload of session-initiate,
/// session-accept and session-info messages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JingleAuthentication {
    /// The supported authentication methods.
    pub supported_methods: Vec<AuthenticationMethod>,
    /// The current authentication method.
    pub method: Option<AuthenticationMethod>,
    /// Raw SPAKE message bytes.
    pub spake_message: Vec<u8>,
    /// Raw verification hash bytes.
    pub verification_hash: Vec<u8>,
    /// Raw certificate bytes.
    pub certificate: Vec<u8>,
    /// Pairing information.
    pub pairing_info: Option<PairingInfo>,
    /// Generic ID attribute, used by some authenticators.
    pub id: String,
    /// SessionAuthz host token.
    pub session_authz_host_token: String,
    /// SessionAuthz session token.
    pub session_authz_session_token: String,
    /// Pairing error message, if any.
    pub pairing_error: String,
    /// Fake values for testing.
    pub test_id: String,
    /// Fake values for testing.
    pub test_key: Vec<u8>,
}

/// `JingleAuthentication::PairingInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PairingInfo {
    pub client_id: String,
}

impl JingleAuthentication {
    /// `JingleAuthentication::kDefaultPairingError`: the fallback of an
    /// incoming pairing failure that has no diagnostic string, so that
    /// `!pairing_error.empty()` still triggers the PIN fallback.
    pub const DEFAULT_PAIRING_ERROR: &'static str = "unknown";

    /// `JingleAuthentication::is_empty()`: true if no field is set.
    pub fn is_empty(&self) -> bool {
        self.supported_methods.is_empty()
            && self.method.is_none()
            && self.spake_message.is_empty()
            && self.verification_hash.is_empty()
            && self.certificate.is_empty()
            && self.pairing_info.is_none()
            && self.session_authz_host_token.is_empty()
            && self.session_authz_session_token.is_empty()
            && self.pairing_error.is_empty()
            && self.id.is_empty()
            && self.test_id.is_empty()
            && self.test_key.is_empty()
    }
}

/// `IceTransportInfo`: the ICE transport information, with its candidates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IceTransportInfo<C> {
    pub candidates: Vec<NamedCandidate<C>>,
}

/// `IceTransportInfo::NamedCandidate`: an ICE candidate with an optional name
/// and SDP m-line index. `C` is the type of `webrtc::Candidate`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamedCandidate<C> {
    pub name: String,
    pub candidate: C,
    pub sdp_m_line_index: Option<i32>,
}

impl<C> NamedCandidate<C> {
    /// `NamedCandidate(name, candidate, sdp_m_line_index)`.
    pub fn new(name: &str, candidate: C, sdp_m_line_index: Option<i32>) -> Self {
        Self {
            name: name.to_string(),
            candidate,
            sdp_m_line_index,
        }
    }
}

/// `JingleTransportInfo`: the transport information of a Jingle session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JingleTransportInfo<C> {
    pub candidates: Vec<NamedCandidate<C>>,
    pub session_description: Option<SessionDescription>,
}

/// `HostAttributesAttachment`: host attributes sent as an attachment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostAttributesAttachment {
    pub attribute: Vec<String>,
}

/// `HostConfigAttachment`: host configuration settings sent as an attachment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostConfigAttachment {
    pub settings: BTreeMap<String, String>,
}

/// `Attachment`: a generic attachment with host attributes or configuration.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attachment {
    pub host_attributes: Option<HostAttributesAttachment>,
    pub host_config: Option<HostConfigAttachment>,
}

/// `SessionInitiate`: the payload of a "session-initiate" Jingle action.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionInitiate<C> {
    pub authentication: Option<JingleAuthentication>,
    pub transport_info: Option<JingleTransportInfo<C>>,
}

/// `SessionAccept`: the payload of a "session-accept" Jingle action.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionAccept<C> {
    pub authentication: Option<JingleAuthentication>,
    pub transport_info: Option<JingleTransportInfo<C>>,
}

/// `SessionInfo`: the payload of a "session-info" Jingle action.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionInfo {
    pub authentication: Option<JingleAuthentication>,
    /// Generic info for session-info messages that are not authentication.
    pub generic_info: Option<GenericInfo>,
}

/// `SessionInfo::GenericInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GenericInfo {
    pub name: String,
    pub namespace_uri: String,
    pub body: String,
}

/// `SessionTerminate`: the payload of a "session-terminate" Jingle action.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionTerminate {
    pub reason: SessionTerminateReason,
    pub error_code: String,
    pub error_details: String,
    pub error_location: String,
}

/// `SessionTerminate::Reason`, from XEP-0166, section 7.2.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SessionTerminateReason {
    #[default]
    Unspecified,
    Success,
    Decline,
    Cancel,
    Expired,
    GeneralError,
    FailedApplication,
    IncompatibleParameters,
    UnknownReason,
}

/// `JingleMessage::ActionType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActionType {
    #[default]
    UnknownAction,
    SessionInitiate,
    SessionAccept,
    SessionTerminate,
    SessionInfo,
    TransportInfo,
}

/// `JingleMessage::Payload`: the structured data of an XML payload.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Payload<C> {
    /// The `std::monostate` of the variant: no value.
    #[default]
    Unset,
    SessionInitiate(SessionInitiate<C>),
    SessionAccept(SessionAccept<C>),
    SessionInfo(SessionInfo),
    JingleTransportInfo(JingleTransportInfo<C>),
    SessionTerminate(SessionTerminate),
}

/// The action names of `kActionTypes`.
const ACTION_TYPES: [NameMapElement<ActionType>; 5] = [
    NameMapElement {
        value: ActionType::SessionInitiate,
        name: "session-initiate",
    },
    NameMapElement {
        value: ActionType::SessionAccept,
        name: "session-accept",
    },
    NameMapElement {
        value: ActionType::SessionTerminate,
        name: "session-terminate",
    },
    NameMapElement {
        value: ActionType::SessionInfo,
        name: "session-info",
    },
    NameMapElement {
        value: ActionType::TransportInfo,
        name: "transport-info",
    },
];

/// `JingleMessage`: a Jingle message payload for session negotiation.
///
/// The C++ copy constructor and assignment copy the description with
/// `Clone()`, which is what the `Clone` implementation does here.
pub struct JingleMessage<C> {
    /// Unique identifier for the message.
    pub message_id: String,
    pub from: SignalingAddress,
    pub to: SignalingAddress,
    /// The unique identifier for this Jingle session.
    pub sid: String,
    /// JID of the session initiator.
    pub initiator: String,
    pub description: Option<Box<dyn ContentDescription>>,
    pub attachments: Vec<Attachment>,
    /// Value from the `<reason>` tag, if it is present in the message.
    pub reason: SessionTerminateReason,
    /// CRD-specific error code, which gives more detail than `reason`.
    pub error_code: ErrorCode,
    /// Optional human-readable details about the error.
    pub error_details: String,
    /// Optional string that names the code location of the error.
    pub error_location: String,
    action: ActionType,
    payload: Payload<C>,
}

impl<C> JingleMessage<C> {
    /// `JingleMessage::GetActionName(action)`.
    pub fn get_action_name(action: ActionType) -> &'static str {
        value_to_name(&ACTION_TYPES, action)
    }

    /// `JingleMessage::ActionFromPayload(payload)`.
    pub fn action_from_payload(payload: &Payload<C>) -> ActionType {
        match payload {
            Payload::Unset => ActionType::UnknownAction,
            Payload::SessionInitiate(_) => ActionType::SessionInitiate,
            Payload::SessionAccept(_) => ActionType::SessionAccept,
            Payload::SessionInfo(_) => ActionType::SessionInfo,
            Payload::JingleTransportInfo(_) => ActionType::TransportInfo,
            Payload::SessionTerminate(_) => ActionType::SessionTerminate,
        }
    }

    /// `JingleMessage(to, payload, sid)`: the action follows the payload.
    pub fn new(to: SignalingAddress, payload: Payload<C>, sid: &str) -> Self {
        let mut message = Self {
            to,
            sid: sid.to_string(),
            ..Self::default()
        };
        message.set_payload(payload);
        message
    }

    /// `JingleMessage::action()`.
    pub fn action(&self) -> ActionType {
        self.action
    }

    /// `JingleMessage::payload()`.
    pub fn payload(&self) -> &Payload<C> {
        &self.payload
    }

    /// `JingleMessage::SetPayload(payload)`: also sets the action.
    pub fn set_payload(&mut self, payload: Payload<C>) {
        self.action = Self::action_from_payload(&payload);
        self.payload = payload;
    }

    /// `JingleMessage::ToSerializedXml()`, with the converter as an argument.
    pub fn to_serialized_xml(&self, converter: &dyn JingleMessageConverter<C>) -> String {
        converter.jingle_message_to_xml(self)
    }

    /// `JingleMessage::ToFtlIqStanza()`, with the converter as an argument.
    pub fn to_ftl_iq_stanza(&self, converter: &dyn JingleMessageConverter<C>) -> IqStanza {
        converter.jingle_message_to_proto(self)
    }
}

impl<C> Default for JingleMessage<C> {
    fn default() -> Self {
        Self {
            message_id: String::new(),
            from: SignalingAddress::default(),
            to: SignalingAddress::default(),
            sid: String::new(),
            initiator: String::new(),
            description: None,
            attachments: Vec::new(),
            reason: SessionTerminateReason::Unspecified,
            error_code: ErrorCode::UnknownError,
            error_details: String::new(),
            error_location: String::new(),
            action: ActionType::UnknownAction,
            payload: Payload::Unset,
        }
    }
}

impl<C: Clone> Clone for JingleMessage<C> {
    fn clone(&self) -> Self {
        Self {
            message_id: self.message_id.clone(),
            from: self.from.clone(),
            to: self.to.clone(),
            sid: self.sid.clone(),
            initiator: self.initiator.clone(),
            description: self.description.as_ref().map(|d| d.clone_description()),
            attachments: self.attachments.clone(),
            reason: self.reason,
            error_code: self.error_code,
            error_details: self.error_details.clone(),
            error_location: self.error_location.clone(),
            action: self.action,
            payload: self.payload.clone(),
        }
    }
}

/// The type of a reply: a success or an error.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReplyType {
    #[default]
    ReplyResult,
    ReplyError,
}

/// `JingleMessageReply::ErrorType`: the condition of an IQ-level error.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ErrorType {
    #[default]
    Unspecified,
    BadRequest,
    NotImplemented,
    InvalidSid,
    UnexpectedRequest,
    UnsupportedInfo,
}

/// `JingleMessageReply`: a response to a Jingle message, a success or an error.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JingleMessageReply {
    /// The role of this reply in the IQ request and response pattern.
    pub reply_type: ReplyType,
    /// The error, if `reply_type` is `ReplyError`.
    pub error_type: Option<ErrorType>,
    /// Optional descriptive text for the error.
    pub text: String,
    /// Unique identifier for the message, used to pair it with the request.
    pub message_id: String,
    pub from: SignalingAddress,
    pub to: SignalingAddress,
}

impl JingleMessageReply {
    /// `JingleMessageReply(ErrorType error)`: an error without text.
    pub fn with_error(error: ErrorType) -> Self {
        Self::with_error_and_text(error, "")
    }

    /// `JingleMessageReply(ErrorType error, const std::string& text)`.
    pub fn with_error_and_text(error: ErrorType, text: &str) -> Self {
        Self {
            reply_type: ReplyType::ReplyError,
            error_type: Some(error),
            text: text.to_string(),
            ..Self::default()
        }
    }

    /// `JingleMessageReply::ToSerializedXml()`, with the converter as an
    /// argument.
    pub fn to_serialized_xml<C>(&self, converter: &dyn JingleMessageConverter<C>) -> String {
        converter.jingle_message_reply_to_xml(self)
    }

    /// `JingleMessageReply::ToFtlIqStanza()`, with the converter as an
    /// argument.
    pub fn to_ftl_iq_stanza<C>(&self, converter: &dyn JingleMessageConverter<C>) -> IqStanza {
        converter.jingle_message_reply_to_proto(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type ActionType = super::ActionType;

    /// A content description that holds an authentication, for the copy tests.
    #[derive(Clone, Debug, Default)]
    struct TestDescription(JingleAuthentication);

    impl ContentDescription for TestDescription {
        fn clone_description(&self) -> Box<dyn ContentDescription> {
            Box::new(TestDescription(self.0.clone()))
        }

        fn authentication(&self) -> &JingleAuthentication {
            &self.0
        }
    }

    #[test]
    fn action_helpers() {
        assert_eq!(
            JingleMessage::<()>::get_action_name(ActionType::SessionInitiate),
            "session-initiate"
        );
        assert_eq!(
            JingleMessage::<()>::get_action_name(ActionType::SessionAccept),
            "session-accept"
        );
        assert_eq!(
            JingleMessage::<()>::get_action_name(ActionType::SessionTerminate),
            "session-terminate"
        );
        assert_eq!(
            JingleMessage::<()>::get_action_name(ActionType::SessionInfo),
            "session-info"
        );
        assert_eq!(
            JingleMessage::<()>::get_action_name(ActionType::TransportInfo),
            "transport-info"
        );
        assert_eq!(
            JingleMessage::<()>::action_from_payload(&Payload::Unset),
            ActionType::UnknownAction
        );
        assert_eq!(
            JingleMessage::<()>::action_from_payload(&Payload::SessionInitiate(
                SessionInitiate::default()
            )),
            ActionType::SessionInitiate
        );
        assert_eq!(
            JingleMessage::<()>::action_from_payload(&Payload::SessionAccept(
                SessionAccept::default()
            )),
            ActionType::SessionAccept
        );
        assert_eq!(
            JingleMessage::<()>::action_from_payload(&Payload::SessionInfo(SessionInfo::default())),
            ActionType::SessionInfo
        );
        assert_eq!(
            JingleMessage::<()>::action_from_payload(&Payload::JingleTransportInfo(
                JingleTransportInfo::default()
            )),
            ActionType::TransportInfo
        );
        assert_eq!(
            JingleMessage::<()>::action_from_payload(&Payload::SessionTerminate(
                SessionTerminate::default()
            )),
            ActionType::SessionTerminate
        );
    }

    #[test]
    fn copy_and_assign() {
        let mut message = JingleMessage::<()> {
            sid: "test_sid".to_string(),
            description: Some(Box::new(TestDescription(JingleAuthentication::default()))),
            ..Default::default()
        };

        let copy = message.clone();
        assert_eq!(copy.sid, "test_sid");
        let copy_description = copy
            .description
            .as_deref()
            .map(|d| d as *const dyn ContentDescription as *const ());
        let original_description = message
            .description
            .as_deref()
            .map(|d| d as *const dyn ContentDescription as *const ());
        assert!(copy_description.is_some());
        assert_ne!(copy_description, original_description);

        let mut assign = JingleMessage::<()>::default();
        assign.clone_from(&message);
        assert_eq!(assign.sid, "test_sid");
        let assign_description = assign
            .description
            .as_deref()
            .map(|d| d as *const dyn ContentDescription as *const ());
        assert!(assign_description.is_some());
        assert_ne!(assign_description, original_description);

        message.description = None;
        assign.clone_from(&message);
        assert!(assign.description.is_none());
    }

    #[test]
    fn is_empty() {
        let mut auth = JingleAuthentication::default();
        assert!(auth.is_empty());

        auth.supported_methods = vec![AuthenticationMethod::SharedSecretSpake2Curve25519];
        assert!(!auth.is_empty());
        auth.supported_methods.clear();

        auth.method = Some(AuthenticationMethod::SharedSecretSpake2Curve25519);
        assert!(!auth.is_empty());
        auth.method = None;

        auth.spake_message = vec![1];
        assert!(!auth.is_empty());
        auth.spake_message.clear();

        auth.verification_hash = vec![1];
        assert!(!auth.is_empty());
        auth.verification_hash.clear();

        auth.certificate = vec![1];
        assert!(!auth.is_empty());
        auth.certificate.clear();

        auth.pairing_info = Some(PairingInfo::default());
        assert!(!auth.is_empty());
        auth.pairing_info = None;

        auth.id = "test".to_string();
        assert!(!auth.is_empty());
        auth.id.clear();

        auth.session_authz_host_token = "test".to_string();
        assert!(!auth.is_empty());
        auth.session_authz_host_token.clear();

        auth.session_authz_session_token = "test".to_string();
        assert!(!auth.is_empty());
        auth.session_authz_session_token.clear();

        auth.pairing_error = "test".to_string();
        assert!(!auth.is_empty());
        auth.pairing_error.clear();

        auth.test_id = "test".to_string();
        assert!(!auth.is_empty());
        auth.test_id.clear();

        auth.test_key = vec![1];
        assert!(!auth.is_empty());
    }

    #[test]
    fn named_candidate_constructor() {
        let named = NamedCandidate::new("test_name", (), Some(5));
        assert_eq!(named.name, "test_name");
        assert_eq!(named.sdp_m_line_index, Some(5));
    }
}
