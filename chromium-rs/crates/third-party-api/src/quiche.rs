// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The few types of QUICHE (QUIC and HTTP/2) that Chromium's `net` code passes
//! around: versions, tags, server names and settings.
//!
//! QUICHE is not part of the Chromium repository. This was written from its
//! public behaviour and not compared with its source.

use std::collections::BTreeMap;

/// The handshake of a QUIC version (`quic::HandshakeProtocol`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HandshakeProtocol {
    #[default]
    Unsupported,
    QuicCrypto,
    Tls13,
}

/// The transport of a QUIC version (`quic::QuicTransportVersion`), with the
/// values that QUICHE uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum QuicTransportVersion {
    #[default]
    Unsupported = 0,
    Version46 = 46,
    IetfDraft29 = 73,
    IetfRfcV1 = 80,
    IetfRfcV2 = 82,
    ReservedForNegotiation = 999,
}

/// A QUIC version (`quic::ParsedQuicVersion`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParsedQuicVersion {
    pub handshake_protocol: HandshakeProtocol,
    pub transport_version: QuicTransportVersion,
}

pub type ParsedQuicVersionVector = Vec<ParsedQuicVersion>;

impl ParsedQuicVersion {
    pub const fn rfc_v2() -> Self {
        Self::tls(QuicTransportVersion::IetfRfcV2)
    }

    pub const fn rfc_v1() -> Self {
        Self::tls(QuicTransportVersion::IetfRfcV1)
    }

    pub const fn draft29() -> Self {
        Self::tls(QuicTransportVersion::IetfDraft29)
    }

    pub const fn q046() -> Self {
        Self {
            handshake_protocol: HandshakeProtocol::QuicCrypto,
            transport_version: QuicTransportVersion::Version46,
        }
    }

    pub const fn unsupported() -> Self {
        Self {
            handshake_protocol: HandshakeProtocol::Unsupported,
            transport_version: QuicTransportVersion::Unsupported,
        }
    }

    const fn tls(transport_version: QuicTransportVersion) -> Self {
        Self {
            handshake_protocol: HandshakeProtocol::Tls13,
            transport_version,
        }
    }

    pub fn is_known(&self) -> bool {
        self.transport_version != QuicTransportVersion::Unsupported
    }

    /// True for the versions that carry HTTP/3.
    pub fn uses_http3(&self) -> bool {
        matches!(
            self.transport_version,
            QuicTransportVersion::IetfDraft29
                | QuicTransportVersion::IetfRfcV1
                | QuicTransportVersion::IetfRfcV2
        )
    }

    /// True when the ALPN of this version stands for RFCv1.
    pub fn alpn_defer_to_rfc_v1(&self) -> bool {
        self.transport_version == QuicTransportVersion::IetfRfcV2
    }
}

/// `quic::AllSupportedVersions()`, the most preferred first.
pub fn all_supported_versions() -> ParsedQuicVersionVector {
    vec![
        ParsedQuicVersion::rfc_v2(),
        ParsedQuicVersion::rfc_v1(),
        ParsedQuicVersion::draft29(),
        ParsedQuicVersion::q046(),
    ]
}

/// `quic::AlpnForVersion()`.
pub fn alpn_for_version(version: ParsedQuicVersion) -> &'static str {
    match version.transport_version {
        QuicTransportVersion::IetfRfcV1 | QuicTransportVersion::IetfRfcV2 => "h3",
        QuicTransportVersion::IetfDraft29 => "h3-29",
        QuicTransportVersion::Version46 => "h3-Q046",
        _ => "h3-0000",
    }
}

/// `quic::ParsedQuicVersionToString()`.
pub fn parsed_quic_version_to_string(version: ParsedQuicVersion) -> &'static str {
    match version.transport_version {
        QuicTransportVersion::IetfRfcV2 => "RFCv2",
        QuicTransportVersion::IetfRfcV1 => "RFCv1",
        QuicTransportVersion::IetfDraft29 => "draft29",
        QuicTransportVersion::Version46 => "Q046",
        _ => "0",
    }
}

/// `quic::ParseQuicVersionString()`: a name such as `RFCv1`, an ALPN such as
/// `h3`, or a number such as `46`.
pub fn parse_quic_version_string(text: &str) -> ParsedQuicVersion {
    if text == "46" {
        return ParsedQuicVersion::q046();
    }
    all_supported_versions()
        .into_iter()
        .find(|&version| {
            text == parsed_quic_version_to_string(version)
                || (text == alpn_for_version(version) && !version.alpn_defer_to_rfc_v1())
        })
        .unwrap_or_default()
}

