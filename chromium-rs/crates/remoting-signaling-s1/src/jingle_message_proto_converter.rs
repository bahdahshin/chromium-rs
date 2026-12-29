// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/jingle_message_proto_converter.h` and `.cc`.
//!
//! The C++ `webrtc::IceCandidate` is used through [`WebrtcCandidateCodec`],
//! which the caller supplies. The C++ functions take no codec argument, so the
//! Rust functions take one as the first argument.

use chromium_base::strings::{base64_decode, base64_encode, trim_ascii_whitespace};
use chromium_proto::remoting::proto::ftl::v1::webrtc;
use chromium_proto::remoting::proto::ftl::v1::xmpp as ftl;
use components_sync_s6::signaling::jingle_data_structures::{
    Attachment, ErrorType, HostAttributesAttachment, HostConfigAttachment, JingleAuthentication,
    JingleMessage, JingleMessageReply, JingleTransportInfo, NamedCandidate, PairingInfo, Payload,
    ReplyType, SessionAccept, SessionDescription, SessionDescriptionType, SessionInfo,
    SessionInitiate, SessionTerminate, SessionTerminateReason,
};
use components_sync_s6::signaling::jingle_message_xml_converter::{
    ChromotingContentDescription, WebrtcCandidateCodec,
};
use remoting_base_s1::authentication_method::AuthenticationMethod;
use remoting_base_s1::errors::{error_code_to_string, parse_error_code, ErrorCode};
use remoting_signaling_4::signaling_address::SignalingAddress;
use remoting_signaling_4::signaling_id_util::FTL_RESOURCE_PREFIX;

type IqStanza = ftl::IqStanza;

fn auth_method_to_proto(method: AuthenticationMethod) -> ftl::AuthenticationMethod {
    match method {
        AuthenticationMethod::Invalid => {
            ftl::AuthenticationMethod::AUTHENTICATION_METHOD_UNSPECIFIED
        }
        AuthenticationMethod::SharedSecretSpake2Curve25519 => {
            ftl::AuthenticationMethod::AUTHENTICATION_METHOD_SPAKE2_CURVE25519
        }
        AuthenticationMethod::PairedSpake2Curve25519 => {
            ftl::AuthenticationMethod::AUTHENTICATION_METHOD_PAIRED_SPAKE2_CURVE25519
        }
        AuthenticationMethod::CloudSessionAuthzSpake2Curve25519 => {
            ftl::AuthenticationMethod::AUTHENTICATION_METHOD_CLOUD_SESSION_AUTHZ_SPAKE2_CURVE25519
        }
        AuthenticationMethod::CorpSessionAuthzSpake2Curve25519 => {
            ftl::AuthenticationMethod::AUTHENTICATION_METHOD_CORP_SESSION_AUTHZ_SPAKE2_CURVE25519
        }
    }
}

fn proto_to_auth_method(method: ftl::AuthenticationMethod) -> AuthenticationMethod {
    match method {
        ftl::AuthenticationMethod::AUTHENTICATION_METHOD_UNSPECIFIED => {
            AuthenticationMethod::Invalid
        }
        ftl::AuthenticationMethod::AUTHENTICATION_METHOD_SPAKE2_CURVE25519 => {
            AuthenticationMethod::SharedSecretSpake2Curve25519
        }
        ftl::AuthenticationMethod::AUTHENTICATION_METHOD_PAIRED_SPAKE2_CURVE25519 => {
            AuthenticationMethod::PairedSpake2Curve25519
        }
        ftl::AuthenticationMethod::AUTHENTICATION_METHOD_CLOUD_SESSION_AUTHZ_SPAKE2_CURVE25519 => {
            AuthenticationMethod::CloudSessionAuthzSpake2Curve25519
        }
        ftl::AuthenticationMethod::AUTHENTICATION_METHOD_CORP_SESSION_AUTHZ_SPAKE2_CURVE25519 => {
            AuthenticationMethod::CorpSessionAuthzSpake2Curve25519
        }
        _ => AuthenticationMethod::Invalid,
    }
}

