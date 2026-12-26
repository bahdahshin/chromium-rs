// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/dns_response.{h,cc}`: resource records, the iterator over
//! them, and the buffer that holds a DNS response.
//!
//! `DnsQuery` is a trait here. The C++ class is in `net/dns/dns_query.{h,cc}`,
//! which no crate ports. Only the accessors that the response code calls are
//! in the trait.

use std::rc::Rc;

use chromium_base::bytes::{Reader, Writer};
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer, IOBufferWithSize};
use net_cert_s2::dns_protocol::{self, Header};
use net_http_s2::dns_names_util;

use crate::record_rdata::has_valid_size;

/// The size of the DNS header (RFC 1035, section 4.1.1).
const HEADER_SIZE: usize = 12;

/// The bits of the flags word that hold the RCODE.
const RCODE_MASK: u16 = 0xf;

/// The size of a resource record without its name and RDATA: TYPE, CLASS, TTL
/// and RDLENGTH.
const RESOURCE_RECORD_SIZE_WITHOUT_NAME_AND_RDATA: usize = 10;

/// The biggest UDP message, plus one byte to detect a message that is too big.
const MAX_UDP_SIZE_PLUS_ONE: usize = dns_protocol::MAX_UDP_SIZE as usize + 1;

/// The longest DNS name on the wire, in bytes.
const MAX_NAME_LENGTH: usize = dns_protocol::MAX_NAME_LENGTH as usize;

/// The longest dotted name that a parser stores.
const MAX_CHAR_NAME_LENGTH: usize = dns_protocol::MAX_CHAR_NAME_LENGTH as usize;

/// A DNS query, as far as the response code needs it.
///
/// The C++ `DnsQuery` class is not ported in any crate. Implementors provide
/// the question section and the fields of the query.
pub trait DnsQuery {
    /// The ID of the query.
    fn id(&self) -> u16;

    /// The name in wire format.
    fn qname(&self) -> &[u8];

    /// The type of the question.
    fn qtype(&self) -> u16;

    /// The question section: the name, TYPE and CLASS, in wire format.
    fn question(&self) -> &[u8];

    /// The size of the question section.
    fn question_size(&self) -> usize {
        self.question().len()
    }

    /// Builds a query with one question, `DnsQuery(id, qname, qtype)` in C++.
    fn from_question(id: u16, qname: &[u8], qtype: u16) -> Self
    where
        Self: Sized;
}

/// A resource record, as in RFC 1035, section 4.1.3.
///
/// The RDATA that a parser reads is a view into the packet, which is why the
/// record has the lifetime `'a` of the packet, as in C++ where it is a raw span.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DnsResourceRecord<'a> {
    /// The name of the record in dotted form. For OPT records (RFC 6891) this
    /// is empty, since OPT records use the root domain. It may hold any bytes.
    pub name: Vec<u8>,
    pub r#type: u16,
    pub klass: u16,
    pub ttl: u32,
    /// RDATA that the record owns. If it is not empty, it is the RDATA of the
    /// record. See [`DnsResourceRecord::rdata`].
    pub owned_rdata: Vec<u8>,
    /// RDATA that is a view into the packet, set by
    /// [`DnsRecordParser::read_record`]. It is used when `owned_rdata` is empty.
    parsed_rdata: &'a [u8],
}

