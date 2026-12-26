// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The tests of `remoting/signaling/jingle_data_structures_unittest.cc` that
//! parse or write XML: `SessionInitiateWebrtc`, `SessionAcceptWebrtc`,
//! `SessionTerminate`, `SessionInfo`, `MessageId`, `JingleMessageReplyTest.ToXml`,
//! `RemotingErrorCode`, `Attachment` and `AttachmentsMessage`.

use super::*;
use remoting_base_s1::errors::{error_code_to_string, ErrorCode};

/// The namespace of `xmlns` declarations, which `VerifyXml` skips.
const XMLNS_NAMESPACE: &str = "http://www.w3.org/2000/xmlns/";

use crate::signaling::jingle_data_structures::{
    ActionType, ErrorType, JingleMessage, JingleMessageReply, Payload, SessionTerminateReason,
};

/// Stands in for `webrtc::IceCandidate`. It keeps the candidate text as it
/// is, so the tests check the XML around a candidate, not its SDP syntax.
struct VerbatimCandidates;

impl WebrtcCandidateCodec<String> for VerbatimCandidates {
    fn create_candidate(
        &self,
        _sdp_mid: &str,
        _sdp_mline_index: i32,
        text: &str,
    ) -> Option<String> {
        Some(text.to_string())
    }

    fn candidate_to_string(
        &self,
        _name: &str,
        _sdp_m_line_index: i32,
        candidate: &String,
    ) -> String {
        candidate.clone()
    }
}

/// `VerifyXml(exp, val, error)`: the elements must have the same names, body
/// text and attributes, and the same children in the same order. The
/// namespace declarations are skipped.
fn verify_xml(exp: &XmlElement, val: &XmlElement) -> Result<(), String> {
    if exp.name() != val.name() {
        return Err(format!(
            "{:?} is expected, but {:?} found",
            exp.name(),
            val.name()
        ));
    }
    if exp.body_text() != val.body_text() {
        return Err(format!(
            "{:?} is expected, but {:?} found in <{}>",
            exp.body_text(),
            val.body_text(),
            exp.name().local_part()
        ));
    }

    let is_declaration =
        |name: &QName| name.namespace() == XMLNS_NAMESPACE || *name == QName::new("", "xmlns");
    for exp_attr in exp.attrs() {
        if is_declaration(&exp_attr.name) {
            continue;
        }
        if val.attr(&exp_attr.name) != exp_attr.value {
            return Err(format!(
                "In <{}> attribute {} is expected to be set to {}",
                exp.name().local_part(),
                exp_attr.name.local_part(),
                exp_attr.value
            ));
        }
    }
    for val_attr in val.attrs() {
        if is_declaration(&val_attr.name) {
            continue;
        }
        if exp.attr(&val_attr.name) != val_attr.value {
            return Err(format!(
                "In <{}> unexpected attribute {}",
                exp.name().local_part(),
                val_attr.name.local_part()
            ));
        }
    }

    let exp_children = exp.elements();
    let val_children = val.elements();
    for (exp_child, val_child) in exp_children.iter().zip(val_children.iter()) {
        verify_xml(exp_child, val_child)?;
    }
    if exp_children.len() > val_children.len() {
        return Err(format!(
            "<{:?}> is expected, but not found",
            exp_children[val_children.len()].name()
        ));
    }
    if val_children.len() > exp_children.len() {
        return Err(format!(
            "Unexpected <{:?}> found",
            val_children[exp_children.len()].name()
        ));
    }
    Ok(())
}

/// `ParseFormatAndCompare`: parses the message, writes it back, and checks
/// that the XML is the same.
fn parse_format_and_compare(message_text: &str) -> JingleMessage<String> {
    let source = XmlElement::for_str(message_text).expect("the test XML is well formed");
    assert!(is_jingle_message(&source));

    let mut message = JingleMessage::default();
    let mut error = String::new();
    assert!(
        jingle_message_from_xml(&source, &mut message, &VerbatimCandidates, &mut error),
        "{error}"
    );

    let formatted = jingle_message_to_xml(&message, &VerbatimCandidates);
    if let Err(error) = verify_xml(&source, &formatted) {
        panic!("{error}");
    }
    message
}

