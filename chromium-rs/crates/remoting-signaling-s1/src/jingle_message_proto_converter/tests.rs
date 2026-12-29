// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `jingle_message_proto_converter_unittest.cc`.
//!
//! The C++ tests use real `webrtc::IceCandidate` parsing. These tests use
//! [`FakeCodec`] instead: a candidate is the line itself, which must start with
//! `candidate:`.

use chromium_proto::remoting::proto::ftl::v1::webrtc as ftl_webrtc;
use chromium_proto::remoting::proto::ftl::v1::xmpp as ftl;
use chromium_proto::wire::Message as WireMessage;
use components_sync_s6::signaling::jingle_data_structures::{
    Attachment, ErrorType, HostAttributesAttachment, HostConfigAttachment, JingleAuthentication,
    JingleMessage, JingleMessageReply, JingleTransportInfo, NamedCandidate, Payload, ReplyType,
    SessionAccept, SessionDescription, SessionDescriptionType, SessionInfo, SessionInitiate,
    SessionTerminate, SessionTerminateReason,
};
use components_sync_s6::signaling::jingle_message_xml_converter::ChromotingContentDescription;
use remoting_base_s1::authentication_method::AuthenticationMethod;
use remoting_base_s1::errors::ErrorCode;
use remoting_signaling_4::signaling_address::SignalingAddress;

use std::collections::BTreeMap;

use components_sync_s6::signaling::jingle_message_xml_converter::jingle_message_to_xml;
use components_sync_s6::signaling::jingle_message_xml_converter::XmlElement;
use remoting_signaling_4::signaling_id_util::FTL_RESOURCE_PREFIX;

use super::*;

const FROM_LOCAL_ID: &str = "from_user@gmail.com";
const FROM_REGISTRATION_ID: &str = "from_registration_id";
const TO_LOCAL_ID: &str = "to_user@gmail.com";
const TO_REGISTRATION_ID: &str = "to_registration_id";
const MESSAGE_ID: &str = "test_message_id";
const SID: &str = "test_sid";

/// Stands in for `cricket::Candidate` of `webrtc::IceCandidate`. The line is
/// kept as it was parsed.
#[derive(Clone, Debug, PartialEq, Eq)]
struct FakeCandidate {
    line: String,
    protocol: String,
    candidate_type: String,
}

impl FakeCandidate {
    fn protocol(&self) -> &str {
        &self.protocol
    }

    fn candidate_type(&self) -> &str {
        &self.candidate_type
    }
}

/// Stands in for `webrtc::IceCandidate`: a candidate is its own line, which
/// must start with `candidate:`, and have a protocol and a `typ` value.
struct FakeCodec;

impl WebrtcCandidateCodec<FakeCandidate> for FakeCodec {
    fn create_candidate(
        &self,
        _sdp_mid: &str,
        _sdp_mline_index: i32,
        text: &str,
    ) -> Option<FakeCandidate> {
        if !text.starts_with("candidate:") {
            return None;
        }
        let fields: Vec<&str> = text.split_whitespace().collect();
        let protocol = fields.get(2)?.to_string();
        let typ_index = fields.iter().position(|field| *field == "typ")?;
        let candidate_type = fields.get(typ_index + 1)?.to_string();
        Some(FakeCandidate {
            line: text.to_string(),
            protocol,
            candidate_type,
        })
    }

    fn candidate_to_string(
        &self,
        _name: &str,
        _sdp_mline_index: i32,
        candidate: &FakeCandidate,
    ) -> String {
        candidate.line.clone()
    }
}

fn from_address() -> SignalingAddress {
    SignalingAddress::create_ftl_signaling_address(FROM_LOCAL_ID, FROM_REGISTRATION_ID)
}

fn to_address() -> SignalingAddress {
    SignalingAddress::create_ftl_signaling_address(TO_LOCAL_ID, TO_REGISTRATION_ID)
}

/// A message from `from_address()` to `to_address()` with the test ids.
fn base_message() -> JingleMessage<FakeCandidate> {
    let mut message = JingleMessage::default();
    message.from = from_address();
    message.to = to_address();
    message.message_id = MESSAGE_ID.to_string();
    message.sid = SID.to_string();
    message
}

fn to_proto(message: &JingleMessage<FakeCandidate>) -> ftl::IqStanza {
    jingle_message_to_proto(&FakeCodec, message)
}

fn from_proto(stanza: &ftl::IqStanza) -> Result<JingleMessage<FakeCandidate>, String> {
    let mut message = JingleMessage::default();
    let mut error = String::new();
    if jingle_message_from_proto(&FakeCodec, stanza, &mut message, &mut error) {
        Ok(message)
    } else {
        Err(error)
    }
}

fn expect_error(result: Result<JingleMessage<FakeCandidate>, String>) -> String {
    match result {
        Ok(_) => panic!("expected an error"),
        Err(error) => error,
    }
}

fn create_test_authentication() -> JingleAuthentication {
    JingleAuthentication {
        supported_methods: vec![
            AuthenticationMethod::SharedSecretSpake2Curve25519,
            AuthenticationMethod::PairedSpake2Curve25519,
        ],
        method: Some(AuthenticationMethod::SharedSecretSpake2Curve25519),
        spake_message: vec![0x01; 32],
        verification_hash: vec![0xAA; 32],
        certificate: vec![0xBB; 32],
        session_authz_host_token: "aG9zdF90b2tlbl9zYW1wbGU=".to_string(),
        session_authz_session_token: "c2Vzc2lvbl90b2tlbl9zYW1wbGU=".to_string(),
        pairing_info: Some(PairingInfo {
            client_id: "paired_client_uuid_abc123".to_string(),
        }),
        ..Default::default()
    }
}

fn payload_initiate(initiate: SessionInitiate<FakeCandidate>) -> Payload<FakeCandidate> {
    Payload::SessionInitiate(initiate)
}

fn empty_initiate() -> SessionInitiate<FakeCandidate> {
    SessionInitiate {
        authentication: None,
        transport_info: None,
    }
}

fn empty_accept() -> SessionAccept<FakeCandidate> {
    SessionAccept {
        authentication: None,
        transport_info: None,
    }
}

fn session_initiate_of(
    message: &JingleMessage<FakeCandidate>,
) -> Option<&SessionInitiate<FakeCandidate>> {
    match message.payload() {
        Payload::SessionInitiate(initiate) => Some(initiate),
        _ => None,
    }
}

fn stanza_session_initiate(stanza: &ftl::IqStanza) -> &ftl::SessionInitiate {
    match &stanza.payload {
        Some(ftl::IqStanza_PayloadOneof::Jingle(jingle)) => jingle.session_initiate(),
        _ => panic!("not a Jingle stanza"),
    }
}

fn stanza_jingle(stanza: &ftl::IqStanza) -> &ftl::JingleMessage {
    match &stanza.payload {
        Some(ftl::IqStanza_PayloadOneof::Jingle(jingle)) => jingle,
        _ => panic!("not a Jingle stanza"),
    }
}

#[test]
fn convert_session_initiate() {
    let mut message = base_message();
    message.set_payload(payload_initiate(empty_initiate()));

    let stanza = to_proto(&message);
    assert_eq!(stanza.id(), MESSAGE_ID);
    assert_eq!(stanza.sender().local_part(), "from_user");
    assert_eq!(stanza.sender().domain_part(), "gmail.com");
    assert_eq!(stanza.sender().resource_part(), FROM_REGISTRATION_ID);
    assert_eq!(stanza.receiver().local_part(), "to_user");
    assert_eq!(stanza.receiver().domain_part(), "gmail.com");
    assert_eq!(stanza.receiver().resource_part(), TO_REGISTRATION_ID);
    assert!(stanza.has_jingle());
    assert_eq!(stanza_jingle(&stanza).session_id(), SID);
    assert!(stanza_jingle(&stanza).has_session_initiate());

    let converted = from_proto(&stanza).expect("conversion");
    assert_eq!(converted.message_id, MESSAGE_ID);
    assert_eq!(converted.from, from_address());
    assert_eq!(converted.to, to_address());
    assert_eq!(converted.sid, SID);
    assert!(matches!(converted.payload(), Payload::SessionInitiate(_)));
}

