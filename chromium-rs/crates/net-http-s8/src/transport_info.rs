// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net::TransportInfo` from `net/base/transport_info.{h,cc}`: how a connection
//! reaches its peer.

use std::fmt;

use net_base_s2::ip_endpoint::IPEndPoint;
use net_ssl_s1::next_proto::{next_proto_to_string, NextProto};

/// `net::TransportType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TransportType {
    /// `kDirect`: directly to a peer.
    #[default]
    Direct,
    /// `kProxied`: to a proxy of some kind.
    Proxied,
    /// `kCached`: "established" to a cache entry.
    Cached,
    /// `kCachedFromProxy`: to a cache entry that was loaded through a proxy.
    CachedFromProxy,
}

/// `net::TransportTypeToString`.
pub fn transport_type_to_string(transport_type: TransportType) -> &'static str {
    match transport_type {
        TransportType::Direct => "TransportType::kDirect",
        TransportType::Proxied => "TransportType::kProxied",
        TransportType::Cached => "TransportType::kCached",
        TransportType::CachedFromProxy => "TransportType::kCachedFromProxy",
    }
}

impl fmt::Display for TransportType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(transport_type_to_string(*self))
    }
}

/// `net::TransportInfo`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransportInfo {
    pub transport_type: TransportType,
    /// The peer or the proxy that the resource came from, which for a cached
    /// resource is the original one.
    pub endpoint: IPEndPoint,
    /// The value of the ACCEPT_CH frame of HTTP/2 or HTTP/3. Empty if cached.
    pub accept_ch_frame: Vec<u8>,
    /// Whether the connection was secure, with a certificate of a standard root.
    /// Always false if cached.
    pub cert_is_issued_by_known_root: bool,
    /// Always `ProtoUnknown` if cached.
    pub negotiated_protocol: NextProto,
}

impl Default for TransportInfo {
    fn default() -> Self {
        Self {
            transport_type: TransportType::Direct,
            endpoint: IPEndPoint::default(),
            accept_ch_frame: Vec::new(),
            cert_is_issued_by_known_root: false,
            negotiated_protocol: NextProto::ProtoUnknown,
        }
    }
}

impl TransportInfo {
    /// `TransportInfo(type, endpoint, accept_ch_frame, ...)`. A cached transport
    /// must have no ACCEPT_CH frame. As in C++, only debug builds check that.
    pub fn new(
        transport_type: TransportType,
        endpoint: IPEndPoint,
        accept_ch_frame: Vec<u8>,
        cert_is_issued_by_known_root: bool,
        negotiated_protocol: NextProto,
    ) -> Self {
        match transport_type {
            TransportType::Cached | TransportType::CachedFromProxy => {
                debug_assert!(accept_ch_frame.is_empty());
            }
            TransportType::Direct | TransportType::Proxied => {}
        }
        Self {
            transport_type,
            endpoint,
            accept_ch_frame,
            cert_is_issued_by_known_root,
            negotiated_protocol,
        }
    }
}

/// `TransportInfo::ToString`. Bytes of the frame that are not UTF-8 are replaced
/// here, but not in C++.
impl fmt::Display for TransportInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "TransportInfo{{ type = {}, endpoint = {}, accept_ch_frame = {}, \
             cert_is_issued_by_known_root = {}, negotiated_protocol = {} }}",
            self.transport_type,
            self.endpoint,
            String::from_utf8_lossy(&self.accept_ch_frame),
            self.cert_is_issued_by_known_root,
            next_proto_to_string(self.negotiated_protocol),
        )
    }
}

#[cfg(test)]
mod tests {
    use net_base_s1::ip_address::IPAddress;

    use super::*;

    // There are no C++ tests of this file.

    #[test]
    fn text() {
        let info = TransportInfo::new(
            TransportType::Proxied,
            IPEndPoint::new(IPAddress::ipv4_localhost(), 80, None),
            b"foo".to_vec(),
            true,
            NextProto::ProtoHTTP2,
        );
        assert_eq!(
            info.to_string(),
            "TransportInfo{ type = TransportType::kProxied, endpoint = 127.0.0.1:80, \
             accept_ch_frame = foo, cert_is_issued_by_known_root = true, \
             negotiated_protocol = h2 }"
        );
        assert_ne!(info, TransportInfo::default());
        assert_eq!(
            TransportType::CachedFromProxy.to_string(),
            "TransportType::kCachedFromProxy"
        );
        assert_eq!(TransportType::Cached.to_string(), "TransportType::kCached");
        assert_eq!(
            TransportType::default().to_string(),
            "TransportType::kDirect"
        );
    }
}