/// `quic::SpdyUtils::ExtractQuicVersionFromAltSvcEntry()`, from the protocol of
/// the entry.
pub fn extract_quic_version_from_alt_svc_entry(
    protocol_id: &str,
    supported_versions: &[ParsedQuicVersion],
) -> ParsedQuicVersion {
    supported_versions
        .iter()
        .copied()
        .find(|version| {
            !version.alpn_defer_to_rfc_v1() && alpn_for_version(*version) == protocol_id
        })
        .unwrap_or_default()
}

/// Four characters, the first in the lowest byte (`quic::QuicTag`).
pub type QuicTag = u32;
pub type QuicTagVector = Vec<QuicTag>;

/// `quic::MakeQuicTag()`.
pub const fn make_quic_tag(tag: [u8; 4]) -> QuicTag {
    u32::from_le_bytes(tag)
}

/// `quic::QuicTagToString()`: the four characters, or eight hexadecimal digits if
/// one of them cannot be printed. A last byte of 0 or 0xff becomes a space.
pub fn quic_tag_to_string(tag: QuicTag) -> String {
    if tag == 0 {
        return "0".to_string();
    }
    let bytes = tag.to_le_bytes();
    let mut chars = bytes;
    if matches!(chars[3], 0 | 0xff) {
        chars[3] = b' ';
    }
    if chars.iter().all(|c| (0x20..0x7f).contains(c)) {
        chars.iter().map(|c| char::from(*c)).collect()
    } else {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}

/// The host and port of a QUIC server (`quic::QuicServerId`).
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QuicServerId {
    host: String,
    port: u16,
}

impl QuicServerId {
    pub fn new(host: impl Into<String>, port: u16) -> Self {
        Self {
            host: host.into(),
            port,
        }
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// `host:port`. An IPv6 host keeps the brackets that it was given with.
    pub fn to_host_port_string(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}

/// The number of an HTTP/2 setting (`spdy::SpdySettingsId`).
pub type SpdySettingsId = u16;
/// `spdy::SettingsMap`.
pub type SettingsMap = BTreeMap<SpdySettingsId, u32>;

pub const SETTINGS_HEADER_TABLE_SIZE: SpdySettingsId = 1;
pub const SETTINGS_ENABLE_PUSH: SpdySettingsId = 2;
pub const SETTINGS_MAX_CONCURRENT_STREAMS: SpdySettingsId = 3;
pub const SETTINGS_INITIAL_WINDOW_SIZE: SpdySettingsId = 4;
pub const SETTINGS_MAX_FRAME_SIZE: SpdySettingsId = 5;
pub const SETTINGS_MAX_HEADER_LIST_SIZE: SpdySettingsId = 6;
pub const SETTINGS_ENABLE_CONNECT_PROTOCOL: SpdySettingsId = 8;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_version_is_found_by_its_name() {
        for version in all_supported_versions() {
            assert!(version.is_known());
            assert_eq!(
                version,
                parse_quic_version_string(parsed_quic_version_to_string(version))
            );
        }
        assert_eq!(
            ParsedQuicVersion::unsupported(),
            parse_quic_version_string("")
        );
    }

    #[test]
    fn h3_is_rfc_v1() {
        assert_eq!(ParsedQuicVersion::rfc_v1(), parse_quic_version_string("h3"));
        let all = all_supported_versions();
        assert_eq!(
            ParsedQuicVersion::rfc_v1(),
            extract_quic_version_from_alt_svc_entry("h3", &all)
        );
        assert!(!extract_quic_version_from_alt_svc_entry("h2", &all).is_known());
    }

    #[test]
    fn the_first_character_of_a_tag_is_the_lowest_byte() {
        assert_eq!(0x4F4C_4843, make_quic_tag(*b"CHLO"));
    }

    #[test]
    fn tag_text() {
        assert_eq!(quic_tag_to_string(make_quic_tag(*b"SCFG")), "SCFG");
        assert_eq!(quic_tag_to_string(make_quic_tag(*b"SNO ")), "SNO ");
        assert_eq!(quic_tag_to_string(make_quic_tag(*b"CRT\0")), "CRT ");
        assert_eq!(quic_tag_to_string(make_quic_tag(*b"CRT\xff")), "CRT ");
        assert_eq!(
            quic_tag_to_string(make_quic_tag([b'C', 0, b'L', 0x1f])),
            "43004c1f"
        );
        assert_eq!(quic_tag_to_string(0), "0");
    }
}