#[test]
fn convert_session_initiate_corp_session_authz() {
    let mut message = base_message();
    message.message_id = "msg_initiate_001".to_string();
    message.sid = "crd_sess_987654321".to_string();
    message.initiator = FROM_LOCAL_ID.to_string();
    let auth = JingleAuthentication {
        supported_methods: vec![
            AuthenticationMethod::CorpSessionAuthzSpake2Curve25519,
            AuthenticationMethod::SharedSecretSpake2Curve25519,
        ],
        session_authz_host_token: "aG9zdF9hdXRoel90b2tlbl9leGFtcGxlXzEyMzQ1Njc4OTA=".to_string(),
        ..Default::default()
    };
    message.description = Some(Box::new(ChromotingContentDescription::new(auth.clone())));
    let mut host_config = HostConfigAttachment {
        settings: Default::default(),
    };
    host_config
        .settings
        .insert("Av1-Encoder-Speed".to_string(), "11".to_string());
    host_config
        .settings
        .insert("VideoCodecPreset".to_string(), "high_quality".to_string());
    host_config
        .settings
        .insert("EnableMultimon".to_string(), "true".to_string());
    message.attachments.push(Attachment {
        host_attributes: None,
        host_config: Some(host_config),
    });
    message.set_payload(payload_initiate(SessionInitiate {
        authentication: Some(auth.clone()),
        transport_info: None,
    }));

    let stanza = to_proto(&message);
    assert!(stanza_jingle(&stanza).has_session_initiate());
    let proto_auth = stanza_session_initiate(&stanza)
        .authentication
        .as_ref()
        .expect("authentication");
    assert_eq!(
        proto_auth.supported_methods,
        vec![
            ftl::AuthenticationMethod::AUTHENTICATION_METHOD_CORP_SESSION_AUTHZ_SPAKE2_CURVE25519,
            ftl::AuthenticationMethod::AUTHENTICATION_METHOD_SPAKE2_CURVE25519,
        ]
    );
    assert_eq!(
        proto_auth.session_authz_host_token.as_deref(),
        Some(&b"host_authz_token_example_1234567890"[..])
    );

    let converted = from_proto(&stanza).expect("conversion");
    let converted_initiate = session_initiate_of(&converted).expect("session-initiate");
    let converted_auth = converted_initiate
        .authentication
        .as_ref()
        .expect("authentication");
    assert_eq!(
        converted_auth.session_authz_host_token,
        auth.session_authz_host_token
    );
}

#[test]
fn convert_session_initiate_standard_pin() {
    let mut message = base_message();
    message.message_id = "msg_initiate_002a".to_string();
    message.sid = "crd_sess_987654321".to_string();
    message.initiator = FROM_LOCAL_ID.to_string();
    let auth = JingleAuthentication {
        supported_methods: vec![
            AuthenticationMethod::PairedSpake2Curve25519,
            AuthenticationMethod::SharedSecretSpake2Curve25519,
        ],
        ..Default::default()
    };
    message.description = Some(Box::new(ChromotingContentDescription::new(auth.clone())));
    message.set_payload(payload_initiate(SessionInitiate {
        authentication: Some(auth),
        transport_info: None,
    }));

    let stanza = to_proto(&message);
    assert!(stanza_jingle(&stanza).has_session_initiate());
    let proto_auth = stanza_session_initiate(&stanza)
        .authentication
        .as_ref()
        .expect("authentication");
    assert_eq!(
        proto_auth.supported_methods,
        vec![
            ftl::AuthenticationMethod::AUTHENTICATION_METHOD_PAIRED_SPAKE2_CURVE25519,
            ftl::AuthenticationMethod::AUTHENTICATION_METHOD_SPAKE2_CURVE25519,
        ]
    );

    let converted = from_proto(&stanza).expect("conversion");
    let converted_auth = session_initiate_of(&converted)
        .and_then(|initiate| initiate.authentication.as_ref())
        .expect("authentication");
    assert_eq!(
        converted_auth.supported_methods,
        vec![
            AuthenticationMethod::PairedSpake2Curve25519,
            AuthenticationMethod::SharedSecretSpake2Curve25519,
        ]
    );
}

#[test]
fn convert_session_initiate_paired_spake() {
    let mut message = base_message();
    message.message_id = "msg_initiate_002b".to_string();
    message.sid = "crd_sess_987654321".to_string();
    message.initiator = FROM_LOCAL_ID.to_string();
    let auth = JingleAuthentication {
        supported_methods: vec![
            AuthenticationMethod::PairedSpake2Curve25519,
            AuthenticationMethod::SharedSecretSpake2Curve25519,
        ],
        pairing_info: Some(PairingInfo {
            client_id: "paired_client_uuid_abc123".to_string(),
        }),
        ..Default::default()
    };
    message.description = Some(Box::new(ChromotingContentDescription::new(auth.clone())));
    message.set_payload(payload_initiate(SessionInitiate {
        authentication: Some(auth),
        transport_info: None,
    }));

    let stanza = to_proto(&message);
    assert!(stanza_jingle(&stanza).has_session_initiate());
    let proto_auth = stanza_session_initiate(&stanza)
        .authentication
        .as_ref()
        .expect("authentication");
    assert_eq!(
        proto_auth.supported_methods,
        vec![
            ftl::AuthenticationMethod::AUTHENTICATION_METHOD_PAIRED_SPAKE2_CURVE25519,
            ftl::AuthenticationMethod::AUTHENTICATION_METHOD_SPAKE2_CURVE25519,
        ]
    );
    assert_eq!(
        proto_auth
            .pairing_info
            .as_ref()
            .and_then(|info| info.client_id.as_deref()),
        Some("paired_client_uuid_abc123")
    );

    let converted = from_proto(&stanza).expect("conversion");
    let converted_auth = session_initiate_of(&converted)
        .and_then(|initiate| initiate.authentication.as_ref())
        .expect("authentication");
    assert_eq!(
        converted_auth.supported_methods,
        vec![
            AuthenticationMethod::PairedSpake2Curve25519,
            AuthenticationMethod::SharedSecretSpake2Curve25519,
        ]
    );
    assert_eq!(
        converted_auth
            .pairing_info
            .as_ref()
            .map(|info| info.client_id.as_str()),
        Some("paired_client_uuid_abc123")
    );
}

#[test]
fn convert_session_accept_corp_session_authz() {
    let mut message = base_message();
    message.message_id = "msg_accept_003a".to_string();
    message.sid = "crd_sess_987654321".to_string();
    let auth = JingleAuthentication {
        method: Some(AuthenticationMethod::CorpSessionAuthzSpake2Curve25519),
        session_authz_session_token: "c2Vzc2lvbl9hdXRoel90b2tlbl9leGFtcGxlXzA5ODc2NTQzMjE="
            .to_string(),
        spake_message: vec![0x02; 32],
        ..Default::default()
    };
    message.description = Some(Box::new(ChromotingContentDescription::new(auth.clone())));
    message.attachments.push(Attachment {
        host_attributes: Some(HostAttributesAttachment {
            attribute: vec![
                "Debug-Build".to_string(),
                "HWEncoder".to_string(),
                "SupportsIceDatagramTransport".to_string(),
            ],
        }),
        host_config: None,
    });
    message.set_payload(Payload::SessionAccept(SessionAccept {
        authentication: Some(auth.clone()),
        transport_info: None,
    }));

    let stanza = to_proto(&message);
    let proto_accept = match &stanza_jingle(&stanza).action {
        Some(ftl::JingleMessage_ActionOneof::SessionAccept(accept)) => accept,
        _ => panic!("not a session-accept"),
    };
    let proto_auth = proto_accept
        .authentication
        .as_ref()
        .expect("authentication");
    assert_eq!(
        proto_auth.method,
        Some(ftl::AuthenticationMethod::AUTHENTICATION_METHOD_CORP_SESSION_AUTHZ_SPAKE2_CURVE25519)
    );
    assert_eq!(proto_auth.spake_message.as_deref(), Some(&[0x02; 32][..]));
    assert_eq!(
        proto_auth.session_authz_session_token.as_deref(),
        Some(&b"session_authz_token_example_0987654321"[..])
    );

    let converted = from_proto(&stanza).expect("conversion");
    let converted_accept = match converted.payload() {
        Payload::SessionAccept(accept) => accept,
        _ => panic!("not a session-accept"),
    };
    let converted_auth = converted_accept
        .authentication
        .as_ref()
        .expect("authentication");
    assert_eq!(converted_auth.spake_message, auth.spake_message);
    assert_eq!(
        converted_auth.session_authz_session_token,
        auth.session_authz_session_token
    );
    assert_eq!(converted.attachments.len(), 1);
    let host_attributes = converted.attachments[0]
        .host_attributes
        .as_ref()
        .expect("host attributes");
    assert_eq!(
        host_attributes.attribute,
        vec!["Debug-Build", "HWEncoder", "SupportsIceDatagramTransport"]
    );
}

const TEST_CERTIFICATE_BASE64: &str = concat!(
    "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEAyN3rL6u+eG8H9o3F7w4f1mK2s8u1",
    "v9X0y5z6a7b8c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f6a7b8",
    "c9d0e1f2a3b4c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f6a7b8c9d0e1f2a3b4",
    "c5d6e7f8a9b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6e7f8a9b0",
    "c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f6a7b8c9IDAQAB",
);