fn jingle_authentication_to_proto(auth: &JingleAuthentication, proto: &mut ftl::Authentication) {
    for method in &auth.supported_methods {
        proto.supported_methods.push(auth_method_to_proto(*method));
    }
    if let Some(method) = auth.method {
        proto.method = Some(auth_method_to_proto(method));
    }
    if !auth.spake_message.is_empty() {
        proto.spake_message = Some(auth.spake_message.clone());
    }
    if !auth.verification_hash.is_empty() {
        proto.verification_hash = Some(auth.verification_hash.clone());
    }
    if !auth.certificate.is_empty() {
        proto.certificate = Some(auth.certificate.clone());
    }
    if !auth.session_authz_host_token.is_empty() {
        proto.session_authz_host_token =
            Some(match base64_decode(&auth.session_authz_host_token) {
                Some(decoded) => decoded,
                None => auth.session_authz_host_token.as_bytes().to_vec(),
            });
    }
    if !auth.session_authz_session_token.is_empty() {
        proto.session_authz_session_token =
            Some(match base64_decode(&auth.session_authz_session_token) {
                Some(decoded) => decoded,
                None => auth.session_authz_session_token.as_bytes().to_vec(),
            });
    }
    if let Some(pairing_info) = &auth.pairing_info {
        proto.pairing_info = Some(ftl::PairingInfo {
            client_id: Some(pairing_info.client_id.clone()),
            unknown_fields: Vec::new(),
        });
    }
    if !auth.pairing_error.is_empty() {
        proto.pairing_failed = Some(ftl::PairingFailed {
            error: Some(auth.pairing_error.clone()),
            unknown_fields: Vec::new(),
        });
    }
}

/// Re-encodes a session token that the proto holds as raw bytes. A value that
/// is already valid base64 text is kept as it is, which matches clients that
/// send the text form. Other bytes are base64-encoded.
fn session_token_from_proto(raw: &[u8]) -> String {
    let already_base64 = std::str::from_utf8(raw)
        .ok()
        .is_some_and(|text| base64_decode(text).is_some());
    if already_base64 {
        // Valid base64 is ASCII, so this conversion cannot lose data.
        String::from_utf8_lossy(raw).into_owned()
    } else {
        base64_encode(raw)
    }
}

fn jingle_authentication_from_proto(proto: &ftl::Authentication, auth: &mut JingleAuthentication) {
    for method in &proto.supported_methods {
        auth.supported_methods.push(proto_to_auth_method(*method));
    }
    if let Some(method) = proto.method {
        auth.method = Some(proto_to_auth_method(method));
    }
    if let Some(spake) = &proto.spake_message {
        auth.spake_message = spake.clone();
    }
    if let Some(hash) = &proto.verification_hash {
        auth.verification_hash = hash.clone();
    }
    if let Some(certificate) = &proto.certificate {
        auth.certificate = certificate.clone();
    }
    if let Some(client_id) = proto
        .pairing_info
        .as_ref()
        .and_then(|info| info.client_id.as_ref())
    {
        auth.pairing_info = Some(PairingInfo {
            client_id: client_id.clone(),
        });
    }
    if let Some(failed) = &proto.pairing_failed {
        let error = failed.error.as_deref().unwrap_or("");
        auth.pairing_error = if error.is_empty() {
            JingleAuthentication::DEFAULT_PAIRING_ERROR.to_string()
        } else {
            error.to_string()
        };
    }
    if let Some(host_token) = &proto.session_authz_host_token {
        // Hosts that send raw bytes and hosts that send base64 text are both
        // accepted. Raw bytes are re-encoded to base64 text.
        auth.session_authz_host_token = session_token_from_proto(host_token);
    }
    if let Some(session_token) = &proto.session_authz_session_token {
        auth.session_authz_session_token = session_token_from_proto(session_token);
    }
}

