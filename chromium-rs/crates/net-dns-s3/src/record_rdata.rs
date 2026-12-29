// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/record_rdata.{h,cc}`: the parsed RDATA of the record types
//! that the resolver reads.
//!
//! Each type has a `create` function that takes the RDATA bytes and the parser
//! that holds the packet, which is needed to read compressed names. The bytes
//! must be part of the packet of `parser`, as in C++, where names are read with
//! a pointer into the packet.

use std::any::Any;

use chromium_base::bytes::Reader;
use net_base_s1::ip_address::IPAddress;
use net_cert_s2::dns_protocol;

use crate::dns_response::DnsRecordParser;

/// The shortest SRV RDATA: priority, weight and port (RFC 2782).
const SRV_RECORD_MINIMUM_SIZE: usize = 6;

/// The shortest HTTPS RDATA: a 2-octet priority and an empty name.
const HTTPS_RDATA_MINIMUM_SIZE: usize = 3;

/// Returns true if `data` is RDATA in the wire format with a valid size for
/// `type`. Always returns true for types whose size is not known, as in C++.
pub fn has_valid_size(data: &[u8], r#type: u16) -> bool {
    match r#type {
        dns_protocol::TYPE_SRV => data.len() >= SRV_RECORD_MINIMUM_SIZE,
        dns_protocol::TYPE_A => data.len() == IPAddress::IPV4_ADDRESS_SIZE,
        dns_protocol::TYPE_AAAA => data.len() == IPAddress::IPV6_ADDRESS_SIZE,
        dns_protocol::TYPE_HTTPS => data.len() >= HTTPS_RDATA_MINIMUM_SIZE,
        // Names, text and the other types are not checked for size. Unknown
        // types are not checked either (C++ logs them at VLOG(1)).
        _ => true,
    }
}

/// The parsed form of the extra data in a record. It does not include the
/// standard fields of a record such as TTL, name, type and class.
pub trait RecordRdata {
    /// Returns true if `other` has the same type and the same data.
    fn is_equal(&self, other: &dyn RecordRdata) -> bool;

    /// The record type this data belongs to.
    fn r#type(&self) -> u16;

    /// The value as `Any`, so that `is_equal` can check the concrete type.
    fn as_any(&self) -> &dyn Any;
}

/// SRV record format (<http://www.ietf.org/rfc/rfc2782.txt>):
/// 2 bytes network-order unsigned priority, weight and port, then the target
/// as a domain name in wire format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SrvRecordRdata {
    priority: u16,
    weight: u16,
    port: u16,
    target: Vec<u8>,
}

impl SrvRecordRdata {
    /// The record type, `kType` in C++.
    pub const TYPE: u16 = dns_protocol::TYPE_SRV;

    /// Parses SRV RDATA. Returns `None` if the size is wrong or the target
    /// name cannot be read.
    pub fn create(data: &[u8], parser: &DnsRecordParser<'_>) -> Option<Self> {
        if !has_valid_size(data, Self::TYPE) {
            return None;
        }
        let mut reader = Reader::new(data);
        let priority = reader.u16_be()?;
        let weight = reader.u16_be()?;
        let port = reader.u16_be()?;
        let mut target = Vec::new();
        let consumed = parser.read_name(data.get(SRV_RECORD_MINIMUM_SIZE..)?, Some(&mut target));
        if consumed == 0 {
            return None;
        }
        Some(Self {
            priority,
            weight,
            port,
            target,
        })
    }

    pub fn priority(&self) -> u16 {
        self.priority
    }

    pub fn weight(&self) -> u16 {
        self.weight
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// The target, in dotted form. It may hold any bytes.
    pub fn target(&self) -> &[u8] {
        &self.target
    }
}

impl RecordRdata for SrvRecordRdata {
    fn is_equal(&self, other: &dyn RecordRdata) -> bool {
        if other.r#type() != self.r#type() {
            return false;
        }
        let Some(other) = other.as_any().downcast_ref::<Self>() else {
            return false;
        };
        self.weight == other.weight
            && self.port == other.port
            && self.priority == other.priority
            && self.target == other.target
    }

    fn r#type(&self) -> u16 {
        Self::TYPE
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// A record format (<http://www.ietf.org/rfc/rfc1035.txt>): 4 bytes for an
/// IPv4 address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ARecordRdata {
    address: IPAddress,
}

impl ARecordRdata {
    /// The record type, `kType` in C++.
    pub const TYPE: u16 = dns_protocol::TYPE_A;

