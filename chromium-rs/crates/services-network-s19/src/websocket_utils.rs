// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/websocket_utils.{h,cc}`: the check of
//! the connection parameters of a WebSocket.
//!
//! The C++ returns `std::optional<std::string>`: `None` if the parameters are
//! valid, and the error message otherwise. The protocols are byte strings in
//! the C++, so any type that is a byte slice is accepted.

use net_base_s4::isolation_info::{IsolationInfo, RequestType};
use url_s2::gurl::GURL;

/// C++ `IsValidSubprotocolCharacter`: a printable ASCII character that is not a
/// separator of RFC 2616. Space and tab are excluded by the range.
fn is_valid_subprotocol_character(character: u8) -> bool {
    // U+0021 to U+007E.
    let in_range = (b'!'..=b'~').contains(&character);
    // The separators: '"', '(', ')', ',', '/', U+003A to U+0040, U+005B to
    // U+005D and '{', '}'.
    let is_separator = matches!(character, b'"' | b'(' | b')' | b',' | b'/' | b'{' | b'}')
        || (b':'..=b'@').contains(&character)
        || (b'['..=b']').contains(&character);
    in_range && !is_separator
}

/// C++ `IsValidSubprotocolString`: not empty, and every character is valid.
fn is_valid_subprotocol_string(protocol: &[u8]) -> bool {
    !protocol.is_empty() && protocol.iter().all(|&c| is_valid_subprotocol_character(c))
}

/// C++ `IsValidProtocols`: every protocol is valid, and no protocol is listed
/// twice.
fn is_valid_protocols<P: AsRef<[u8]>>(requested_protocols: &[P]) -> bool {
    if !requested_protocols
        .iter()
        .all(|protocol| is_valid_subprotocol_string(protocol.as_ref()))
    {
        return false;
    }
    let mut sorted: Vec<&[u8]> = requested_protocols.iter().map(|p| p.as_ref()).collect();
    sorted.sort_unstable();
    !sorted.windows(2).any(|pair| pair[0] == pair[1])
}

/// `VerifyWebSocketConnectParameters`. Returns `None` if the parameters are
/// valid. Otherwise returns the error message, which the checks give in this
/// order: the request type of the isolation info, the scheme of the URL, and
/// the protocols.
pub fn verify_websocket_connect_parameters<P: AsRef<[u8]>>(
    url: &GURL,
    requested_protocols: &[P],
    isolation_info: &IsolationInfo,
) -> Option<String> {
    if isolation_info.request_type() != RequestType::Other {
        return Some("WebSocket's IsolationInfo::RequestType must be kOther".to_string());
    }

    if !url.scheme_is_ws_or_wss() {
        return Some("Invalid scheme.".to_string());
    }

    if !is_valid_protocols(requested_protocols) {
        return Some("Invalid protocols.".to_string());
    }

    None
}

#[cfg(test)]
mod tests {
    use net_base_s1::registry_controlled_domain::RuleList;
    use net_base_s2::network_isolation_partition::NetworkIsolationPartition as Nip;
    use net_cookies_s2::site_for_cookies::SiteForCookies;
    use url_parse_s1::{gurl, Url};
    use url_s3::origin::Origin;

    use super::*;

    fn create_isolation_info(request_type: RequestType) -> IsolationInfo {
        let deps = Url::default();
        let graph = RuleList::new(&[], &[]);
        let origin = Origin::create(&deps, &gurl("https://example.com"));
        let site_for_cookies = SiteForCookies::from_origin(&deps, &graph, &origin);
        IsolationInfo::create(
            &deps,
            &graph,
            request_type,
            origin.clone(),
            origin,
            site_for_cookies,
            None,
            Nip::General,
            None,
        )
    }

    const NO_PROTOCOLS: &[&str] = &[];

    #[test]
    fn valid_parameters() {
        let isolation_info = create_isolation_info(RequestType::Other);
        assert_eq!(
            verify_websocket_connect_parameters(
                &gurl("ws://example.com/"),
                NO_PROTOCOLS,
                &isolation_info
            ),
            None
        );
        assert_eq!(
            verify_websocket_connect_parameters(
                &gurl("wss://example.com/"),
                &["chat"],
                &isolation_info
            ),
            None
        );
        assert_eq!(
            verify_websocket_connect_parameters(
                &gurl("wss://example.com/"),
                &["chat", "superchat"],
                &isolation_info
            ),
            None
        );
    }

    #[test]
    fn invalid_isolation_info() {
        let expected = "WebSocket's IsolationInfo::RequestType must be kOther";
        assert_eq!(
            verify_websocket_connect_parameters(
                &gurl("ws://example.com/"),
                NO_PROTOCOLS,
                &create_isolation_info(RequestType::MainFrame)
            )
            .as_deref(),
            Some(expected)
        );
        assert_eq!(
            verify_websocket_connect_parameters(
                &gurl("ws://example.com/"),
                NO_PROTOCOLS,
                &create_isolation_info(RequestType::SubFrame)
            )
            .as_deref(),
            Some(expected)
        );
    }

    #[test]
    fn invalid_scheme() {
        let isolation_info = create_isolation_info(RequestType::Other);
        let expected = Some("Invalid scheme.");
        for spec in [
            "http://example.com/",
            "https://example.com/",
            "ftp://example.com/",
            "data:text/plain,Hello",
        ] {
            assert_eq!(
                verify_websocket_connect_parameters(&gurl(spec), NO_PROTOCOLS, &isolation_info)
                    .as_deref(),
                expected,
                "{spec}"
            );
        }
    }

    #[test]
    fn invalid_protocols() {
        let isolation_info = create_isolation_info(RequestType::Other);
        let url = gurl("ws://example.com/");
        let expected = Some("Invalid protocols.");
        let check = |protocols: &[&str]| {
            verify_websocket_connect_parameters(&url, protocols, &isolation_info)
        };
        // Duplicates.
        assert_eq!(check(&["chat", "chat"]).as_deref(), expected);
        // Empty string.
        assert_eq!(check(&[""]).as_deref(), expected);
        // Invalid character: space.
        assert_eq!(check(&["chat room"]).as_deref(), expected);
        // Invalid character: separator.
        assert_eq!(check(&["chat,room"]).as_deref(), expected);
        // Invalid character: control character.
        assert_eq!(check(&["chat\x01"]).as_deref(), expected);
    }

    #[test]
    fn every_separator_is_rejected_and_every_token_character_is_accepted() {
        for c in 0x21u8..=0x7e {
            let expected = !b"\"(),/:;<=>?@[\\]{}".contains(&c);
            assert_eq!(is_valid_subprotocol_character(c), expected, "{c:#x}");
        }
        for c in [0x00u8, 0x20, 0x7f, 0x80, 0xff] {
            assert!(!is_valid_subprotocol_character(c), "{c:#x}");
        }
    }

    #[test]
    fn protocols_are_compared_as_bytes() {
        let isolation_info = create_isolation_info(RequestType::Other);
        let url = gurl("ws://example.com/");
        let protocols: Vec<Vec<u8>> = vec![b"chat".to_vec(), b"chat".to_vec()];
        assert_eq!(
            verify_websocket_connect_parameters(&url, &protocols, &isolation_info).as_deref(),
            Some("Invalid protocols.")
        );
    }
}