fn sdp_type_to_proto(sdp_type: SessionDescriptionType) -> webrtc::SessionDescription_SdpType {
    match sdp_type {
        SessionDescriptionType::Unspecified => {
            webrtc::SessionDescription_SdpType::SDP_TYPE_UNSPECIFIED
        }
        SessionDescriptionType::Offer => webrtc::SessionDescription_SdpType::OFFER,
        SessionDescriptionType::Answer => webrtc::SessionDescription_SdpType::ANSWER,
    }
}

fn proto_to_sdp_type(sdp_type: webrtc::SessionDescription_SdpType) -> SessionDescriptionType {
    match sdp_type {
        webrtc::SessionDescription_SdpType::SDP_TYPE_UNSPECIFIED => {
            SessionDescriptionType::Unspecified
        }
        webrtc::SessionDescription_SdpType::OFFER => SessionDescriptionType::Offer,
        webrtc::SessionDescription_SdpType::ANSWER => SessionDescriptionType::Answer,
        _ => SessionDescriptionType::Unspecified,
    }
}

fn jingle_transport_info_to_proto<C>(
    codec: &dyn WebrtcCandidateCodec<C>,
    transport: &JingleTransportInfo<C>,
    proto: &mut ftl::TransportInfo,
) {
    if let Some(sdp) = &transport.session_description {
        proto.session_description = Some(webrtc::SessionDescription {
            r#type: Some(sdp_type_to_proto(sdp.r#type)),
            sdp: Some(sdp.sdp.clone()),
            signature: if sdp.signature.is_empty() {
                None
            } else {
                Some(sdp.signature.clone())
            },
            unknown_fields: Vec::new(),
        });
    }

    for candidate in &transport.candidates {
        let Some(line_index) = candidate.sdp_m_line_index else {
            // The C++ logs "Ignoring candidate without sdp_m_line_index" here.
            continue;
        };
        let candidate_str =
            codec.candidate_to_string(&candidate.name, line_index, &candidate.candidate);
        proto.candidates.push(webrtc::IceCandidate {
            candidate: Some(candidate_str),
            sdp_mid: Some(candidate.name.clone()),
            sdp_m_line_index: Some(line_index),
            unknown_fields: Vec::new(),
        });
    }
}

fn jingle_transport_info_from_proto<C>(
    codec: &dyn WebrtcCandidateCodec<C>,
    proto: &ftl::TransportInfo,
    transport: &mut JingleTransportInfo<C>,
) -> bool {
    if let Some(proto_sdp) = &proto.session_description {
        transport.session_description = Some(SessionDescription {
            r#type: proto_sdp
                .r#type
                .map_or(SessionDescriptionType::Unspecified, proto_to_sdp_type),
            sdp: proto_sdp.sdp.clone().unwrap_or_default(),
            signature: proto_sdp.signature.clone().unwrap_or_default(),
        });
    }

    for proto_candidate in &proto.candidates {
        let (Some(line_index), Some(name), Some(text)) = (
            proto_candidate.sdp_m_line_index,
            proto_candidate.sdp_mid.as_deref(),
            proto_candidate.candidate.as_deref(),
        ) else {
            // The C++ logs "Incomplete candidate in proto, skipping" here.
            continue;
        };
        // The C++ logs the parse error and skips the candidate.
        let Some(candidate) = codec.create_candidate(name, line_index, text) else {
            continue;
        };
        transport.candidates.push(NamedCandidate {
            name: name.to_string(),
            candidate,
            sdp_m_line_index: Some(line_index),
        });
    }
    true
}

