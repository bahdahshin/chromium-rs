// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/jingle_message_struct_converter.h` and `.cc`.
//!
//! The C++ `webrtc::Candidate` is the type parameter `C`. Its two calls of
//! the converter, `ToCandidateAttribute()` and `ParseCandidateString()`, are
//! the trait [`CandidateCodec`], which the caller supplies.
//!
//! The Rust structs of `remoting-protocol-s3` keep the signature of a session
//! description, and the SPAKE message and verification hash of the
//! authentication, as `String`. The C++ keeps them as bytes (`std::vector<uint8_t>`),
//! and binary data cannot go into a `String` without changing it. So the
//! functions that carry these fields are not ported here: see `lib.rs`.

use std::collections::BTreeMap;

use components_sync_s6::signaling::jingle_data_structures::{
    Attachment, ErrorType, HostAttributesAttachment, HostConfigAttachment, JingleMessageReply,
    NamedCandidate as JingleNamedCandidate, ReplyType, SessionTerminate, SessionTerminateReason,
};
use remoting_protocol_s3::messaging_service::{
    AttachmentStruct, ErrorStanzaCondition, ErrorStanzaStruct, HostAttributesAttachmentStruct,
    HostConfigAttachmentStruct, IceCandidateStruct, IqPayload, IqStanzaStruct, JabberIdStruct,
    JingleReplyStruct, SdpType, SessionTerminateReason as ProtoSessionTerminateReason,
    SessionTerminateStruct,
};
use remoting_signaling_4::signaling_address::SignalingAddress;

/// The calls on `webrtc::Candidate` that the converter makes.
pub trait CandidateCodec<C> {
    /// `candidate.ToCandidateAttribute(true)`.
    fn to_candidate_attribute(&self, candidate: &C) -> String;

    /// `webrtc::Candidate::ParseCandidateString(text)`. Returns `None` if the
    /// text is not a candidate.
    fn parse_candidate_string(&self, text: &str) -> Option<C>;
}

/// `SignalingAddressToJabberIdStruct()`.
pub fn signaling_address_to_jabber_id_struct(address: &SignalingAddress) -> JabberIdStruct {
    let mut jabber_id = JabberIdStruct::default();
    if address.is_empty() {
        return jabber_id;
    }

    // The resource is what follows the first '/', and the domain is what
    // follows the first '@' of the rest, as `base::SplitStringOnce` does.
    let email_part = match address.id().split_once('/') {
        Some((email_part, resource_part)) => {
            jabber_id.resource_part = resource_part.to_string();
            email_part
        }
        None => address.id(),
    };

    match email_part.split_once('@') {
        Some((local_part, domain_part)) => {
            jabber_id.local_part = local_part.to_string();
            jabber_id.domain_part = domain_part.to_string();
        }
        None => jabber_id.local_part = email_part.to_string(),
    }

    jabber_id
}

/// `JabberIdStructToSignalingAddress()`.
pub fn jabber_id_struct_to_signaling_address(jabber_id: &JabberIdStruct) -> SignalingAddress {
    if jabber_id.local_part.is_empty() {
        return SignalingAddress::default();
    }

    let mut id = jabber_id.local_part.clone();
    if !jabber_id.domain_part.is_empty() {
        id.push('@');
        id.push_str(&jabber_id.domain_part);
    }
    if !jabber_id.resource_part.is_empty() {
        id.push('/');
        id.push_str(&jabber_id.resource_part);
    }
    SignalingAddress::from_id(&id)
}

/// `ToSdpTypeStruct()`.
pub fn to_sdp_type_struct(
    sdp_type: components_sync_s6::signaling::jingle_data_structures::SessionDescriptionType,
) -> SdpType {
    use components_sync_s6::signaling::jingle_data_structures::SessionDescriptionType as Type;
    match sdp_type {
        Type::Unspecified => SdpType::Unspecified,
        Type::Offer => SdpType::Offer,
        Type::Answer => SdpType::Answer,
    }
}

/// `FromSdpTypeStruct()`.
pub fn from_sdp_type_struct(
    sdp_type: SdpType,
) -> components_sync_s6::signaling::jingle_data_structures::SessionDescriptionType {
    use components_sync_s6::signaling::jingle_data_structures::SessionDescriptionType as Type;
    match sdp_type {
        SdpType::Unspecified => Type::Unspecified,
        SdpType::Offer => Type::Offer,
        SdpType::Answer => Type::Answer,
    }
}

