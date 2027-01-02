// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Part of `chrome/browser/ash/net/network_diagnostics/network_diagnostics_util.{h,cc}`:
//! the STUN functions, `kStunHeaderSize`, `GetStunHeader()` and
//! `GetStunNetworkAnnotationTag()`. The rest of the file is not ported yet.

use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};

/// `kStunHeaderSize` (an `int` in C++).
pub const STUN_HEADER_SIZE: usize = 20;

/// The traffic annotation's proto text, as in the C++ source.
const STUN_ANNOTATION_PROTO: &str = r#"
      semantics {
        sender: "NetworkDiagnosticsRoutines"
        description:
            "Routines send network traffic to hosts in order to "
            "validate the internet connection on a device."
        trigger:
            "A routine attempts a socket connection or makes an http/s "
            "request."
        data:
          "For UDP connections, data is sent along with the origin "
          "(scheme-host-port). The primary purpose of the UDP prober is to "
          "send a STUN packet header to a STUN server. For TCP connections, "
          "only the origin is sent. No user identifier is sent along with the "
          "data."
        destination: GOOGLE_OWNED_SERVICE
      }
      policy {
        cookies_allowed: NO
        policy_exception_justification:
            "Not implemented. Does not contain user identifier."
      }
  "#;

/// `GetStunHeader()`: the fixed 20-byte STUN binding request header.
pub fn get_stun_header() -> &'static [u8; STUN_HEADER_SIZE] {
    static STUN_HEADER: [u8; STUN_HEADER_SIZE] = [
        0x00, 0x01, 0x00, 0x00, 0x21, 0x12, 0xa4, 0x42, 0x79, 0x64, 0x66, 0x36, 0x66, 0x53, 0x42,
        0x73, 0x76, 0x77, 0x76, 0x75,
    ];
    &STUN_HEADER
}

/// `GetStunNetworkAnnotationTag()`: the annotation of STUN traffic.
pub fn get_stun_network_annotation_tag() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new("network_diagnostics_stun"),
        STUN_ANNOTATION_PROTO,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stun_header_has_the_fixed_bytes() {
        let header = get_stun_header();
        assert_eq!(header.len(), STUN_HEADER_SIZE);
        assert_eq!(
            &header[..8],
            &[0x00, 0x01, 0x00, 0x00, 0x21, 0x12, 0xa4, 0x42]
        );
        assert_eq!(header[19], 0x75);
    }
}
