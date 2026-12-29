// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/dns_query.{h,cc}`: an on-the-wire DNS query message.
//!
//! The header, question and OPT record are written into one owned buffer, in
//! the same byte layout as the DNS wire format.

use chromium_base::bytes::Reader;
use chromium_base::feature::FeatureList;
use net_base_s3::features::USE_STRUCTURED_DNS_ERRORS;
use net_base_s4::io_buffer::{IOBuffer, IOBufferWithSize};
use net_cert_s2::dns_protocol::{Header, CLASS_IN, FLAG_RD, FLAG_RESPONSE};
use net_dns_14::dns_protocol::{EDNS_EXTENDED_DNS_ERROR, EDNS_PADDING, TYPE_OPT};
use net_dns_14::opt_record_rdata::{EdeOpt, Opt, OptRecordRdata, PaddingOpt, OPT_HEADER_SIZE};
use net_http_s2::dns_names_util::network_to_dotted_name;

/// Size of the DNS header (RFC 1035, section 4.1.1).
const HEADER_SIZE: usize = 12;

/// Size of the fixed part of an OPT RR. https://tools.ietf.org/html/rfc6891#section-6.1.2
const OPT_RR_FIXED_SIZE: usize = 11;

/// https://tools.ietf.org/html/rfc6891#section-6.2.5
/// Upstream note (robpercival): a good value for this is not determined programmatically.
const MAX_UDP_PAYLOAD_SIZE: u16 = 4096;

/// `dns_protocol::kMaxNameLength`, as a `usize`.
const MAX_NAME_LENGTH_USIZE: usize = 255;

/// The padding block length of `BLOCK_LENGTH_128`.
const PADDING_BLOCK_LENGTH: usize = 128;

/// Returns the size of the question section for a QNAME of `qname_size`
/// bytes: QNAME, QTYPE and QCLASS.
fn question_size(qname_size: usize) -> usize {
    qname_size + 2 + 2
}

/// Buffer size of OPT record for `rdata`. Does not include the OPT record or
/// the RDATA added for padding.
fn opt_record_size(rdata: Option<&OptRecordRdata>) -> usize {
    rdata.map_or(0, |rdata| OPT_RR_FIXED_SIZE + rdata.buf().len())
}

/// Padding size includes the OPT header for the padding. It does not include
/// the OPT record header (`OPT_RR_FIXED_SIZE`), even when added just for padding.
fn determine_padding_size(unpadded_size: usize, padding_strategy: PaddingStrategy) -> usize {
    match padding_strategy {
        PaddingStrategy::None => 0,
        PaddingStrategy::BlockLength128 => {
            let mut padding_size = OPT_HEADER_SIZE;
            let remainder = (padding_size + unpadded_size) % PADDING_BLOCK_LENGTH;
            padding_size += (PADDING_BLOCK_LENGTH - remainder) % PADDING_BLOCK_LENGTH;
            debug_assert_eq!((unpadded_size + padding_size) % PADDING_BLOCK_LENGTH, 0);
            padding_size
        }
    }
}