fn signaling_address_to_jabber_id(address: &SignalingAddress, jabber_id: &mut ftl::JabberId) {
    if address.is_empty() {
        return;
    }

    if let Some((username, registration_id)) = address.get_ftl_info() {
        match username.split_once('@') {
            Some((local, domain)) => {
                jabber_id.local_part = Some(local.to_string());
                jabber_id.domain_part = Some(domain.to_string());
            }
            None => jabber_id.local_part = Some(username.clone()),
        }
        jabber_id.resource_part = Some(registration_id);
    } else {
        match address.id().split_once('@') {
            Some((local, domain)) => {
                jabber_id.local_part = Some(local.to_string());
                jabber_id.domain_part = Some(domain.to_string());
            }
            None => jabber_id.local_part = Some(address.id().to_string()),
        }
    }
}

fn jabber_id_to_signaling_address(jabber_id: &ftl::JabberId) -> SignalingAddress {
    let local_part = jabber_id.local_part();
    if local_part.is_empty() {
        return SignalingAddress::default();
    }

    let mut username = local_part.to_string();
    let domain_part = jabber_id.domain_part();
    if !domain_part.is_empty() && !username.contains('@') {
        username.push('@');
        username.push_str(domain_part);
    }

    let resource_part = jabber_id.resource_part();
    if !resource_part.is_empty() {
        let registration_id = resource_part
            .strip_prefix(FTL_RESOURCE_PREFIX)
            .unwrap_or(resource_part);
        return SignalingAddress::create_ftl_signaling_address(&username, registration_id);
    }

    SignalingAddress::from_id(&username)
}

fn jingle_terminate_reason_to_proto(
    reason: SessionTerminateReason,
) -> ftl::SessionTerminate_Reason {
    match reason {
        SessionTerminateReason::Unspecified => ftl::SessionTerminate_Reason::REASON_UNSPECIFIED,
        SessionTerminateReason::Success => ftl::SessionTerminate_Reason::SUCCESS,
        SessionTerminateReason::Decline => ftl::SessionTerminate_Reason::DECLINE,
        SessionTerminateReason::Cancel => ftl::SessionTerminate_Reason::CANCEL,
        SessionTerminateReason::Expired => ftl::SessionTerminate_Reason::EXPIRED,
        SessionTerminateReason::GeneralError => ftl::SessionTerminate_Reason::GENERAL_ERROR,
        SessionTerminateReason::FailedApplication => {
            ftl::SessionTerminate_Reason::FAILED_APPLICATION
        }
        SessionTerminateReason::IncompatibleParameters => {
            ftl::SessionTerminate_Reason::INCOMPATIBLE_PARAMETERS
        }
        SessionTerminateReason::UnknownReason => ftl::SessionTerminate_Reason::UNKNOWN_REASON,
    }
}

fn proto_terminate_reason_to_jingle(
    reason: ftl::SessionTerminate_Reason,
) -> SessionTerminateReason {
    match reason {
        ftl::SessionTerminate_Reason::REASON_UNSPECIFIED => SessionTerminateReason::Unspecified,
        ftl::SessionTerminate_Reason::SUCCESS => SessionTerminateReason::Success,
        ftl::SessionTerminate_Reason::DECLINE => SessionTerminateReason::Decline,
        ftl::SessionTerminate_Reason::CANCEL => SessionTerminateReason::Cancel,
        ftl::SessionTerminate_Reason::EXPIRED => SessionTerminateReason::Expired,
        ftl::SessionTerminate_Reason::GENERAL_ERROR => SessionTerminateReason::GeneralError,
        ftl::SessionTerminate_Reason::FAILED_APPLICATION => {
            SessionTerminateReason::FailedApplication
        }
        ftl::SessionTerminate_Reason::INCOMPATIBLE_PARAMETERS => {
            SessionTerminateReason::IncompatibleParameters
        }
        ftl::SessionTerminate_Reason::UNKNOWN_REASON => SessionTerminateReason::UnknownReason,
        _ => SessionTerminateReason::UnknownReason,
    }
}

