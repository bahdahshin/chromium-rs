// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/signaling/jingle_message_xml_converter.h` and `.cc`.
//!
//! The C++ file works on libjingle's `XmlElement`, which is not in the tree.
//! This module has its own small element type, [`XmlElement`], with qualified
//! names and attributes, and a parser for the XML that the Jingle messages use
//! ([`XmlElement::for_str`]). The parser follows the namespace rules of XML:
//! an unprefixed element takes the default namespace in scope, an unprefixed
//! attribute has no namespace, and `xml:` attributes have the XML namespace.
//! `xmlns` declarations are not kept as attributes, since the C++ comparisons
//! skip them.
//!
//! The webrtc candidate parsing (`webrtc::IceCandidate`) is not ported. The
//! caller supplies it as the trait [`WebrtcCandidateCodec`]. The class
//! `ContentDescription` of `content_description.h` is taken as the trait
//! [`ContentDescription`], and [`ChromotingContentDescription`] is the class
//! that the parser builds from a `<description>` element.
//!
//! The C++ functions take `JingleMessage` as `remoting::JingleMessage`. Here
//! they are generic over `C`, the type of `webrtc::Candidate`, like the data
//! structures of [`super::jingle_data_structures`].

use chromium_base::strings::trim_ascii_whitespace;
use chromium_base::strings::{base64_decode, base64_encode, string_to_int};
use remoting_base_s1::authentication_method::{
    authentication_method_to_string, parse_authentication_method_string, AuthenticationMethod,
};
use remoting_base_s1::errors::{error_code_to_string, parse_error_code, ErrorCode};
use remoting_base_s1::name_value_map::{name_to_value, value_to_name_unchecked, NameMapElement};
use remoting_signaling_4::signaling_address::{Direction, SignalingAddress};

use super::jingle_data_structures::{
    ActionType, Attachment, ContentDescription, ErrorType, GenericInfo, HostAttributesAttachment,
    HostConfigAttachment, JingleAuthentication, JingleMessage, JingleMessageReply,
    JingleTransportInfo, NamedCandidate, PairingInfo, Payload, ReplyType, SessionAccept,
    SessionDescription, SessionDescriptionType, SessionInfo, SessionInitiate, SessionTerminate,
    SessionTerminateReason,
};

/// `kJabberNamespace`.
const JABBER_NAMESPACE: &str = "jabber:client";
/// `kJingleNamespace`.
const JINGLE_NAMESPACE: &str = "urn:xmpp:jingle:1";
/// `kXmlNamespace`: the namespace of `xml:` attributes.
const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";
/// `kChromotingXmlNamespace` of `remoting/base/constants.cc`.
const CHROMOTING_XML_NAMESPACE: &str = "google:remoting";
/// `kWebrtcTransportNamespace`.
const WEBRTC_TRANSPORT_NAMESPACE: &str = "google:remoting:webrtc";
/// `ContentDescription::kChromotingContentName`.
const CHROMOTING_CONTENT_NAME: &str = "chromoting";

/// The most nested elements that the parser accepts. The input comes from the
/// network, so the parser must not recurse without a limit.
const MAX_PARSE_DEPTH: usize = 256;

/// `kActionTypes` of the converter.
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

/// `kReasons` of the converter. `UnknownReason` and `Unspecified` have no name.
const REASONS: [NameMapElement<SessionTerminateReason>; 7] = [
    NameMapElement {
        value: SessionTerminateReason::Success,
        name: "success",
    },
    NameMapElement {
        value: SessionTerminateReason::Decline,
        name: "decline",
    },
    NameMapElement {
        value: SessionTerminateReason::Cancel,
        name: "cancel",
    },
    NameMapElement {
        value: SessionTerminateReason::Expired,
        name: "expired",
    },
    NameMapElement {
        value: SessionTerminateReason::GeneralError,
        name: "general-error",
    },
    NameMapElement {
        value: SessionTerminateReason::FailedApplication,
        name: "failed-application",
    },
    NameMapElement {
        value: SessionTerminateReason::IncompatibleParameters,
        name: "incompatible-parameters",
    },
];

/// A qualified XML name: a namespace URI and a local part. This is libjingle's
/// `QName`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QName {
    namespace: String,
    local_part: String,
}

impl QName {
    /// `QName(namespace, local_part)`.
    pub fn new(namespace: &str, local_part: &str) -> Self {
        Self {
            namespace: namespace.to_string(),
            local_part: local_part.to_string(),
        }
    }

    /// `QName::Namespace()`: empty for a name without a namespace.
    pub fn namespace(&self) -> &str {
        &self.namespace
    }

    /// `QName::LocalPart()`.
    pub fn local_part(&self) -> &str {
        &self.local_part
    }
}

/// An attribute of an [`XmlElement`]: `XmlAttr` in libjingle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XmlAttr {
    /// The qualified name of the attribute.
    pub name: QName,
    /// The value, with the entity references decoded.
    pub value: String,
}

/// An XML element: libjingle's `XmlElement`. It holds its attributes, its
/// child elements and the text of its body.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct XmlElement {
    name: QName,
    attrs: Vec<XmlAttr>,
    elements: Vec<XmlElement>,
    body: String,
}

impl XmlElement {
    /// `XmlElement(name)`: an element without attributes, children or text.
    pub fn new(name: QName) -> Self {
        Self {
            name,
            ..Self::default()
        }
    }

    /// `XmlElement::ForStr(text)`: parses one element. Returns `None` if the
    /// text is not well formed. Whitespace, comments and an `<?xml?>`
    /// declaration may come before and after the element. A DTD is rejected.
    pub fn for_str(text: &str) -> Option<XmlElement> {
        let mut parser = Parser { text, pos: 0 };
        parser.skip_misc()?;
        let root = parser.parse_element(&[], 0)?;
        parser.skip_misc()?;
        if parser.pos != text.len() {
            return None;
        }
        Some(root)
    }

    /// `XmlElement::Name()`.
    pub fn name(&self) -> &QName {
        &self.name
    }

    /// `XmlElement::FirstAttr()` and `NextAttr()`, in document order.
    pub fn attrs(&self) -> &[XmlAttr] {
        &self.attrs
    }

    /// `XmlElement::Attr(name)`: the value, or the empty string if the
    /// attribute is not set.
    pub fn attr(&self, name: &QName) -> &str {
        self.attrs
            .iter()
            .find(|attr| attr.name == *name)
            .map_or("", |attr| attr.value.as_str())
    }

