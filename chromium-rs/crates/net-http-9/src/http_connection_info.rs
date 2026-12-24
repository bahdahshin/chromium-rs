// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_connection_info.{h,cc}`.

/// The kind of connection used to fetch a response.
///
/// The discriminants are persisted, so they must not change. Deprecated
/// values keep their numbers and their names become `Deprecated*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum HttpConnectionInfo {
    Unknown = 0,
    Http11 = 1,
    DeprecatedSpdy2 = 2,
    DeprecatedSpdy3 = 3,
    Http2 = 4,
    QuicUnknownVersion = 5,
    DeprecatedHttp2_14 = 6,
    DeprecatedHttp2_15 = 7,
    Http09 = 8,
    Http10 = 9,
    Quic32 = 10,
    Quic33 = 11,
    Quic34 = 12,
    Quic35 = 13,
    Quic36 = 14,
    Quic37 = 15,
    Quic38 = 16,
    Quic39 = 17,
    Quic40 = 18,
    Quic41 = 19,
    Quic42 = 20,
    Quic43 = 21,
    QuicQ099 = 22,
    Quic44 = 23,
    Quic45 = 24,
    Quic46 = 25,
    Quic47 = 26,
    Quic999 = 27,
    QuicQ048 = 28,
    QuicQ049 = 29,
    QuicQ050 = 30,
    QuicT048 = 31,
    QuicT049 = 32,
    QuicT050 = 33,
    QuicT099 = 34,
    QuicDraft25 = 35,
    QuicDraft27 = 36,
    QuicDraft28 = 37,
    QuicDraft29 = 38,
    QuicT051 = 39,
    QuicRfcV1 = 40,
    DeprecatedQuic2Draft1 = 41,
    Quic2Draft8 = 42,
}

/// `kMaxValue` in the C++ enum: the largest discriminant.
pub const HTTP_CONNECTION_INFO_MAX_VALUE: u8 = HttpConnectionInfo::Quic2Draft8 as u8;

/// The coarse protocol classes used for histograms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpConnectionInfoCoarse {
    Http1,
    Http2,
    Quic,
    Other,
}

/// `HttpConnectionInfoToString`.
///
/// The C++ code calls `NOTREACHED()` for `kDEPRECATED_SPDY2` and then falls
/// through to the `spdy/3` case. This port returns `"spdy/3"` for that value
/// too, and does not stop the process. See the crate documentation.
pub fn http_connection_info_to_string(connection_info: HttpConnectionInfo) -> &'static str {
    use HttpConnectionInfo as I;
    match connection_info {
        I::Unknown => "unknown",
        I::Http11 => "http/1.1",
        I::DeprecatedSpdy2 | I::DeprecatedSpdy3 => "spdy/3",
        // Deprecated HTTP/2 drafts are wire compatible with h2, so they share
        // its name.
        I::DeprecatedHttp2_14 | I::DeprecatedHttp2_15 | I::Http2 => "h2",
        I::QuicUnknownVersion => "http/2+quic",
        I::Quic32 => "http/2+quic/32",
        I::Quic33 => "http/2+quic/33",
        I::Quic34 => "http/2+quic/34",
        I::Quic35 => "http/2+quic/35",
        I::Quic36 => "http/2+quic/36",
        I::Quic37 => "http/2+quic/37",
        I::Quic38 => "http/2+quic/38",
        I::Quic39 => "http/2+quic/39",
        I::Quic40 => "http/2+quic/40",
        I::Quic41 => "http/2+quic/41",
        I::Quic42 => "http/2+quic/42",
        I::Quic43 => "http/2+quic/43",
        I::Quic44 => "http/2+quic/44",
        I::Quic45 => "http/2+quic/45",
        I::Quic46 => "http/2+quic/46",
        I::Quic47 => "http/2+quic/47",
        I::QuicQ048 => "h3-Q048",
        I::QuicT048 => "h3-T048",
        I::QuicQ049 => "h3-Q049",
        I::QuicT049 => "h3-T049",
        I::QuicQ050 => "h3-Q050",
        I::QuicT050 => "h3-T050",
        I::QuicQ099 => "h3-Q099",
        I::QuicDraft25 => "h3-25",
        I::QuicDraft27 => "h3-27",
        I::QuicDraft28 => "h3-28",
        I::QuicDraft29 => "h3-29",
        I::QuicT099 => "h3-T099",
        I::Http09 => "http/0.9",
        I::Http10 => "http/1.0",
        I::Quic999 => "http2+quic/999",
        I::QuicT051 => "h3-T051",
        I::QuicRfcV1 => "h3",
        I::DeprecatedQuic2Draft1 => "h3/quic2draft01",
        I::Quic2Draft8 => "h3/quic2draft08",
    }
}

