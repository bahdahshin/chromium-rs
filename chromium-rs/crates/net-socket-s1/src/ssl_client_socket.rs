// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of part of `net/socket/ssl_client_socket.h` and
//! `net/socket/ssl_client_socket.cc`.
//!
//! Only `SSLClientSocket::SerializeNextProtos` is here. The rest needs
//! `SSLConfig`, `CertVerifier`, `TransportSecurityState`, the session cache,
//! the SCT auditing delegate, `X509Certificate` and the TLS library. None of
//! those has a crate yet, and the rows of `PORTED.tsv` say so.

use crate::next_proto::{next_proto_to_string, NextProtoVector};

/// Encodes the protocols for the ALPN extension: each one is a length byte
/// followed by its name. A protocol longer than 255 bytes, or empty, is left
/// out. The C++ logs a warning for each one, which this port does not.
pub fn serialize_next_protos(next_protos: &NextProtoVector) -> Vec<u8> {
    let mut wire_protos = Vec::new();
    for &next_proto in next_protos {
        let proto = next_proto_to_string(next_proto);
        let Ok(length) = u8::try_from(proto.len()) else {
            continue;
        };
        if length == 0 {
            continue;
        }
        wire_protos.push(length);
        wire_protos.extend_from_slice(proto.as_bytes());
    }
    wire_protos
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::next_proto::NextProto;

    #[test]
    fn serializes_length_prefixed_names() {
        let protos = vec![NextProto::ProtoHTTP11, NextProto::ProtoHTTP2];
        assert_eq!(
            serialize_next_protos(&protos),
            b"\x08http/1.1\x02h2".to_vec()
        );
    }

    #[test]
    fn unknown_protocol_is_serialized_by_its_name() {
        // `next_proto_to_string` gives "unknown" for ProtoUnknown, which is not
        // empty, so it is kept, as in the C++.
        let protos = vec![NextProto::ProtoUnknown];
        assert_eq!(serialize_next_protos(&protos), b"\x07unknown".to_vec());
    }

    #[test]
    fn empty_list_gives_nothing() {
        assert!(serialize_next_protos(&Vec::new()).is_empty());
    }
}