    /// `XmlElement::SetAttr(name, value)`: replaces the value if it is set.
    pub fn set_attr(&mut self, name: QName, value: &str) {
        match self.attrs.iter_mut().find(|attr| attr.name == name) {
            Some(attr) => attr.value = value.to_string(),
            None => self.attrs.push(XmlAttr {
                name,
                value: value.to_string(),
            }),
        }
    }

    /// `XmlElement::BodyText()`: the text of the body.
    pub fn body_text(&self) -> &str {
        &self.body
    }

    /// `XmlElement::SetBodyText(text)`.
    pub fn set_body_text(&mut self, text: &str) {
        self.body = text.to_string();
    }

    /// `XmlElement::AddElement(child)`.
    pub fn add_element(&mut self, child: XmlElement) {
        self.elements.push(child);
    }

    /// The child elements in document order.
    pub fn elements(&self) -> &[XmlElement] {
        &self.elements
    }

    /// `XmlElement::FirstElement()`.
    pub fn first_element(&self) -> Option<&XmlElement> {
        self.elements.first()
    }

    /// `XmlElement::FirstNamed(name)`.
    pub fn first_named(&self, name: &QName) -> Option<&XmlElement> {
        self.elements.iter().find(|element| element.name == *name)
    }

    /// `FirstNamed(name)` followed by `NextNamed(name)`: all the children
    /// with this name, in document order.
    pub fn named_elements(&self, name: &QName) -> Vec<&XmlElement> {
        self.elements
            .iter()
            .filter(|element| element.name == *name)
            .collect()
    }
}

/// Decodes the five predefined entities and the character references.
/// Returns `None` for a reference that is not closed or not known.
fn decode_entities(raw: &str) -> Option<String> {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(rest.get(..amp)?);
        let after = rest.get(amp + 1..)?;
        let semi = after.find(';')?;
        let entity = after.get(..semi)?;
        let decoded = match entity {
            "lt" => '<',
            "gt" => '>',
            "amp" => '&',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let code = match entity.strip_prefix("#x") {
                    Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                    None => entity.strip_prefix('#')?.parse::<u32>().ok()?,
                };
                char::from_u32(code)?
            }
        };
        out.push(decoded);
        rest = after.get(semi + 1..)?;
    }
    out.push_str(rest);
    Some(out)
}

/// The parser state: the text and the position in bytes. The position is
/// always on a character boundary.
struct Parser<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.pos).copied()
    }

    fn starts_with(&self, prefix: &str) -> bool {
        self.text
            .as_bytes()
            .get(self.pos..)
            .is_some_and(|rest| rest.starts_with(prefix.as_bytes()))
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.pos += 1;
        }
    }

    fn expect(&mut self, byte: u8) -> Option<()> {
        if self.peek()? == byte {
            self.pos += 1;
            Some(())
        } else {
            None
        }
    }

    /// Reads up to `delimiter` and moves past it.
    fn read_until(&mut self, delimiter: &str) -> Option<&'a str> {
        let rest = self.text.get(self.pos..)?;
        let end = rest.find(delimiter)?;
        let value = rest.get(..end)?;
        self.pos += end + delimiter.len();
        Some(value)
    }

    /// Reads an ASCII name.
    fn read_name(&mut self) -> Option<&'a str> {
        let start = self.pos;
        while let Some(byte) = self.peek() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b':') {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return None;
        }
        self.text.get(start..self.pos)
    }

    /// Skips whitespace, comments and processing instructions, such as the
    /// XML declaration. A DTD is not skipped, so it makes the parse fail.
    fn skip_misc(&mut self) -> Option<()> {
        loop {
            self.skip_whitespace();
            if self.starts_with("<?") {
                self.pos += 2;
                self.read_until("?>")?;
            } else if self.starts_with("<!--") {
                self.pos += 4;
                self.read_until("-->")?;
            } else {
                return Some(());
            }
        }
    }

    /// Parses one element. `scopes` holds the namespace declarations of the
    /// enclosing elements, as (prefix, URI) pairs. The empty prefix is the
    /// default namespace.
    fn parse_element(&mut self, scopes: &[(String, String)], depth: usize) -> Option<XmlElement> {
        if depth > MAX_PARSE_DEPTH {
            return None;
        }
        self.expect(b'<')?;
        let raw_name = self.read_name()?;
        let mut declarations: Vec<(String, String)> = Vec::new();
        let mut raw_attrs: Vec<(&'a str, String)> = Vec::new();
        loop {
            self.skip_whitespace();
            match self.peek()? {
                b'/' | b'>' => break,
                _ => {
                    let attr_name = self.read_name()?;
                    self.skip_whitespace();
                    self.expect(b'=')?;
                    self.skip_whitespace();
                    let quote = self.peek()?;
                    let delimiter = match quote {
                        b'"' => "\"",
                        b'\'' => "'",
                        _ => return None,
                    };
                    self.pos += 1;
                    let value = decode_entities(self.read_until(delimiter)?)?;
                    if attr_name == "xmlns" {
                        declarations.push((String::new(), value));
                    } else if let Some(prefix) = attr_name.strip_prefix("xmlns:") {
                        declarations.push((prefix.to_string(), value));
                    } else {
                        raw_attrs.push((attr_name, value));
                    }
                }
            }
        }

        let mut scope = scopes.to_vec();
        scope.extend(declarations);
        let name = resolve_name(raw_name, &scope, true)?;
        let mut attrs = Vec::with_capacity(raw_attrs.len());
        for (raw, value) in raw_attrs {
            let name = resolve_name(raw, &scope, false)?;
            attrs.push(XmlAttr { name, value });
        }
        let mut element = XmlElement {
            name,
            attrs,
            ..XmlElement::default()
        };

        if self.starts_with("/>") {
            self.pos += 2;
            return Some(element);
        }
        self.expect(b'>')?;
        loop {
            if self.starts_with("</") {
                self.pos += 2;
                if self.read_name()? != raw_name {
                    return None;
                }
                self.skip_whitespace();
                self.expect(b'>')?;
                return Some(element);
            } else if self.starts_with("<!--") {
                self.pos += 4;
                self.read_until("-->")?;
            } else if self.starts_with("<![CDATA[") {
                self.pos += 9;
                let text = self.read_until("]]>")?;
                element.body.push_str(text);
            } else if self.starts_with("<?") {
                self.pos += 2;
                self.read_until("?>")?;
            } else if self.starts_with("<") {
                let child = self.parse_element(&scope, depth + 1)?;
                element.elements.push(child);
            } else {
                let rest = self.text.get(self.pos..)?;
                if rest.is_empty() {
                    return None;
                }
                let end = rest.find('<').unwrap_or(rest.len());
                let raw_text = rest.get(..end)?;
                element.body.push_str(&decode_entities(raw_text)?);
                self.pos += end;
            }
        }
    }
}