#[test]
fn convert_session_accept_spake2_host_certificate() {
    let decoded_cert =
        chromium_base::strings::base64_decode(TEST_CERTIFICATE_BASE64).expect("valid base64");
    let mut message = base_message();
    message.message_id = "msg_accept_003b".to_string();
    message.sid = "crd_sess_987654321".to_string();
    let auth = JingleAuthentication {
        method: Some(AuthenticationMethod::SharedSecretSpake2Curve25519),
        certificate: decoded_cert.clone(),
        spake_message: vec![0x01; 32],
        ..Default::default()
    };
    message.description = Some(Box::new(ChromotingContentDescription::new(auth.clone())));
    message.set_payload(Payload::SessionAccept(SessionAccept {
        authentication: Some(auth.clone()),
        transport_info: None,
    }));

    let stanza = to_proto(&message);
    let proto_accept = match &stanza_jingle(&stanza).action {
        Some(ftl::JingleMessage_ActionOneof::SessionAccept(accept)) => accept,
        _ => panic!("not a session-accept"),
    };
    let proto_auth = proto_accept
        .authentication
        .as_ref()
        .expect("authentication");
    assert_eq!(
        proto_auth.method,
        Some(ftl::AuthenticationMethod::AUTHENTICATION_METHOD_SPAKE2_CURVE25519)
    );
    assert_eq!(proto_auth.certificate.as_deref(), Some(&decoded_cert[..]));
    assert_eq!(proto_auth.spake_message.as_deref(), Some(&[0x01; 32][..]));

    let converted = from_proto(&stanza).expect("conversion");
    let converted_accept = match converted.payload() {
        Payload::SessionAccept(accept) => accept,
        _ => panic!("not a session-accept"),
    };
    let converted_auth = converted_accept
        .authentication
        .as_ref()
        .expect("authentication");
    assert_eq!(
        converted_auth.method,
        Some(AuthenticationMethod::SharedSecretSpake2Curve25519)
    );
    assert_eq!(converted_auth.certificate, auth.certificate);
    assert_eq!(converted_auth.spake_message, auth.spake_message);
}

#[test]
fn convert_session_terminate_clean_teardown() {
    let mut message = base_message();
    message.message_id = "msg_term_clean".to_string();
    message.sid = "crd_sess_987654321".to_string();
    message.set_payload(Payload::SessionTerminate(SessionTerminate {
        reason: SessionTerminateReason::Success,
        error_code: String::new(),
        error_details: String::new(),
        error_location: String::new(),
    }));

    let stanza = to_proto(&message);
    let proto_terminate = match &stanza_jingle(&stanza).action {
        Some(ftl::JingleMessage_ActionOneof::SessionTerminate(terminate)) => terminate,
        _ => panic!("not a session-terminate"),
    };
    assert_eq!(
        proto_terminate.reason,
        Some(ftl::SessionTerminate_Reason::SUCCESS)
    );
    assert!(proto_terminate.error_code.is_none());

    let converted = from_proto(&stanza).expect("conversion");
    match converted.payload() {
        Payload::SessionTerminate(terminate) => {
            assert_eq!(terminate.reason, SessionTerminateReason::Success);
        }
        _ => panic!("not a session-terminate"),
    }
}

#[test]
fn convert_session_terminate_max_session_length_expired() {
    let mut message = base_message();
    message.message_id = "msg_term_err".to_string();
    message.sid = "crd_sess_987654321".to_string();
    message.reason = SessionTerminateReason::Expired;
    message.error_code = ErrorCode::MaxSessionLength;
    message.error_details =
        "The maximum allowed session duration (20 hours) has elapsed.".to_string();
    message.error_location = "remoting/host/client_session.cc:512".to_string();
    message.set_payload(Payload::SessionTerminate(SessionTerminate {
        reason: SessionTerminateReason::Unspecified,
        error_code: String::new(),
        error_details: String::new(),
        error_location: String::new(),
    }));

    let stanza = to_proto(&message);
    let proto_terminate = match &stanza_jingle(&stanza).action {
        Some(ftl::JingleMessage_ActionOneof::SessionTerminate(terminate)) => terminate,
        _ => panic!("not a session-terminate"),
    };
    assert_eq!(
        proto_terminate.reason,
        Some(ftl::SessionTerminate_Reason::EXPIRED)
    );
    assert_eq!(
        proto_terminate.error_code.as_deref(),
        Some("MAX_SESSION_LENGTH")
    );
    assert_eq!(
        proto_terminate.error_details.as_deref(),
        Some("The maximum allowed session duration (20 hours) has elapsed.")
    );
    assert_eq!(
        proto_terminate.error_location.as_deref(),
        Some("remoting/host/client_session.cc:512")
    );

    let converted = from_proto(&stanza).expect("conversion");
    assert_eq!(converted.reason, SessionTerminateReason::Expired);
    assert_eq!(converted.error_code, ErrorCode::MaxSessionLength);
    assert_eq!(
        converted.error_details,
        "The maximum allowed session duration (20 hours) has elapsed."
    );
    assert_eq!(
        converted.error_location,
        "remoting/host/client_session.cc:512"
    );
}

fn verify_authentication(actual: &JingleAuthentication, expected: &JingleAuthentication) {
    assert_eq!(actual.supported_methods, expected.supported_methods);
    assert_eq!(actual.method, expected.method);
    assert_eq!(actual.spake_message, expected.spake_message);
    assert_eq!(actual.verification_hash, expected.verification_hash);
    assert_eq!(actual.certificate, expected.certificate);
    assert_eq!(
        actual.session_authz_host_token,
        expected.session_authz_host_token
    );
    assert_eq!(
        actual.session_authz_session_token,
        expected.session_authz_session_token
    );
    match &expected.pairing_info {
        Some(expected_info) => {
            let actual_info = actual.pairing_info.as_ref().expect("pairing info");
            assert_eq!(actual_info.client_id, expected_info.client_id);
        }
        None => assert!(actual.pairing_info.is_none()),
    }
    assert_eq!(actual.pairing_error, expected.pairing_error);
}

#[test]
fn convert_terminate_with_direct_fields() {
    let mut message = base_message();
    message.message_id = "msg_term_direct".to_string();
    message.sid = SID.to_string();
    message.reason = SessionTerminateReason::GeneralError;
    message.error_code = ErrorCode::HostOverload;
    message.error_details = "Host is overloaded".to_string();
    message.error_location = "host.cc:123".to_string();
    message.set_payload(Payload::SessionTerminate(SessionTerminate {
        reason: SessionTerminateReason::Unspecified,
        error_code: String::new(),
        error_details: String::new(),
        error_location: String::new(),
    }));

    let stanza = to_proto(&message);
    let proto_terminate = match &stanza_jingle(&stanza).action {
        Some(ftl::JingleMessage_ActionOneof::SessionTerminate(terminate)) => terminate,
        _ => panic!("not a session-terminate"),
    };
    assert_eq!(
        proto_terminate.reason,
        Some(ftl::SessionTerminate_Reason::GENERAL_ERROR)
    );
    assert_eq!(proto_terminate.error_code.as_deref(), Some("HOST_OVERLOAD"));
    assert_eq!(
        proto_terminate.error_details.as_deref(),
        Some("Host is overloaded")
    );
    assert_eq!(
        proto_terminate.error_location.as_deref(),
        Some("host.cc:123")
    );

    let converted = from_proto(&stanza).expect("conversion");
    assert_eq!(converted.reason, SessionTerminateReason::GeneralError);
    assert_eq!(converted.error_code, ErrorCode::HostOverload);
    assert_eq!(converted.error_details, "Host is overloaded");
    assert_eq!(converted.error_location, "host.cc:123");
    match converted.payload() {
        Payload::SessionTerminate(terminate) => {
            assert_eq!(terminate.reason, SessionTerminateReason::GeneralError);
            assert_eq!(terminate.error_code, "HOST_OVERLOAD");
            assert_eq!(terminate.error_details, "Host is overloaded");
            assert_eq!(terminate.error_location, "host.cc:123");
        }
        _ => panic!("not a session-terminate"),
    }
}

fn reply_base() -> JingleMessageReply {
    JingleMessageReply {
        from: from_address(),
        to: to_address(),
        ..Default::default()
    }
}

#[test]
fn convert_reply_result() {
    let mut reply = reply_base();
    reply.message_id = "msg_reply_008_res".to_string();
    reply.reply_type = ReplyType::ReplyResult;

    let stanza = jingle_message_reply_to_proto(&reply);
    assert_eq!(stanza.id(), "msg_reply_008_res");
    assert!(stanza.has_reply());
    assert_eq!(stanza.sender().local_part(), "from_user");
    assert_eq!(stanza.sender().domain_part(), "gmail.com");
    assert_eq!(stanza.receiver().local_part(), "to_user");
    assert_eq!(stanza.receiver().domain_part(), "gmail.com");

    let mut converted = JingleMessageReply::default();
    assert!(jingle_message_reply_from_proto(&stanza, &mut converted));
    assert_eq!(converted.message_id, "msg_reply_008_res");
    assert_eq!(converted.from, from_address());
    assert_eq!(converted.to, to_address());
    assert_eq!(converted.reply_type, ReplyType::ReplyResult);
}