/// Builds OPT record rdata for the query by cloning `opt_rdata` (if any),
/// adding feature-driven EDNS options, and adding padding if requested.
/// Returns `None` if no OPT record is needed.
fn merge_opt_record_rdata_and_add_padding(
    opt_rdata: Option<&OptRecordRdata>,
    padding_strategy: PaddingStrategy,
    no_opt_buffer_size: usize,
    features: &FeatureList,
) -> Option<OptRecordRdata> {
    let structured_errors_enabled = features.is_enabled(&USE_STRUCTURED_DNS_ERRORS);

    // If no input OPT record rdata, no padding, and structured errors are
    // disabled, no OPT record rdata is needed.
    if opt_rdata.is_none()
        && padding_strategy == PaddingStrategy::None
        && !structured_errors_enabled
    {
        return None;
    }

    // The C++ code re-parses the input buffer. The input was already parsed, so
    // a clone has the same options and bytes.
    let mut merged_opt_rdata = match opt_rdata {
        Some(rdata) => rdata.clone(),
        None => OptRecordRdata::default(),
    };

    // If kUseStructuredDnsErrors is enabled, ensure EDE option exists.
    if structured_errors_enabled && !merged_opt_rdata.contains_opt_code(EDNS_EXTENDED_DNS_ERROR) {
        merged_opt_rdata.add_opt(Opt::Ede(EdeOpt::create_structured_errors_request()));
    }

    let unpadded_size = no_opt_buffer_size + opt_record_size(Some(&merged_opt_rdata));
    let padding_size = determine_padding_size(unpadded_size, padding_strategy);

    if padding_size > 0 {
        // `merged_opt_rdata` must not already contain padding if DnsQuery is to
        // add padding.
        debug_assert!(!merged_opt_rdata.contains_opt_code(EDNS_PADDING));
        // OPT header is the minimum amount of padding.
        debug_assert!(padding_size >= OPT_HEADER_SIZE);

        // The padding length is below 128 here, so it fits in a `u16`.
        let padding_len = u16::try_from(padding_size - OPT_HEADER_SIZE).unwrap_or(u16::MAX);
        merged_opt_rdata.add_opt(Opt::Padding(PaddingOpt::with_len(padding_len)));
    }

    Some(merged_opt_rdata)
}

/// Reads the six 16-bit header fields. Returns `None` if the header is short.
fn read_header(reader: &mut Reader<'_>) -> Option<Header> {
    Some(Header {
        id: reader.u16_be()?,
        flags: reader.u16_be()?,
        qdcount: reader.u16_be()?,
        ancount: reader.u16_be()?,
        nscount: reader.u16_be()?,
        arcount: reader.u16_be()?,
    })
}

/// Reads an uncompressed name in DNS format, for example
/// `"\x03" "www" "\x08" "chromium" "\x03" "com" "\x00"`. The name is written to
/// `out` with its terminating zero label. Compression pointers are rejected.
/// Returns false on malformed input. The C++ code calls this `ReadName`.
fn read_name(reader: &mut Reader<'_>, out: &mut Vec<u8>) -> bool {
    out.clear();
    let Some(mut label_length) = reader.u8() else {
        return false;
    };
    while label_length != 0 {
        let label_length_usize = usize::from(label_length);
        if out.len() + 1 + label_length_usize > MAX_NAME_LENGTH_USIZE {
            return false;
        }
        out.push(label_length);

        let Some(label) = reader.read(label_length_usize) else {
            return false;
        };
        out.extend_from_slice(label);

        let Some(next) = reader.u8() else {
            return false;
        };
        label_length = next;
    }
    debug_assert!(out.len() <= MAX_NAME_LENGTH_USIZE);
    out.push(0);
    true
}

/// `DnsQuery::PaddingStrategy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaddingStrategy {
    /// Query will not be padded. Recommended strategy when the query will not
    /// be encrypted.
    None,
    /// Query will be padded to the next multiple of 128 octets. Recommended
    /// strategy (per RFC 8467) when the query will be encrypted, for example
    /// through DNS-over-HTTPS.
    BlockLength128,
}

/// Represents an on-the-wire DNS query message as an object.
///
/// Copies are independent: `Clone` copies the whole buffer, as the C++ copy
/// constructor does. The buffer is owned. C++ shares it between the query and
/// its caller, so writes made through one are seen through the other. Here the
/// query owns it.
#[derive(Debug)]
pub struct DnsQuery {
    /// Size of the DNS name (*NOT* hostname) we are trying to resolve. Used to
    /// calculate offsets.
    qname_size: usize,
    /// Contains query bytes, in the DNS wire format.
    io_buffer: IOBufferWithSize,
}

impl Clone for DnsQuery {
    /// Copies the query, with an independent buffer. C++ `DnsQuery(const DnsQuery&)`.
    fn clone(&self) -> Self {
        let mut copy = Self::from_buffer(IOBufferWithSize::new(0));
        copy.copy_from(self);
        copy
    }
}