/// Resolves a prefixed or unprefixed name in `scope`. An unprefixed element
/// name takes the default namespace. An unprefixed attribute name has none.
fn resolve_name(raw: &str, scope: &[(String, String)], is_element: bool) -> Option<QName> {
    match raw.split_once(':') {
        Some((prefix, local_part)) => {
            let namespace = if prefix == "xml" {
                XML_NAMESPACE.to_string()
            } else {
                scope
                    .iter()
                    .rev()
                    .find(|(declared, _)| declared == prefix)
                    .map(|(_, uri)| uri.clone())?
            };
            Some(QName {
                namespace,
                local_part: local_part.to_string(),
            })
        }
        None => {
            let namespace = if is_element {
                scope
                    .iter()
                    .rev()
                    .find(|(declared, _)| declared.is_empty())
                    .map_or_else(String::new, |(_, uri)| uri.clone())
            } else {
                String::new()
            };
            Some(QName {
                namespace,
                local_part: raw.to_string(),
            })
        }
    }
}

/// `XmlContainsDtd(xml)`: true if the text contains `<!DOCTYPE`, ignoring
/// case and NUL bytes.
pub fn xml_contains_dtd(xml: &str) -> bool {
    const DOCTYPE: &[u8] = b"<!DOCTYPE";
    let mut matched = 0;
    for &byte in xml.as_bytes() {
        if byte == 0 {
            continue;
        }
        let upper = byte.to_ascii_uppercase();
        if DOCTYPE.get(matched) == Some(&upper) {
            matched += 1;
            if matched == DOCTYPE.len() {
                return true;
            }
        } else if DOCTYPE.first() == Some(&upper) {
            matched = 1;
        } else {
            matched = 0;
        }
    }
    false
}

/// The parts of `webrtc::IceCandidate` that the converter calls. The SDP
/// syntax of a candidate is not ported, so the caller supplies it.
pub trait WebrtcCandidateCodec<C> {
    /// `webrtc::IceCandidate::Create(sdp_mid, sdp_mline_index, text)`.
    /// Returns `None` if `text` is not a candidate.
    fn create_candidate(&self, sdp_mid: &str, sdp_mline_index: i32, text: &str) -> Option<C>;

    /// `webrtc::IceCandidate(name, sdp_m_line_index, candidate).ToString()`.
    /// Returns the empty string if the candidate cannot be serialized.
    fn candidate_to_string(&self, name: &str, sdp_m_line_index: i32, candidate: &C) -> String;
}

/// The content description of `content_description.h`, as the parser builds
/// it: a `ContentDescription` that holds the authentication of a
/// `<description>` element. Its own port is planned in `remoting-base-s4`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChromotingContentDescription {
    authentication: JingleAuthentication,
}

impl ChromotingContentDescription {
    /// `ContentDescription::kChromotingContentName`.
    pub const CONTENT_NAME: &'static str = CHROMOTING_CONTENT_NAME;

    /// `ContentDescription(const JingleAuthentication&)`.
    pub fn new(authentication: JingleAuthentication) -> Self {
        Self { authentication }
    }
}

impl ContentDescription for ChromotingContentDescription {
    fn clone_description(&self) -> Box<dyn ContentDescription> {
        Box::new(self.clone())
    }

    fn authentication(&self) -> &JingleAuthentication {
        &self.authentication
    }
}

fn jabber(local_part: &str) -> QName {
    QName::new(JABBER_NAMESPACE, local_part)
}

fn jingle(local_part: &str) -> QName {
    QName::new(JINGLE_NAMESPACE, local_part)
}

fn chromoting(local_part: &str) -> QName {
    QName::new(CHROMOTING_XML_NAMESPACE, local_part)
}

fn webrtc(local_part: &str) -> QName {
    QName::new(WEBRTC_TRANSPORT_NAMESPACE, local_part)
}

/// A name without a namespace.
fn plain(local_part: &str) -> QName {
    QName::new("", local_part)
}

/// `base::TrimWhitespaceASCII(text, TRIM_ALL)`.
fn trim_ascii(text: &str) -> &str {
    text.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r'))
}

/// `base::CollapseWhitespaceASCII(text, false)`: each run of ASCII whitespace
/// becomes one space.
fn collapse_whitespace_ascii(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_whitespace = false;
    for c in text.chars() {
        if matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r') {
            if !in_whitespace {
                out.push(' ');
            }
            in_whitespace = true;
        } else {
            out.push(c);
            in_whitespace = false;
        }
    }
    out
}

/// `base::SplitString(text, sep, TRIM_WHITESPACE, SPLIT_WANT_NONEMPTY)`.
fn split_nonempty(text: &str, separator: char) -> Vec<String> {
    text.split(separator)
        .map(trim_ascii_whitespace)
        .filter(|piece| !piece.is_empty())
        .map(str::to_string)
        .collect()
}

/// The reply is an error only if both the type and the error are set.
fn reply_error_type(reply: &JingleMessageReply) -> Option<ErrorType> {
    if reply.reply_type == ReplyType::ReplyError {
        reply.error_type
    } else {
        None
    }
}

/// `CreateIqElement(type, id, to, from)`.
fn create_iq_element(
    type_attr: &str,
    id: &str,
    to: &SignalingAddress,
    from: &SignalingAddress,
) -> XmlElement {
    let mut iq = XmlElement::new(jabber("iq"));
    iq.set_attr(plain("type"), type_attr);
    if !id.is_empty() {
        iq.set_attr(plain("id"), id);
    }
    if !to.is_empty() {
        let (name, value) = to.attribute_for_message(Direction::To);
        iq.set_attr(plain(name), value);
    }
    if !from.is_empty() {
        let (name, value) = from.attribute_for_message(Direction::From);
        iq.set_attr(plain(name), value);
    }
    iq
}

