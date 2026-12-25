// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/socket/next_proto.h` and `net/socket/next_proto.cc`.
//!
//! `base::EnumSet<NextProto, ...>` is a `BTreeSet` here.

use std::collections::BTreeSet;

/// The application protocol negotiated on a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum NextProto {
    ProtoUnknown = 0,
    ProtoHTTP11 = 1,
    ProtoHTTP2 = 2,
    ProtoQUIC = 3,
}

/// The largest value of [`NextProto`]. Mirrors `NextProto::kMaxValue`.
pub const NEXT_PROTO_MAX_VALUE: NextProto = NextProto::ProtoQUIC;

/// A list of protocols.
pub type NextProtoVector = Vec<NextProto>;

/// A set of protocols.
pub type NextProtoSet = BTreeSet<NextProto>;

/// Returns the protocol named by an ALPN string, or `ProtoUnknown`.
pub fn next_proto_from_string(proto_string: &str) -> NextProto {
    match proto_string {
        "http/1.1" => NextProto::ProtoHTTP11,
        "h2" => NextProto::ProtoHTTP2,
        "quic" | "hq" => NextProto::ProtoQUIC,
        _ => NextProto::ProtoUnknown,
    }
}

/// Returns the name of `next_proto`, or "unknown".
pub fn next_proto_to_string(next_proto: NextProto) -> &'static str {
    match next_proto {
        NextProto::ProtoHTTP11 => "http/1.1",
        NextProto::ProtoHTTP2 => "h2",
        NextProto::ProtoQUIC => "quic",
        NextProto::ProtoUnknown => "unknown",
    }
}

/// Returns the histogram suffix for `next_proto`.
pub fn negotiated_protocol_to_histogram_suffix(next_proto: NextProto) -> &'static str {
    match next_proto {
        NextProto::ProtoHTTP11 => "H1",
        NextProto::ProtoHTTP2 => "H2",
        NextProto::ProtoQUIC => "H3",
        NextProto::ProtoUnknown => "Unknown",
    }
}

/// Returns the coalesced histogram suffix for `next_proto`. Unknown protocols
/// count as HTTP/1.1.
pub fn negotiated_protocol_to_histogram_suffix_coalesced(next_proto: NextProto) -> &'static str {
    match next_proto {
        NextProto::ProtoHTTP11 | NextProto::ProtoUnknown => "H1",
        NextProto::ProtoHTTP2 => "H2",
        NextProto::ProtoQUIC => "H3",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_string() {
        assert_eq!(next_proto_from_string("http/1.1"), NextProto::ProtoHTTP11);
        assert_eq!(next_proto_from_string("h2"), NextProto::ProtoHTTP2);
        assert_eq!(next_proto_from_string("quic"), NextProto::ProtoQUIC);
        assert_eq!(next_proto_from_string("hq"), NextProto::ProtoQUIC);
        assert_eq!(next_proto_from_string("h3"), NextProto::ProtoUnknown);
        assert_eq!(next_proto_from_string(""), NextProto::ProtoUnknown);
    }

    #[test]
    fn to_string() {
        assert_eq!(next_proto_to_string(NextProto::ProtoHTTP11), "http/1.1");
        assert_eq!(next_proto_to_string(NextProto::ProtoHTTP2), "h2");
        assert_eq!(next_proto_to_string(NextProto::ProtoQUIC), "quic");
        assert_eq!(next_proto_to_string(NextProto::ProtoUnknown), "unknown");
    }

    #[test]
    fn histogram_suffixes() {
        assert_eq!(
            negotiated_protocol_to_histogram_suffix(NextProto::ProtoUnknown),
            "Unknown"
        );
        assert_eq!(
            negotiated_protocol_to_histogram_suffix_coalesced(NextProto::ProtoUnknown),
            "H1"
        );
        assert_eq!(
            negotiated_protocol_to_histogram_suffix_coalesced(NextProto::ProtoQUIC),
            "H3"
        );
    }
}