impl DnsResourceRecord<'_> {
    /// Stores `value` as the owned RDATA, `SetOwnedRdata` in C++. `value` must
    /// not be empty.
    pub fn set_owned_rdata(&mut self, value: &[u8]) {
        debug_assert!(!value.is_empty());
        self.owned_rdata = value.to_vec();
    }

    /// The RDATA of the record: the owned RDATA if there is any, else the RDATA
    /// that was parsed.
    pub fn rdata(&self) -> &[u8] {
        if self.owned_rdata.is_empty() {
            self.parsed_rdata
        } else {
            &self.owned_rdata
        }
    }

    /// The size of the record on the wire: NAME, TYPE, CLASS, TTL, RDLENGTH and
    /// RDATA. The RDATA is the owned RDATA if there is any.
    ///
    /// # Panics
    ///
    /// If the name is empty and the type is not OPT, or the name is not empty
    /// and the type is OPT.
    pub fn calculate_record_size(&self) -> usize {
        let name_size = if self.r#type == dns_protocol::TYPE_OPT {
            // Per RFC 6891, the OPT pseudo-RR name field must be the root
            // domain, which is a single zero byte.
            assert!(self.name.is_empty(), "OPT records must have an empty name");
            1
        } else {
            assert!(!self.name.is_empty(), "records must have a name");
            // Whether the name ends with a dot (the root domain) decides the
            // size: 1 byte for the dot, or 2 for the length and the zero byte.
            // See RFC 1035, section 3.1, and `dotted_name_to_network`.
            let has_final_dot = self.name.last() == Some(&b'.');
            self.name.len() + if has_final_dot { 1 } else { 2 }
        };
        name_size + RESOURCE_RECORD_SIZE_WITHOUT_NAME_AND_RDATA + self.rdata().len()
    }

    /// True if the RDATA is owned, or if no RDATA was parsed. Writing a record
    /// needs this, as `CHECK_EQ(rdata.data(), owned_rdata.data())` does in C++.
    fn rdata_is_owned(&self) -> bool {
        !self.owned_rdata.is_empty() || self.parsed_rdata.is_empty()
    }
}

/// Where a parser reads, see [`DnsRecordParser`]. It is kept in a response,
/// since the parser itself borrows the packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ParserState {
    packet_len: usize,
    offset: usize,
    num_records: usize,
}

/// Iterator over the resource records of a DNS packet. It reads names and
/// records from `packet`, starting at an offset.
#[derive(Clone, Copy, Debug, Default)]
pub struct DnsRecordParser<'a> {
    packet: &'a [u8],
    num_records: usize,
    num_records_parsed: usize,
    /// The current offset in the packet.
    cur: usize,
}

impl<'a> DnsRecordParser<'a> {
    /// Creates a parser over `packet`, starting at `offset`. `read_record`
    /// fails once `num_records` records have been read, even if more data
    /// looks like a record.
    ///
    /// # Panics
    ///
    /// If `offset` is past the end of `packet`.
    pub fn new(packet: &'a [u8], offset: usize, num_records: usize) -> Self {
        assert!(
            offset <= packet.len(),
            "offset is past the end of the packet"
        );
        Self {
            packet,
            num_records,
            num_records_parsed: 0,
            cur: offset,
        }
    }

    /// True if the parser was initialized with a packet.
    pub fn is_valid(&self) -> bool {
        !self.packet.is_empty()
    }

    /// True if no bytes remain in the packet.
    pub fn at_end(&self) -> bool {
        self.cur == self.packet.len()
    }

    /// The current offset into the packet.
    pub fn offset(&self) -> usize {
        self.cur
    }

    /// Parses a (possibly compressed) DNS name that starts at `pos`. `pos`
    /// must be a part of the packet, as in C++ where it is a pointer into it.
    /// Stores the name in dotted form in `out`, unless `out` is `None`, and
    /// returns the number of bytes consumed. Returns 0 on failure. On failure,
    /// `out` may hold a partial name.
    ///
    /// This is exposed to allow parsing compressed names within RDATA for types
    /// such as NS, CNAME, PTR, MX and SOA. See RFC 1035, section 4.1.4.
    ///
    /// # Panics
    ///
    /// If `pos` is not inside the packet.
    pub fn read_name(&self, pos: &[u8], out: Option<&mut Vec<u8>>) -> usize {
        let initial_offset = self.offset_of(pos);
        self.read_name_at(initial_offset, out)
    }