/// `CreateErrorElement(reply)`. The text of the reply replaces the default
/// text of the error type if it is not empty. The C++ code also adds an
/// `undefined-condition` for a name outside the Jabber namespace, which never
/// happens, since every name here is in that namespace.
fn create_error_element(error_type: ErrorType, text: &str) -> XmlElement {
    let (type_attr, name, default_text) = match error_type {
        ErrorType::BadRequest => ("modify", "bad-request", ""),
        ErrorType::NotImplemented => ("cancel", "feature-bad-request", ""),
        ErrorType::InvalidSid => ("modify", "item-not-found", "Invalid SID"),
        ErrorType::UnexpectedRequest => ("modify", "unexpected-request", ""),
        ErrorType::UnsupportedInfo => ("modify", "feature-not-implemented", ""),
        ErrorType::Unspecified => ("cancel", "unspecified-error", ""),
    };
    let mut error = XmlElement::new(jabber("error"));
    error.set_attr(plain("type"), type_attr);
    error.add_element(XmlElement::new(jabber(name)));
    let error_text = if text.is_empty() { default_text } else { text };
    if !error_text.is_empty() {
        let mut text_element = XmlElement::new(jabber("text"));
        text_element.set_attr(QName::new(XML_NAMESPACE, "lang"), "en");
        text_element.set_body_text(error_text);
        error.add_element(text_element);
    }
    error
}

/// The `<jingle>` element of a reply without an error.
fn empty_jingle_element() -> XmlElement {
    XmlElement::new(jingle("jingle"))
}

/// `JingleMessageReplyToXml(reply)`.
pub fn jingle_message_reply_to_xml(reply: &JingleMessageReply) -> XmlElement {
    let error = reply_error_type(reply);
    let mut iq = create_iq_element(
        if error.is_some() { "error" } else { "result" },
        &reply.message_id,
        &reply.to,
        &reply.from,
    );
    match error {
        Some(error_type) => iq.add_element(create_error_element(error_type, &reply.text)),
        None => iq.add_element(empty_jingle_element()),
    }
    iq
}

/// `JingleMessageReplyToXml(reply, original_message)`. The reply goes back to
/// the sender of `original_message`. An error reply also carries the original
/// message, as the C++ code does.
pub fn jingle_message_reply_to_xml_for_message<C>(
    reply: &JingleMessageReply,
    original_message: &JingleMessage<C>,
    codec: &dyn WebrtcCandidateCodec<C>,
) -> XmlElement {
    let error = reply_error_type(reply);
    let mut iq = create_iq_element(
        if error.is_some() { "error" } else { "result" },
        &original_message.message_id,
        &original_message.from,
        &SignalingAddress::default(),
    );
    match error {
        Some(error_type) => {
            let original_xml = jingle_message_to_xml(original_message, codec);
            for child in original_xml.elements() {
                iq.add_element(child.clone());
            }
            iq.add_element(create_error_element(error_type, &reply.text));
        }
        None => iq.add_element(empty_jingle_element()),
    }
    iq
}

/// `JingleMessageReplyToXml(reply, request_stanza)`. The reply goes back to
/// the sender of the request, with the request's ID. An error reply also
/// carries the children of the request.
pub fn jingle_message_reply_to_xml_for_request(
    reply: &JingleMessageReply,
    request_stanza: &XmlElement,
) -> XmlElement {
    let original_from = SignalingAddress::parse(request_stanza.attr(&plain("from")));
    let error = reply_error_type(reply);
    let mut iq = create_iq_element(
        if error.is_some() { "error" } else { "result" },
        request_stanza.attr(&plain("id")),
        &original_from,
        &SignalingAddress::default(),
    );
    match error {
        Some(error_type) => {
            for child in request_stanza.elements() {
                iq.add_element(child.clone());
            }
            iq.add_element(create_error_element(error_type, &reply.text));
        }
        None => iq.add_element(empty_jingle_element()),
    }
    iq
}

/// `JingleMessageReplyFromXml(stanza, reply)`. Returns false for a stanza
/// that is not an IQ of type `result` or `error`.
pub fn jingle_message_reply_from_xml(stanza: &XmlElement, reply: &mut JingleMessageReply) -> bool {
    if *stanza.name() != jabber("iq") {
        return false;
    }
    let type_attr = stanza.attr(&plain("type"));
    if type_attr == "result" {
        reply.reply_type = ReplyType::ReplyResult;
        reply.error_type = None;
        return true;
    }
    if type_attr != "error" {
        return false;
    }

    reply.reply_type = ReplyType::ReplyError;
    match stanza.first_named(&jabber("error")) {
        Some(error_tag) => {
            let error_type = if error_tag.first_named(&jabber("bad-request")).is_some() {
                ErrorType::BadRequest
            } else if error_tag
                .first_named(&jabber("feature-bad-request"))
                .is_some()
            {
                ErrorType::NotImplemented
            } else if error_tag.first_named(&jabber("item-not-found")).is_some() {
                ErrorType::InvalidSid
            } else if error_tag
                .first_named(&jabber("unexpected-request"))
                .is_some()
            {
                ErrorType::UnexpectedRequest
            } else if error_tag
                .first_named(&jabber("feature-not-implemented"))
                .is_some()
            {
                ErrorType::UnsupportedInfo
            } else {
                ErrorType::Unspecified
            };
            reply.error_type = Some(error_type);
            if let Some(text_tag) = error_tag.first_named(&jabber("text")) {
                reply.text = text_tag.body_text().to_string();
            }
        }
        None => reply.error_type = Some(ErrorType::Unspecified),
    }
    true
}

/// `IsJingleMessage(stanza)`: an IQ of type `set` with a `<jingle>` child.
pub fn is_jingle_message(stanza: &XmlElement) -> bool {
    *stanza.name() == jabber("iq")
        && stanza.attr(&plain("type")) == "set"
        && stanza.first_named(&jingle("jingle")).is_some()
}

/// The name of `action` in the Jingle XML. The C++ code calls `LOG(FATAL)` if
/// the action has no name.
fn action_name(action: ActionType) -> Option<&'static str> {
    value_to_name_unchecked(&ACTION_TYPES, action)
}