/// The C++ test is parameterized over these cases.
#[test]
fn convert_reply_error_all_conditions() {
    let cases = [
        (
            "msg_reply_008_bad_req",
            ErrorType::BadRequest,
            ftl::ErrorStanza_Condition::BAD_REQUEST,
            "Bad request payload",
        ),
        (
            "msg_reply_008_not_impl",
            ErrorType::NotImplemented,
            ftl::ErrorStanza_Condition::NOT_IMPLEMENTED,
            "Feature not implemented",
        ),
        (
            "msg_reply_008_invalid_sid",
            ErrorType::InvalidSid,
            ftl::ErrorStanza_Condition::INVALID_SID,
            "Invalid session ID",
        ),
        (
            "msg_reply_008_unexp_req",
            ErrorType::UnexpectedRequest,
            ftl::ErrorStanza_Condition::UNEXPECTED_REQUEST,
            "Unexpected request in current state",
        ),
        (
            "msg_reply_008_unsupp_info",
            ErrorType::UnsupportedInfo,
            ftl::ErrorStanza_Condition::UNSUPPORTED_INFO,
            "Unsupported info element",
        ),
        (
            "msg_reply_008_unspec",
            ErrorType::Unspecified,
            ftl::ErrorStanza_Condition::CONDITION_UNSPECIFIED,
            "Unspecified error",
        ),
    ];
    for (stanza_id, error_type, proto_condition, error_text) in cases {
        let mut reply = reply_base();
        reply.message_id = stanza_id.to_string();
        reply.reply_type = ReplyType::ReplyError;
        reply.error_type = Some(error_type);
        reply.text = error_text.to_string();

        let stanza = jingle_message_reply_to_proto(&reply);
        assert_eq!(stanza.id(), stanza_id);
        assert!(stanza.has_error());
        assert_eq!(stanza.error().condition(), proto_condition);
        assert_eq!(stanza.error().text(), error_text);

        let mut converted = JingleMessageReply::default();
        assert!(jingle_message_reply_from_proto(&stanza, &mut converted));
        assert_eq!(converted.message_id, stanza_id);
        assert_eq!(converted.reply_type, ReplyType::ReplyError);
        assert_eq!(converted.error_type, Some(error_type));
        assert_eq!(converted.text, error_text);
    }
}

#[test]
fn convert_session_initiate_with_auth() {
    let mut message = base_message();
    message.message_id = MESSAGE_ID.to_string();
    message.sid = SID.to_string();
    message.initiator = FROM_LOCAL_ID.to_string();
    let auth = create_test_authentication();
    message.set_payload(payload_initiate(SessionInitiate {
        authentication: Some(auth.clone()),
        transport_info: None,
    }));

    let stanza = to_proto(&message);
    assert!(stanza_jingle(&stanza).has_session_initiate());
    let proto_initiate = stanza_session_initiate(&stanza);
    let initiator = proto_initiate.initiator.as_ref().expect("initiator");
    assert_eq!(initiator.local_part(), "from_user");
    assert_eq!(initiator.domain_part(), "gmail.com");
    assert!(proto_initiate.authentication.is_some());

    let converted = from_proto(&stanza).expect("conversion");
    assert_eq!(converted.initiator, FROM_LOCAL_ID);
    let converted_initiate = session_initiate_of(&converted).expect("session-initiate");
    verify_authentication(
        converted_initiate
            .authentication
            .as_ref()
            .expect("authentication"),
        &auth,
    );
    let description = converted.description.as_ref().expect("description");
    verify_authentication(description.authentication(), &auth);
}

#[test]
fn convert_session_accept_with_auth() {
    let mut message = base_message();
    message.message_id = MESSAGE_ID.to_string();
    message.sid = SID.to_string();
    let auth = create_test_authentication();
    message.set_payload(Payload::SessionAccept(SessionAccept {
        authentication: Some(auth.clone()),
        transport_info: None,
    }));

    let stanza = to_proto(&message);
    let proto_accept = match &stanza_jingle(&stanza).action {
        Some(ftl::JingleMessage_ActionOneof::SessionAccept(accept)) => accept,
        _ => panic!("not a session-accept"),
    };
    let proto_auth = proto_accept
        .authentication
        .as_ref()
        .expect("authentication");
    assert!(proto_auth.pairing_failed.is_none());

    let converted = from_proto(&stanza).expect("conversion");
    let converted_accept = match converted.payload() {
        Payload::SessionAccept(accept) => accept,
        _ => panic!("not a session-accept"),
    };
    verify_authentication(
        converted_accept
            .authentication
            .as_ref()
            .expect("authentication"),
        &auth,
    );
    let description = converted.description.as_ref().expect("description");
    verify_authentication(description.authentication(), &auth);
}

#[test]
fn convert_session_accept_with_description_auth() {
    let mut message = base_message();
    message.message_id = MESSAGE_ID.to_string();
    message.sid = SID.to_string();
    message.set_payload(Payload::SessionAccept(empty_accept()));
    let auth = create_test_authentication();
    message.description = Some(Box::new(ChromotingContentDescription::new(auth.clone())));

    let stanza = to_proto(&message);
    let proto_accept = match &stanza_jingle(&stanza).action {
        Some(ftl::JingleMessage_ActionOneof::SessionAccept(accept)) => accept,
        _ => panic!("not a session-accept"),
    };
    let proto_auth = proto_accept
        .authentication
        .as_ref()
        .expect("authentication");
    assert!(proto_auth.pairing_failed.is_none());
    assert_eq!(
        proto_auth.method,
        Some(ftl::AuthenticationMethod::AUTHENTICATION_METHOD_SPAKE2_CURVE25519)
    );

    let converted = from_proto(&stanza).expect("conversion");
    let description = converted.description.as_ref().expect("description");
    verify_authentication(description.authentication(), &auth);
}

#[test]
fn convert_session_info_with_auth() {
    let mut message = base_message();
    message.message_id = MESSAGE_ID.to_string();
    message.sid = SID.to_string();
    let auth = create_test_authentication();
    message.set_payload(Payload::SessionInfo(SessionInfo {
        authentication: Some(auth.clone()),
        generic_info: None,
    }));

    let stanza = to_proto(&message);
    let jingle = stanza_jingle(&stanza);
    assert!(jingle.has_session_info());
    let proto_info = match &jingle.action {
        Some(ftl::JingleMessage_ActionOneof::SessionInfo(info)) => info,
        _ => panic!("not a session-info"),
    };
    let proto_auth = proto_info.authentication.as_ref().expect("authentication");
    assert!(proto_auth.pairing_failed.is_none());

    let converted = from_proto(&stanza).expect("conversion");
    let converted_info = match converted.payload() {
        Payload::SessionInfo(info) => info,
        _ => panic!("not a session-info"),
    };
    verify_authentication(
        converted_info
            .authentication
            .as_ref()
            .expect("authentication"),
        &auth,
    );
}

#[test]
fn convert_session_info_verification_hash() {
    let mut message = base_message();
    message.message_id = "msg_info_004".to_string();
    message.sid = "crd_sess_987654321".to_string();
    let hash_str = "01234567890123456789012345678901";
    let auth = JingleAuthentication {
        verification_hash: hash_str.as_bytes().to_vec(),
        ..Default::default()
    };
    message.set_payload(Payload::SessionInfo(SessionInfo {
        authentication: Some(auth.clone()),
        generic_info: None,
    }));

    let stanza = to_proto(&message);
    let jingle = stanza_jingle(&stanza);
    assert!(jingle.has_session_info());
    let proto_info = match &jingle.action {
        Some(ftl::JingleMessage_ActionOneof::SessionInfo(info)) => info,
        _ => panic!("not a session-info"),
    };
    let proto_auth = proto_info.authentication.as_ref().expect("authentication");
    assert_eq!(
        proto_auth.verification_hash.as_deref(),
        Some(hash_str.as_bytes())
    );

    let converted = from_proto(&stanza).expect("conversion");
    let converted_info = match converted.payload() {
        Payload::SessionInfo(info) => info,
        _ => panic!("not a session-info"),
    };
    assert_eq!(
        converted_info
            .authentication
            .as_ref()
            .expect("authentication")
            .verification_hash,
        auth.verification_hash
    );
}