    /// Parses the next resource record into `out`. Returns true on success.
    ///
    /// The fields of `out` are written in order as they are read, as in C++. So
    /// a record that fails may have some of its fields changed.
    ///
    /// # Panics
    ///
    /// If the parser has no packet, as in C++ where the parser is checked to be
    /// valid.
    pub fn read_record(&mut self, out: &mut DnsResourceRecord<'a>) -> bool {
        assert!(!self.packet.is_empty(), "the parser has no packet");
        // Do not parse more than the claimed number of records.
        if self.num_records_parsed >= self.num_records {
            return false;
        }
        let consumed = self.read_name_at(self.cur, Some(&mut out.name));
        if consumed == 0 {
            return false;
        }
        let Some(rest) = self.packet.get(self.cur + consumed..) else {
            return false;
        };
        let mut reader = Reader::new(rest);
        let Some(r#type) = reader.u16_be() else {
            return false;
        };
        out.r#type = r#type;
        let Some(klass) = reader.u16_be() else {
            return false;
        };
        out.klass = klass;
        let Some(ttl) = reader.u32_be() else {
            return false;
        };
        out.ttl = ttl;
        let Some(rdlen) = reader.u16_be() else {
            return false;
        };
        let Some(rdata) = reader.read(usize::from(rdlen)) else {
            return false;
        };
        out.parsed_rdata = rdata;
        // TYPE (2 bytes) + CLASS (2 bytes) + TTL (4 bytes) + RDLENGTH (2 bytes)
        // + RDATA.
        self.cur += consumed + 2 + 2 + 4 + 2 + usize::from(rdlen);
        self.num_records_parsed += 1;
        true
    }

    /// Reads a question: its name in dotted form, and its QTYPE. QCLASS is
    /// skipped. Returns true on success.
    pub fn read_question(&mut self, out_dotted_qname: &mut Vec<u8>, out_qtype: &mut u16) -> bool {
        let consumed = self.read_name_at(self.cur, Some(out_dotted_qname));
        if consumed == 0 {
            return false;
        }
        let remaining = self.packet.len().saturating_sub(self.cur);
        if consumed + 2 * 2 > remaining {
            return false;
        }
        let start = self.cur + consumed;
        let Some(qtype) = self
            .packet
            .get(start..start + 2)
            .and_then(|bytes| <[u8; 2]>::try_from(bytes).ok())
        else {
            return false;
        };
        *out_qtype = u16::from_be_bytes(qtype);
        // QTYPE + QCLASS.
        self.cur += consumed + 2 * 2;
        true
    }

    /// The offset of `pos` in the packet.
    ///
    /// # Panics
    ///
    /// If `pos` is not inside the packet.
    fn offset_of(&self, pos: &[u8]) -> usize {
        let base = self.packet.as_ptr() as usize;
        let start = pos.as_ptr() as usize;
        assert!(
            base <= start && start <= base + self.packet.len(),
            "the name must be inside the packet"
        );
        start - base
    }

    /// Reads the name at `initial_offset`, as `read_name` does.
    fn read_name_at(&self, initial_offset: usize, mut out: Option<&mut Vec<u8>>) -> usize {
        let packet = self.packet;
        if initial_offset == packet.len() {
            return 0;
        }
        if let Some(out) = out.as_deref_mut() {
            out.clear();
        }
        let mut offset = initial_offset;
        // Counts the bytes seen, to detect loops of pointers.
        let mut seen: usize = 0;
        // Bytes consumed before the first jump.
        let mut consumed: usize = 0;
        // The length of the encoded name: the label lengths and the labels.
        // RFC 1034 limits it to 255 octets.
        let mut encoded_name_len: usize = 0;
        loop {
            let Some(&first) = packet.get(offset) else {
                return 0;
            };
            match first & dns_protocol::LABEL_MASK {
                dns_protocol::LABEL_POINTER => {
                    if packet.len() < 2 || offset > packet.len() - 2 {
                        // Truncated or missing label pointer.
                        return 0;
                    }
                    if consumed == 0 {
                        consumed = offset - initial_offset + 2;
                        if out.is_none() {
                            // If the name is not stored, that is all we need.
                            return consumed;
                        }
                    }
                    seen += 2;
                    // If the whole packet was seen, there is a loop.
                    if seen > packet.len() {
                        return 0;
                    }
                    let Some(pair) = packet
                        .get(offset..offset + 2)
                        .and_then(|bytes| <[u8; 2]>::try_from(bytes).ok())
                    else {
                        return 0;
                    };
                    let new_offset = u16::from_be_bytes(pair);
                    offset = usize::from(new_offset & dns_protocol::OFFSET_MASK);
                    if offset >= packet.len() {
                        // The pointer points outside the packet.
                        return 0;
                    }
                }
                dns_protocol::LABEL_DIRECT => {
                    let label_len = usize::from(first);
                    offset += 1;
                    // The root domain is not stored.
                    if label_len == 0 {
                        if consumed == 0 {
                            consumed = offset - initial_offset;
                        }
                        return consumed;
                    }
                    // One octet for the length, and `label_len` for the label.
                    encoded_name_len += 1 + label_len;
                    if encoded_name_len > MAX_NAME_LENGTH {
                        return 0;
                    }
                    if label_len >= packet.len().saturating_sub(offset) {
                        // Truncated or missing label.
                        return 0;
                    }
                    let Some(label) = packet.get(offset..offset + label_len) else {
                        return 0;
                    };
                    if let Some(out) = out.as_deref_mut() {
                        if !out.is_empty() {
                            out.push(b'.');
                        }
                        out.extend_from_slice(label);
                        assert!(out.len() <= MAX_CHAR_NAME_LENGTH);
                    }
                    offset += label_len;
                    seen += 1 + label_len;
                }
                // The other two label types are reserved, and invalid.
                _ => return 0,
            }
        }
    }
}