/// `JingleMessageToXml(message)`.
///
/// # Panics
///
/// Panics if the action of the message has no name, which is the `LOG(FATAL)`
/// of the C++ code. A message whose payload is not set, the action
/// `UnknownAction`, is such a message.
pub fn jingle_message_to_xml<C>(
    message: &JingleMessage<C>,
    codec: &dyn WebrtcCandidateCodec<C>,
) -> XmlElement {
    debug_assert!(!message.to.is_empty());
    let mut root = create_iq_element("set", &message.message_id, &message.to, &message.from);

    let action = message.action();
    let Some(action_attr) = action_name(action) else {
        panic!("Invalid action value {action:?}");
    };
    let mut jingle_tag = XmlElement::new(jingle("jingle"));
    jingle_tag.set_attr(plain("sid"), &message.sid);
    jingle_tag.set_attr(plain("action"), action_attr);

    for attachment in &message.attachments {
        jingle_tag.add_element(attachment_to_xml(attachment));
    }

    if action == ActionType::SessionInfo {
        if let Payload::SessionInfo(session_info) = message.payload() {
            session_info_to_xml(session_info, &mut jingle_tag);
        }
        root.add_element(jingle_tag);
        return root;
    }

    if action == ActionType::SessionInitiate {
        jingle_tag.set_attr(plain("initiator"), &message.initiator);
    }

    if message.reason != SessionTerminateReason::Unspecified {
        // A reason without a name is not written. The C++ code would pass a
        // null name to the QName, which the converter never does for the
        // reasons that the protocol defines.
        if let Some(reason_name) = value_to_name_unchecked(&REASONS, message.reason) {
            let mut reason_tag = XmlElement::new(jingle("reason"));
            reason_tag.add_element(XmlElement::new(jingle(reason_name)));
            jingle_tag.add_element(reason_tag);

            if message.error_code != ErrorCode::UnknownError {
                let mut error_code_tag = XmlElement::new(chromoting("error-code"));
                error_code_tag.set_body_text(error_code_to_string(message.error_code));
                jingle_tag.add_element(error_code_tag);
            }

            if !message.error_details.is_empty() {
                let mut details_tag = XmlElement::new(chromoting("error-details"));
                details_tag.set_body_text(&message.error_details);
                jingle_tag.add_element(details_tag);
            }

            if !message.error_location.is_empty() {
                let mut location_tag = XmlElement::new(chromoting("error-location"));
                location_tag.set_body_text(&message.error_location);
                jingle_tag.add_element(location_tag);
            }
        }
    }

    if action != ActionType::SessionTerminate {
        let mut content_tag = XmlElement::new(jingle("content"));
        content_tag.set_attr(plain("name"), CHROMOTING_CONTENT_NAME);
        content_tag.set_attr(plain("creator"), "initiator");

        if let Some(description) = message.description.as_deref() {
            content_tag.add_element(content_description_to_xml(description));
        }

        let transport_info: Option<&JingleTransportInfo<C>> = match message.payload() {
            Payload::SessionInitiate(initiate) => initiate.transport_info.as_ref(),
            Payload::SessionAccept(accept) => accept.transport_info.as_ref(),
            Payload::JingleTransportInfo(transport) => Some(transport),
            _ => None,
        };
        if let Some(transport) = transport_info {
            content_tag.add_element(jingle_transport_info_to_xml(transport, codec));
        } else if message.description.is_some() {
            content_tag.add_element(XmlElement::new(webrtc("transport")));
        }
        jingle_tag.add_element(content_tag);
    }

    root.add_element(jingle_tag);
    root
}

/// The `<content>` child of the `<jingle>` element, with its name checked.
fn parse_content<'a>(jingle_tag: &'a XmlElement, error: &mut String) -> Option<&'a XmlElement> {
    let Some(content) = jingle_tag.first_named(&jingle("content")) else {
        *error = "content tag is missing".to_string();
        return None;
    };
    let content_name = content.attr(&plain("name"));
    if content_name != CHROMOTING_CONTENT_NAME {
        *error = format!("Unexpected content name: {content_name}");
        return None;
    }
    Some(content)
}

/// `ParseInitiateOrAccept`.
fn parse_initiate_or_accept<C>(
    jingle_tag: &XmlElement,
    action: ActionType,
    message: &mut JingleMessage<C>,
    codec: &dyn WebrtcCandidateCodec<C>,
    error: &mut String,
) -> bool {
    let Some(content) = parse_content(jingle_tag, error) else {
        return false;
    };

    let Some(transport_tag) = content.first_named(&webrtc("transport")) else {
        *error = "WebRTC transport is missing".to_string();
        return false;
    };
    let mut transport_info = JingleTransportInfo {
        candidates: Vec::new(),
        session_description: None,
    };
    if !jingle_transport_info_from_xml(transport_tag, &mut transport_info, codec) {
        *error = "Failed to parse JingleTransportInfo from XML (WebRTC)".to_string();
        return false;
    }

    let Some(description_tag) = content.first_named(&chromoting("description")) else {
        *error = "Missing chromoting content description".to_string();
        return false;
    };
    let Some(description) = content_description_from_xml(description_tag) else {
        *error = "Failed to parse content description".to_string();
        return false;
    };
    let authentication = description.authentication().clone();
    message.description = Some(description);

    if action == ActionType::SessionInitiate {
        message.set_payload(Payload::SessionInitiate(SessionInitiate {
            authentication: Some(authentication),
            transport_info: Some(transport_info),
        }));
    } else {
        message.set_payload(Payload::SessionAccept(SessionAccept {
            authentication: Some(authentication),
            transport_info: Some(transport_info),
        }));
    }
    true
}

/// `ParseTransportInfoAction`.
fn parse_transport_info_action<C>(
    jingle_tag: &XmlElement,
    message: &mut JingleMessage<C>,
    codec: &dyn WebrtcCandidateCodec<C>,
    error: &mut String,
) -> bool {
    let Some(content) = parse_content(jingle_tag, error) else {
        return false;
    };
    let Some(transport_tag) = content.first_named(&webrtc("transport")) else {
        *error = "No transport found in transport-info message".to_string();
        return false;
    };
    let mut transport_info = JingleTransportInfo {
        candidates: Vec::new(),
        session_description: None,
    };
    if !jingle_transport_info_from_xml(transport_tag, &mut transport_info, codec) {
        *error = "Failed to parse JingleTransportInfo from XML (WebRTC)".to_string();
        return false;
    }
    message.set_payload(Payload::JingleTransportInfo(transport_info));
    true
}

/// `ParseSessionInfoAction`.
fn parse_session_info_action<C>(jingle_tag: &XmlElement, message: &mut JingleMessage<C>) -> bool {
    let mut session_info = SessionInfo::default();
    if !session_info_from_xml(jingle_tag, &mut session_info) {
        return false;
    }
    message.set_payload(Payload::SessionInfo(session_info));
    true
}

