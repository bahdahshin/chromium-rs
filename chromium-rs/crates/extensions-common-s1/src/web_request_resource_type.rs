// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/common/api/web_request/web_request_resource_type.{h,cc}`:
//! the resource types of the `webRequest` API.

/// `WebRequestResourceType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum WebRequestResourceType {
    MainFrame,
    SubFrame,
    Stylesheet,
    Script,
    Image,
    Font,
    Object,
    Xhr,
    Ping,
    CspReport,
    Media,
    WebSocket,
    WebTransport,
    Webbundle,
    /// The type is unknown, or differs from all the above.
    Other,
}

/// The names of the types, in the order of the C++ table `kResourceTypes`.
const RESOURCE_TYPES: [(&str, WebRequestResourceType); 15] = [
    ("main_frame", WebRequestResourceType::MainFrame),
    ("sub_frame", WebRequestResourceType::SubFrame),
    ("stylesheet", WebRequestResourceType::Stylesheet),
    ("script", WebRequestResourceType::Script),
    ("image", WebRequestResourceType::Image),
    ("font", WebRequestResourceType::Font),
    ("object", WebRequestResourceType::Object),
    ("xmlhttprequest", WebRequestResourceType::Xhr),
    ("ping", WebRequestResourceType::Ping),
    ("csp_report", WebRequestResourceType::CspReport),
    ("media", WebRequestResourceType::Media),
    ("websocket", WebRequestResourceType::WebSocket),
    ("webtransport", WebRequestResourceType::WebTransport),
    ("webbundle", WebRequestResourceType::Webbundle),
    ("other", WebRequestResourceType::Other),
];

/// `WebRequestResourceTypeToString()`: the name of the type.
pub fn web_request_resource_type_to_string(type_: WebRequestResourceType) -> &'static str {
    match type_ {
        WebRequestResourceType::MainFrame => "main_frame",
        WebRequestResourceType::SubFrame => "sub_frame",
        WebRequestResourceType::Stylesheet => "stylesheet",
        WebRequestResourceType::Script => "script",
        WebRequestResourceType::Image => "image",
        WebRequestResourceType::Font => "font",
        WebRequestResourceType::Object => "object",
        WebRequestResourceType::Xhr => "xmlhttprequest",
        WebRequestResourceType::Ping => "ping",
        WebRequestResourceType::CspReport => "csp_report",
        WebRequestResourceType::Media => "media",
        WebRequestResourceType::WebSocket => "websocket",
        WebRequestResourceType::WebTransport => "webtransport",
        WebRequestResourceType::Webbundle => "webbundle",
        WebRequestResourceType::Other => "other",
    }
}

/// `ParseWebRequestResourceType()`: the type with the given name, or `None`.
/// The text is bytes, as the C++ `std::string_view`; bytes that are not the
/// name of a type never match.
pub fn parse_web_request_resource_type(text: &[u8]) -> Option<WebRequestResourceType> {
    RESOURCE_TYPES
        .iter()
        .find(|(name, _)| name.as_bytes() == text)
        .map(|(_, type_)| *type_)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [WebRequestResourceType; 15] = [
        WebRequestResourceType::MainFrame,
        WebRequestResourceType::SubFrame,
        WebRequestResourceType::Stylesheet,
        WebRequestResourceType::Script,
        WebRequestResourceType::Image,
        WebRequestResourceType::Font,
        WebRequestResourceType::Object,
        WebRequestResourceType::Xhr,
        WebRequestResourceType::Ping,
        WebRequestResourceType::CspReport,
        WebRequestResourceType::Media,
        WebRequestResourceType::WebSocket,
        WebRequestResourceType::WebTransport,
        WebRequestResourceType::Webbundle,
        WebRequestResourceType::Other,
    ];

    #[test]
    fn names_round_trip() {
        for type_ in ALL {
            let name = web_request_resource_type_to_string(type_);
            assert_eq!(
                parse_web_request_resource_type(name.as_bytes()),
                Some(type_)
            );
        }
        assert_eq!(
            web_request_resource_type_to_string(WebRequestResourceType::Xhr),
            "xmlhttprequest"
        );
        assert_eq!(
            web_request_resource_type_to_string(WebRequestResourceType::Other),
            "other"
        );
    }

    #[test]
    fn unknown_names_do_not_match() {
        assert_eq!(parse_web_request_resource_type(b""), None);
        assert_eq!(parse_web_request_resource_type(b"Main_frame"), None);
        assert_eq!(parse_web_request_resource_type(b"main_frame "), None);
        assert_eq!(parse_web_request_resource_type(&[0xff, 0x80, b'o']), None);
    }
}
