// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/public/dns_protocol.h`: the constants of the DNS wire
//! protocol and the header of a DNS message.
//!
//! The C++ names are kept with the `dns_protocol` prefix dropped. The C++
//! constants are in the `net::dns_protocol` namespace.

/// The default DNS port.
pub const DEFAULT_PORT: u16 = 53;
/// The default multicast DNS port.
pub const DEFAULT_PORT_MULTICAST: u16 = 5353;
/// The IPv4 multicast group of mDNS.
pub const MDNS_MULTICAST_GROUP_IPV4: &str = "224.0.0.251";
/// The IPv6 multicast group of mDNS.
pub const MDNS_MULTICAST_GROUP_IPV6: &str = "FF02::FB";

/// The header of a DNS message. The C++ struct is packed, and its six fields
/// are 16 bits each, in network byte order on the wire.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Header {
    pub id: u16,
    pub flags: u16,
    pub qdcount: u16,
    pub ancount: u16,
    pub nscount: u16,
    pub arcount: u16,
}

pub const LABEL_MASK: u8 = 0xc0;
pub const LABEL_POINTER: u8 = 0xc0;
pub const LABEL_DIRECT: u8 = 0x0;
pub const OFFSET_MASK: u16 = 0x3fff;
pub const MDNS_CLASS_MASK: u16 = 0x7FFF;
pub const MAX_NAME_LENGTH: i32 = 255;
pub const MAX_CHAR_NAME_LENGTH: u16 = 254;
pub const MAX_LABEL_LENGTH: i32 = 63;
pub const MAX_UDP_SIZE: i32 = 512;
pub const MAX_MULTICAST_SIZE: i32 = 9000;
pub const RESOURCE_RECORD_SIZE_IN_BYTES_WITHOUT_NAME_AND_RDATA: i32 = 10;
pub const CLASS_IN: u16 = 1;
pub const FLAG_CACHE_FLUSH: u16 = 0x8000;
pub const TYPE_A: u16 = 1;
pub const TYPE_CNAME: u16 = 5;
pub const TYPE_SOA: u16 = 6;
pub const TYPE_PTR: u16 = 12;
pub const TYPE_TXT: u16 = 16;
pub const TYPE_AAAA: u16 = 28;
pub const TYPE_SRV: u16 = 33;
pub const TYPE_OPT: u16 = 41;
pub const TYPE_NSEC: u16 = 47;
pub const TYPE_HTTPS: u16 = 65;
pub const TYPE_ANY: u16 = 255;
pub const RCODE_NOERROR: u8 = 0;
pub const RCODE_FORMERR: u8 = 1;
pub const RCODE_SERVFAIL: u8 = 2;
pub const RCODE_NXDOMAIN: u8 = 3;
pub const RCODE_NOTIMP: u8 = 4;
pub const RCODE_REFUSED: u8 = 5;
pub const EDNS_PADDING: u16 = 12;
pub const EDNS_EXTENDED_DNS_ERROR: u16 = 15;
pub const FLAG_RESPONSE: u16 = 0x8000;
/// Authoritative Answer, a response flag.
pub const FLAG_AA: u16 = 0x400;
/// Recursion Desired, a query flag.
pub const FLAG_RD: u16 = 0x100;
/// Truncated, a server flag.
pub const FLAG_TC: u16 = 0x200;
pub const HTTPS_SERVICE_PARAM_KEY_MANDATORY: u16 = 0;
pub const HTTPS_SERVICE_PARAM_KEY_ALPN: u16 = 1;
pub const HTTPS_SERVICE_PARAM_KEY_NO_DEFAULT_ALPN: u16 = 2;
pub const HTTPS_SERVICE_PARAM_KEY_PORT: u16 = 3;
pub const HTTPS_SERVICE_PARAM_KEY_IPV4_HINT: u16 = 4;
pub const HTTPS_SERVICE_PARAM_KEY_ECH_CONFIG: u16 = 5;
pub const HTTPS_SERVICE_PARAM_KEY_IPV6_HINT: u16 = 6;
/// The default ALPN of an HTTPS service.
pub const HTTPS_SERVICE_DEFAULT_ALPN: &str = "http/1.1";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_is_zero_by_default() {
        assert_eq!(Header::default().qdcount, 0);
        assert_eq!(Header::default().id, 0);
    }

    #[test]
    fn label_bits() {
        assert_eq!(LABEL_MASK & LABEL_POINTER, LABEL_POINTER);
        assert_eq!(OFFSET_MASK, 0x3fff);
        assert_eq!(MAX_NAME_LENGTH, 255);
    }
}