/// `JingleMessageFromXml(stanza, message, error)`. Fills in `message` from the
/// IQ stanza. Returns false, with the reason in `error`, if the stanza is not
/// a valid Jingle message.
pub fn jingle_message_from_xml<C>(
    stanza: &XmlElement,
    message: &mut JingleMessage<C>,
    codec: &dyn WebrtcCandidateCodec<C>,
    error: &mut String,
) -> bool {
    if *stanza.name() != jabber("iq") {
        *error = "Not an IQ stanza".to_string();
        return false;
    }

    let type_attr = stanza.attr(&plain("type"));
    if type_attr != "set" {
        // This might be a result or error reply.
        *error = format!("Not a Jingle set message (type={type_attr})");
        return false;
    }

    let Some(jingle_tag) = stanza.first_named(&jingle("jingle")) else {
        *error = "jingle tag is missing".to_string();
        return false;
    };

    message.from = SignalingAddress::parse(stanza.attr(&plain("from")));
    message.to = SignalingAddress::parse(stanza.attr(&plain("to")));
    if message.from.is_empty() || message.to.is_empty() {
        *error = "Missing signaling address".to_string();
        return false;
    }

    message.message_id = stanza.attr(&plain("id")).to_string();
    message.initiator = jingle_tag.attr(&plain("initiator")).to_string();

    message.sid = jingle_tag.attr(&plain("sid")).to_string();
    if message.sid.is_empty() {
        *error = "sid attribute is missing".to_string();
        return false;
    }

    let action_str = jingle_tag.attr(&plain("action"));
    if action_str.is_empty() {
        *error = "action attribute is missing".to_string();
        return false;
    }
    let Some(action) = name_to_value(&ACTION_TYPES, action_str) else {
        *error = format!("Unknown action {action_str}");
        return false;
    };

    for attachments_tag in jingle_tag.named_elements(&chromoting("attachments")) {
        let mut attachment = Attachment::default();
        if attachment_from_xml(attachments_tag, &mut attachment) {
            message.attachments.push(attachment);
        }
    }

    if let Some(reason_tag) = jingle_tag.first_named(&jingle("reason")) {
        if let Some(reason_child) = reason_tag.first_element() {
            message.reason = name_to_value(&REASONS, reason_child.name().local_part())
                .unwrap_or(SessionTerminateReason::UnknownReason);
        }
    }

    if let Some(error_code_tag) = jingle_tag.first_named(&chromoting("error-code")) {
        let body = error_code_tag.body_text();
        if !body.is_empty() {
            // An unknown code is reported as an unknown error.
            message.error_code = parse_error_code(body).unwrap_or(ErrorCode::UnknownError);
        }
    }

    if let Some(details_tag) = jingle_tag.first_named(&chromoting("error-details")) {
        message.error_details = details_tag.body_text().to_string();
    }

    if let Some(location_tag) = jingle_tag.first_named(&chromoting("error-location")) {
        message.error_location = location_tag.body_text().to_string();
    }

    match action {
        ActionType::SessionInitiate | ActionType::SessionAccept => {
            parse_initiate_or_accept(jingle_tag, action, message, codec, error)
        }
        ActionType::TransportInfo => parse_transport_info_action(jingle_tag, message, codec, error),
        ActionType::SessionTerminate => {
            message.set_payload(Payload::SessionTerminate(SessionTerminate::default()));
            true
        }
        ActionType::SessionInfo => parse_session_info_action(jingle_tag, message),
        ActionType::UnknownAction => {
            *error = "Unhandled action type".to_string();
            false
        }
    }
}

/// `FormatSessionDescription`.
fn format_session_description(description: &SessionDescription) -> XmlElement {
    let mut result = XmlElement::new(webrtc("session-description"));
    let type_attr = match description.r#type {
        SessionDescriptionType::Offer => "offer",
        SessionDescriptionType::Answer => "answer",
        // NOTREACHED() in the C++ code. A release build keeps an empty type.
        SessionDescriptionType::Unspecified => "",
    };
    result.set_attr(plain("type"), type_attr);
    result.set_body_text(&description.sdp);
    if !description.signature.is_empty() {
        result.set_attr(plain("signature"), &base64_encode(&description.signature));
    }
    result
}

/// `ParseSessionDescription`. Returns false for a type that is not `offer` or
/// `answer`, an empty SDP, or a signature that is not base64.
fn parse_session_description(element: &XmlElement, description: &mut SessionDescription) -> bool {
    description.r#type = match element.attr(&plain("type")) {
        "offer" => SessionDescriptionType::Offer,
        "answer" => SessionDescriptionType::Answer,
        _ => return false,
    };

    description.sdp = element.body_text().to_string();
    if description.sdp.is_empty() {
        return false;
    }

    let signature_str = element.attr(&plain("signature"));
    if !signature_str.is_empty() {
        match base64_decode(signature_str) {
            Some(signature) => description.signature = signature,
            None => return false,
        }
    }
    true
}

/// `ParseWebrtcCandidate`. Returns `None` if the candidate element is not
/// valid.
fn parse_webrtc_candidate<C>(
    element: &XmlElement,
    codec: &dyn WebrtcCandidateCodec<C>,
) -> Option<NamedCandidate<C>> {
    let candidate_str = element.body_text();
    let sdp_mid = element.attr(&plain("sdpMid"));
    if candidate_str.is_empty() || sdp_mid.is_empty() {
        return None;
    }
    let sdp_m_line_index: i32 = string_to_int(element.attr(&plain("sdpMLineIndex")))?;
    let candidate = codec.create_candidate(sdp_mid, sdp_m_line_index, candidate_str)?;
    Some(NamedCandidate::new(
        sdp_mid,
        candidate,
        Some(sdp_m_line_index),
    ))
}

/// `FormatWebrtcCandidate`. Returns `None` if the candidate cannot be
/// serialized, or if it has no SDP m-line index.
fn format_webrtc_candidate<C>(
    candidate: &NamedCandidate<C>,
    codec: &dyn WebrtcCandidateCodec<C>,
) -> Option<XmlElement> {
    let sdp_m_line_index = candidate.sdp_m_line_index?;
    let candidate_str =
        codec.candidate_to_string(&candidate.name, sdp_m_line_index, &candidate.candidate);
    if candidate_str.is_empty() {
        return None;
    }
    let mut result = XmlElement::new(webrtc("candidate"));
    result.set_body_text(&candidate_str);
    result.set_attr(plain("sdpMid"), &candidate.name);
    result.set_attr(plain("sdpMLineIndex"), &sdp_m_line_index.to_string());
    Some(result)
}

/// `JingleTransportInfoToXml(transport)`.
pub fn jingle_transport_info_to_xml<C>(
    transport: &JingleTransportInfo<C>,
    codec: &dyn WebrtcCandidateCodec<C>,
) -> XmlElement {
    let mut result = XmlElement::new(webrtc("transport"));
    if let Some(description) = &transport.session_description {
        result.add_element(format_session_description(description));
    }
    for candidate in &transport.candidates {
        if let Some(candidate_xml) = format_webrtc_candidate(candidate, codec) {
            result.add_element(candidate_xml);
        }
    }
    result
}