/// `JingleMessageToProto`: the IQ stanza of a Jingle message.
///
/// # Panics
///
/// Panics when the payload is unset (`NOTREACHED`).
pub fn jingle_message_to_proto<C>(
    codec: &dyn WebrtcCandidateCodec<C>,
    message: &JingleMessage<C>,
) -> IqStanza {
    let mut stanza = IqStanza {
        id: Some(message.message_id.clone()),
        ..Default::default()
    };
    let mut sender = ftl::JabberId::default();
    signaling_address_to_jabber_id(&message.from, &mut sender);
    stanza.sender = Some(sender);
    let mut receiver = ftl::JabberId::default();
    signaling_address_to_jabber_id(&message.to, &mut receiver);
    stanza.receiver = Some(receiver);

    let mut jingle = ftl::JingleMessage {
        session_id: Some(message.sid.clone()),
        ..Default::default()
    };

    match message.payload() {
        Payload::SessionInitiate(initiate) => {
            let mut proto_initiate = ftl::SessionInitiate::default();
            if !message.initiator.is_empty() {
                let mut initiator = ftl::JabberId::default();
                signaling_address_to_jabber_id(
                    &SignalingAddress::from_id(&message.initiator),
                    &mut initiator,
                );
                proto_initiate.initiator = Some(initiator);
            }
            if let Some(auth) = &initiate.authentication {
                let mut proto_auth = ftl::Authentication::default();
                jingle_authentication_to_proto(auth, &mut proto_auth);
                proto_initiate.authentication = Some(proto_auth);
            } else if let Some(description) = &message.description {
                let mut proto_auth = ftl::Authentication::default();
                jingle_authentication_to_proto(description.authentication(), &mut proto_auth);
                proto_initiate.authentication = Some(proto_auth);
            }
            jingle.action = Some(ftl::JingleMessage_ActionOneof::SessionInitiate(
                proto_initiate,
            ));
        }
        Payload::SessionAccept(accept) => {
            let mut proto_accept = ftl::SessionAccept::default();
            if let Some(auth) = &accept.authentication {
                let mut proto_auth = ftl::Authentication::default();
                jingle_authentication_to_proto(auth, &mut proto_auth);
                proto_accept.authentication = Some(proto_auth);
            } else if let Some(description) = &message.description {
                let mut proto_auth = ftl::Authentication::default();
                jingle_authentication_to_proto(description.authentication(), &mut proto_auth);
                proto_accept.authentication = Some(proto_auth);
            }
            jingle.action = Some(ftl::JingleMessage_ActionOneof::SessionAccept(proto_accept));
        }
        Payload::SessionTerminate(terminate) => {
            let mut proto_terminate = ftl::SessionTerminate::default();
            let mut reason = message.reason;
            if reason == SessionTerminateReason::Unspecified {
                reason = terminate.reason;
            }
            proto_terminate.reason = Some(jingle_terminate_reason_to_proto(reason));

            let error_code = if message.error_code != ErrorCode::UnknownError {
                error_code_to_string(message.error_code).to_string()
            } else {
                terminate.error_code.clone()
            };
            if !error_code.is_empty() {
                proto_terminate.error_code = Some(error_code);
            }

            let mut error_details = message.error_details.clone();
            if error_details.is_empty() {
                error_details = terminate.error_details.clone();
            }
            if !error_details.is_empty() {
                proto_terminate.error_details = Some(error_details);
            }

            let mut error_location = message.error_location.clone();
            if error_location.is_empty() {
                error_location = terminate.error_location.clone();
            }
            if !error_location.is_empty() {
                proto_terminate.error_location = Some(error_location);
            }
            jingle.action = Some(ftl::JingleMessage_ActionOneof::SessionTerminate(
                proto_terminate,
            ));
        }
        Payload::SessionInfo(session_info) => {
            let mut proto_session_info = ftl::SessionInfo::default();
            if let Some(auth) = &session_info.authentication {
                let mut proto_auth = ftl::Authentication::default();
                jingle_authentication_to_proto(auth, &mut proto_auth);
                proto_session_info.authentication = Some(proto_auth);
            } else if let Some(description) = &message.description {
                let mut proto_auth = ftl::Authentication::default();
                jingle_authentication_to_proto(description.authentication(), &mut proto_auth);
                proto_session_info.authentication = Some(proto_auth);
            }
            jingle.action = Some(ftl::JingleMessage_ActionOneof::SessionInfo(
                proto_session_info,
            ));
        }
        Payload::JingleTransportInfo(transport) => {
            let mut proto_transport = ftl::TransportInfo::default();
            jingle_transport_info_to_proto(codec, transport, &mut proto_transport);
            jingle.action = Some(ftl::JingleMessage_ActionOneof::TransportInfo(
                proto_transport,
            ));
        }
        Payload::Unset => panic!("Unknown message payload."),
    }

    for attachment in &message.attachments {
        if let Some(host_attributes) = &attachment.host_attributes {
            jingle.attachments.push(ftl::Attachment {
                attachment: Some(ftl::Attachment_AttachmentOneof::HostAttributes(
                    ftl::HostAttributesAttachment {
                        attribute: host_attributes.attribute.clone(),
                        unknown_fields: Vec::new(),
                    },
                )),
                unknown_fields: Vec::new(),
            });
        } else if let Some(host_config) = &attachment.host_config {
            jingle.attachments.push(ftl::Attachment {
                attachment: Some(ftl::Attachment_AttachmentOneof::HostConfig(
                    ftl::HostConfigAttachment {
                        settings: host_config.settings.clone(),
                        unknown_fields: Vec::new(),
                    },
                )),
                unknown_fields: Vec::new(),
            });
        }
        // The C++ logs "Ignored unknown or empty attachment type." here.
    }

    stanza.payload = Some(ftl::IqStanza_PayloadOneof::Jingle(jingle));
    stanza
}

