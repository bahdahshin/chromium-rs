// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Constants from `net/dns/public/dns_protocol.h`. That header is not part of
//! this crate's slice, so the values used here are copied from it.

/// Record type A (RFC 1035).
pub const TYPE_A: u16 = 1;
/// Record type CNAME (RFC 1035).
pub const TYPE_CNAME: u16 = 5;
/// Record type PTR (RFC 1035).
pub const TYPE_PTR: u16 = 12;
/// Record type TXT (RFC 1035).
pub const TYPE_TXT: u16 = 16;
/// Record type AAAA (RFC 3596).
pub const TYPE_AAAA: u16 = 28;
/// Record type SRV (RFC 2782).
pub const TYPE_SRV: u16 = 33;
/// Record type OPT (RFC 6891).
pub const TYPE_OPT: u16 = 41;
/// Record type NSEC (RFC 4034).
pub const TYPE_NSEC: u16 = 47;
/// Record type HTTPS (RFC 9460).
pub const TYPE_HTTPS: u16 = 65;

/// Mask for the class of an mDNS record. The top bit is the cache flush bit
/// (RFC 6762).
pub const MDNS_CLASS_MASK: u16 = 0x7FFF;

/// EDNS option codes (RFC 6891, RFC 7830, RFC 8914).
pub const EDNS_PADDING: u16 = 12;
pub const EDNS_EXTENDED_DNS_ERROR: u16 = 15;