/// `JingleTransportInfoFromXml(element, transport)`. Returns false if the
/// element is not in the WebRTC transport namespace, or if one of its parts is
/// not valid. The parts that were read before the error stay in `transport`.
pub fn jingle_transport_info_from_xml<C>(
    element: &XmlElement,
    transport: &mut JingleTransportInfo<C>,
    codec: &dyn WebrtcCandidateCodec<C>,
) -> bool {
    transport.candidates.clear();
    transport.session_description = None;

    if element.name().namespace() != WEBRTC_TRANSPORT_NAMESPACE {
        return false;
    }

    if let Some(description_tag) = element.first_named(&webrtc("session-description")) {
        let mut description = SessionDescription::default();
        if !parse_session_description(description_tag, &mut description) {
            return false;
        }
        transport.session_description = Some(description);
    }

    for candidate_tag in element.named_elements(&webrtc("candidate")) {
        let Some(candidate) = parse_webrtc_candidate(candidate_tag, codec) else {
            return false;
        };
        transport.candidates.push(candidate);
    }
    true
}

/// `AttachmentToXml(attachment)`.
pub fn attachment_to_xml(attachment: &Attachment) -> XmlElement {
    let mut result = XmlElement::new(chromoting("attachments"));

    if let Some(host_attributes) = &attachment.host_attributes {
        let mut attributes_tag = XmlElement::new(chromoting("host-attributes"));
        attributes_tag.set_body_text(&host_attributes.attribute.join(","));
        result.add_element(attributes_tag);
    }

    if let Some(host_config) = &attachment.host_config {
        let mut config_tag = XmlElement::new(chromoting("host-configuration"));
        let pairs: Vec<String> = host_config
            .settings
            .iter()
            .map(|(key, value)| format!("{key}:{value}"))
            .collect();
        config_tag.set_body_text(&pairs.join(","));
        result.add_element(config_tag);
    }

    result
}

/// `AttachmentFromXml(element, attachment)`. Returns false if the element is
/// not an attachments element. Attribute children and XML attributes take
/// precedence over the body text, as the C++ code does.
pub fn attachment_from_xml(element: &XmlElement, attachment: &mut Attachment) -> bool {
    if *element.name() != chromoting("attachments") {
        return false;
    }

    if let Some(attributes_tag) = element.first_named(&chromoting("host-attributes")) {
        let mut attributes = HostAttributesAttachment::default();
        let attribute_tags = attributes_tag.named_elements(&chromoting("attribute"));
        let has_attribute_children = !attribute_tags.is_empty();
        for attribute_tag in attribute_tags {
            let trimmed = trim_ascii(attribute_tag.body_text());
            if trimmed.is_empty() || trimmed.contains(',') {
                continue;
            }
            attributes.attribute.push(trimmed.to_string());
        }
        if !has_attribute_children {
            attributes.attribute = split_nonempty(attributes_tag.body_text(), ',');
        }
        attachment.host_attributes = Some(attributes);
    }

    if let Some(config_tag) = element.first_named(&chromoting("host-configuration")) {
        let mut config = HostConfigAttachment::default();
        let mut has_config_attributes = false;
        for attr in config_tag.attrs() {
            if !attr.name.namespace().is_empty()
                || attr.name.local_part() == "xmlns"
                || attr.name.local_part().is_empty()
            {
                continue;
            }
            has_config_attributes = true;
            let key = trim_ascii(attr.name.local_part());
            let value = trim_ascii(&attr.value);
            if key.is_empty() || key.contains([',', ':']) || value.contains([',', ':']) {
                continue;
            }
            // std::map::emplace keeps the first value of a key.
            config
                .settings
                .entry(key.to_string())
                .or_insert_with(|| value.to_string());
        }
        if !has_config_attributes {
            for pair in split_nonempty(config_tag.body_text(), ',') {
                let Some((key, value)) = pair.split_once(':') else {
                    continue;
                };
                let key = trim_ascii(key);
                let value = trim_ascii(value);
                if key.is_empty() || value.contains(':') {
                    continue;
                }
                config.settings.insert(key.to_string(), value.to_string());
            }
        }
        attachment.host_config = Some(config);
    }

    true
}

/// `JingleAuthenticationToXml(authentication)`.
pub fn jingle_authentication_to_xml(authentication: &JingleAuthentication) -> XmlElement {
    let mut result = XmlElement::new(chromoting("authentication"));

    if !authentication.supported_methods.is_empty() {
        let method_names: Vec<String> = authentication
            .supported_methods
            .iter()
            .map(|method| authentication_method_to_string(*method))
            .collect();
        result.set_attr(plain("supported-methods"), &method_names.join(","));
    }

    if let Some(method) = authentication.method {
        result.set_attr(plain("method"), &authentication_method_to_string(method));
    }

    if !authentication.id.is_empty() {
        result.set_attr(plain("id"), &authentication.id);
    }

    if !authentication.spake_message.is_empty() {
        let mut spake_el = XmlElement::new(chromoting("spake-message"));
        spake_el.set_body_text(&base64_encode(&authentication.spake_message));
        result.add_element(spake_el);
    }

    if !authentication.verification_hash.is_empty() {
        let mut hash_el = XmlElement::new(chromoting("verification-hash"));
        hash_el.set_body_text(&base64_encode(&authentication.verification_hash));
        result.add_element(hash_el);
    }

    if !authentication.certificate.is_empty() {
        let mut cert_el = XmlElement::new(chromoting("certificate"));
        cert_el.set_body_text(&base64_encode(&authentication.certificate));
        result.add_element(cert_el);
    }

    if !authentication.session_authz_host_token.is_empty() {
        let mut host_token_el = XmlElement::new(chromoting("host-token"));
        host_token_el.set_body_text(&authentication.session_authz_host_token);
        result.add_element(host_token_el);
    }

    if !authentication.session_authz_session_token.is_empty() {
        let mut session_token_el = XmlElement::new(chromoting("session-token"));
        session_token_el.set_body_text(&authentication.session_authz_session_token);
        result.add_element(session_token_el);
    }

    if let Some(pairing_info) = &authentication.pairing_info {
        let mut pairing_el = XmlElement::new(chromoting("pairing-info"));
        pairing_el.set_attr(plain("client-id"), &pairing_info.client_id);
        result.add_element(pairing_el);
    }

    if !authentication.pairing_error.is_empty() {
        let mut pairing_failed_el = XmlElement::new(chromoting("pairing-failed"));
        pairing_failed_el.set_attr(plain("error"), &authentication.pairing_error);
        result.add_element(pairing_failed_el);
    }

    if !authentication.test_id.is_empty() {
        let mut test_id_el = XmlElement::new(chromoting("test-id"));
        test_id_el.set_body_text(&authentication.test_id);
        result.add_element(test_id_el);
    }

    if !authentication.test_key.is_empty() {
        let mut test_key_el = XmlElement::new(chromoting("test-key"));
        test_key_el.set_body_text(&base64_encode(&authentication.test_key));
        result.add_element(test_key_el);
    }

    result
}