fn parse_message(message_text: &str) -> JingleMessage<String> {
    let source = XmlElement::for_str(message_text).expect("the test XML is well formed");
    let mut message = JingleMessage::default();
    let mut error = String::new();
    assert!(
        jingle_message_from_xml(&source, &mut message, &VerbatimCandidates, &mut error),
        "{error}"
    );
    message
}

#[test]
fn session_initiate_webrtc() {
    let text = "<iq to='user@gmail.com/chromoting016DBB07' type='set' \
        from='user@gmail.com/chromiumsy5C6A652D' xmlns='jabber:client'>\
        <jingle xmlns='urn:xmpp:jingle:1' action='session-initiate' sid='2227053353' \
        initiator='user@gmail.com/chromiumsy5C6A652D'>\
        <content name='chromoting' creator='initiator'>\
        <description xmlns='google:remoting'><authentication>\
        <spake-message>RmFrZSBhdXRoIHRva2VuCg==</spake-message>\
        </authentication></description>\
        <transport xmlns='google:remoting:webrtc' />\
        </content></jingle></iq>";

    let message = parse_format_and_compare(text);

    assert_eq!(message.action(), ActionType::SessionInitiate);
}

#[test]
fn session_accept_webrtc() {
    let text = "<cli:iq from='user@gmail.com/chromoting016DBB07' \
        to='user@gmail.com/chromiumsy5C6A652D' type='set' xmlns:cli='jabber:client'>\
        <jingle action='session-accept' sid='2227053353' xmlns='urn:xmpp:jingle:1'>\
        <content creator='initiator' name='chromoting'>\
        <description xmlns='google:remoting'><authentication>\
        <certificate>MIICpjCCAY6gW0Cert0TANBgkqhkiG9w0BAQUFA=</certificate>\
        </authentication></description>\
        <transport xmlns='google:remoting:webrtc' />\
        </content></jingle></cli:iq>";

    let message = parse_format_and_compare(text);

    assert_eq!(message.action(), ActionType::SessionAccept);
}

#[test]
fn session_terminate() {
    let text = "<cli:iq from='user@gmail.com/chromoting016DBB07' \
        to='user@gmail.com/chromiumsy5C6A652D' type='set' xmlns:cli='jabber:client'>\
        <jingle action='session-terminate' sid='2227053353' xmlns='urn:xmpp:jingle:1'>\
        <reason><success/></reason>\
        </jingle></cli:iq>";

    let message = parse_format_and_compare(text);

    assert_eq!(message.action(), ActionType::SessionTerminate);
}

#[test]
fn session_info() {
    let text = "<cli:iq from='user@gmail.com/chromoting016DBB07' \
        to='user@gmail.com/chromiumsy5C6A652D' type='set' xmlns:cli='jabber:client'>\
        <jingle action='session-info' sid='2227053353' xmlns='urn:xmpp:jingle:1'>\
        <test-info>TestMessage</test-info>\
        </jingle></cli:iq>";

    let message = parse_format_and_compare(text);

    assert_eq!(message.action(), ActionType::SessionInfo);
    let Payload::SessionInfo(session_info) = message.payload() else {
        panic!("the payload is not a session-info");
    };
    let generic_info = session_info
        .generic_info
        .as_ref()
        .expect("the generic info is set");
    assert_eq!(generic_info.name, "test-info");
    assert_eq!(generic_info.namespace_uri, "urn:xmpp:jingle:1");
    assert_eq!(generic_info.body, "TestMessage");
}

#[test]
fn message_id() {
    let text = "<iq to='user@gmail.com/chromoting016DBB07' id='test_id' type='set' \
        from='user@gmail.com/chromiumsy5C6A652D' xmlns='jabber:client'>\
        <jingle xmlns='urn:xmpp:jingle:1' action='session-info' sid='2227053353'>\
        <test-info>TestMessage</test-info>\
        </jingle></iq>";

    let message = parse_format_and_compare(text);

    assert_eq!(message.message_id, "test_id");
}

