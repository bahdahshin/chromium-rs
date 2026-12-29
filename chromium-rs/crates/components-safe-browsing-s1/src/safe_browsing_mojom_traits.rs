// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/content/common/safe_browsing_mojom_traits.h`.
//!
//! The C++ header has four `mojo::EnumTraits` specializations. Each has a
//! `ToMojom` and a `FromMojom` function. Here they are four plain functions.
//! The C++ `NOTREACHED()` calls end the process. Here they panic.

use chromium_mojom::components::safe_browsing::content::common::safe_browsing::{
    WebRequestContactInitiatorType, WebRequestProtocolType,
};
use chromium_proto::components::safe_browsing::core::common::proto::csd::{
    ExtensionTelemetryReportRequest_SignalInfo_RemoteHostContactedInfo_RemoteHostInfo_ContactInitiator as ContactInitiator,
    ExtensionTelemetryReportRequest_SignalInfo_RemoteHostContactedInfo_RemoteHostInfo_ProtocolType as ProtocolType,
};

/// `EnumTraits<mojom::WebRequestProtocolType, RemoteHostInfo::ProtocolType>::ToMojom`.
///
/// # Panics
///
/// Panics on `UNSPECIFIED` and on values that the protocol does not list. The
/// mojom enum has no such value, and senders always pass a concrete type.
pub fn web_request_protocol_type_to_mojom(input: ProtocolType) -> WebRequestProtocolType {
    match input {
        ProtocolType::HTTP_HTTPS => WebRequestProtocolType::kHttpHttps,
        ProtocolType::WEBSOCKET => WebRequestProtocolType::kWebSocket,
        _ => panic!("NOTREACHED: no mojom WebRequestProtocolType for {input:?}"),
    }
}

/// `EnumTraits<mojom::WebRequestProtocolType, RemoteHostInfo::ProtocolType>::FromMojom`.
pub fn web_request_protocol_type_from_mojom(input: WebRequestProtocolType) -> ProtocolType {
    match input {
        WebRequestProtocolType::kHttpHttps => ProtocolType::HTTP_HTTPS,
        WebRequestProtocolType::kWebSocket => ProtocolType::WEBSOCKET,
    }
}

/// `EnumTraits<mojom::WebRequestContactInitiatorType, RemoteHostInfo::ContactInitiator>::ToMojom`.
///
/// # Panics
///
/// Panics on `CONTACT_INITIATOR_UNSPECIFIED` and on values that the proto does
/// not list, as the C++ `NOTREACHED()` does.
pub fn web_request_contact_initiator_type_to_mojom(
    input: ContactInitiator,
) -> WebRequestContactInitiatorType {
    match input {
        ContactInitiator::EXTENSION => WebRequestContactInitiatorType::kExtension,
        ContactInitiator::CONTENT_SCRIPT => WebRequestContactInitiatorType::kContentScript,
        _ => panic!("NOTREACHED: no mojom WebRequestContactInitiatorType for {input:?}"),
    }
}

/// `EnumTraits<mojom::WebRequestContactInitiatorType, RemoteHostInfo::ContactInitiator>::FromMojom`.
pub fn web_request_contact_initiator_type_from_mojom(
    input: WebRequestContactInitiatorType,
) -> ContactInitiator {
    match input {
        WebRequestContactInitiatorType::kExtension => ContactInitiator::EXTENSION,
        WebRequestContactInitiatorType::kContentScript => ContactInitiator::CONTENT_SCRIPT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_type_round_trips() {
        assert_eq!(
            web_request_protocol_type_to_mojom(ProtocolType::HTTP_HTTPS),
            WebRequestProtocolType::kHttpHttps
        );
        assert_eq!(
            web_request_protocol_type_to_mojom(ProtocolType::WEBSOCKET),
            WebRequestProtocolType::kWebSocket
        );
        for mojom in [
            WebRequestProtocolType::kHttpHttps,
            WebRequestProtocolType::kWebSocket,
        ] {
            assert_eq!(
                web_request_protocol_type_to_mojom(web_request_protocol_type_from_mojom(mojom)),
                mojom
            );
        }
    }

    #[test]
    fn contact_initiator_round_trips() {
        assert_eq!(
            web_request_contact_initiator_type_to_mojom(ContactInitiator::EXTENSION),
            WebRequestContactInitiatorType::kExtension
        );
        assert_eq!(
            web_request_contact_initiator_type_to_mojom(ContactInitiator::CONTENT_SCRIPT),
            WebRequestContactInitiatorType::kContentScript
        );
        for mojom in [
            WebRequestContactInitiatorType::kExtension,
            WebRequestContactInitiatorType::kContentScript,
        ] {
            assert_eq!(
                web_request_contact_initiator_type_to_mojom(
                    web_request_contact_initiator_type_from_mojom(mojom)
                ),
                mojom
            );
        }
    }

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn unspecified_protocol_type_panics() {
        let _ = web_request_protocol_type_to_mojom(ProtocolType::UNSPECIFIED);
    }

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn unspecified_contact_initiator_panics() {
        let _ = web_request_contact_initiator_type_to_mojom(
            ContactInitiator::CONTACT_INITIATOR_UNSPECIFIED,
        );
    }
}