/// `JingleMessageFromProto`: fills `message` from `stanza`. On failure, sets
/// `error` and returns false. Fields that were read before the failure stay
/// set, as in the C++.
pub fn jingle_message_from_proto<C>(
    codec: &dyn WebrtcCandidateCodec<C>,
    stanza: &IqStanza,
    message: &mut JingleMessage<C>,
    error: &mut String,
) -> bool {
    let Some(ftl::IqStanza_PayloadOneof::Jingle(jingle)) = &stanza.payload else {
        *error = "Stanza missing Jingle payload".to_string();
        return false;
    };

    message.message_id = stanza.id().to_string();
    message.from = jabber_id_to_signaling_address(stanza.sender());
    message.to = jabber_id_to_signaling_address(stanza.receiver());
    if message.from.is_empty() || message.to.is_empty() {
        let sender = stanza.sender();
        let receiver = stanza.receiver();
        *error = format!(
            "Missing signaling address (from={}, to={}, sender_local={}, sender_domain={}, receiver_local={}, receiver_domain={})",
            message.from.id(),
            message.to.id(),
            sender.local_part(),
            sender.domain_part(),
            receiver.local_part(),
            receiver.domain_part(),
        );
        return false;
    }
    message.sid = jingle.session_id().to_string();
    if message.sid.is_empty() {
        *error = "sid attribute is missing".to_string();
        return false;
    }

    match &jingle.action {
        Some(ftl::JingleMessage_ActionOneof::SessionInitiate(proto_initiate)) => {
            let mut initiate = SessionInitiate {
                authentication: None,
                transport_info: None,
            };
            let mut auth = JingleAuthentication::default();
            if let Some(proto_auth) = &proto_initiate.authentication {
                jingle_authentication_from_proto(proto_auth, &mut auth);
                initiate.authentication = Some(auth.clone());
            }
            message.description = Some(Box::new(ChromotingContentDescription::new(auth)));
            if let Some(initiator) = &proto_initiate.initiator {
                message.initiator = jabber_id_to_signaling_address(initiator).id().to_string();
            }
            message.set_payload(Payload::SessionInitiate(initiate));
        }
        Some(ftl::JingleMessage_ActionOneof::SessionAccept(proto_accept)) => {
            let mut accept = SessionAccept {
                authentication: None,
                transport_info: None,
            };
            let mut auth = JingleAuthentication::default();
            if let Some(proto_auth) = &proto_accept.authentication {
                jingle_authentication_from_proto(proto_auth, &mut auth);
                accept.authentication = Some(auth.clone());
            }
            message.description = Some(Box::new(ChromotingContentDescription::new(auth)));
            message.set_payload(Payload::SessionAccept(accept));
        }
        Some(ftl::JingleMessage_ActionOneof::SessionTerminate(proto_terminate)) => {
            let mut terminate = SessionTerminate {
                reason: proto_terminate.reason.map_or(
                    SessionTerminateReason::Unspecified,
                    proto_terminate_reason_to_jingle,
                ),
                error_code: proto_terminate.error_code.clone().unwrap_or_default(),
                error_details: proto_terminate.error_details.clone().unwrap_or_default(),
                error_location: String::new(),
            };
            if let Some(location) = &proto_terminate.error_location {
                terminate.error_location = location.clone();
            }

            // Set fields on the message directly, matching XML behavior.
            message.reason = terminate.reason;
            if !terminate.error_code.is_empty() {
                match parse_error_code(&terminate.error_code) {
                    Some(code) => message.error_code = code,
                    None => {
                        // The C++ logs "Unknown error-code received".
                        message.error_code = ErrorCode::UnknownError;
                    }
                }
            }
            message.error_details = terminate.error_details.clone();
            message.error_location = terminate.error_location.clone();

            message.set_payload(Payload::SessionTerminate(terminate));
        }
        Some(ftl::JingleMessage_ActionOneof::SessionInfo(proto_session_info)) => {
            let mut session_info = SessionInfo {
                authentication: None,
                generic_info: None,
            };
            if let Some(proto_auth) = &proto_session_info.authentication {
                let mut auth = JingleAuthentication::default();
                jingle_authentication_from_proto(proto_auth, &mut auth);
                session_info.authentication = Some(auth);
            }
            message.set_payload(Payload::SessionInfo(session_info));
        }
        Some(ftl::JingleMessage_ActionOneof::TransportInfo(proto_transport)) => {
            let mut transport = JingleTransportInfo {
                candidates: Vec::new(),
                session_description: None,
            };
            if !jingle_transport_info_from_proto(codec, proto_transport, &mut transport) {
                *error = "Failed to parse TransportInfo from proto".to_string();
                return false;
            }
            message.set_payload(Payload::JingleTransportInfo(transport));
        }
        None => {
            *error = "Unknown Jingle action".to_string();
            return false;
        }
    }

    for proto_attachment in &jingle.attachments {
        let attachment = match &proto_attachment.attachment {
            Some(ftl::Attachment_AttachmentOneof::HostAttributes(proto_host_attributes)) => {
                // Hosts prior to M160 emitted comma-joined attribute strings in
                // a single repeated element. Split on ',' and trim the pieces,
                // as the C++ does.
                let mut attribute = Vec::new();
                for raw_attribute in &proto_host_attributes.attribute {
                    for piece in raw_attribute.split(',') {
                        let trimmed = trim_ascii_whitespace(piece);
                        if !trimmed.is_empty() {
                            attribute.push(trimmed.to_string());
                        }
                    }
                }
                Attachment {
                    host_attributes: Some(HostAttributesAttachment { attribute }),
                    host_config: None,
                }
            }
            Some(ftl::Attachment_AttachmentOneof::HostConfig(proto_host_config)) => Attachment {
                host_attributes: None,
                host_config: Some(HostConfigAttachment {
                    settings: proto_host_config.settings.clone(),
                }),
            },
            None => {
                // The C++ logs "Ignored unknown attachment type." here.
                continue;
            }
        };
        message.attachments.push(attachment);
    }

    true
}