/// `ToTerminateReasonStruct()`.
pub fn to_terminate_reason_struct(reason: SessionTerminateReason) -> ProtoSessionTerminateReason {
    match reason {
        SessionTerminateReason::Unspecified => ProtoSessionTerminateReason::Unspecified,
        SessionTerminateReason::Success => ProtoSessionTerminateReason::Success,
        SessionTerminateReason::Decline => ProtoSessionTerminateReason::Decline,
        SessionTerminateReason::Cancel => ProtoSessionTerminateReason::Cancel,
        SessionTerminateReason::Expired => ProtoSessionTerminateReason::Expired,
        SessionTerminateReason::GeneralError => ProtoSessionTerminateReason::GeneralError,
        SessionTerminateReason::FailedApplication => ProtoSessionTerminateReason::FailedApplication,
        SessionTerminateReason::IncompatibleParameters => {
            ProtoSessionTerminateReason::IncompatibleParameters
        }
        SessionTerminateReason::UnknownReason => ProtoSessionTerminateReason::UnknownReason,
    }
}

/// `FromTerminateReasonStruct()`.
pub fn from_terminate_reason_struct(reason: ProtoSessionTerminateReason) -> SessionTerminateReason {
    match reason {
        ProtoSessionTerminateReason::Unspecified => SessionTerminateReason::Unspecified,
        ProtoSessionTerminateReason::Success => SessionTerminateReason::Success,
        ProtoSessionTerminateReason::Decline => SessionTerminateReason::Decline,
        ProtoSessionTerminateReason::Cancel => SessionTerminateReason::Cancel,
        ProtoSessionTerminateReason::Expired => SessionTerminateReason::Expired,
        ProtoSessionTerminateReason::GeneralError => SessionTerminateReason::GeneralError,
        ProtoSessionTerminateReason::FailedApplication => SessionTerminateReason::FailedApplication,
        ProtoSessionTerminateReason::IncompatibleParameters => {
            SessionTerminateReason::IncompatibleParameters
        }
        ProtoSessionTerminateReason::UnknownReason => SessionTerminateReason::UnknownReason,
    }
}

/// `ToErrorConditionStruct()`.
pub fn to_error_condition_struct(error_type: ErrorType) -> ErrorStanzaCondition {
    match error_type {
        ErrorType::BadRequest => ErrorStanzaCondition::BadRequest,
        ErrorType::NotImplemented => ErrorStanzaCondition::NotImplemented,
        ErrorType::InvalidSid => ErrorStanzaCondition::InvalidSid,
        ErrorType::UnexpectedRequest => ErrorStanzaCondition::UnexpectedRequest,
        ErrorType::UnsupportedInfo => ErrorStanzaCondition::UnsupportedInfo,
        ErrorType::Unspecified => ErrorStanzaCondition::Unspecified,
    }
}

/// `FromErrorConditionStruct()`.
pub fn from_error_condition_struct(condition: ErrorStanzaCondition) -> ErrorType {
    match condition {
        ErrorStanzaCondition::BadRequest => ErrorType::BadRequest,
        ErrorStanzaCondition::NotImplemented => ErrorType::NotImplemented,
        ErrorStanzaCondition::InvalidSid => ErrorType::InvalidSid,
        ErrorStanzaCondition::UnexpectedRequest => ErrorType::UnexpectedRequest,
        ErrorStanzaCondition::UnsupportedInfo => ErrorType::UnsupportedInfo,
        ErrorStanzaCondition::Unspecified => ErrorType::Unspecified,
    }
}

/// `IceCandidateToStruct()`. An index that is not set is sent as -1.
pub fn ice_candidate_to_struct<C>(
    candidate: &JingleNamedCandidate<C>,
    codec: &dyn CandidateCodec<C>,
) -> IceCandidateStruct {
    IceCandidateStruct {
        candidate: codec.to_candidate_attribute(&candidate.candidate),
        sdp_mid: candidate.name.clone(),
        sdp_m_line_index: candidate.sdp_m_line_index.unwrap_or(-1),
    }
}

/// `IceCandidateFromStruct()`. If the text is not a candidate, the C++ logs a
/// warning and keeps a default `webrtc::Candidate`, which is `C::default()`
/// here.
pub fn ice_candidate_from_struct<C: Default>(
    struct_val: &IceCandidateStruct,
    codec: &dyn CandidateCodec<C>,
) -> JingleNamedCandidate<C> {
    let sdp_m_line_index = if struct_val.sdp_m_line_index >= 0 {
        Some(struct_val.sdp_m_line_index)
    } else {
        None
    };
    // LOG(WARNING) << "Failed to parse candidate string" when it fails.
    let candidate = codec
        .parse_candidate_string(&struct_val.candidate)
        .unwrap_or_default();
    JingleNamedCandidate {
        name: struct_val.sdp_mid.clone(),
        candidate,
        sdp_m_line_index,
    }
}