/// A buffer that holds a DNS response, with the header and the parser that
/// reads its records.
///
/// The buffer is shared, so it can only be filled once with [`IOBuffer::fill`]
/// through [`DnsResponse::io_buffer`]. A response that is built with
/// [`DnsResponse::new_response`] holds a buffer that is already filled.
pub struct DnsResponse {
    /// The buffer into which the bytes of the response are read. `None` if
    /// building the response failed.
    io_buffer: Option<Rc<dyn IOBuffer>>,
    /// The size of the buffer in use.
    io_buffer_size: usize,
    /// The parser, set by an `init_parse` call that succeeded.
    parser: Option<ParserState>,
    /// True once the ID has been read from the buffer.
    id_available: bool,
    dotted_qnames: Vec<Vec<u8>>,
    qtypes: Vec<u16>,
}

/// Options for [`DnsResponse::with_options`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResponseOptions {
    /// The RCODE of the response.
    pub rcode: u8,
    /// Whether the records are checked against the query and against their
    /// types, before they are written. The checks are skipped for tests that
    /// build malformed responses.
    pub validate_records: bool,
    /// Whether names are checked as Internet hostnames.
    pub validate_names_as_internet_hostnames: bool,
}

impl Default for ResponseOptions {
    fn default() -> Self {
        Self {
            rcode: dns_protocol::RCODE_NOERROR,
            validate_records: true,
            validate_names_as_internet_hostnames: true,
        }
    }
}

impl Default for DnsResponse {
    /// A response with a buffer for the largest possible UDP message, plus one
    /// byte to detect malformed responses. `DnsResponse()` in C++.
    fn default() -> Self {
        let buffer: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(MAX_UDP_SIZE_PLUS_ONE));
        Self::empty(Some(buffer), MAX_UDP_SIZE_PLUS_ONE)
    }
}

impl DnsResponse {
    /// A response with nothing parsed.
    fn empty(io_buffer: Option<Rc<dyn IOBuffer>>, io_buffer_size: usize) -> Self {
        Self {
            io_buffer,
            io_buffer_size,
            parser: None,
            id_available: false,
            dotted_qnames: Vec::new(),
            qtypes: Vec::new(),
        }
    }