/// `JingleMessageReplyToProto`: the IQ stanza of a reply.
pub fn jingle_message_reply_to_proto(reply: &JingleMessageReply) -> IqStanza {
    let mut stanza = IqStanza {
        id: Some(reply.message_id.clone()),
        ..Default::default()
    };
    let mut sender = ftl::JabberId::default();
    signaling_address_to_jabber_id(&reply.from, &mut sender);
    stanza.sender = Some(sender);
    let mut receiver = ftl::JabberId::default();
    signaling_address_to_jabber_id(&reply.to, &mut receiver);
    stanza.receiver = Some(receiver);

    if reply.reply_type == ReplyType::ReplyResult {
        stanza.payload = Some(ftl::IqStanza_PayloadOneof::Reply(
            ftl::JingleReply::default(),
        ));
    } else {
        // Ensure we set the error case even if error_type is missing.
        let mut error = ftl::ErrorStanza {
            condition: Some(ftl::ErrorStanza_Condition::CONDITION_UNSPECIFIED),
            ..Default::default()
        };
        if !reply.text.is_empty() {
            error.text = Some(reply.text.clone());
        }
        if let Some(error_type) = reply.error_type {
            error.condition = Some(match error_type {
                ErrorType::BadRequest => ftl::ErrorStanza_Condition::BAD_REQUEST,
                ErrorType::NotImplemented => ftl::ErrorStanza_Condition::NOT_IMPLEMENTED,
                ErrorType::InvalidSid => ftl::ErrorStanza_Condition::INVALID_SID,
                ErrorType::UnexpectedRequest => ftl::ErrorStanza_Condition::UNEXPECTED_REQUEST,
                ErrorType::UnsupportedInfo => ftl::ErrorStanza_Condition::UNSUPPORTED_INFO,
                ErrorType::Unspecified => ftl::ErrorStanza_Condition::CONDITION_UNSPECIFIED,
            });
        }
        stanza.payload = Some(ftl::IqStanza_PayloadOneof::Error(error));
    }
    stanza
}