    /// Parses A RDATA. Returns `None` if the size is not 4 bytes.
    pub fn create(data: &[u8], _parser: &DnsRecordParser<'_>) -> Option<Self> {
        if !has_valid_size(data, Self::TYPE) {
            return None;
        }
        Some(Self {
            address: IPAddress::new(data),
        })
    }

    pub fn address(&self) -> &IPAddress {
        &self.address
    }
}

impl RecordRdata for ARecordRdata {
    fn is_equal(&self, other: &dyn RecordRdata) -> bool {
        if other.r#type() != self.r#type() {
            return false;
        }
        let Some(other) = other.as_any().downcast_ref::<Self>() else {
            return false;
        };
        self.address == other.address
    }

    fn r#type(&self) -> u16 {
        Self::TYPE
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// AAAA record format (<http://www.ietf.org/rfc/rfc1035.txt>): 16 bytes for an
/// IPv6 address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AAAARecordRdata {
    address: IPAddress,
}

impl AAAARecordRdata {
    /// The record type, `kType` in C++.
    pub const TYPE: u16 = dns_protocol::TYPE_AAAA;

    /// Parses AAAA RDATA. Returns `None` if the size is not 16 bytes.
    pub fn create(data: &[u8], _parser: &DnsRecordParser<'_>) -> Option<Self> {
        if !has_valid_size(data, Self::TYPE) {
            return None;
        }
        Some(Self {
            address: IPAddress::new(data),
        })
    }

    pub fn address(&self) -> &IPAddress {
        &self.address
    }
}

impl RecordRdata for AAAARecordRdata {
    fn is_equal(&self, other: &dyn RecordRdata) -> bool {
        if other.r#type() != self.r#type() {
            return false;
        }
        let Some(other) = other.as_any().downcast_ref::<Self>() else {
            return false;
        };
        self.address == other.address
    }

    fn r#type(&self) -> u16 {
        Self::TYPE
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// CNAME record format (<http://www.ietf.org/rfc/rfc1035.txt>): the canonical
/// name, as a domain name in wire format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CnameRecordRdata {
    cname: Vec<u8>,
}

impl CnameRecordRdata {
    /// The record type, `kType` in C++.
    pub const TYPE: u16 = dns_protocol::TYPE_CNAME;

    /// Parses CNAME RDATA. Returns `None` if the name cannot be read.
    pub fn create(data: &[u8], parser: &DnsRecordParser<'_>) -> Option<Self> {
        let mut cname = Vec::new();
        if parser.read_name(data, Some(&mut cname)) == 0 {
            return None;
        }
        Some(Self { cname })
    }

    /// The canonical name, in dotted form. It may hold any bytes.
    pub fn cname(&self) -> &[u8] {
        &self.cname
    }
}

impl RecordRdata for CnameRecordRdata {
    fn is_equal(&self, other: &dyn RecordRdata) -> bool {
        if other.r#type() != self.r#type() {
            return false;
        }
        let Some(other) = other.as_any().downcast_ref::<Self>() else {
            return false;
        };
        self.cname == other.cname
    }

    fn r#type(&self) -> u16 {
        Self::TYPE
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// PTR record format (<http://www.ietf.org/rfc/rfc1035.txt>): a domain name in
/// wire format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PtrRecordRdata {
    ptrdomain: Vec<u8>,
}

impl PtrRecordRdata {
    /// The record type, `kType` in C++.
    pub const TYPE: u16 = dns_protocol::TYPE_PTR;

    /// Parses PTR RDATA. Returns `None` if the name cannot be read.
    pub fn create(data: &[u8], parser: &DnsRecordParser<'_>) -> Option<Self> {
        let mut ptrdomain = Vec::new();
        if parser.read_name(data, Some(&mut ptrdomain)) == 0 {
            return None;
        }
        Some(Self { ptrdomain })
    }

    /// The domain, in dotted form. It may hold any bytes.
    pub fn ptrdomain(&self) -> &[u8] {
        &self.ptrdomain
    }
}

impl RecordRdata for PtrRecordRdata {
    fn is_equal(&self, other: &dyn RecordRdata) -> bool {
        if other.r#type() != self.r#type() {
            return false;
        }
        let Some(other) = other.as_any().downcast_ref::<Self>() else {
            return false;
        };
        self.ptrdomain == other.ptrdomain
    }

    fn r#type(&self) -> u16 {
        Self::TYPE
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// TXT record format (<http://www.ietf.org/rfc/rfc1035.txt>): one or more
/// character-strings. Each is a length octet followed by that many characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TxtRecordRdata {
    texts: Vec<Vec<u8>>,
}