/// `SerializeToString` followed by `ParseFromString`.
fn wire_round_trip(stanza: &ftl::IqStanza) -> ftl::IqStanza {
    let bytes = WireMessage::encode(stanza);
    <ftl::IqStanza as WireMessage>::decode(&bytes).expect("parse")
}

fn session_accept_auth(stanza: &ftl::IqStanza) -> &ftl::Authentication {
    match &stanza_jingle(stanza).action {
        Some(ftl::JingleMessage_ActionOneof::SessionAccept(accept)) => {
            accept.authentication.as_ref().expect("authentication")
        }
        _ => panic!("not a session-accept"),
    }
}

fn session_info_auth(stanza: &ftl::IqStanza) -> &ftl::Authentication {
    match &stanza_jingle(stanza).action {
        Some(ftl::JingleMessage_ActionOneof::SessionInfo(info)) => {
            info.authentication.as_ref().expect("authentication")
        }
        _ => panic!("not a session-info"),
    }
}

#[test]
fn convert_session_accept_pairing_failed_with_spake_message() {
    let mut message = base_message();
    message.message_id = "msg_accept_pairing_failed".to_string();
    message.sid = "crd_sess_987654321".to_string();
    let auth = JingleAuthentication {
        method: Some(AuthenticationMethod::PairedSpake2Curve25519),
        spake_message: vec![0x05; 32],
        certificate: vec![0xBB; 32],
        pairing_error: "unknown-client-id".to_string(),
        ..Default::default()
    };
    message.description = Some(Box::new(ChromotingContentDescription::new(auth.clone())));
    message.set_payload(Payload::SessionAccept(empty_accept()));

    let stanza = to_proto(&message);
    let proto_auth = session_accept_auth(&stanza);
    assert_eq!(
        proto_auth.method,
        Some(ftl::AuthenticationMethod::AUTHENTICATION_METHOD_PAIRED_SPAKE2_CURVE25519)
    );
    assert_eq!(proto_auth.spake_message.as_deref(), Some(&[0x05; 32][..]));
    assert_eq!(proto_auth.certificate.as_deref(), Some(&[0xBB; 32][..]));
    assert_eq!(
        proto_auth
            .pairing_failed
            .as_ref()
            .and_then(|failed| failed.error.as_deref()),
        Some("unknown-client-id")
    );

    let wire_stanza = wire_round_trip(&stanza);
    let converted = from_proto(&wire_stanza).expect("conversion");
    let description = converted.description.as_ref().expect("description");
    assert!(!description.authentication().is_empty());
    assert_eq!(
        description.authentication().method,
        Some(AuthenticationMethod::PairedSpake2Curve25519)
    );
    assert_eq!(
        description.authentication().pairing_error,
        "unknown-client-id"
    );
    assert_eq!(
        description.authentication().spake_message,
        auth.spake_message
    );
    assert_eq!(description.authentication().certificate, auth.certificate);

    let converted_accept = match converted.payload() {
        Payload::SessionAccept(accept) => accept,
        _ => panic!("not a session-accept"),
    };
    let converted_auth = converted_accept
        .authentication
        .as_ref()
        .expect("authentication");
    assert_eq!(
        converted_auth.method,
        Some(AuthenticationMethod::PairedSpake2Curve25519)
    );
    assert_eq!(converted_auth.pairing_error, "unknown-client-id");
    assert_eq!(converted_auth.spake_message, auth.spake_message);
    assert_eq!(converted_auth.certificate, auth.certificate);
}

// Note: Live Chromium authenticators always attach pairing_error alongside the
// new PIN authenticator's spake_message. This test strictly exercises
// converter-level preservation when pairing_failed is the only populated field
// on Authentication.
#[test]
fn convert_session_info_standalone_pairing_failed() {
    let mut message = base_message();
    message.message_id = "msg_info_002c".to_string();
    message.sid = "crd_sess_987654321".to_string();
    let auth = JingleAuthentication {
        pairing_error: "invalid-shared-secret".to_string(),
        ..Default::default()
    };
    message.set_payload(Payload::SessionInfo(SessionInfo {
        authentication: Some(auth),
        generic_info: None,
    }));

    let stanza = to_proto(&message);
    let jingle = stanza_jingle(&stanza);
    assert!(jingle.has_session_info());
    let proto_auth = session_info_auth(&stanza);
    assert!(proto_auth.spake_message.is_none());
    assert_eq!(
        proto_auth
            .pairing_failed
            .as_ref()
            .and_then(|failed| failed.error.as_deref()),
        Some("invalid-shared-secret")
    );

    let wire_stanza = wire_round_trip(&stanza);
    let converted = from_proto(&wire_stanza).expect("conversion");
    let converted_info = match converted.payload() {
        Payload::SessionInfo(info) => info,
        _ => panic!("not a session-info"),
    };
    let converted_auth = converted_info
        .authentication
        .as_ref()
        .expect("authentication");
    assert!(!converted_auth.is_empty());
    assert!(converted_auth.spake_message.is_empty());
    assert_eq!(converted_auth.pairing_error, "invalid-shared-secret");
}

#[test]
fn convert_session_info_pairing_failed_with_spake_message() {
    let mut message = base_message();
    message.message_id = "msg_info_pairing_failed_spake".to_string();
    message.sid = "crd_sess_987654321".to_string();
    let auth = JingleAuthentication {
        spake_message: vec![0x07; 32],
        pairing_error: "invalid-shared-secret".to_string(),
        ..Default::default()
    };
    message.set_payload(Payload::SessionInfo(SessionInfo {
        authentication: Some(auth.clone()),
        generic_info: None,
    }));

    let stanza = to_proto(&message);
    assert!(stanza_jingle(&stanza).has_session_info());
    let proto_auth = session_info_auth(&stanza);
    assert_eq!(proto_auth.spake_message.as_deref(), Some(&[0x07; 32][..]));
    assert_eq!(
        proto_auth
            .pairing_failed
            .as_ref()
            .and_then(|failed| failed.error.as_deref()),
        Some("invalid-shared-secret")
    );

    let converted = from_proto(&stanza).expect("conversion");
    let converted_info = match converted.payload() {
        Payload::SessionInfo(info) => info,
        _ => panic!("not a session-info"),
    };
    let converted_auth = converted_info
        .authentication
        .as_ref()
        .expect("authentication");
    assert_eq!(converted_auth.spake_message, auth.spake_message);
    assert_eq!(converted_auth.pairing_error, "invalid-shared-secret");
}

#[test]
fn convert_session_info_pairing_failed_empty_error_uses_fallback() {
    let mut template = base_message();
    template.message_id = "msg_info_pairing_failed_empty".to_string();
    template.sid = "crd_sess_987654321".to_string();
    template.set_payload(Payload::SessionInfo(SessionInfo {
        authentication: None,
        generic_info: None,
    }));

    // 1. Submessage present with unset `error` field (`pairing_failed {}`).
    let mut unset_error_stanza = to_proto(&template);
    set_session_info_auth(
        &mut unset_error_stanza,
        ftl::Authentication {
            pairing_failed: Some(ftl::PairingFailed::default()),
            ..Default::default()
        },
    );
    let converted_unset = from_proto(&unset_error_stanza).expect("conversion");
    let unset_info = match converted_unset.payload() {
        Payload::SessionInfo(info) => info,
        _ => panic!("not a session-info"),
    };
    let unset_auth = unset_info.authentication.as_ref().expect("authentication");
    assert!(!unset_auth.is_empty());
    assert_eq!(
        unset_auth.pairing_error,
        JingleAuthentication::DEFAULT_PAIRING_ERROR
    );

    // 2. Submessage present with empty `error` string (`error: ""`).
    let mut empty_error_stanza = to_proto(&template);
    set_session_info_auth(
        &mut empty_error_stanza,
        ftl::Authentication {
            pairing_failed: Some(ftl::PairingFailed {
                error: Some(String::new()),
                unknown_fields: Vec::new(),
            }),
            ..Default::default()
        },
    );
    let converted_empty = from_proto(&empty_error_stanza).expect("conversion");
    let empty_info = match converted_empty.payload() {
        Payload::SessionInfo(info) => info,
        _ => panic!("not a session-info"),
    };
    let empty_auth = empty_info.authentication.as_ref().expect("authentication");
    assert!(!empty_auth.is_empty());
    assert_eq!(
        empty_auth.pairing_error,
        JingleAuthentication::DEFAULT_PAIRING_ERROR
    );
}

fn set_session_info_auth(stanza: &mut ftl::IqStanza, auth: ftl::Authentication) {
    match &mut stanza.payload {
        Some(ftl::IqStanza_PayloadOneof::Jingle(jingle)) => match &mut jingle.action {
            Some(ftl::JingleMessage_ActionOneof::SessionInfo(info)) => {
                info.authentication = Some(auth);
            }
            _ => panic!("not a session-info"),
        },
        _ => panic!("not a Jingle stanza"),
    }
}