#[test]
fn reply_to_xml() {
    let incoming1 = "<cli:iq from='user@gmail.com/chromoting016DBB07' id='4' \
        to='user@gmail.com/chromiumsy5C6A652D' type='set' xmlns:cli='jabber:client'>\
        <jingle action='session-terminate' sid='2227053353' xmlns='urn:xmpp:jingle:1'>\
        <reason><success/></reason>\
        </jingle></cli:iq>";
    let incoming2 = "<cli:iq from='remoting@bot.talk.google.com' id='4' \
        to='user@gmail.com/chromoting_ftl_5C6A652D' type='set' xmlns:cli='jabber:client'>\
        <jingle action='session-terminate' sid='2227053353' xmlns='urn:xmpp:jingle:1'>\
        <reason><success/></reason>\
        </jingle></cli:iq>";
    let terminate_to_chromoting = "<jingle action='session-terminate' sid='2227053353' \
        xmlns='urn:xmpp:jingle:1'><reason><success/></reason></jingle>";
    let terminate_to_bot = "<jingle action='session-terminate' sid='2227053353' \
        xmlns='urn:xmpp:jingle:1'><reason><success/></reason></jingle>";
    let to_chromoting = "to='user@gmail.com/chromoting016DBB07'";
    let to_bot = "to='remoting@bot.talk.google.com'";

    // (error, error text, expected XML, incoming message).
    let cases: [(Option<ErrorType>, &str, String, &str); 8] = [
        (
            Some(ErrorType::BadRequest),
            "",
            format!(
                "<iq xmlns='jabber:client' {to_chromoting} id='4' type='error'>\
                {terminate_to_chromoting}\
                <error type='modify'><bad-request/></error></iq>"
            ),
            incoming1,
        ),
        (
            Some(ErrorType::BadRequest),
            "ErrorText",
            format!(
                "<iq xmlns='jabber:client' {to_chromoting} id='4' type='error'>\
                {terminate_to_chromoting}\
                <error type='modify'><bad-request/>\
                <text xml:lang='en'>ErrorText</text></error></iq>"
            ),
            incoming1,
        ),
        (
            Some(ErrorType::NotImplemented),
            "",
            format!(
                "<iq xmlns='jabber:client' {to_chromoting} id='4' type='error'>\
                {terminate_to_chromoting}\
                <error type='cancel'><feature-bad-request/></error></iq>"
            ),
            incoming1,
        ),
        (
            Some(ErrorType::InvalidSid),
            "",
            format!(
                "<iq xmlns='jabber:client' {to_chromoting} id='4' type='error'>\
                {terminate_to_chromoting}\
                <error type='modify'><item-not-found/>\
                <text xml:lang='en'>Invalid SID</text></error></iq>"
            ),
            incoming1,
        ),
        (
            Some(ErrorType::InvalidSid),
            "ErrorText",
            format!(
                "<iq xmlns='jabber:client' {to_chromoting} id='4' type='error'>\
                {terminate_to_chromoting}\
                <error type='modify'><item-not-found/>\
                <text xml:lang='en'>ErrorText</text></error></iq>"
            ),
            incoming1,
        ),
        (
            Some(ErrorType::UnexpectedRequest),
            "",
            format!(
                "<iq xmlns='jabber:client' {to_chromoting} id='4' type='error'>\
                {terminate_to_chromoting}\
                <error type='modify'><unexpected-request/></error></iq>"
            ),
            incoming1,
        ),
        (
            Some(ErrorType::InvalidSid),
            "ErrorText",
            format!(
                "<iq xmlns='jabber:client' {to_bot} id='4' type='error'>\
                {terminate_to_bot}\
                <error type='modify'><item-not-found/>\
                <text xml:lang='en'>ErrorText</text></error></iq>"
            ),
            incoming2,
        ),
        (
            None,
            "",
            format!(
                "<iq xmlns='jabber:client' {to_bot} id='4' type='result'>\
                <jingle xmlns='urn:xmpp:jingle:1'/></iq>"
            ),
            incoming2,
        ),
    ];

    for (index, (error, error_text, expected_text, incoming_message)) in cases.iter().enumerate() {
        let incoming = XmlElement::for_str(incoming_message).expect("the incoming XML parses");
        let reply_msg = match error {
            Some(error) => JingleMessageReply::with_error_and_text(*error, error_text),
            None => JingleMessageReply::default(),
        };
        let reply = jingle_message_reply_to_xml_for_request(&reply_msg, &incoming);

        let expected = XmlElement::for_str(expected_text).expect("the expected XML parses");
        if let Err(error) = verify_xml(&expected, &reply) {
            panic!("case {index}: {error}");
        }
    }
}