impl TxtRecordRdata {
    /// The record type, `kType` in C++.
    pub const TYPE: u16 = dns_protocol::TYPE_TXT;

    /// Parses TXT RDATA. Returns `None` if the data is empty or a
    /// character-string is cut short.
    pub fn create(data: &[u8], _parser: &DnsRecordParser<'_>) -> Option<Self> {
        // Per RFC 1035, section 3.3.14, a TXT record must contain at least one
        // string entry.
        if data.is_empty() {
            return None;
        }
        let mut reader = Reader::new(data);
        let mut texts = Vec::new();
        while !reader.remaining().is_empty() {
            let length = reader.u8()?;
            let text = reader.read(usize::from(length))?;
            texts.push(text.to_vec());
        }
        Some(Self { texts })
    }

    /// The character-strings, in order. Each may hold any bytes.
    pub fn texts(&self) -> &[Vec<u8>] {
        &self.texts
    }
}

impl RecordRdata for TxtRecordRdata {
    fn is_equal(&self, other: &dyn RecordRdata) -> bool {
        if other.r#type() != self.r#type() {
            return false;
        }
        let Some(other) = other.as_any().downcast_ref::<Self>() else {
            return false;
        };
        self.texts == other.texts
    }

    fn r#type(&self) -> u16 {
        Self::TYPE
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Only the subset of the NSEC record format that mDNS needs. The format is in
/// <http://www.ietf.org/rfc/rfc3845.txt>, and the mDNS subset in
/// <http://www.rfc-editor.org/rfc/rfc6762.txt>, section 6.1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NsecRecordRdata {
    bitmap: Vec<u8>,
}

impl NsecRecordRdata {
    /// The record type, `kType` in C++.
    pub const TYPE: u16 = dns_protocol::TYPE_NSEC;

    /// Parses NSEC RDATA. Returns `None` if the bitmap is missing, has a block
    /// other than zero, or is not 1 to 32 bytes long.
    pub fn create(data: &[u8], parser: &DnsRecordParser<'_>) -> Option<Self> {
        // The "next domain" is read and ignored, since it has no meaning for
        // mDNS.
        let next_domain_length = parser.read_name(data, None);
        // If the next domain was not read, or the data is too short for the
        // bitmap header, there is no record.
        if next_domain_length == 0 || data.len() < next_domain_length + 2 {
            return None;
        }
        // The block number must be zero in mDNS-specific NSEC records. The
        // bitmap length must be between 1 and 32.
        let block_number = *data.get(next_domain_length)?;
        let length = *data.get(next_domain_length + 1)?;
        if block_number != 0 || length == 0 || length > 32 {
            return None;
        }
        let bitmap_data = data.get(next_domain_length + 2..)?;
        // A single block holds the whole bitmap, so the data must end exactly
        // after it.
        if bitmap_data.len() != usize::from(length) {
            return None;
        }
        Some(Self {
            bitmap: bitmap_data.to_vec(),
        })
    }

    /// The length of the bitmap in bits. It is between 8 and 256, per RFC 3845,
    /// section 2.1.2.
    pub fn bitmap_length(&self) -> u16 {
        debug_assert!(self.bitmap.len() <= 32);
        // The bitmap holds at most 32 bytes, so 256 bits fit in u16.
        u16::try_from(self.bitmap.len() * 8).unwrap_or(u16::MAX)
    }

    /// Returns bit `i` of the bitmap. Bits within a byte go from the most to the
    /// least significant. If the bit is set, a record of type `i` exists for the
    /// domain name of this NSEC record.
    pub fn get_bit(&self, i: usize) -> bool {
        let byte_num = i / 8;
        let Some(&byte) = self.bitmap.get(byte_num) else {
            return false;
        };
        let bit_num = 7 - i % 8;
        (byte & (1 << bit_num)) != 0
    }
}

impl RecordRdata for NsecRecordRdata {
    fn is_equal(&self, other: &dyn RecordRdata) -> bool {
        if other.r#type() != self.r#type() {
            return false;
        }
        let Some(other) = other.as_any().downcast_ref::<Self>() else {
            return false;
        };
        self.bitmap == other.bitmap
    }

    fn r#type(&self) -> u16 {
        Self::TYPE
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

#[cfg(test)]
mod tests;