/// `JingleMessageReplyFromProto`: fills `reply` from `stanza`. Returns false
/// when the stanza is neither a result nor an error.
pub fn jingle_message_reply_from_proto(stanza: &IqStanza, reply: &mut JingleMessageReply) -> bool {
    reply.message_id = stanza.id().to_string();
    reply.from = jabber_id_to_signaling_address(stanza.sender());
    reply.to = jabber_id_to_signaling_address(stanza.receiver());

    match &stanza.payload {
        Some(ftl::IqStanza_PayloadOneof::Reply(_)) => {
            reply.reply_type = ReplyType::ReplyResult;
            true
        }
        Some(ftl::IqStanza_PayloadOneof::Error(error)) => {
            reply.reply_type = ReplyType::ReplyError;
            let condition = error.condition();
            reply.error_type = Some(if condition == ftl::ErrorStanza_Condition::BAD_REQUEST {
                ErrorType::BadRequest
            } else if condition == ftl::ErrorStanza_Condition::NOT_IMPLEMENTED {
                ErrorType::NotImplemented
            } else if condition == ftl::ErrorStanza_Condition::INVALID_SID {
                ErrorType::InvalidSid
            } else if condition == ftl::ErrorStanza_Condition::UNEXPECTED_REQUEST {
                ErrorType::UnexpectedRequest
            } else if condition == ftl::ErrorStanza_Condition::UNSUPPORTED_INFO {
                ErrorType::UnsupportedInfo
            } else {
                ErrorType::Unspecified
            });
            reply.text = error.text().to_string();
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests;