#[test]
fn remoting_error_code() {
    const ALL_ERROR_CODES: [ErrorCode; 33] = [
        ErrorCode::Ok,
        ErrorCode::PeerIsOffline,
        ErrorCode::SessionRejected,
        ErrorCode::IncompatibleProtocol,
        ErrorCode::AuthenticationFailed,
        ErrorCode::InvalidAccount,
        ErrorCode::ChannelConnectionError,
        ErrorCode::SignalingError,
        ErrorCode::SignalingTimeout,
        ErrorCode::HostOverload,
        ErrorCode::MaxSessionLength,
        ErrorCode::HostConfigurationError,
        ErrorCode::UnknownError,
        ErrorCode::ElevationError,
        ErrorCode::HostCertificateError,
        ErrorCode::HostRegistrationError,
        ErrorCode::ExistingAdminSession,
        ErrorCode::AuthzPolicyCheckFailed,
        ErrorCode::DisallowedByPolicy,
        ErrorCode::LocationAuthzPolicyCheckFailed,
        ErrorCode::UnauthorizedAccount,
        ErrorCode::ReauthzPolicyCheckFailed,
        ErrorCode::NoCommonAuthMethod,
        ErrorCode::LoginScreenNotSupported,
        ErrorCode::SessionPoliciesChanged,
        ErrorCode::UnexpectedAuthenticatorError,
        ErrorCode::InvalidState,
        ErrorCode::InvalidArgument,
        ErrorCode::NetworkFailure,
        ErrorCode::OperationTimeout,
        ErrorCode::SoftwareUpgraded,
        ErrorCode::LocalSessionRunning,
        ErrorCode::UncurtainedSession,
    ];

    let begin = "<cli:iq from='user@gmail.com/chromoting016DBB07' \
        to='user@gmail.com/chromiumsy5C6A652D' type='set' xmlns:cli='jabber:client'>\
        <jingle action='session-terminate' sid='2227053353' xmlns='urn:xmpp:jingle:1'>\
        <reason><decline/></reason>\
        <gr:error-code xmlns:gr='google:remoting'>";
    let end = "</gr:error-code></jingle></cli:iq>";

    for error in ALL_ERROR_CODES {
        let text = format!("{begin}{}{end}", error_code_to_string(error));
        let message = if error == ErrorCode::UnknownError {
            // UNKNOWN_ERROR is not written to XML, so only the parse is checked.
            parse_message(&text)
        } else {
            parse_format_and_compare(&text)
        };

        assert_eq!(message.action(), ActionType::SessionTerminate);
        assert_eq!(message.reason, SessionTerminateReason::Decline);
        assert_eq!(message.error_code, error);
    }
}

#[test]
fn attachment() {
    let text = "<gr:attachments xmlns:gr='google:remoting'>\
        <gr:host-attributes>Debug-Build,ChromeBrand,Win10+</gr:host-attributes>\
        <gr:host-configuration>Detect-Updated-Region:true,SomeOtherSetting:Value\
        </gr:host-configuration>\
        <gr:unrecognized-tag>Some value</gr:unrecognized-tag>\
        </gr:attachments>";

    let source = XmlElement::for_str(text).expect("the test XML is well formed");
    let mut attachment = Attachment::default();
    assert!(attachment_from_xml(&source, &mut attachment));

    let host_attributes = attachment
        .host_attributes
        .as_ref()
        .expect("the host attributes are set");
    assert_eq!(
        host_attributes.attribute,
        ["Debug-Build", "ChromeBrand", "Win10+"]
    );

    let host_config = attachment
        .host_config
        .as_ref()
        .expect("the host configuration is set");
    assert_eq!(host_config.settings.len(), 2);
    assert_eq!(host_config.settings["Detect-Updated-Region"], "true");
    assert_eq!(host_config.settings["SomeOtherSetting"], "Value");

    // The unrecognized tag is lost.
    let formatted = attachment_to_xml(&attachment);
    assert!(formatted
        .first_named(&QName::new("google:remoting", "host-attributes"))
        .is_some());
    assert!(formatted
        .first_named(&QName::new("google:remoting", "host-configuration"))
        .is_some());
    assert!(formatted
        .first_named(&QName::new("google:remoting", "unrecognized-tag"))
        .is_none());
}