/// `HostAttributesToStruct()`.
pub fn host_attributes_to_struct(
    attributes: &HostAttributesAttachment,
) -> HostAttributesAttachmentStruct {
    HostAttributesAttachmentStruct {
        attribute: attributes.attribute.clone(),
    }
}

/// `HostAttributesFromStruct()`.
pub fn host_attributes_from_struct(
    struct_val: &HostAttributesAttachmentStruct,
) -> HostAttributesAttachment {
    HostAttributesAttachment {
        attribute: struct_val.attribute.clone(),
    }
}

/// `HostConfigToStruct()`.
pub fn host_config_to_struct(config: &HostConfigAttachment) -> HostConfigAttachmentStruct {
    HostConfigAttachmentStruct {
        settings: config.settings.clone(),
    }
}

/// `HostConfigFromStruct()`.
pub fn host_config_from_struct(struct_val: &HostConfigAttachmentStruct) -> HostConfigAttachment {
    let settings: BTreeMap<String, String> = struct_val.settings.clone();
    HostConfigAttachment { settings }
}

/// `AttachmentToStruct()`.
pub fn attachment_to_struct(attachment: &Attachment) -> AttachmentStruct {
    AttachmentStruct {
        host_attributes: attachment
            .host_attributes
            .as_ref()
            .map(host_attributes_to_struct),
        host_config: attachment.host_config.as_ref().map(host_config_to_struct),
    }
}

/// `AttachmentFromStruct()`.
pub fn attachment_from_struct(struct_val: &AttachmentStruct) -> Attachment {
    Attachment {
        host_attributes: struct_val
            .host_attributes
            .as_ref()
            .map(host_attributes_from_struct),
        host_config: struct_val.host_config.as_ref().map(host_config_from_struct),
    }
}

/// `SessionTerminateToStruct()`.
pub fn session_terminate_to_struct(terminate: &SessionTerminate) -> SessionTerminateStruct {
    SessionTerminateStruct {
        reason: to_terminate_reason_struct(terminate.reason),
        error_code: terminate.error_code.clone(),
        error_details: terminate.error_details.clone(),
        error_location: terminate.error_location.clone(),
    }
}

/// `SessionTerminateFromStruct()`.
pub fn session_terminate_from_struct(struct_val: &SessionTerminateStruct) -> SessionTerminate {
    SessionTerminate {
        reason: from_terminate_reason_struct(struct_val.reason),
        error_code: struct_val.error_code.clone(),
        error_details: struct_val.error_details.clone(),
        error_location: struct_val.error_location.clone(),
    }
}

/// `JingleMessageReplyToStruct()`.
pub fn jingle_message_reply_to_struct(reply: &JingleMessageReply) -> IqStanzaStruct {
    let mut stanza = IqStanzaStruct {
        id: reply.message_id.clone(),
        sender: signaling_address_to_jabber_id_struct(&reply.from),
        receiver: signaling_address_to_jabber_id_struct(&reply.to),
        ..IqStanzaStruct::default()
    };

    if reply.reply_type == ReplyType::ReplyResult {
        stanza.payload = IqPayload::JingleReply(JingleReplyStruct);
    } else {
        let mut error_struct = ErrorStanzaStruct::default();
        if let Some(error_type) = reply.error_type {
            error_struct.condition = to_error_condition_struct(error_type);
        }
        error_struct.text = reply.text.clone();
        stanza.payload = IqPayload::Error(error_struct);
    }

    stanza
}