impl DnsQuery {
    /// Constructs a query message from `qname`, which *MUST* be in a valid DNS
    /// name format, and `qtype`. The qclass is set to IN.
    ///
    /// If `opt_rdata` is `Some`, an OPT record is added to the "Additional"
    /// section of the query. `features` is the feature list that the C++ code
    /// reads from the global `base::FeatureList`.
    pub fn new(
        id: u16,
        qname: &[u8],
        qtype: u16,
        opt_rdata: Option<&OptRecordRdata>,
        padding_strategy: PaddingStrategy,
        features: &FeatureList,
    ) -> Self {
        debug_assert!(network_to_dotted_name(qname, false).is_some_and(|name| !name.is_empty()));

        let qname_size = qname.len();
        let mut buffer_size = HEADER_SIZE + question_size(qname_size);
        let merged_opt_rdata = merge_opt_record_rdata_and_add_padding(
            opt_rdata,
            padding_strategy,
            buffer_size,
            features,
        );
        if merged_opt_rdata.is_some() {
            buffer_size += opt_record_size(merged_opt_rdata.as_ref());
        }

        let arcount: u16 = if merged_opt_rdata.is_some() { 1 } else { 0 };
        let mut bytes: Vec<u8> = Vec::with_capacity(buffer_size);

        // Header. The template sets the RD bit and QDCOUNT to 1.
        bytes.extend_from_slice(&id.to_be_bytes());
        bytes.extend_from_slice(&FLAG_RD.to_be_bytes());
        bytes.extend_from_slice(&1u16.to_be_bytes());
        bytes.extend_from_slice(&0u16.to_be_bytes());
        bytes.extend_from_slice(&0u16.to_be_bytes());
        bytes.extend_from_slice(&arcount.to_be_bytes());

        // Question section, after the header.
        bytes.extend_from_slice(qname);
        bytes.extend_from_slice(&qtype.to_be_bytes());
        bytes.extend_from_slice(&CLASS_IN.to_be_bytes());

        if let Some(merged) = &merged_opt_rdata {
            debug_assert_ne!(merged.opt_count(), 0);

            // OPT pseudo-resource record.
            bytes.push(0); // empty domain name (root domain)
            bytes.extend_from_slice(&TYPE_OPT.to_be_bytes());
            bytes.extend_from_slice(&MAX_UDP_PAYLOAD_SIZE.to_be_bytes()); // class
                                                                          // TTL: rcode does not apply to requests, version 0, and no "DNSSEC OK"
                                                                          // flag. Upstream note (robpercival): set the "DNSSEC OK" flag if DNSSEC is supported.
            bytes.push(0); // rcode
            bytes.push(0); // version
            bytes.extend_from_slice(&0u16.to_be_bytes()); // flags

            // RDATA.
            let rdata = merged.buf();
            // The length is written as a `uint16_t`, so a longer RDATA is cut to
            // its low 16 bits, as in C++.
            let rdlen = (rdata.len() & 0xFFFF) as u16;
            bytes.extend_from_slice(&rdlen.to_be_bytes());
            bytes.extend_from_slice(rdata);
        }

        let mut io_buffer = IOBufferWithSize::new(bytes.len());
        for (dst, src) in io_buffer.span_mut().iter_mut().zip(bytes.iter()) {
            *dst = *src;
        }

        Self {
            qname_size,
            io_buffer,
        }
    }

    /// Constructs an empty query from a raw packet in `buffer`. If the raw
    /// packet represents a valid DNS query in the wire format (RFC 1035),
    /// [`Self::parse`] populates the query.
    pub fn from_buffer(buffer: IOBufferWithSize) -> Self {
        Self {
            qname_size: 0,
            io_buffer: buffer,
        }
    }

    /// Copies `orig` into `self`, with a new buffer of the same bytes. C++
    /// `CopyFrom`.
    fn copy_from(&mut self, orig: &DnsQuery) {
        self.qname_size = orig.qname_size;
        let source = orig.io_buffer.span();
        let mut buffer = IOBufferWithSize::new(source.len());
        for (dst, src) in buffer.span_mut().iter_mut().zip(source.iter()) {
            *dst = *src;
        }
        self.io_buffer = buffer;
    }

    /// Returns the first 12 bytes of the buffer, which hold the header. `None`
    /// if the buffer is shorter than a header.
    fn header_bytes(&self) -> Option<&[u8]> {
        self.io_buffer.span().get(..HEADER_SIZE)
    }