const REALISTIC_BUNDLE_SDP: &str = concat!(
    "v=0\r\n",
    "o=- 4123456789012345 2 IN IP4 127.0.0.1\r\n",
    "s=-\r\n",
    "t=0 0\r\n",
    "a=group:BUNDLE 0 1 2\r\n",
    "a=msid-semantic: WMS\r\n",
    "m=audio 9 UDP/TLS/RTP/SAVPF 111\r\n",
    "c=IN IP4 0.0.0.0\r\n",
    "a=rtcp:9 IN IP4 0.0.0.0\r\n",
    "a=ice-ufrag:UFrG\r\n",
    "a=ice-pwd:PassWord1234567890ABCDEF\r\n",
    "a=fingerprint:sha-256 00:11:22:33:44:55:66:77:88:99:AA:BB:CC:DD:EE:FF\r\n",
    "a=setup:actpass\r\n",
    "a=mid:0\r\n",
    "a=sendrecv\r\n",
    "a=rtcp-mux\r\n",
    "a=rtpmap:111 opus/48000/2\r\n",
    "m=video 9 UDP/TLS/RTP/SAVPF 96\r\n",
    "c=IN IP4 0.0.0.0\r\n",
    "a=ice-ufrag:UFrG\r\n",
    "a=ice-pwd:PassWord1234567890ABCDEF\r\n",
    "a=fingerprint:sha-256 00:11:22:33:44:55:66:77:88:99:AA:BB:CC:DD:EE:FF\r\n",
    "a=setup:actpass\r\n",
    "a=mid:1\r\n",
    "a=rtpmap:96 VP9/90000\r\n",
    "m=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\n",
    "c=IN IP4 0.0.0.0\r\n",
    "a=ice-ufrag:UFrG\r\n",
    "a=ice-pwd:PassWord1234567890ABCDEF\r\n",
    "a=fingerprint:sha-256 00:11:22:33:44:55:66:77:88:99:AA:BB:CC:DD:EE:FF\r\n",
    "a=mid:2\r\n",
    "a=sctp-port:5000\r\n",
    "a=max-message-size:262144\r\n",
);

/// Parses `line` as the C++ test does with `webrtc::IceCandidate::Create`.
fn parse_candidate(mid: &str, mline: i32, line: &str) -> FakeCandidate {
    FakeCodec
        .create_candidate(mid, mline, line)
        .expect("valid candidate")
}

fn transport_of(message: &JingleMessage<FakeCandidate>) -> &JingleTransportInfo<FakeCandidate> {
    match message.payload() {
        Payload::JingleTransportInfo(transport) => transport,
        _ => panic!("not a transport-info"),
    }
}

fn proto_transport_of(stanza: &ftl::IqStanza) -> &ftl::TransportInfo {
    match &stanza_jingle(stanza).action {
        Some(ftl::JingleMessage_ActionOneof::TransportInfo(transport)) => transport,
        _ => panic!("not a transport-info"),
    }
}