    /// Builds a response from `answers`, `authority_records` and
    /// `additional_records`, and the query. The parser is initialized as well.
    /// Uses the default [`ResponseOptions`].
    ///
    /// # Panics
    ///
    /// In debug builds, if a record cannot be written. See
    /// [`DnsResponse::with_options`].
    pub fn new_response(
        id: u16,
        is_authoritative: bool,
        answers: &[DnsResourceRecord<'_>],
        authority_records: &[DnsResourceRecord<'_>],
        additional_records: &[DnsResourceRecord<'_>],
        query: Option<&dyn DnsQuery>,
    ) -> Self {
        Self::with_options(
            id,
            is_authoritative,
            answers,
            authority_records,
            additional_records,
            query,
            ResponseOptions::default(),
        )
    }

    /// Builds a response with `options`. See [`DnsResponse::new_response`].
    ///
    /// If the records cannot be written, the response has no buffer, and it is
    /// not valid. C++ has the same result, but in debug builds it also fails a
    /// DCHECK at that point, which this port does too.
    ///
    /// # Panics
    ///
    /// If a record has no name (or, for OPT, has one), as `CalculateRecordSize`
    /// requires. Also if a record has RDATA that is not owned, which is the case
    /// for a record that was read from a packet and has no owned RDATA.
    pub fn with_options(
        id: u16,
        is_authoritative: bool,
        answers: &[DnsResourceRecord<'_>],
        authority_records: &[DnsResourceRecord<'_>],
        additional_records: &[DnsResourceRecord<'_>],
        query: Option<&dyn DnsQuery>,
        options: ResponseOptions,
    ) -> Self {
        let mut header = Header {
            id,
            ..Header::default()
        };
        let mut success = true;
        if let Some(query) = query {
            success &= id == query.id();
            debug_assert!(success);
            // DnsQuery only supports a single question.
            header.qdcount = 1;
        }
        header.flags |= dns_protocol::FLAG_RESPONSE;
        if is_authoritative {
            header.flags |= dns_protocol::FLAG_AA;
        }
        debug_assert_eq!(0, options.rcode & !(RCODE_MASK as u8));
        header.flags |= u16::from(options.rcode);
        // The counts are 16 bits on the wire, so they are truncated like in C++.
        header.ancount = answers.len() as u16;
        header.nscount = authority_records.len() as u16;
        header.arcount = additional_records.len() as u16;

        // The response starts with the header and the question, if any.
        let mut response_size = match query {
            Some(query) => HEADER_SIZE + query.question_size(),
            None => HEADER_SIZE,
        };
        for record in answers
            .iter()
            .chain(authority_records)
            .chain(additional_records)
        {
            response_size += record.calculate_record_size();
        }

        let mut writer = Writer::default();
        write_header(&mut writer, &header);
        if let Some(query) = query {
            success &= write_question(&mut writer, query);
            debug_assert!(success);
        }

        // The answer section.
        for answer in answers {
            success &= write_answer(&mut writer, answer, query, options);
            debug_assert!(success);
        }
        // The authority section.
        for record in authority_records {
            success &= write_record(&mut writer, record, options);
            debug_assert!(success);
        }
        // The additional section.
        for record in additional_records {
            success &= write_record(&mut writer, record, options);
            debug_assert!(success);
        }

        let bytes = writer.into_vec();
        // The bytes must fill the size that was computed. More bytes than that
        // would not have fitted in C++, and fail the write.
        if bytes.len() > response_size {
            success = false;
        }
        if !success {
            return Self::empty(None, 0);
        }
        debug_assert_eq!(bytes.len(), response_size);

        let mut buffer = IOBufferWithSize::new(response_size);
        if let Some(dst) = buffer.span_mut().get_mut(..bytes.len()) {
            dst.copy_from_slice(&bytes);
        }
        let buffer: Rc<dyn IOBuffer> = Rc::new(buffer);
        let mut response = Self::empty(Some(buffer), response_size);
        match query {
            Some(query) => {
                response.init_parse(response_size, query);
            }
            None => {
                response.init_parse_without_query(response_size);
            }
        }
        response
    }

    /// A response for a query that has no answers, `CreateEmptyNoDataResponse`
    /// in C++. `Q` is the type of the query that is built for it.
    pub fn create_empty_no_data_response<Q: DnsQuery>(
        id: u16,
        is_authoritative: bool,
        qname: &[u8],
        qtype: u16,
    ) -> Self {
        let query = Q::from_question(id, qname, qtype);
        Self::new_response(id, is_authoritative, &[], &[], &[], Some(&query))
    }

    /// A response over `buffer`, of `size` bytes. The buffer is shared, as a
    /// read into it may be in progress. Call [`DnsResponse::init_parse`] or
    /// [`DnsResponse::init_parse_without_query`] after the read.
    pub fn from_io_buffer(buffer: Rc<dyn IOBuffer>, size: usize) -> Self {
        Self::empty(Some(buffer), size)
    }

    /// A response with a buffer of `length` bytes, for TCP transactions.
    ///
    /// The buffer is filled once, with [`IOBuffer::fill`], so a TCP read that
    /// comes in pieces cannot write into it. This is a difference from C++.
    pub fn with_length(length: usize) -> Self {
        let buffer: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(length));
        Self::empty(Some(buffer), length)
    }

    /// A response that holds a copy of `data`. The parser starts at
    /// `answer_offset`, and it reads as many records as the packet holds. Used
    /// for testing only.
    ///
    /// # Panics
    ///
    /// If `answer_offset` is past the end of `data`.
    pub fn from_data(data: &[u8], answer_offset: usize) -> Self {
        let mut buffer = IOBufferWithSize::new(data.len());
        buffer.span_mut().copy_from_slice(data);
        let size = data.len();
        let mut response = Self::empty(Some(Rc::new(buffer)), size);
        assert!(answer_offset <= size, "the answers start past the data");
        response.parser = Some(ParserState {
            packet_len: size,
            offset: answer_offset,
            num_records: usize::MAX,
        });
        response
    }

    /// The buffer that the bytes of the response are read into. `None` if
    /// building the response failed.
    pub fn io_buffer(&self) -> Option<Rc<dyn IOBuffer>> {
        self.io_buffer.clone()
    }

    /// The size of the buffer.
    pub fn io_buffer_size(&self) -> usize {
        self.io_buffer_size
    }

    /// Checks that the packet in the buffer, of `nbytes` bytes, matches `query`.
    /// On success, the parser is positioned at the answer section. Returns true
    /// if the packet matches. This should only be called if the response is
    /// built from a raw buffer.
    ///
    /// Appends the question to the list of questions, as C++ does.
    pub fn init_parse(&mut self, nbytes: usize, query: &dyn DnsQuery) -> bool {
        let question = query.question();
        // The response includes the question, so it must be at least that big.
        if nbytes < HEADER_SIZE + question.len() || nbytes > self.io_buffer_size {
            return false;
        }
        // The buffer holds at least the ID now.
        self.id_available = true;
        debug_assert!(self.id().is_some());
        // The IDs must match.
        if self.id() != Some(query.id()) {
            return false;
        }
        // Not a response?
        if self.header().flags & dns_protocol::FLAG_RESPONSE == 0 {
            return false;
        }
        // The question count must be 1.
        if self.header().qdcount != 1 {
            return false;
        }
        // The question section must match.
        let Some(subspan) = self.span().get(HEADER_SIZE..HEADER_SIZE + question.len()) else {
            return false;
        };
        if question != subspan {
            return false;
        }
        let Some(dotted_qname) = dns_names_util::network_to_dotted_name(query.qname(), false)
        else {
            return false;
        };
        let packet_len = nbytes.min(self.span().len());
        let offset = HEADER_SIZE + question.len();
        if offset > packet_len {
            return false;
        }
        self.dotted_qnames.push(dotted_qname);
        self.qtypes.push(query.qtype());

        // Only `num_records` records are parsed. Any more bytes are garbage
        // after the end of the response.
        let num_records = self.num_records();
        self.parser = Some(ParserState {
            packet_len,
            offset,
            num_records,
        });
        true
    }

    /// Like [`DnsResponse::init_parse`], but without a query. The questions are
    /// read from the packet, and replace the list of questions.
    pub fn init_parse_without_query(&mut self, nbytes: usize) -> bool {
        if nbytes < HEADER_SIZE || nbytes > self.io_buffer_size {
            return false;
        }
        self.id_available = true;
        // Not a response?
        if self.header().flags & dns_protocol::FLAG_RESPONSE == 0 {
            return false;
        }
        // The buffer is shared, so it is held here, not borrowed from `self`,
        // which is changed below.
        let Some(buffer) = self.io_buffer.clone() else {
            return false;
        };
        let packet_len = nbytes.min(buffer.span().len());
        if packet_len < HEADER_SIZE {
            return false;
        }
        let num_records = self.num_records();
        let qdcount = usize::from(self.header().qdcount);
        let Some(packet) = buffer.span().get(..packet_len) else {
            return false;
        };
        let mut parser = DnsRecordParser::new(packet, HEADER_SIZE, num_records);

        // The list grows as questions are read. Its size is not reserved from
        // the count in the header, since that count comes from the network.
        let mut parsed_qnames: Vec<Vec<u8>> = Vec::new();
        let mut parsed_qtypes: Vec<u16> = Vec::new();
        for _ in 0..qdcount {
            let mut dotted_qname = Vec::new();
            let mut qtype = 0;
            if !parser.read_question(&mut dotted_qname, &mut qtype) {
                // The parser is invalid again.
                self.parser = None;
                return false;
            }
            parsed_qnames.push(dotted_qname);
            parsed_qtypes.push(qtype);
        }
        self.dotted_qnames = parsed_qnames;
        self.qtypes = parsed_qtypes;
        self.parser = Some(ParserState {
            packet_len,
            offset: parser.offset(),
            num_records,
        });
        true
    }

    /// The ID, if it can be read. It is known once the buffer holds at least a
    /// header. It is `None` before that, or after a failed parse that stopped
    /// before the ID.
    pub fn id(&self) -> Option<u16> {
        if !self.id_available {
            return None;
        }
        Some(self.header().id)
    }

    /// True if the response is valid: after a successful `init_parse`, or after
    /// a successful construction from records.
    pub fn is_valid(&self) -> bool {
        self.parser.is_some()
    }

    /// The flags, without the RCODE.
    pub fn flags(&self) -> u16 {
        debug_assert!(self.is_valid());
        self.header().flags & !RCODE_MASK
    }

    /// The RCODE.
    pub fn rcode(&self) -> u8 {
        debug_assert!(self.is_valid());
        // The mask keeps 4 bits, so the value fits in u8.
        u8::try_from(self.header().flags & RCODE_MASK).unwrap_or(0)
    }

    pub fn question_count(&self) -> u32 {
        debug_assert!(self.is_valid());
        u32::from(self.header().qdcount)
    }

    pub fn answer_count(&self) -> u32 {
        debug_assert!(self.is_valid());
        u32::from(self.header().ancount)
    }

    pub fn authority_count(&self) -> u32 {
        debug_assert!(self.is_valid());
        u32::from(self.header().nscount)
    }

    pub fn additional_answer_count(&self) -> u32 {
        debug_assert!(self.is_valid());
        u32::from(self.header().arcount)
    }

    /// The types of the questions, in order.
    pub fn qtypes(&self) -> &[u16] {
        debug_assert!(self.is_valid());
        debug_assert_eq!(self.question_count() as usize, self.qtypes.len());
        &self.qtypes
    }

    /// The names of the questions in dotted form, in order. They may hold any
    /// bytes.
    pub fn dotted_qnames(&self) -> &[Vec<u8>] {
        debug_assert!(self.is_valid());
        debug_assert_eq!(self.question_count() as usize, self.dotted_qnames.len());
        &self.dotted_qnames
    }

    /// The type of the only question. For responses with exactly one question.
    pub fn get_single_qtype(&self) -> u16 {
        debug_assert_eq!(self.qtypes().len(), 1);
        self.qtypes().first().copied().unwrap_or(0)
    }

    /// The name of the only question, in dotted form. For responses with exactly
    /// one question.
    pub fn get_single_dotted_name(&self) -> &[u8] {
        debug_assert_eq!(self.dotted_qnames().len(), 1);
        self.dotted_qnames().first().map_or(&[][..], Vec::as_slice)
    }

    /// An iterator over the records of the answer section. It is only valid
    /// while the response is. Calling it again gives an iterator at the same
    /// start.
    pub fn parser(&self) -> DnsRecordParser<'_> {
        debug_assert!(self.is_valid());
        let Some(state) = self.parser else {
            return DnsRecordParser::default();
        };
        let packet = self.span().get(..state.packet_len).unwrap_or(&[]);
        DnsRecordParser::new(packet, state.offset, state.num_records)
    }

    /// The bytes of the buffer, or nothing if there is no buffer.
    fn span(&self) -> &[u8] {
        match &self.io_buffer {
            Some(buffer) => buffer.span(),
            None => &[],
        }
    }

    /// The header, read from the start of the buffer. A buffer that is too
    /// short gives an all-zero header.
    fn header(&self) -> Header {
        let mut reader = Reader::new(self.span());
        let (Some(id), Some(flags), Some(qdcount), Some(ancount), Some(nscount), Some(arcount)) = (
            reader.u16_be(),
            reader.u16_be(),
            reader.u16_be(),
            reader.u16_be(),
            reader.u16_be(),
            reader.u16_be(),
        ) else {
            return Header::default();
        };
        Header {
            id,
            flags,
            qdcount,
            ancount,
            nscount,
            arcount,
        }
    }

    /// The number of records in the answer, authority and additional sections.
    fn num_records(&self) -> usize {
        let header = self.header();
        usize::from(header.ancount) + usize::from(header.nscount) + usize::from(header.arcount)
    }
}

/// Writes the header. The fields are in host order, and go out in network order.
fn write_header(writer: &mut Writer, header: &Header) {
    writer.u16_be(header.id);
    writer.u16_be(header.flags);
    writer.u16_be(header.qdcount);
    writer.u16_be(header.ancount);
    writer.u16_be(header.nscount);
    writer.u16_be(header.arcount);
}

/// Writes the question section of `query`.
fn write_question(writer: &mut Writer, query: &dyn DnsQuery) -> bool {
    writer.write(query.question());
    true
}

/// Writes one record. Returns false if the record cannot be written.
fn write_record(
    writer: &mut Writer,
    record: &DnsResourceRecord<'_>,
    options: ResponseOptions,
) -> bool {
    assert!(
        record.rdata_is_owned(),
        "the RDATA of a record to write must be owned"
    );
    if options.validate_records && !has_valid_size(&record.owned_rdata, record.r#type) {
        return false;
    }
    // Per RFC 6891, the name of an OPT record must be the root domain, which is
    // a single zero byte.
    let domain_name = if record.r#type == dns_protocol::TYPE_OPT {
        assert!(
            record.name.is_empty(),
            "OPT records must have an empty name"
        );
        Some(vec![0])
    } else {
        // The dotted name is checked as a string. A name that is not UTF-8 cannot
        // be checked, so it is refused.
        std::str::from_utf8(&record.name).ok().and_then(|name| {
            dns_names_util::dotted_name_to_network(
                name,
                options.validate_names_as_internet_hostnames,
            )
        })
    };
    let Some(domain_name) = domain_name else {
        return false;
    };
    writer.write(&domain_name);
    writer.u16_be(record.r#type);
    writer.u16_be(record.klass);
    writer.u32_be(record.ttl);
    // The length goes out in 16 bits, and is truncated like in C++.
    writer.u16_be(record.owned_rdata.len() as u16);
    // Use the owned RDATA to build the response.
    writer.write(&record.owned_rdata);
    true
}

/// Writes one answer. An answer should match the query type, except that a
/// CNAME can always be added.
fn write_answer(
    writer: &mut Writer,
    answer: &DnsResourceRecord<'_>,
    query: Option<&dyn DnsQuery>,
    options: ResponseOptions,
) -> bool {
    if options.validate_records {
        if let Some(query) = query {
            if answer.r#type != query.qtype() && answer.r#type != dns_protocol::TYPE_CNAME {
                // A mismatched answer type (VLOG(1) in C++).
                return false;
            }
        }
    }
    write_record(writer, answer, options)
}

#[cfg(test)]
mod tests;