/// `JingleAuthenticationFromXml(element, authentication)`. Returns false if
/// the element is not an authentication element, or if a base64 part is not
/// valid. The parts that were read before the error stay in `authentication`.
pub fn jingle_authentication_from_xml(
    element: &XmlElement,
    authentication: &mut JingleAuthentication,
) -> bool {
    if *element.name() != chromoting("authentication") {
        return false;
    }

    let supported_methods = element.attr(&plain("supported-methods"));
    if !supported_methods.is_empty() {
        for name in split_nonempty(supported_methods, ',') {
            let method = parse_authentication_method_string(&name);
            if method != AuthenticationMethod::Invalid {
                authentication.supported_methods.push(method);
            }
        }
    }

    let method_attr = element.attr(&plain("method"));
    if !method_attr.is_empty() {
        authentication.method = Some(parse_authentication_method_string(method_attr));
    }

    authentication.id = element.attr(&plain("id")).to_string();

    if let Some(spake_el) = element.first_named(&chromoting("spake-message")) {
        match base64_decode(&collapse_whitespace_ascii(spake_el.body_text())) {
            Some(spake_message) => authentication.spake_message = spake_message,
            None => return false,
        }
    }

    if let Some(hash_el) = element.first_named(&chromoting("verification-hash")) {
        match base64_decode(&collapse_whitespace_ascii(hash_el.body_text())) {
            Some(verification_hash) => authentication.verification_hash = verification_hash,
            None => return false,
        }
    }

    if let Some(cert_el) = element.first_named(&chromoting("certificate")) {
        match base64_decode(&collapse_whitespace_ascii(cert_el.body_text())) {
            Some(certificate) => authentication.certificate = certificate,
            None => return false,
        }
    }

    if let Some(host_token_el) = element.first_named(&chromoting("host-token")) {
        authentication.session_authz_host_token = host_token_el.body_text().to_string();
    }

    if let Some(session_token_el) = element.first_named(&chromoting("session-token")) {
        authentication.session_authz_session_token = session_token_el.body_text().to_string();
    }

    if let Some(pairing_el) = element.first_named(&chromoting("pairing-info")) {
        authentication.pairing_info = Some(PairingInfo {
            client_id: pairing_el.attr(&plain("client-id")).to_string(),
        });
    }

    if let Some(pairing_failed_el) = element.first_named(&chromoting("pairing-failed")) {
        let error = pairing_failed_el.attr(&plain("error"));
        authentication.pairing_error = if error.is_empty() {
            JingleAuthentication::DEFAULT_PAIRING_ERROR.to_string()
        } else {
            error.to_string()
        };
    }

    if let Some(test_id_el) = element.first_named(&chromoting("test-id")) {
        authentication.test_id = test_id_el.body_text().to_string();
    }

    if let Some(test_key_el) = element.first_named(&chromoting("test-key")) {
        // The C++ code keeps an empty key if the base64 is not valid.
        authentication.test_key = base64_decode(test_key_el.body_text()).unwrap_or_default();
    }

    true
}

/// `SessionInfoToXml(session_info, jingle_element)`: appends the children of
/// a session-info message to `jingle_element`.
pub fn session_info_to_xml(session_info: &SessionInfo, jingle_element: &mut XmlElement) {
    if let Some(authentication) = &session_info.authentication {
        jingle_element.add_element(jingle_authentication_to_xml(authentication));
    }
    if let Some(generic_info) = &session_info.generic_info {
        let mut generic_el =
            XmlElement::new(QName::new(&generic_info.namespace_uri, &generic_info.name));
        generic_el.set_body_text(&generic_info.body);
        jingle_element.add_element(generic_el);
    }
}

/// `IsAuthenticatorMessage(message)`: the element is an `<authentication>`.
fn is_authenticator_message(message: &XmlElement) -> bool {
    *message.name() == chromoting("authentication")
}

/// `FindAuthenticatorMessage(message)`: the first `<authentication>` child.
fn find_authenticator_message(message: &XmlElement) -> Option<&XmlElement> {
    message.first_named(&chromoting("authentication"))
}

/// `SessionInfoFromXml(jingle_element, session_info)`. Always returns true,
/// as in the C++ code. The attachment children are skipped, since a plugin
/// message is not a session-info.
pub fn session_info_from_xml(jingle_element: &XmlElement, session_info: &mut SessionInfo) -> bool {
    let attachments = chromoting("attachments");
    let child = jingle_element
        .elements()
        .iter()
        .find(|element| element.name() != &attachments);

    if let Some(child) = child {
        if is_authenticator_message(child) {
            let mut authentication = JingleAuthentication::default();
            if jingle_authentication_from_xml(child, &mut authentication) {
                session_info.authentication = Some(authentication);
            }
        } else {
            session_info.generic_info = Some(GenericInfo {
                name: child.name().local_part().to_string(),
                namespace_uri: child.name().namespace().to_string(),
                body: child.body_text().to_string(),
            });
        }
    }
    true
}

/// `ContentDescriptionToXml(description)`.
pub fn content_description_to_xml(description: &dyn ContentDescription) -> XmlElement {
    let mut root = XmlElement::new(chromoting("description"));
    root.add_element(jingle_authentication_to_xml(description.authentication()));
    root
}

/// `ContentDescriptionFromXml(element)`. Returns `None` if the element is not
/// a `<description>`. The C++ code ignores the result of the authentication
/// parse, so a description always comes back, with the authentication parts
/// that were read.
pub fn content_description_from_xml(element: &XmlElement) -> Option<Box<dyn ContentDescription>> {
    if *element.name() != chromoting("description") {
        return None;
    }

    let mut authentication = JingleAuthentication::default();
    if let Some(authentication_tag) = find_authenticator_message(element) {
        let _ = jingle_authentication_from_xml(authentication_tag, &mut authentication);
    }
    Some(Box::new(ChromotingContentDescription::new(authentication)))
}

#[cfg(test)]
mod tests;