#[test]
fn attachments_message() {
    // The attachments come first in the jingle element, as the converter
    // writes them.
    let template = "<cli:iq from='user@gmail.com/chromoting016DBB07' \
        to='user@gmail.com/chromiumsy5C6A652D' type='set' xmlns:cli='jabber:client'>\
        <jingle action='$1' sid='2227053353' xmlns='urn:xmpp:jingle:1'>\
        <gr:attachments xmlns:gr='google:remoting'>\
        <gr:host-attributes>Debug-Build</gr:host-attributes>\
        </gr:attachments>$2</jingle></cli:iq>";

    let initiate_content = "<content creator='initiator' name='chromoting'>\
        <description xmlns='google:remoting'><authentication>\
        <spake-message>RmFrZSBhdXRoIHRva2VuCg==</spake-message>\
        </authentication></description>\
        <transport xmlns='google:remoting:webrtc' /></content>";
    let transport_content = "<content name='chromoting' creator='initiator'>\
        <transport xmlns='google:remoting:webrtc'>\
        <candidate sdpMid='event' sdpMLineIndex='0'>\
        candidate:1 1 udp 2122194688 172.23.164.186 59089 typ host generation 0\
        </candidate></transport></content>";

    let cases = [
        (ActionType::SessionInitiate, initiate_content),
        (ActionType::SessionAccept, initiate_content),
        (ActionType::SessionTerminate, "<reason><success/></reason>"),
        (
            ActionType::SessionInfo,
            "<test-info>test-message</test-info>",
        ),
        (ActionType::TransportInfo, transport_content),
    ];

    for (action_type, extra) in cases {
        let name = JingleMessage::<String>::get_action_name(action_type);
        let text = template.replace("$1", name).replace("$2", extra);

        let message = parse_format_and_compare(&text);

        assert_eq!(message.action(), action_type);
        assert_eq!(message.attachments.len(), 1);
        let host_attributes = message.attachments[0]
            .host_attributes
            .as_ref()
            .expect("the host attributes are set");
        assert_eq!(host_attributes.attribute, ["Debug-Build"]);
    }
}

#[test]
fn xml_for_str_rejects_malformed_text() {
    assert!(XmlElement::for_str("<a>").is_none());
    assert!(XmlElement::for_str("<a></b>").is_none());
    assert!(XmlElement::for_str("<a/><b/>").is_none());
    assert!(XmlElement::for_str("<a x=1/>").is_none());
    assert!(XmlElement::for_str("<a>&unknown;</a>").is_none());
    assert!(XmlElement::for_str("<!DOCTYPE a><a/>").is_none());
    let nested = format!("{}{}", "<a>".repeat(300), "</a>".repeat(300));
    assert!(XmlElement::for_str(&nested).is_none());
}

#[test]
fn xml_for_str_decodes_entities_and_namespaces() {
    let element = XmlElement::for_str("<p:a xmlns:p='urn:p' b='x&amp;y'>1&lt;2</p:a>")
        .expect("the text is well formed");
    assert_eq!(element.name(), &QName::new("urn:p", "a"));
    assert_eq!(element.attr(&QName::new("", "b")), "x&y");
    assert_eq!(element.body_text(), "1<2");
}

#[test]
fn xml_contains_dtd_ignores_case() {
    assert!(xml_contains_dtd("<!doctype note>"));
    assert!(xml_contains_dtd("<a>\0<!DOCTYPE x></a>"));
    assert!(!xml_contains_dtd("<a>DOCTYPE</a>"));
}