#[test]
fn convert_transport_info_realistic_bundle_sdp_and_ice_batch() {
    let mut message = base_message();
    message.message_id = "msg_transport_005".to_string();
    message.sid = "crd_sess_987654321".to_string();
    let sdp = SessionDescription {
        r#type: SessionDescriptionType::Offer,
        sdp: REALISTIC_BUNDLE_SDP.to_string(),
        signature: vec![0x01, 0x02, 0x03, 0x04],
    };
    let candidate_defs = [
        ("0", 0, "candidate:1001 1 udp 2122260223 192.168.1.150 54321 typ host generation 0"),
        ("0", 0, "candidate:1002 1 udp 2122260222 2607:f8b0:4005:805::200e 54322 typ host generation 0"),
        ("1", 1, "candidate:1003 1 tcp 1518280447 192.168.1.150 9 typ host tcptype active generation 0"),
        ("1", 1, "candidate:2001 1 udp 1686052607 74.125.250.1 54321 typ srflx raddr 192.168.1.150 rport 54321 generation 0"),
        ("0", 0, "candidate:3001 1 udp 41885695 74.125.250.200 19302 typ relay raddr 74.125.250.1 rport 54321 generation 0"),
    ];
    let candidates = candidate_defs
        .iter()
        .map(|(mid, mline, line)| NamedCandidate {
            name: mid.to_string(),
            candidate: parse_candidate(mid, *mline, line),
            sdp_m_line_index: Some(*mline),
        })
        .collect();
    message.set_payload(Payload::JingleTransportInfo(JingleTransportInfo {
        candidates,
        session_description: Some(sdp.clone()),
    }));

    let stanza = to_proto(&message);
    assert!(stanza_jingle(&stanza).has_transport_info());
    assert_eq!(proto_transport_of(&stanza).candidates.len(), 5);

    let converted = from_proto(&stanza).expect("conversion");
    let converted_transport = transport_of(&converted);
    let converted_sdp = converted_transport
        .session_description
        .as_ref()
        .expect("session description");
    assert_eq!(converted_sdp.sdp, REALISTIC_BUNDLE_SDP);
    assert_eq!(converted_sdp.r#type, SessionDescriptionType::Offer);
    assert_eq!(converted_sdp.signature, sdp.signature);
    assert_eq!(converted_transport.candidates.len(), 5);
    assert_eq!(converted_transport.candidates[0].name, "0");
    assert_eq!(converted_transport.candidates[0].sdp_m_line_index, Some(0));
    assert_eq!(
        converted_transport.candidates[0].candidate.protocol(),
        "udp"
    );
    assert_eq!(converted_transport.candidates[2].name, "1");
    assert_eq!(converted_transport.candidates[2].sdp_m_line_index, Some(1));
    assert_eq!(
        converted_transport.candidates[2].candidate.protocol(),
        "tcp"
    );
    assert_eq!(converted_transport.candidates[3].name, "1");
    assert_eq!(converted_transport.candidates[3].sdp_m_line_index, Some(1));
    assert_eq!(
        converted_transport.candidates[3].candidate.candidate_type(),
        "srflx"
    );
    assert_eq!(converted_transport.candidates[4].name, "0");
    assert_eq!(converted_transport.candidates[4].sdp_m_line_index, Some(0));
    assert_eq!(
        converted_transport.candidates[4].candidate.candidate_type(),
        "relay"
    );
}

#[test]
fn convert_transport_info_initial_answer_with_signature() {
    let mut message = base_message();
    message.message_id = "msg_transport_006a".to_string();
    message.sid = "crd_sess_987654321".to_string();
    let sig_str = "signature_hmac_example_1234567890";
    let sdp = SessionDescription {
        r#type: SessionDescriptionType::Answer,
        sdp: concat!(
            "v=0\r\no=- 5123456789012345 2 IN IP4 127.0.0.1\r\ns=-\r\n",
            "t=0 0\r\na=group:BUNDLE 0 1 2\r\n",
            "m=audio 9 UDP/TLS/RTP/SAVPF 111\r\nc=IN IP4 0.0.0.0\r\n",
            "a=ice-ufrag:ClientUfrag123\r\n",
            "a=ice-pwd:ClientPassword1234567890\r\n",
            "a=fingerprint:sha-256 AA:BB:CC:DD:EE:FF:00:11:22:33:44:55:66:77:",
            "88:99:AA:BB:CC:DD:EE:FF:00:11:22:33:44:55:66:77:88:99\r\n",
            "a=setup:active\r\na=mid:0\r\na=sendrecv\r\na=rtcp-mux\r\n",
            "a=rtpmap:111 opus/48000/2\r\n",
        )
        .to_string(),
        signature: sig_str.as_bytes().to_vec(),
    };
    message.set_payload(Payload::JingleTransportInfo(JingleTransportInfo {
        candidates: Vec::new(),
        session_description: Some(sdp.clone()),
    }));

    let stanza = to_proto(&message);
    let proto_transport = proto_transport_of(&stanza);
    let proto_sdp = proto_transport
        .session_description
        .as_ref()
        .expect("session description");
    assert_eq!(
        proto_sdp.r#type,
        Some(ftl_webrtc::SessionDescription_SdpType::ANSWER)
    );
    assert_eq!(proto_sdp.signature.as_deref(), Some(sig_str.as_bytes()));

    let converted = from_proto(&stanza).expect("conversion");
    let converted_transport = transport_of(&converted);
    let converted_sdp = converted_transport
        .session_description
        .as_ref()
        .expect("session description");
    assert_eq!(converted_sdp.r#type, SessionDescriptionType::Answer);
    assert_eq!(converted_sdp.sdp, sdp.sdp);
    assert_eq!(converted_sdp.signature, sdp.signature);
}

#[test]
fn convert_transport_info_ice_restart_offer() {
    let mut message = base_message();
    message.message_id = "msg_restart_006b".to_string();
    message.sid = "crd_sess_987654321".to_string();
    let sdp = SessionDescription {
        r#type: SessionDescriptionType::Offer,
        sdp: concat!(
            "v=0\r\no=- 4123456789012345 3 IN IP4 127.0.0.1\r\ns=-\r\n",
            "t=0 0\r\na=group:BUNDLE 0 1 2\r\n",
            "m=audio 9 UDP/TLS/RTP/SAVPF 111\r\nc=IN IP4 0.0.0.0\r\n",
            "a=ice-ufrag:NewClientUfrag\r\n",
            "a=ice-pwd:NewClientPassword1234567890\r\n",
            "a=fingerprint:sha-256 00:11:22:33:44:55:66:77:88:99:AA:BB:CC:DD:",
            "EE:FF:00:11:22:33:44:55:66:77:88:99:AA:BB:CC:DD:EE:FF\r\n",
            "a=setup:actpass\r\na=mid:0\r\na=sendrecv\r\na=rtcp-mux\r\n",
            "a=rtpmap:111 opus/48000/2\r\n",
        )
        .to_string(),
        signature: Vec::new(),
    };
    let candidate = parse_candidate(
        "0",
        0,
        "candidate:5001 1 udp 2122260223 10.0.0.5 54321 typ host generation 1",
    );
    message.set_payload(Payload::JingleTransportInfo(JingleTransportInfo {
        candidates: vec![NamedCandidate {
            name: "0".to_string(),
            candidate,
            sdp_m_line_index: Some(0),
        }],
        session_description: Some(sdp.clone()),
    }));

    let stanza = to_proto(&message);
    let proto_transport = proto_transport_of(&stanza);
    let proto_sdp = proto_transport
        .session_description
        .as_ref()
        .expect("session description");
    assert_eq!(
        proto_sdp.r#type,
        Some(ftl_webrtc::SessionDescription_SdpType::OFFER)
    );
    assert_eq!(proto_transport.candidates.len(), 1);
    assert_eq!(proto_transport.candidates[0].sdp_mid.as_deref(), Some("0"));

    let converted = from_proto(&stanza).expect("conversion");
    let converted_transport = transport_of(&converted);
    let converted_sdp = converted_transport
        .session_description
        .as_ref()
        .expect("session description");
    assert_eq!(converted_sdp.r#type, SessionDescriptionType::Offer);
    assert_eq!(converted_sdp.sdp, sdp.sdp);
    assert_eq!(converted_transport.candidates.len(), 1);
    assert_eq!(converted_transport.candidates[0].name, "0");
    assert_eq!(converted_transport.candidates[0].sdp_m_line_index, Some(0));
}

#[test]
fn convert_transport_info_with_malformed_candidates() {
    let mut message = base_message();
    message.message_id = MESSAGE_ID.to_string();
    message.sid = SID.to_string();
    let sdp = SessionDescription {
        r#type: SessionDescriptionType::Offer,
        sdp: "test_sdp".to_string(),
        signature: Vec::new(),
    };
    let candidate = parse_candidate(
        "audio",
        0,
        "candidate:842163049 1 udp 16777215 127.0.0.1 12345 typ host",
    );
    message.set_payload(Payload::JingleTransportInfo(JingleTransportInfo {
        candidates: vec![NamedCandidate {
            name: "audio".to_string(),
            candidate,
            sdp_m_line_index: Some(0),
        }],
        session_description: Some(sdp),
    }));

    let mut stanza = to_proto(&message);
    // Now manually add malformed candidates to the proto stanza.
    let transport_info = match &mut stanza.payload {
        Some(ftl::IqStanza_PayloadOneof::Jingle(jingle)) => match &mut jingle.action {
            Some(ftl::JingleMessage_ActionOneof::TransportInfo(transport)) => transport,
            _ => panic!("not a transport-info"),
        },
        _ => panic!("not a Jingle stanza"),
    };
    // 1. Incomplete candidate (missing sdp_m_line_index).
    transport_info.candidates.push(ftl_webrtc::IceCandidate {
        candidate: Some("candidate:842163049 1 udp 16777215 127.0.0.1 12346 typ host".to_string()),
        sdp_mid: Some("video".to_string()),
        sdp_m_line_index: None,
        unknown_fields: Vec::new(),
    });
    // 2. Malformed candidate (invalid candidate string).
    transport_info.candidates.push(ftl_webrtc::IceCandidate {
        candidate: Some("invalid candidate string".to_string()),
        sdp_mid: Some("video".to_string()),
        sdp_m_line_index: Some(1),
        unknown_fields: Vec::new(),
    });

    let converted = from_proto(&stanza).expect("conversion");
    let converted_transport = transport_of(&converted);
    // Should only have the one valid candidate.
    assert_eq!(converted_transport.candidates.len(), 1);
    assert_eq!(converted_transport.candidates[0].name, "audio");
    assert_eq!(converted_transport.candidates[0].sdp_m_line_index, Some(0));
}

fn sender_stanza(stanza_type: &str) -> ftl::IqStanza {
    let mut stanza = ftl::IqStanza {
        id: Some(MESSAGE_ID.to_string()),
        ..Default::default()
    };
    stanza.sender = Some(ftl::JabberId {
        local_part: Some(TEST_SENDER_LOCAL.to_string()),
        domain_part: Some(TEST_SENDER_DOMAIN.to_string()),
        resource_part: Some(format!("{FTL_RESOURCE_PREFIX}{TEST_SENDER_REGISTRATION}")),
        unknown_fields: Vec::new(),
    });
    stanza.receiver = Some(ftl::JabberId {
        local_part: Some(TEST_RECEIVER_LOCAL.to_string()),
        domain_part: Some(TEST_RECEIVER_DOMAIN.to_string()),
        resource_part: Some(format!("{FTL_RESOURCE_PREFIX}{TEST_RECEIVER_REGISTRATION}")),
        unknown_fields: Vec::new(),
    });
    match stanza_type {
        "jingle" => {
            stanza.payload = Some(ftl::IqStanza_PayloadOneof::Jingle(ftl::JingleMessage {
                session_id: Some(SID.to_string()),
                action: Some(ftl::JingleMessage_ActionOneof::SessionInitiate(
                    ftl::SessionInitiate::default(),
                )),
                attachments: Vec::new(),
                unknown_fields: Vec::new(),
            }));
        }
        _ => {
            stanza.payload = Some(ftl::IqStanza_PayloadOneof::Reply(
                ftl::JingleReply::default(),
            ));
        }
    }
    stanza
}

const TEST_SENDER_LOCAL: &str = "user";
const TEST_SENDER_DOMAIN: &str = "test_domain.com";
const TEST_SENDER_EMAIL: &str = "user@test_domain.com";
const TEST_SENDER_REGISTRATION: &str = "00000000-1111-2222-3333-444444444444";
const TEST_RECEIVER_LOCAL: &str = "host";
const TEST_RECEIVER_DOMAIN: &str = "robot_domain.com";
const TEST_RECEIVER_EMAIL: &str = "host@robot_domain.com";
const TEST_RECEIVER_REGISTRATION: &str = "00000000-1111-2222-3333-555555555555";

#[test]
fn convert_incoming_split_sender() {
    let stanza = sender_stanza("jingle");
    let converted = from_proto(&stanza).expect("conversion");
    let expected_from =
        SignalingAddress::create_ftl_signaling_address(TEST_SENDER_EMAIL, TEST_SENDER_REGISTRATION)
            .id()
            .to_string();
    let expected_to = SignalingAddress::create_ftl_signaling_address(
        TEST_RECEIVER_EMAIL,
        TEST_RECEIVER_REGISTRATION,
    )
    .id()
    .to_string();
    assert_eq!(converted.from.id(), expected_from);
    assert_eq!(converted.to.id(), expected_to);
}

#[test]
fn convert_incoming_reply_split_sender() {
    let stanza = sender_stanza("reply");
    let mut converted = JingleMessageReply::default();
    assert!(jingle_message_reply_from_proto(&stanza, &mut converted));
    let expected_from =
        SignalingAddress::create_ftl_signaling_address(TEST_SENDER_EMAIL, TEST_SENDER_REGISTRATION)
            .id()
            .to_string();
    let expected_to = SignalingAddress::create_ftl_signaling_address(
        TEST_RECEIVER_EMAIL,
        TEST_RECEIVER_REGISTRATION,
    )
    .id()
    .to_string();
    assert_eq!(converted.from.id(), expected_from);
    assert_eq!(converted.to.id(), expected_to);
}

#[test]
fn convert_attachments_round_trip() {
    let mut message = base_message();
    message.message_id = MESSAGE_ID.to_string();
    message.sid = SID.to_string();
    message.set_payload(payload_initiate(empty_initiate()));
    message.attachments.push(Attachment {
        host_attributes: Some(HostAttributesAttachment {
            attribute: vec!["Debug-Build".to_string(), "HWEncoder".to_string()],
        }),
        host_config: None,
    });
    let mut settings = BTreeMap::new();
    settings.insert("Av1-Encoder-Speed".to_string(), "11".to_string());
    message.attachments.push(Attachment {
        host_attributes: None,
        host_config: Some(HostConfigAttachment { settings }),
    });

    let stanza = to_proto(&message);
    assert_eq!(stanza_jingle(&stanza).attachments.len(), 2);

    let converted = from_proto(&stanza).expect("conversion");
    assert_eq!(converted.attachments.len(), 2);
    let host_attributes = converted.attachments[0]
        .host_attributes
        .as_ref()
        .expect("host attributes");
    assert_eq!(host_attributes.attribute, vec!["Debug-Build", "HWEncoder"]);
    let host_config = converted.attachments[1]
        .host_config
        .as_ref()
        .expect("host config");
    assert_eq!(host_config.settings.len(), 1);
    assert_eq!(
        host_config
            .settings
            .get("Av1-Encoder-Speed")
            .map(String::as_str),
        Some("11")
    );
}

/// True when some element below `element` has the body text `text`.
fn has_body_text(element: &XmlElement, text: &str) -> bool {
    element.body_text() == text
        || element
            .elements()
            .iter()
            .any(|child| has_body_text(child, text))
}

#[test]
fn convert_host_attributes_attachment_splits_legacy_comma_joined_tokens() {
    let mut message = base_message();
    message.message_id = MESSAGE_ID.to_string();
    message.sid = SID.to_string();
    message.set_payload(Payload::SessionAccept(empty_accept()));

    let mut stanza = to_proto(&message);
    if let Some(ftl::IqStanza_PayloadOneof::Jingle(jingle)) = &mut stanza.payload {
        jingle.attachments.push(ftl::Attachment {
            attachment: Some(ftl::Attachment_AttachmentOneof::HostAttributes(
                ftl::HostAttributesAttachment {
                    attribute: vec![
                        "Debug-Build, HWEncoder ".to_string(),
                        "MultiProcessHost".to_string(),
                    ],
                    unknown_fields: Vec::new(),
                },
            )),
            unknown_fields: Vec::new(),
        });
    }

    let converted = from_proto(&stanza).expect("conversion");
    assert_eq!(converted.attachments.len(), 1);
    let host_attributes = converted.attachments[0]
        .host_attributes
        .as_ref()
        .expect("host attributes");
    assert_eq!(
        host_attributes.attribute,
        vec!["Debug-Build", "HWEncoder", "MultiProcessHost"]
    );
    let xml = jingle_message_to_xml(&converted, &FakeCodec);
    assert!(has_body_text(
        &xml,
        "Debug-Build,HWEncoder,MultiProcessHost"
    ));
}

// The C++ test casts 999 to the enum. A Rust enum cannot hold that value, so
// these three tests use the proto side instead: an unknown number that the
// proto holds converts to the unknown value on the Rust side.

#[test]
fn convert_unknown_terminate_reason() {
    let mut stanza = ftl::IqStanza {
        id: Some(MESSAGE_ID.to_string()),
        ..Default::default()
    };
    stanza.payload = Some(ftl::IqStanza_PayloadOneof::Jingle(ftl::JingleMessage {
        session_id: Some(SID.to_string()),
        action: Some(ftl::JingleMessage_ActionOneof::SessionTerminate(
            ftl::SessionTerminate {
                reason: Some(ftl::SessionTerminate_Reason(999)),
                error_code: None,
                error_details: None,
                error_location: None,
                unknown_fields: Vec::new(),
            },
        )),
        attachments: Vec::new(),
        unknown_fields: Vec::new(),
    }));
    stanza.sender = Some(ftl::JabberId {
        local_part: Some("from_user".to_string()),
        domain_part: Some("gmail.com".to_string()),
        resource_part: Some(FROM_REGISTRATION_ID.to_string()),
        unknown_fields: Vec::new(),
    });
    stanza.receiver = Some(ftl::JabberId {
        local_part: Some("to_user".to_string()),
        domain_part: Some("gmail.com".to_string()),
        resource_part: Some(TO_REGISTRATION_ID.to_string()),
        unknown_fields: Vec::new(),
    });
    let converted = from_proto(&stanza).expect("conversion");
    assert_eq!(converted.reason, SessionTerminateReason::UnknownReason);
    // The reverse direction: the unknown reason is sent as UNKNOWN_REASON.
    let mut message = base_message();
    message.reason = SessionTerminateReason::UnknownReason;
    message.set_payload(Payload::SessionTerminate(SessionTerminate {
        reason: SessionTerminateReason::UnknownReason,
        error_code: String::new(),
        error_details: String::new(),
        error_location: String::new(),
    }));
    let out = to_proto(&message);
    match &stanza_jingle(&out).action {
        Some(ftl::JingleMessage_ActionOneof::SessionTerminate(terminate)) => {
            assert_eq!(
                terminate.reason,
                Some(ftl::SessionTerminate_Reason::UNKNOWN_REASON)
            );
        }
        _ => panic!("not a session-terminate"),
    }
}

#[test]
fn convert_unknown_auth_method() {
    let auth_proto = ftl::Authentication {
        supported_methods: vec![ftl::AuthenticationMethod(999)],
        method: Some(ftl::AuthenticationMethod(999)),
        ..Default::default()
    };
    let mut stanza = ftl::IqStanza {
        id: Some(MESSAGE_ID.to_string()),
        ..Default::default()
    };
    stanza.payload = Some(ftl::IqStanza_PayloadOneof::Jingle(ftl::JingleMessage {
        session_id: Some(SID.to_string()),
        action: Some(ftl::JingleMessage_ActionOneof::SessionInitiate(
            ftl::SessionInitiate {
                initiator: None,
                authentication: Some(auth_proto),
                unknown_fields: Vec::new(),
            },
        )),
        attachments: Vec::new(),
        unknown_fields: Vec::new(),
    }));
    stanza.sender = Some(ftl::JabberId {
        local_part: Some("from_user".to_string()),
        domain_part: Some("gmail.com".to_string()),
        resource_part: Some(FROM_REGISTRATION_ID.to_string()),
        unknown_fields: Vec::new(),
    });
    stanza.receiver = Some(ftl::JabberId {
        local_part: Some("to_user".to_string()),
        domain_part: Some("gmail.com".to_string()),
        resource_part: Some(TO_REGISTRATION_ID.to_string()),
        unknown_fields: Vec::new(),
    });
    let converted = from_proto(&stanza).expect("conversion");
    let converted_auth = session_initiate_of(&converted)
        .and_then(|initiate| initiate.authentication.as_ref())
        .expect("authentication");
    assert_eq!(
        converted_auth.supported_methods,
        vec![AuthenticationMethod::Invalid]
    );
    assert_eq!(converted_auth.method, Some(AuthenticationMethod::Invalid));
}

#[test]
fn convert_unknown_sdp_type() {
    let proto_sdp = ftl_webrtc::SessionDescription {
        r#type: Some(ftl_webrtc::SessionDescription_SdpType(999)),
        sdp: Some("test_sdp".to_string()),
        signature: None,
        unknown_fields: Vec::new(),
    };
    let stanza = {
        let mut stanza = sender_stanza("jingle");
        if let Some(ftl::IqStanza_PayloadOneof::Jingle(jingle)) = &mut stanza.payload {
            jingle.action = Some(ftl::JingleMessage_ActionOneof::TransportInfo(
                ftl::TransportInfo {
                    candidates: Vec::new(),
                    session_description: Some(proto_sdp),
                    unknown_fields: Vec::new(),
                },
            ));
        }
        stanza
    };
    let converted = from_proto(&stanza).expect("conversion");
    let converted_sdp = transport_of(&converted)
        .session_description
        .as_ref()
        .expect("session description");
    assert_eq!(converted_sdp.r#type, SessionDescriptionType::Unspecified);
}

#[test]
fn convert_missing_headers() {
    let mut message = base_message();
    message.message_id = MESSAGE_ID.to_string();
    message.sid = String::new();
    message.set_payload(payload_initiate(empty_initiate()));

    let mut stanza = to_proto(&message);
    assert_eq!(
        expect_error(from_proto(&stanza)),
        "sid attribute is missing"
    );

    if let Some(ftl::IqStanza_PayloadOneof::Jingle(jingle)) = &mut stanza.payload {
        jingle.session_id = Some(SID.to_string());
    }
    stanza.sender = None;
    let error = expect_error(from_proto(&stanza));
    assert!(error.starts_with("Missing signaling address"));
}