/// `JingleMessageReplyFromStruct()`. Returns false if the payload is neither a
/// result nor an error.
pub fn jingle_message_reply_from_struct(
    stanza: &IqStanzaStruct,
    reply: &mut JingleMessageReply,
) -> bool {
    match &stanza.payload {
        IqPayload::JingleReply(_) => {
            reply.reply_type = ReplyType::ReplyResult;
        }
        IqPayload::Error(error_struct) => {
            reply.reply_type = ReplyType::ReplyError;
            reply.error_type = Some(from_error_condition_struct(error_struct.condition));
            reply.text = error_struct.text.clone();
        }
        _ => return false,
    }

    // Top-level overrides from the stanza.
    if !stanza.id.is_empty() {
        reply.message_id = stanza.id.clone();
    }
    if !stanza.sender.local_part.is_empty() {
        reply.from = jabber_id_struct_to_signaling_address(&stanza.sender);
    }
    if !stanza.receiver.local_part.is_empty() {
        reply.to = jabber_id_struct_to_signaling_address(&stanza.receiver);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default, Clone, Debug, PartialEq)]
    struct FakeCandidate {
        text: String,
    }

    /// Accepts any text that starts with "candidate:".
    struct FakeCodec;

    impl CandidateCodec<FakeCandidate> for FakeCodec {
        fn to_candidate_attribute(&self, candidate: &FakeCandidate) -> String {
            candidate.text.clone()
        }

        fn parse_candidate_string(&self, text: &str) -> Option<FakeCandidate> {
            text.starts_with("candidate:").then(|| FakeCandidate {
                text: text.to_string(),
            })
        }
    }

    const FROM_JID: &str = "from@domain.com/resource";
    const TO_JID: &str = "to@domain.com/resource";

    #[test]
    fn jid_conversion_with_resource_and_domain() {
        let jid = signaling_address_to_jabber_id_struct(&SignalingAddress::from_id(
            "user@domain.com/resource",
        ));
        assert_eq!(jid.local_part, "user");
        assert_eq!(jid.domain_part, "domain.com");
        assert_eq!(jid.resource_part, "resource");
    }

    #[test]
    fn jid_conversion_without_resource() {
        let jid =
            signaling_address_to_jabber_id_struct(&SignalingAddress::from_id("user@domain.com"));
        assert_eq!(jid.local_part, "user");
        assert_eq!(jid.domain_part, "domain.com");
        assert_eq!(jid.resource_part, "");
    }

    #[test]
    fn jid_conversion_local_part_only() {
        let jid = signaling_address_to_jabber_id_struct(&SignalingAddress::from_id("user"));
        assert_eq!(jid.local_part, "user");
        assert_eq!(jid.domain_part, "");
        assert_eq!(jid.resource_part, "");
    }

    #[test]
    fn jid_conversion_resource_without_domain() {
        let jid =
            signaling_address_to_jabber_id_struct(&SignalingAddress::from_id("user/resource"));
        assert_eq!(jid.local_part, "user");
        assert_eq!(jid.domain_part, "");
        assert_eq!(jid.resource_part, "resource");
    }

    #[test]
    fn jid_struct_to_address_round_trips() {
        for id in [
            "user@domain.com/resource",
            "user@domain.com",
            "user",
            "user/resource",
        ] {
            let jid = signaling_address_to_jabber_id_struct(&SignalingAddress::from_id(id));
            assert_eq!(jabber_id_struct_to_signaling_address(&jid).id(), id);
        }
    }

    /// `JidConversionTest.JabberIdStructToSignalingAddress`: the parts of the
    /// struct give the address.
    #[test]
    fn jid_struct_parts_give_the_address() {
        let cases = [
            ("user", "domain.com", "resource", "user@domain.com/resource"),
            ("user", "domain.com", "", "user@domain.com"),
            ("user", "", "", "user"),
            ("user", "", "resource", "user/resource"),
        ];
        for (local_part, domain_part, resource_part, id) in cases {
            let jid = JabberIdStruct {
                local_part: local_part.to_string(),
                domain_part: domain_part.to_string(),
                resource_part: resource_part.to_string(),
            };
            assert_eq!(jabber_id_struct_to_signaling_address(&jid).id(), id);
        }
    }

    #[test]
    fn empty_address_gives_empty_jid() {
        let jid = signaling_address_to_jabber_id_struct(&SignalingAddress::default());
        assert!(jid.local_part.is_empty());
        assert!(jid.domain_part.is_empty());
        assert!(jid.resource_part.is_empty());
    }

    #[test]
    fn empty_jid_gives_empty_address() {
        let addr = jabber_id_struct_to_signaling_address(&JabberIdStruct::default());
        assert!(addr.id().is_empty());
    }

    #[test]
    fn reply_result_conversion() {
        let reply = JingleMessageReply {
            message_id: "reply_id".to_string(),
            from: SignalingAddress::from_id(FROM_JID),
            to: SignalingAddress::from_id(TO_JID),
            reply_type: ReplyType::ReplyResult,
            ..JingleMessageReply::default()
        };

        let stanza = jingle_message_reply_to_struct(&reply);
        assert_eq!(stanza.id, "reply_id");
        assert_eq!(stanza.sender.local_part, "from");
        assert_eq!(stanza.receiver.local_part, "to");

        let mut reply2 = JingleMessageReply::default();
        assert!(jingle_message_reply_from_struct(&stanza, &mut reply2));
        assert_eq!(reply2.message_id, "reply_id");
        assert_eq!(reply2.from.id(), FROM_JID);
        assert_eq!(reply2.to.id(), TO_JID);
        assert_eq!(reply2.reply_type, ReplyType::ReplyResult);
    }

    #[test]
    fn reply_error_conversion() {
        let reply = JingleMessageReply {
            from: SignalingAddress::from_id(FROM_JID),
            to: SignalingAddress::from_id(TO_JID),
            message_id: "reply_id".to_string(),
            reply_type: ReplyType::ReplyError,
            error_type: Some(ErrorType::BadRequest),
            text: "Bad Request Details".to_string(),
        };

        let stanza = jingle_message_reply_to_struct(&reply);
        let IqPayload::Error(error_struct) = &stanza.payload else {
            panic!("expected an error payload");
        };
        assert_eq!(error_struct.condition, ErrorStanzaCondition::BadRequest);
        assert_eq!(error_struct.text, "Bad Request Details");

        let mut reply2 = JingleMessageReply::default();
        assert!(jingle_message_reply_from_struct(&stanza, &mut reply2));
        assert_eq!(reply2.reply_type, ReplyType::ReplyError);
        assert_eq!(reply2.error_type, Some(ErrorType::BadRequest));
        assert_eq!(reply2.text, "Bad Request Details");
    }

    #[test]
    fn reply_from_stanza_without_payload_fails() {
        let stanza = IqStanzaStruct::default();
        let mut reply = JingleMessageReply::default();
        assert!(!jingle_message_reply_from_struct(&stanza, &mut reply));
    }

    #[test]
    fn terminate_reason_round_trips_each_value() {
        for reason in [
            SessionTerminateReason::Unspecified,
            SessionTerminateReason::Success,
            SessionTerminateReason::Decline,
            SessionTerminateReason::Cancel,
            SessionTerminateReason::Expired,
            SessionTerminateReason::GeneralError,
            SessionTerminateReason::FailedApplication,
            SessionTerminateReason::IncompatibleParameters,
            SessionTerminateReason::UnknownReason,
        ] {
            assert_eq!(
                from_terminate_reason_struct(to_terminate_reason_struct(reason)),
                reason
            );
        }
    }

    #[test]
    fn error_condition_round_trips_each_value() {
        for error_type in [
            ErrorType::BadRequest,
            ErrorType::NotImplemented,
            ErrorType::InvalidSid,
            ErrorType::UnexpectedRequest,
            ErrorType::UnsupportedInfo,
            ErrorType::Unspecified,
        ] {
            assert_eq!(
                from_error_condition_struct(to_error_condition_struct(error_type)),
                error_type
            );
        }
    }

    #[test]
    fn host_attributes_attachment_round_trips() {
        let attachment = Attachment {
            host_attributes: Some(HostAttributesAttachment {
                attribute: vec!["attr1".to_string(), "attr2".to_string()],
            }),
            host_config: None,
        };
        let struct_val = attachment_to_struct(&attachment);
        let host_attributes = struct_val.host_attributes.as_ref();
        assert_eq!(
            host_attributes.map(|a| a.attribute.clone()),
            Some(vec!["attr1".to_string(), "attr2".to_string()])
        );
        assert!(struct_val.host_config.is_none());
        assert_eq!(attachment_from_struct(&struct_val), attachment);
    }

    #[test]
    fn ice_candidate_index_minus_one_means_unset() {
        let codec = FakeCodec;
        let named = JingleNamedCandidate {
            name: "audio".to_string(),
            candidate: FakeCandidate {
                text: "candidate:1 1 udp".to_string(),
            },
            sdp_m_line_index: None,
        };
        let struct_val = ice_candidate_to_struct(&named, &codec);
        assert_eq!(struct_val.sdp_m_line_index, -1);
        assert_eq!(struct_val.sdp_mid, "audio");
        let back = ice_candidate_from_struct(&struct_val, &codec);
        assert_eq!(back.sdp_m_line_index, None);
        assert_eq!(back.candidate, named.candidate);
    }

    #[test]
    fn ice_candidate_that_does_not_parse_keeps_default_candidate() {
        let codec = FakeCodec;
        let struct_val = IceCandidateStruct {
            candidate: "not a candidate".to_string(),
            sdp_mid: "video".to_string(),
            sdp_m_line_index: 3,
        };
        let named = ice_candidate_from_struct(&struct_val, &codec);
        assert_eq!(named.name, "video");
        assert_eq!(named.sdp_m_line_index, Some(3));
        assert_eq!(named.candidate, FakeCandidate::default());
    }
}