    /// Clones `self` verbatim, with the ID field of the header set to `id`.
    /// Returns `None` if the buffer has no header.
    pub fn clone_with_new_id(&self, id: u16) -> Option<Box<DnsQuery>> {
        self.header_bytes()?;
        let mut clone = self.clone();
        let dst = clone.io_buffer.span_mut().get_mut(..2)?;
        dst.copy_from_slice(&id.to_be_bytes());
        Some(Box::new(clone))
    }

    /// Returns true and populates the query if the internally stored raw packet
    /// can be parsed. This should only be called when the query is constructed
    /// from the raw buffer.
    ///
    /// `valid_bytes` is the number of initialized bytes in the raw buffer. For
    /// example, the buffer may be allocated with the maximum size of a UDP
    /// packet, but only the bytes received from the network are valid. If
    /// parsing needs more than `valid_bytes`, this returns false. A count past
    /// the end of the buffer is treated as the whole buffer.
    pub fn parse(&mut self, valid_bytes: usize) -> bool {
        if self.io_buffer.span().is_empty() {
            return false;
        }
        let mut reader = Reader::new(self.io_buffer.first(valid_bytes));
        let Some(header) = read_header(&mut reader) else {
            return false;
        };
        if header.flags & FLAG_RESPONSE != 0 {
            return false;
        }
        if header.qdcount != 1 {
            // Not supporting parsing a DNS query with multiple (or zero)
            // questions.
            return false;
        }
        let mut qname: Vec<u8> = Vec::new();
        if !read_name(&mut reader, &mut qname) {
            return false;
        }
        let (Some(_qtype), Some(qclass)) = (reader.u16_be(), reader.u16_be()) else {
            return false;
        };
        if qclass != CLASS_IN {
            return false;
        }
        // `io_buffer` now contains the raw packet of a valid DNS query. Only
        // `qname_size` needs to be set.
        self.qname_size = qname.len();
        true
    }

    /// The ID field of the header, in host byte order. `None` if the buffer has
    /// no header.
    pub fn id(&self) -> Option<u16> {
        let header = self.header_bytes()?;
        let bytes: [u8; 2] = header.get(..2)?.try_into().ok()?;
        Some(u16::from_be_bytes(bytes))
    }

    /// The QNAME, in DNS format, with its terminating zero. `None` if the
    /// buffer is shorter than the query.
    pub fn qname(&self) -> Option<&[u8]> {
        self.io_buffer
            .span()
            .get(HEADER_SIZE..HEADER_SIZE + self.qname_size)
    }

    /// The QTYPE. `None` if the buffer is shorter than the query.
    pub fn qtype(&self) -> Option<u16> {
        let start = HEADER_SIZE + self.qname_size;
        let bytes: [u8; 2] = self
            .io_buffer
            .span()
            .get(start..start + 2)?
            .try_into()
            .ok()?;
        Some(u16::from_be_bytes(bytes))
    }

    /// Returns the Question section of the query. Used when matching the
    /// response. `None` if the buffer is shorter than the question.
    pub fn question(&self) -> Option<&[u8]> {
        self.io_buffer
            .span()
            .get(HEADER_SIZE..HEADER_SIZE + question_size(self.qname_size))
    }

    /// Returns the size of the question section.
    pub fn question_size(&self) -> usize {
        question_size(self.qname_size)
    }

    /// IOBuffer accessor to be used for writing out the query. The buffer has
    /// the same byte layout as the DNS query wire format.
    pub fn io_buffer(&self) -> &IOBufferWithSize {
        &self.io_buffer
    }

    /// Sets the flags field of the header. The C++ code stores the value as
    /// given, without a byte-order conversion. This does the same, in native
    /// byte order. Returns false, and changes nothing, if the buffer has no
    /// header.
    pub fn set_flags(&mut self, flags: u16) -> bool {
        if self.header_bytes().is_none() {
            return false;
        }
        match self.io_buffer.span_mut().get_mut(2..4) {
            Some(dst) => {
                dst.copy_from_slice(&flags.to_ne_bytes());
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests;