/// `HttpConnectionInfoCoarseToString`. These strings are used by histograms
/// and must not change.
pub fn http_connection_info_coarse_to_string(
    connection_info_coarse: HttpConnectionInfoCoarse,
) -> &'static str {
    match connection_info_coarse {
        HttpConnectionInfoCoarse::Http1 => "Http1",
        HttpConnectionInfoCoarse::Http2 => "Http2",
        HttpConnectionInfoCoarse::Quic => "Http3",
        HttpConnectionInfoCoarse::Other => "Other",
    }
}

/// `HttpConnectionInfoToCoarse`.
pub fn http_connection_info_to_coarse(info: HttpConnectionInfo) -> HttpConnectionInfoCoarse {
    use HttpConnectionInfo as I;
    match info {
        I::Http09 | I::Http10 | I::Http11 => HttpConnectionInfoCoarse::Http1,
        I::Http2
        | I::DeprecatedSpdy2
        | I::DeprecatedSpdy3
        | I::DeprecatedHttp2_14
        | I::DeprecatedHttp2_15 => HttpConnectionInfoCoarse::Http2,
        I::QuicUnknownVersion
        | I::Quic32
        | I::Quic33
        | I::Quic34
        | I::Quic35
        | I::Quic36
        | I::Quic37
        | I::Quic38
        | I::Quic39
        | I::Quic40
        | I::Quic41
        | I::Quic42
        | I::Quic43
        | I::Quic44
        | I::Quic45
        | I::Quic46
        | I::Quic47
        | I::QuicQ048
        | I::QuicT048
        | I::QuicQ049
        | I::QuicT049
        | I::QuicQ050
        | I::QuicT050
        | I::QuicQ099
        | I::QuicT099
        | I::Quic999
        | I::QuicDraft25
        | I::QuicDraft27
        | I::QuicDraft28
        | I::QuicDraft29
        | I::QuicT051
        | I::QuicRfcV1
        | I::DeprecatedQuic2Draft1
        | I::Quic2Draft8 => HttpConnectionInfoCoarse::Quic,
        I::Unknown => HttpConnectionInfoCoarse::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The expected values below were read from the C++ switch statements.
    #[test]
    fn persisted_values() {
        assert_eq!(0, HttpConnectionInfo::Unknown as u8);
        assert_eq!(4, HttpConnectionInfo::Http2 as u8);
        assert_eq!(10, HttpConnectionInfo::Quic32 as u8);
        assert_eq!(42, HTTP_CONNECTION_INFO_MAX_VALUE);
    }

    #[test]
    fn names() {
        assert_eq!(
            "unknown",
            http_connection_info_to_string(HttpConnectionInfo::Unknown)
        );
        assert_eq!(
            "http/1.1",
            http_connection_info_to_string(HttpConnectionInfo::Http11)
        );
        assert_eq!(
            "spdy/3",
            http_connection_info_to_string(HttpConnectionInfo::DeprecatedSpdy3)
        );
        assert_eq!(
            "h2",
            http_connection_info_to_string(HttpConnectionInfo::DeprecatedHttp2_15)
        );
        assert_eq!(
            "h3-T051",
            http_connection_info_to_string(HttpConnectionInfo::QuicT051)
        );
        assert_eq!(
            "h3",
            http_connection_info_to_string(HttpConnectionInfo::QuicRfcV1)
        );
    }

    #[test]
    fn coarse_names() {
        assert_eq!(
            "Http1",
            http_connection_info_coarse_to_string(HttpConnectionInfoCoarse::Http1)
        );
        assert_eq!(
            "Http3",
            http_connection_info_coarse_to_string(HttpConnectionInfoCoarse::Quic)
        );
        assert_eq!(
            "Other",
            http_connection_info_coarse_to_string(HttpConnectionInfoCoarse::Other)
        );
    }

    #[test]
    fn coarse_mapping() {
        assert_eq!(
            HttpConnectionInfoCoarse::Http1,
            http_connection_info_to_coarse(HttpConnectionInfo::Http10)
        );
        assert_eq!(
            HttpConnectionInfoCoarse::Http2,
            http_connection_info_to_coarse(HttpConnectionInfo::DeprecatedSpdy2)
        );
        assert_eq!(
            HttpConnectionInfoCoarse::Quic,
            http_connection_info_to_coarse(HttpConnectionInfo::Quic2Draft8)
        );
        assert_eq!(
            HttpConnectionInfoCoarse::Other,
            http_connection_info_to_coarse(HttpConnectionInfo::Unknown)
        );
    }
}
