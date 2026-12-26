// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `net/dns/dns_response_unittest.cc`. The byte arrays are copied
//! from the C++ source with a script, so they are the same bytes.
//!
//! The C++ tests use `DnsQuery`, which is not ported. `TestQuery` below is the
//! query that these tests use. It only builds the question section and parses
//! a query packet with a single question. Its own behaviour is not what these
//! tests check.

use std::rc::Rc;

use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer};
use net_cert_s2::dns_protocol;
use net_http_s2::dns_names_util;

use super::*;

/// The size of the DNS header.
const HEADER_LEN: usize = 12;

/// A query with one question, as `DnsQuery(id, qname, qtype)` builds it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct TestQuery {
    id: u16,
    qname: Vec<u8>,
    qtype: u16,
    question: Vec<u8>,
}

impl TestQuery {
    /// `CloneWithNewId` in C++.
    fn with_id(&self, id: u16) -> Self {
        Self { id, ..self.clone() }
    }

    /// The size of the query packet: the header and the question. It is the
    /// size of `io_buffer()` in C++.
    fn packet_size(&self) -> usize {
        HEADER_LEN + self.question.len()
    }
}

impl DnsQuery for TestQuery {
    fn id(&self) -> u16 {
        self.id
    }

    fn qname(&self) -> &[u8] {
        &self.qname
    }

    fn qtype(&self) -> u16 {
        self.qtype
    }

    fn question(&self) -> &[u8] {
        &self.question
    }

    fn from_question(id: u16, qname: &[u8], qtype: u16) -> Self {
        let mut question = qname.to_vec();
        question.extend_from_slice(&qtype.to_be_bytes());
        // QCLASS is always IN.
        question.extend_from_slice(&dns_protocol::CLASS_IN.to_be_bytes());
        Self {
            id,
            qname: qname.to_vec(),
            qtype,
            question,
        }
    }
}

/// Parses a query packet with one question, for the tests that start from a
/// raw query buffer.
fn query_from_packet(packet: &[u8]) -> TestQuery {
    let id = u16::from_be_bytes([packet[0], packet[1]]);
    let mut end = HEADER_LEN;
    while packet[end] != 0 {
        end += usize::from(packet[end]) + 1;
    }
    let qname = packet[HEADER_LEN..=end].to_vec();
    let qtype = u16::from_be_bytes([packet[end + 1], packet[end + 2]]);
    let question = packet[HEADER_LEN..end + 5].to_vec();
    TestQuery {
        id,
        qname,
        qtype,
        question,
    }
}

/// Builds a name of `name_len` bytes on the wire, and its dotted form. The
/// labels are of at most 63 bytes, as RFC 1034 wants.
fn build_rfc1034_name(name_len: usize) -> (Vec<u8>, Vec<u8>) {
    assert_ne!(name_len, 1);
    let max_label_len = 63;
    let mut data = Vec::new();
    let mut dotted = Vec::new();
    while data.len() < name_len {
        let mut label_len = std::cmp::min(name_len - data.len() - 1, max_label_len);
        // The remainder must not be 1, because that would leave room for a label
        // length but not for a label.
        if name_len - data.len() - label_len - 1 == 1 {
            assert!(label_len > 1);
            label_len -= 1;
        }
        data.push(label_len as u8);
        let size_with_label = data.len() + label_len;
        while data.len() < size_with_label {
            // The C++ takes a uint8_t, so the length is cut to 8 bits here.
            let chr = (data.len() as u8) % 26 + b'A';
            data.push(chr);
            dotted.push(chr);
            assert!(data.len() <= name_len);
        }
        dotted.push(b'.');
    }
    // The final dot is omitted.
    if !dotted.is_empty() {
        dotted.pop();
    }
    assert_eq!(data.len(), name_len);
    // The final zero-length label, which is not counted in the name length.
    data.push(0);
    (data, dotted)
}

/// A buffer that holds `data`, filled once, as a read would fill it.
fn shared_buffer(data: &[u8]) -> Rc<dyn IOBuffer> {
    let buffer: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(data.len()));
    assert!(buffer.fill(data));
    buffer
}

/// A response whose default buffer holds `data`.
fn response_with(data: &[u8]) -> DnsResponse {
    let response = DnsResponse::default();
    let buffer = response
        .io_buffer()
        .expect("the default response has a buffer");
    assert!(buffer.fill(data));
    response
}

/// The bytes that a built response holds, up to its size.
fn written_bytes(response: &DnsResponse) -> Vec<u8> {
    let buffer = response.io_buffer().expect("the response has a buffer");
    buffer.span()[..response.io_buffer_size()].to_vec()
}

#[test]
fn parser_constructor() {
    let data = [0u8];
    assert!(!DnsRecordParser::default().is_valid());
    assert!(DnsRecordParser::new(&data, 0, 0).is_valid());
    assert!(DnsRecordParser::new(&data, 1, 0).is_valid());
    assert!(!DnsRecordParser::new(&data, 0, 0).at_end());
    assert!(DnsRecordParser::new(&data, 1, 0).at_end());
}

#[test]
fn read_name() {
    // All labels "foo.example.com", then a pointer, then a pointer chain.
    let data: &[u8] = b"\x03foo\x07example\x03com\x00\x03bar\xc0\x04\xc0\x11";
    let mut parser = DnsRecordParser::new(data, 0, 0);
    assert!(parser.is_valid());

    let mut out = Vec::new();
    assert_eq!(0x11, parser.read_name(&data[0x00..], Some(&mut out)));
    assert_eq!(out, b"foo.example.com".to_vec());

    // The last "." is never stored.
    out.clear();
    assert_eq!(0x1, parser.read_name(&data[0x10..], Some(&mut out)));
    assert_eq!(out, Vec::<u8>::new());

    out.clear();
    assert_eq!(0x6, parser.read_name(&data[0x11..], Some(&mut out)));
    assert_eq!(out, b"bar.example.com".to_vec());

    out.clear();
    assert_eq!(0x2, parser.read_name(&data[0x17..], Some(&mut out)));
    assert_eq!(out, b"bar.example.com".to_vec());

    // Parse a name without storing it.
    assert_eq!(0x11, parser.read_name(&data[0x00..], None));
    assert_eq!(0x1, parser.read_name(&data[0x10..], None));
    assert_eq!(0x6, parser.read_name(&data[0x11..], None));
    assert_eq!(0x2, parser.read_name(&data[0x17..], None));

    // It works even if the initial position is different.
    parser = DnsRecordParser::new(data, 0x12, 0);
    assert_eq!(0x6, parser.read_name(&data[0x11..], None));
}

#[test]
fn read_name_fail() {
    let data: &[u8] = &[
        // Label length beyond the packet.
        0x30, b'x', b'x', 0x00, // Pointer offset beyond the packet.
        0xc0, 0x20, // Pointer loop.
        0xc0, 0x08, 0xc0, 0x06, // Incorrect label type.
        0x80, 0x00, // Truncated name, without the root label.
        0x02, b'x', b'x',
    ];
    let parser = DnsRecordParser::new(data, 0, 0);
    assert!(parser.is_valid());
    let mut out = Vec::new();
    assert_eq!(0, parser.read_name(&data[0x00..], Some(&mut out)));
    assert_eq!(0, parser.read_name(&data[0x04..], Some(&mut out)));
    assert_eq!(0, parser.read_name(&data[0x08..], Some(&mut out)));
    assert_eq!(0, parser.read_name(&data[0x0a..], Some(&mut out)));
    assert_eq!(0, parser.read_name(&data[0x0c..], Some(&mut out)));
    assert_eq!(0, parser.read_name(&data[0x0e..], Some(&mut out)));
}

#[test]
fn read_name_good_length() {
    for name_len in [2usize, 10, 40, 250, 254, 255] {
        let (data, expected_name) = build_rfc1034_name(name_len);
        assert_eq!(data.len(), name_len + 1);
        let parser = DnsRecordParser::new(&data, 0, 0);
        assert!(parser.is_valid());
        let mut out = Vec::new();
        assert_eq!(data.len(), parser.read_name(&data, Some(&mut out)));
        assert_eq!(out, expected_name);
    }
}

#[test]
fn read_name_too_long_fail() {
    for name_len in [256usize, 257, 258, 300, 10000] {
        let (data, _) = build_rfc1034_name(name_len);
        assert_eq!(data.len(), name_len + 1);
        let parser = DnsRecordParser::new(&data, 0, 0);
        assert!(parser.is_valid());
        let mut out = Vec::new();
        assert_eq!(0, parser.read_name(&data, Some(&mut out)));
    }
}

#[test]
fn rejects_names_with_loops() {
    // www.example with a pointer to byte 25, then garbage, then foo with a
    // pointer to byte 4.
    let data: &[u8] = b"\x03www\x07example\xc0\x19aaaaaaaaaaa\x03foo\xc0\x04";
    let parser = DnsRecordParser::new(data, 0, 0);
    assert!(parser.is_valid());
    let mut out = Vec::new();
    assert_eq!(0, parser.read_name(data, Some(&mut out)));
}

#[test]
fn rejects_names_pointing_outside_data() {
    // www.example with a pointer to byte 25, which is past the end.
    let data: &[u8] = b"\x03www\x07example\xc0\x19";
    let parser = DnsRecordParser::new(data, 0, 0);
    assert!(parser.is_valid());
    let mut out = Vec::new();
    assert_eq!(0, parser.read_name(data, Some(&mut out)));
}

#[test]
fn parses_valid_pointer() {
    // www.example with a pointer to byte 18, then garbage, then .test.
    let data: &[u8] = b"\x03www\x07example\xc0\x12aaaa\x04test\x00";
    let parser = DnsRecordParser::new(data, 0, 0);
    assert!(parser.is_valid());
    let mut out = Vec::new();
    assert_eq!(14, parser.read_name(data, Some(&mut out)));
    assert_eq!(out, b"www.example.test".to_vec());
}

#[test]
fn rejects_names_with_invalid_label_type_as_pointer() {
    // The label 0x80 has the reserved type 10.
    let data: &[u8] = b"\x03www\x07example\x80\x12aaaa\x04test\x00";
    let parser = DnsRecordParser::new(data, 0, 0);
    assert!(parser.is_valid());
    let mut out = Vec::new();
    assert_eq!(0, parser.read_name(data, Some(&mut out)));
}

#[test]
fn rejects_names_with_invalid_label_type_as_length() {
    // The label 0x44 has the reserved type 01, so it is not a length. The
    // zeroes after it are there in case it were read as a length.
    let mut data: Vec<u8> = b"\x03www\x07example\x44test\x00".to_vec();
    data.extend_from_slice(&[0u8; 256]);
    let parser = DnsRecordParser::new(&data, 0, 0);
    assert!(parser.is_valid());
    let mut out = Vec::new();
    assert_eq!(0, parser.read_name(&data, Some(&mut out)));
}

#[test]
fn read_record() {
    let data: &[u8] = &[
        0x07, 0x65, 0x78, 0x61, 0x6d, 0x70, 0x6c, 0x65, 0x03, 0x63, 0x6f, 0x6d, 0x00, 0x00, 0x05,
        0x00, 0x01, 0x00, 0x01, 0x24, 0x74, 0x00, 0x06, 0x03, 0x66, 0x6f, 0x6f, 0xc0, 0x00, 0x03,
        0x62, 0x61, 0x72, 0xc0, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x20, 0x13, 0x55, 0x00, 0x04,
        0x7f, 0x02, 0x04, 0x01,
    ];
    let mut parser = DnsRecordParser::new(data, 0, 2);
    let mut record = DnsResourceRecord::default();
    assert!(parser.read_record(&mut record));
    assert_eq!(record.name, b"example.com".to_vec());
    assert_eq!(dns_protocol::TYPE_CNAME, record.r#type);
    assert_eq!(dns_protocol::CLASS_IN, record.klass);
    assert_eq!(0x0001_2474, record.ttl);
    assert_eq!(6, record.rdata().len());

    let mut out = Vec::new();
    assert_eq!(6, parser.read_name(record.rdata(), Some(&mut out)));
    assert_eq!(out, b"foo.example.com".to_vec());
    assert!(!parser.at_end());

    assert!(parser.read_record(&mut record));
    assert_eq!(record.name, b"bar.example.com".to_vec());
    assert_eq!(dns_protocol::TYPE_A, record.r#type);
    assert_eq!(dns_protocol::CLASS_IN, record.klass);
    assert_eq!(0x0020_1355, record.ttl);
    assert_eq!(4, record.rdata().len());
    assert_eq!(record.rdata(), &[0x7f_u8, 0x02, 0x04, 0x01][..]);
    assert!(parser.at_end());

    // A truncated record.
    let mut parser = DnsRecordParser::new(&data[..data.len() - 2], 0, 2);
    assert!(parser.read_record(&mut record));
    assert!(!parser.at_end());
    assert!(!parser.read_record(&mut record));
}

#[test]
fn reads_record_with_long_name() {
    let (dns_name, _) = build_rfc1034_name(dns_protocol::MAX_NAME_LENGTH as usize);
    let mut data = dns_name;
    data.extend_from_slice(&[
        0x00, 0x01, // TYPE=A
        0x00, 0x01, // CLASS=IN
        0x00, 0x01, 0x51, 0x80, // TTL=1 day
        0x00, 0x04, // RDLENGTH=4 bytes
        0xc0, 0xa8, 0x00, 0x01, // 192.168.0.1
    ]);
    let mut parser = DnsRecordParser::new(&data, 0, 1);
    let mut record = DnsResourceRecord::default();
    assert!(parser.read_record(&mut record));
}

#[test]
fn reject_record_with_too_long_name() {
    let (dns_name, _) = build_rfc1034_name(dns_protocol::MAX_NAME_LENGTH as usize + 1);
    let mut data = dns_name;
    data.extend_from_slice(&[
        0x00, 0x01, // TYPE=A
        0x00, 0x01, // CLASS=IN
        0x00, 0x01, 0x51, 0x80, // TTL=1 day
        0x00, 0x04, // RDLENGTH=4 bytes
        0xc0, 0xa8, 0x00, 0x01, // 192.168.0.1
    ]);
    let mut parser = DnsRecordParser::new(&data, 0, 1);
    let mut record = DnsResourceRecord::default();
    assert!(!parser.read_record(&mut record));
}

#[test]
fn reject_record_with_nonended_name() {
    let data: &[u8] = b"\x03www\x06google\x06www";
    let mut parser = DnsRecordParser::new(data, 0, 1);
    let mut record = DnsResourceRecord::default();
    assert!(!parser.read_record(&mut record));
}

#[test]
fn reject_record_name_missing_null_termination() {
    // The name has no final zero before the TYPE field, so the rest of the
    // record cannot be read.
    let data: &[u8] =
        b"\x03www\x06google\x04test\x00\x01\x00\x01\x00\x01\x51\x80\x00\x04\xc0\xa8\x00\x01";
    let mut parser = DnsRecordParser::new(data, 0, 1);
    let mut record = DnsResourceRecord::default();
    assert!(!parser.read_record(&mut record));
}

#[test]
fn reject_reading_too_many_records() {
    let data: &[u8] = b"\x03www\x06google\x04test\x00\x00\x01\x00\x01\x00\x01\x51\x80\x00\x04\xc0\xa8\x00\x01\x03www\x08chromium\x04test\x00\x00\x01\x00\x01\x00\x01\x51\x80\x00\x04\xc0\xa8\x00\x02";
    // Claim 1 record although there are 2.
    let mut parser = DnsRecordParser::new(data, 0, 1);
    let mut record1 = DnsResourceRecord::default();
    assert!(parser.read_record(&mut record1));
    // The second record cannot be read, since only 1 was claimed.
    let mut record2 = DnsResourceRecord::default();
    assert!(!parser.read_record(&mut record2));
}

#[test]
fn reject_reading_past_end() {
    let data: &[u8] = b"\x03www\x06google\x04test\x00\x00\x01\x00\x01\x00\x01\x51\x80\x00\x04\xc0\xa8\x00\x01\x03www\x08chromium\x04test\x00\x00\x01\x00\x01\x00\x01\x51\x80\x00\x04\xc0\xa8\x00\x02";
    // Claim 3 records although there are 2.
    let mut parser = DnsRecordParser::new(data, 0, 3);
    let mut record = DnsResourceRecord::default();
    assert!(parser.read_record(&mut record));
    assert!(parser.read_record(&mut record));
    assert!(!parser.read_record(&mut record));
}

/// The query for the packets of `init_parse` tests.
fn init_parse_query(id: u16, qtype: u16) -> TestQuery {
    TestQuery::from_question(id, b"\x0acodereview\x08chromium\x03org\x00", qtype)
}

/// The OPT record of `BuildTestOptRecord` in C++.
fn build_test_opt_record(
    udp_payload_size: u16,
    extended_rcode_and_flags: u32,
    rdata: &[u8],
) -> DnsResourceRecord<'_> {
    // The name is the root domain, which is empty.
    let mut record = DnsResourceRecord {
        r#type: dns_protocol::TYPE_OPT,
        klass: udp_payload_size,
        ttl: extended_rcode_and_flags,
        ..DnsResourceRecord::default()
    };
    if !rdata.is_empty() {
        record.set_owned_rdata(rdata);
    }
    record
}

#[test]
fn init_parse_basic() {
    let query = init_parse_query(0xcafe, dns_protocol::TYPE_A);
    let response_data: &[u8] = &[
        0xca, 0xfe, 0x81, 0x80, 0x00, 0x01, 0x00, 0x02, 0x00, 0x00, 0x00, 0x01, 0x0a, 0x63, 0x6f,
        0x64, 0x65, 0x72, 0x65, 0x76, 0x69, 0x65, 0x77, 0x08, 0x63, 0x68, 0x72, 0x6f, 0x6d, 0x69,
        0x75, 0x6d, 0x03, 0x6f, 0x72, 0x67, 0x00, 0x00, 0x01, 0x00, 0x01, 0xc0, 0x0c, 0x00, 0x05,
        0x00, 0x01, 0x00, 0x01, 0x24, 0x74, 0x00, 0x12, 0x03, 0x67, 0x68, 0x73, 0x01, 0x6c, 0x06,
        0x67, 0x6f, 0x6f, 0x67, 0x6c, 0x65, 0x03, 0x63, 0x6f, 0x6d, 0x00, 0xc0, 0x35, 0x00, 0x01,
        0x00, 0x01, 0x00, 0x00, 0x00, 0x35, 0x00, 0x04, 0x4a, 0x7d, 0x5f, 0x79, 0x00, 0x00, 0x29,
        0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0xff, 0x00, 0x04, 0xde, 0xad, 0xbe,
        0xef,
    ];
    let mut resp = response_with(response_data);
    assert_eq!(resp.id(), None);

    // Reject too short.
    assert!(!resp.init_parse(query.packet_size() - 1, &query));
    assert!(!resp.is_valid());
    assert_eq!(resp.id(), None);

    // Reject a wrong ID.
    let other_query = query.with_id(0xbeef);
    assert!(!resp.init_parse(response_data.len(), &other_query));
    assert!(!resp.is_valid());
    assert_eq!(resp.id(), Some(0xcafe));

    // Reject a wrong question.
    let wrong_query = init_parse_query(0xcafe, dns_protocol::TYPE_CNAME);
    assert!(!resp.init_parse(response_data.len(), &wrong_query));
    assert!(!resp.is_valid());
    assert_eq!(resp.id(), Some(0xcafe));

    // Accept the matching question.
    assert!(resp.init_parse(response_data.len(), &query));
    assert!(resp.is_valid());

    // Header access.
    assert_eq!(resp.id(), Some(0xcafe));
    assert_eq!(0x8180, resp.flags());
    assert_eq!(0x0, resp.rcode());
    assert_eq!(2, resp.answer_count());
    assert_eq!(1, resp.additional_answer_count());

    // Question access.
    let dotted = std::str::from_utf8(resp.get_single_dotted_name()).expect("ASCII");
    let response_qname = dns_names_util::dotted_name_to_network(dotted, false);
    assert_eq!(response_qname.as_deref(), Some(query.qname()));
    assert_eq!(query.qtype(), resp.get_single_qtype());
    assert_eq!(resp.get_single_dotted_name(), b"codereview.chromium.org");

    let mut record = DnsResourceRecord::default();
    let mut parser = resp.parser();
    assert!(parser.read_record(&mut record));
    assert!(!parser.at_end());
    assert!(parser.read_record(&mut record));
    assert!(!parser.at_end());
    assert!(parser.read_record(&mut record));
    assert!(parser.at_end());
    assert!(!parser.read_record(&mut record));
}

#[test]
fn init_parse_invalid_flags() {
    let query = init_parse_query(0xcafe, dns_protocol::TYPE_A);
    let response_data: &[u8] = &[
        0xca, 0xfe, 0x01, 0x80, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x0a, 0x63, 0x6f,
        0x64, 0x65, 0x72, 0x65, 0x76, 0x69, 0x65, 0x77, 0x08, 0x63, 0x68, 0x72, 0x6f, 0x6d, 0x69,
        0x75, 0x6d, 0x03, 0x6f, 0x72, 0x67, 0x00, 0x00, 0x01, 0x00, 0x01, 0xc0, 0x0c, 0x00, 0x05,
        0x00, 0x01, 0x00, 0x01, 0x24, 0x74, 0x00, 0x12, 0x03, 0x67, 0x68, 0x73, 0x01, 0x6c, 0x06,
        0x67, 0x6f, 0x6f, 0x67, 0x6c, 0x65, 0x03, 0x63, 0x6f, 0x6d, 0x00,
    ];
    let mut resp = response_with(response_data);
    assert!(!resp.init_parse(response_data.len(), &query));
    assert!(!resp.is_valid());
    assert_eq!(resp.id(), Some(0xcafe));
}

#[test]
fn init_parse_rejects_response_without_questions() {
    let response_data: &[u8] = b"\x02\x45\x81\x80\x00\x00\x00\x01\x00\x00\x00\x00\x03\x77\x77\x77\x06\x67\x6f\x6f\x67\x6c\x65\x04\x74\x65\x73\x74\x00\x00\x01\x00\x01\x00\x00\x2a\x30\x00\x04\xa0\xa0\xa0\xa0";
    let mut resp = response_with(response_data);
    assert!(resp.init_parse_without_query(response_data.len()));
    let query =
        TestQuery::from_question(581, b"\x03www\x06google\x04test\x00", dns_protocol::TYPE_A);
    assert!(!resp.init_parse(response_data.len(), &query));
}

#[test]
fn init_parse_rejects_response_with_too_many_questions() {
    let response_data: &[u8] = b"\x02\x46\x81\x80\x00\x02\x00\x00\x00\x00\x00\x00\x03\x77\x77\x77\x06\x67\x6f\x6f\x67\x6c\x65\x04\x74\x65\x73\x74\x00\x00\x01\x00\x01\x03\x77\x77\x77\x08\x63\x68\x72\x6f\x6d\x69\x75\x6d\x04\x74\x65\x73\x74\x00\x00\x01\x00\x01";
    let mut resp = response_with(response_data);
    assert!(resp.init_parse_without_query(response_data.len()));
    let query =
        TestQuery::from_question(582, b"\x03www\x06google\x04test\x00", dns_protocol::TYPE_A);
    assert!(!resp.init_parse(response_data.len(), &query));
}

#[test]
fn init_parse_without_query() {
    let t0: &[u8] = &[
        0x00, 0x00, 0x81, 0x80, 0x00, 0x01, 0x00, 0x06, 0x00, 0x00, 0x00, 0x00, 0x03, 0x77, 0x77,
        0x77, 0x06, 0x67, 0x6f, 0x6f, 0x67, 0x6c, 0x65, 0x03, 0x63, 0x6f, 0x6d, 0x00, 0x00, 0x01,
        0x00, 0x01, 0xc0, 0x0c, 0x00, 0x05, 0x00, 0x01, 0x00, 0x01, 0x4d, 0x13, 0x00, 0x08, 0x03,
        0x77, 0x77, 0x77, 0x01, 0x6c, 0xc0, 0x10, 0xc0, 0x2c, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00,
        0x00, 0xe4, 0x00, 0x04, 0x4a, 0x7d, 0xe2, 0xb3, 0xc0, 0x2c, 0x00, 0x01, 0x00, 0x01, 0x00,
        0x00, 0x00, 0xe4, 0x00, 0x04, 0x4a, 0x7d, 0xe2, 0xb4, 0xc0, 0x2c, 0x00, 0x01, 0x00, 0x01,
        0x00, 0x00, 0x00, 0xe4, 0x00, 0x04, 0x4a, 0x7d, 0xe2, 0xb0, 0xc0, 0x2c, 0x00, 0x01, 0x00,
        0x01, 0x00, 0x00, 0x00, 0xe4, 0x00, 0x04, 0x4a, 0x7d, 0xe2, 0xb1, 0xc0, 0x2c, 0x00, 0x01,
        0x00, 0x01, 0x00, 0x00, 0x00, 0xe4, 0x00, 0x04, 0x4a, 0x7d, 0xe2, 0xb2,
    ];
    let mut resp = response_with(t0);
    assert!(resp.init_parse_without_query(t0.len()));
    assert!(resp.is_valid());
    assert_eq!(0x8180, resp.flags());
    assert_eq!(0x0, resp.rcode());
    // kT0RecordCount: five addresses and one CNAME.
    assert_eq!(6, resp.answer_count());
    assert_eq!(dns_protocol::TYPE_A, resp.get_single_qtype());
    assert_eq!(resp.get_single_dotted_name(), b"www.google.com");

    let mut record = DnsResourceRecord::default();
    let mut parser = resp.parser();
    for _ in 0..6 {
        assert!(!parser.at_end());
        assert!(parser.read_record(&mut record));
    }
    assert!(parser.at_end());
    assert!(!parser.read_record(&mut record));
}

#[test]
fn init_parse_without_query_no_questions() {
    let response_data: &[u8] = &[
        0xca, 0xfe, 0x81, 0x80, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x0a, 0x63, 0x6f,
        0x64, 0x65, 0x72, 0x65, 0x76, 0x69, 0x65, 0x77, 0x08, 0x63, 0x68, 0x72, 0x6f, 0x6d, 0x69,
        0x75, 0x6d, 0x03, 0x6f, 0x72, 0x67, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x35,
        0x00, 0x04, 0x4a, 0x7d, 0x5f, 0x79,
    ];
    let mut resp = response_with(response_data);
    assert!(resp.init_parse_without_query(response_data.len()));
    assert_eq!(resp.id(), Some(0xcafe));
    assert_eq!(0x8180, resp.flags());
    assert_eq!(0x0, resp.rcode());
    assert_eq!(0, resp.question_count());
    assert_eq!(0x1, resp.answer_count());
    assert!(resp.dotted_qnames().is_empty());
    assert!(resp.qtypes().is_empty());

    let mut record = DnsResourceRecord::default();
    let mut parser = resp.parser();
    assert!(!parser.at_end());
    assert!(parser.read_record(&mut record));
    assert_eq!(record.name, b"codereview.chromium.org".to_vec());
    assert_eq!(0x35, record.ttl);
    assert_eq!(dns_protocol::TYPE_A, record.r#type);
    assert!(parser.at_end());
    assert!(!parser.read_record(&mut record));
}

#[test]
fn init_parse_without_query_invalid_flags() {
    let response_data: &[u8] = &[
        0xca, 0xfe, 0x01, 0x80, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x0a, 0x63, 0x6f,
        0x64, 0x65, 0x72, 0x65, 0x76, 0x69, 0x65, 0x77, 0x08, 0x63, 0x68, 0x72, 0x6f, 0x6d, 0x69,
        0x75, 0x6d, 0x03, 0x6f, 0x72, 0x67, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x35,
        0x00, 0x04, 0x4a, 0x7d, 0x5f, 0x79,
    ];
    let mut resp = response_with(response_data);
    assert!(!resp.init_parse_without_query(response_data.len()));
    assert_eq!(resp.id(), Some(0xcafe));
}

#[test]
fn init_parse_without_query_two_questions() {
    let response_data: &[u8] = &[
        0xca, 0xfe, 0x81, 0x80, 0x00, 0x02, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x0a, 0x63, 0x6f,
        0x64, 0x65, 0x72, 0x65, 0x76, 0x69, 0x65, 0x77, 0x08, 0x63, 0x68, 0x72, 0x6f, 0x6d, 0x69,
        0x75, 0x6d, 0x03, 0x6f, 0x72, 0x67, 0x00, 0x00, 0x01, 0x00, 0x01, 0x0b, 0x63, 0x6f, 0x64,
        0x65, 0x72, 0x65, 0x76, 0x69, 0x65, 0x77, 0x32, 0xc0, 0x17, 0x00, 0x01, 0x00, 0x01, 0xc0,
        0x0c, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x35, 0x00, 0x04, 0x4a, 0x7d, 0x5f, 0x79,
    ];
    let mut resp = response_with(response_data);
    assert!(resp.init_parse_without_query(response_data.len()));
    assert_eq!(0x8180, resp.flags());
    assert_eq!(0x0, resp.rcode());
    assert_eq!(2, resp.question_count());
    assert_eq!(0x01, resp.answer_count());
    assert_eq!(
        resp.dotted_qnames(),
        &[
            b"codereview.chromium.org".to_vec(),
            b"codereview2.chromium.org".to_vec()
        ][..]
    );
    assert_eq!(
        resp.qtypes(),
        &[dns_protocol::TYPE_A, dns_protocol::TYPE_A][..]
    );

    let mut record = DnsResourceRecord::default();
    let mut parser = resp.parser();
    assert!(!parser.at_end());
    assert!(parser.read_record(&mut record));
    assert_eq!(record.name, b"codereview.chromium.org".to_vec());
    assert_eq!(0x35, record.ttl);
    assert_eq!(dns_protocol::TYPE_A, record.r#type);
    assert!(parser.at_end());
    assert!(!parser.read_record(&mut record));
}

#[test]
fn init_parse_without_query_packet_too_short() {
    let response_data: &[u8] = &[0xca, 0xfe, 0x81, 0x80, 0x00, 0x00];
    let mut resp = response_with(response_data);
    assert!(!resp.init_parse_without_query(response_data.len()));
}

#[test]
fn init_parse_allows_question_with_long_name() {
    let header: &[u8] = b"\x02\x45\x81\x80\x00\x01\x00\x00\x00\x00\x00\x00";
    let (dns_name, _) = build_rfc1034_name(dns_protocol::MAX_NAME_LENGTH as usize);
    let mut response_data = header.to_vec();
    response_data.extend_from_slice(&dns_name);
    response_data.extend_from_slice(&[0x00, 0x01, 0x00, 0x01]);

    let mut resp1 = response_with(&response_data);
    assert!(resp1.init_parse_without_query(response_data.len()));

    // The second response shares the buffer of the first, as in C++.
    let query = TestQuery::from_question(581, &dns_name, dns_protocol::TYPE_A);
    let buffer = resp1.io_buffer().expect("the response has a buffer");
    let mut resp2 = DnsResponse::from_io_buffer(buffer, response_data.len());
    assert!(resp2.init_parse(response_data.len(), &query));
}

#[test]
fn init_parse_rejects_question_with_too_long_name() {
    let header: &[u8] = b"\x02\x45\x81\x80\x00\x01\x00\x00\x00\x00\x00\x00";
    let (dns_name, _) = build_rfc1034_name(dns_protocol::MAX_NAME_LENGTH as usize + 1);
    let mut response_data = header.to_vec();
    response_data.extend_from_slice(&dns_name);
    response_data.extend_from_slice(&[0x00, 0x01, 0x00, 0x01]);

    let mut resp = response_with(&response_data);
    assert!(!resp.init_parse_without_query(response_data.len()));
    let query = TestQuery::from_question(581, b"\x05query\x04test\x00", dns_protocol::TYPE_A);
    assert!(!resp.init_parse(response_data.len(), &query));
}

#[test]
fn init_parse_rejects_question_with_nonended_name() {
    let response_data: &[u8] = b"\x02\x45\x81\x80\x00\x01\x00\x00\x00\x00\x00\x00\x03\x77\x77\x77\x06\x67\x6f\x6f\x67\x6c\x65\x06\x74\x65\x73\x74";
    let mut resp = response_with(response_data);
    assert!(!resp.init_parse_without_query(response_data.len()));
    let query = TestQuery::from_question(
        581,
        b"\x03www\x06google\x06testtt\x00",
        dns_protocol::TYPE_A,
    );
    assert!(!resp.init_parse(response_data.len(), &query));
}

#[test]
fn init_parse_rejects_response_with_missing_questions() {
    let response_data: &[u8] = b"\x02\x45\x81\x80\x00\x03\x00\x00\x00\x00\x00\x00\x03\x77\x77\x77\x06\x67\x6f\x6f\x67\x6c\x65\x04\x74\x65\x73\x74\x00\x00\x01\x00\x01\x03\x77\x77\x77\x08\x63\x68\x72\x6f\x6d\x69\x75\x6d\x04\x74\x65\x73\x74\x00\x00\x01\x00\x01";
    let mut resp = response_with(response_data);
    assert!(!resp.init_parse_without_query(response_data.len()));
    let query =
        TestQuery::from_question(581, b"\x03www\x06google\x04test\x00", dns_protocol::TYPE_A);
    assert!(!resp.init_parse(response_data.len(), &query));
}

#[test]
fn parser_limited_to_num_claimed_records() {
    let response_data: &[u8] = b"\x02\x45\x81\x80\x00\x01\x00\x01\x00\x02\x00\x01\x03\x77\x77\x77\x06\x67\x6f\x6f\x67\x6c\x65\x04\x74\x65\x73\x74\x00\x00\x01\x00\x01\x03\x77\x77\x77\x06\x67\x6f\x6f\x67\x6c\x65\x04\x74\x65\x73\x74\x00\x00\x01\x00\x01\x00\x01\x51\x80\x00\x04\xc0\xa8\x00\x01\x03\x77\x77\x77\x08\x63\x68\x72\x6f\x6d\x69\x75\x6d\x04\x74\x65\x73\x74\x00\x00\x01\x00\x01\x00\x01\x51\x80\x00\x04\xc0\xa8\x00\x02\x03\x77\x77\x77\x07\x67\x6f\x6f\x67\x6c\x65\x31\x04\x74\x65\x73\x74\x00\x00\x01\x00\x01\x00\x01\x51\x80\x00\x04\xc0\xa8\x00\x03\x03\x77\x77\x77\x09\x63\x68\x72\x6f\x6d\x69\x75\x6d\x31\x04\x74\x65\x73\x74\x00\x00\x01\x00\x01\x00\x01\x51\x80\x00\x04\xc0\xa8\x00\x04\x03\x77\x77\x77\x07\x67\x6f\x6f\x67\x6c\x65\x32\x04\x74\x65\x73\x74\x00\x00\x01\x00\x01\x00\x01\x51\x80\x00\x04\xc0\xa8\x00\x05\x03\x77\x77\x77\x09\x63\x68\x72\x6f\x6d\x69\x75\x6d\x32\x04\x74\x65\x73\x74\x00\x00\x01\x00\x01\x00\x01\x51\x80\x00\x04\xc0\xa8\x00\x06";
    let mut resp1 = response_with(response_data);
    assert!(resp1.init_parse_without_query(response_data.len()));
    let mut parser1 = resp1.parser();
    assert!(parser1.is_valid());
    let mut record1 = DnsResourceRecord::default();
    assert!(parser1.read_record(&mut record1));
    assert!(parser1.read_record(&mut record1));
    assert!(parser1.read_record(&mut record1));
    assert!(parser1.read_record(&mut record1));
    assert!(!parser1.read_record(&mut record1));
    assert!(!parser1.read_record(&mut record1));

    let mut resp2 = response_with(response_data);
    let query =
        TestQuery::from_question(581, b"\x03www\x06google\x04test\x00", dns_protocol::TYPE_A);
    assert!(resp2.init_parse(response_data.len(), &query));
    let mut parser2 = resp2.parser();
    assert!(parser2.is_valid());
    let mut record2 = DnsResourceRecord::default();
    assert!(parser2.read_record(&mut record2));
    assert!(parser2.read_record(&mut record2));
    assert!(parser2.read_record(&mut record2));
    assert!(parser2.read_record(&mut record2));
    assert!(!parser2.read_record(&mut record2));
    assert!(!parser2.read_record(&mut record2));
}

#[test]
fn parser_limited_to_buffer_size() {
    let response_data: &[u8] = b"\x02\x45\x81\x80\x00\x01\x00\x01\x00\x02\x00\x01\x03\x77\x77\x77\x06\x67\x6f\x6f\x67\x6c\x65\x04\x74\x65\x73\x74\x00\x00\x01\x00\x01\x03\x77\x77\x77\x06\x67\x6f\x6f\x67\x6c\x65\x04\x74\x65\x73\x74\x00\x00\x01\x00\x01\x00\x01\x51\x80\x00\x04\xc0\xa8\x00\x01\x03\x77\x77\x77\x08\x63\x68\x72\x6f\x6d\x69\x75\x6d\x04\x74\x65\x73\x74\x00\x00\x01\x00\x01\x00\x01\x51\x80\x00\x04\xc0\xa8\x00\x02";
    let mut resp1 = response_with(response_data);
    assert!(resp1.init_parse_without_query(response_data.len()));
    let mut parser1 = resp1.parser();
    assert!(parser1.is_valid());
    let mut record1 = DnsResourceRecord::default();
    assert!(parser1.read_record(&mut record1));
    assert!(parser1.read_record(&mut record1));
    assert!(!parser1.read_record(&mut record1));
    assert!(!parser1.read_record(&mut record1));

    let mut resp2 = response_with(response_data);
    assert!(resp2.init_parse_without_query(response_data.len()));
    let mut parser2 = resp2.parser();
    assert!(parser2.is_valid());
    let mut record2 = DnsResourceRecord::default();
    assert!(parser2.read_record(&mut record2));
    assert!(parser2.read_record(&mut record2));
    assert!(!parser2.read_record(&mut record2));
    assert!(!parser2.read_record(&mut record2));
}

/// A record of type A with the given name and TTL, and the RDATA `rdata`.
fn record_with_rdata<'a>(
    name: &str,
    r#type: u16,
    ttl: u32,
    rdata: &'a [u8],
) -> DnsResourceRecord<'a> {
    let mut record = DnsResourceRecord {
        name: name.as_bytes().to_vec(),
        r#type,
        klass: dns_protocol::CLASS_IN,
        ttl,
        ..DnsResourceRecord::default()
    };
    record.set_owned_rdata(rdata);
    record
}

#[test]
fn single_a_record_answer() {
    let response_data: &[u8] = &[
        0x12, 0x34, 0x84, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x03, 0x77, 0x77,
        0x77, 0x07, 0x65, 0x78, 0x61, 0x6d, 0x70, 0x6c, 0x65, 0x03, 0x63, 0x6f, 0x6d, 0x00, 0x00,
        0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x78, 0x00, 0x04, 0xc0, 0xa8, 0x00, 0x01,
    ];
    let answers = [record_with_rdata(
        "www.example.com",
        dns_protocol::TYPE_A,
        120,
        &[0xc0, 0xa8, 0x00, 0x01],
    )];
    let response = DnsResponse::new_response(0x1234, true, &answers, &[], &[], None);
    assert!(response.io_buffer().is_some());
    assert!(response.is_valid());
    assert_eq!(written_bytes(&response), response_data);
}

#[test]
fn single_a_record_answer_with_final_dot_in_name() {
    let response_data: &[u8] = &[
        0x12, 0x34, 0x84, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x03, 0x77, 0x77,
        0x77, 0x07, 0x65, 0x78, 0x61, 0x6d, 0x70, 0x6c, 0x65, 0x03, 0x63, 0x6f, 0x6d, 0x00, 0x00,
        0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x78, 0x00, 0x04, 0xc0, 0xa8, 0x00, 0x01,
    ];
    let answers = [record_with_rdata(
        "www.example.com.",
        dns_protocol::TYPE_A,
        120,
        &[0xc0, 0xa8, 0x00, 0x01],
    )];
    let response = DnsResponse::new_response(0x1234, true, &answers, &[], &[], None);
    assert!(response.io_buffer().is_some());
    assert!(response.is_valid());
    assert_eq!(written_bytes(&response), response_data);
}

#[test]
fn single_a_record_answer_with_question() {
    let response_data: &[u8] = &[
        0x12, 0x34, 0x84, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x03, 0x77, 0x77,
        0x77, 0x07, 0x65, 0x78, 0x61, 0x6d, 0x70, 0x6c, 0x65, 0x03, 0x63, 0x6f, 0x6d, 0x00, 0x00,
        0x01, 0x00, 0x01, 0x03, 0x77, 0x77, 0x77, 0x07, 0x65, 0x78, 0x61, 0x6d, 0x70, 0x6c, 0x65,
        0x03, 0x63, 0x6f, 0x6d, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x78, 0x00, 0x04,
        0xc0, 0xa8, 0x00, 0x01,
    ];
    let dns_name = dns_names_util::dotted_name_to_network("www.example.com", false).expect("valid");
    // The OPT record in the query is not part of the question.
    let query = TestQuery::from_question(0x1234, &dns_name, dns_protocol::TYPE_A);
    let answers = [record_with_rdata(
        "www.example.com",
        dns_protocol::TYPE_A,
        120,
        &[0xc0, 0xa8, 0x00, 0x01],
    )];
    let response = DnsResponse::new_response(0x1234, true, &answers, &[], &[], Some(&query));
    assert!(response.io_buffer().is_some());
    assert!(response.is_valid());
    assert_eq!(written_bytes(&response), response_data);
}

#[test]
fn single_answer_with_question_constructed_from_size_inflated_query() {
    let response_data: &[u8] = &[
        0x12, 0x34, 0x84, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x03, 0x77, 0x77,
        0x77, 0x07, 0x65, 0x78, 0x61, 0x6d, 0x70, 0x6c, 0x65, 0x03, 0x63, 0x6f, 0x6d, 0x00, 0x00,
        0x01, 0x00, 0x01, 0x03, 0x77, 0x77, 0x77, 0x07, 0x65, 0x78, 0x61, 0x6d, 0x70, 0x6c, 0x65,
        0x03, 0x63, 0x6f, 0x6d, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x78, 0x00, 0x04,
        0xc0, 0xa8, 0x00, 0x01,
    ];
    let dns_name = dns_names_util::dotted_name_to_network("www.example.com", false).expect("valid");
    // The query packet: the header, the question, and 10 bytes more.
    let buf_size = HEADER_LEN + dns_name.len() + 2 + 2 + 10;
    let mut packet = vec![0u8; buf_size];
    packet[0..2].copy_from_slice(&0x1234u16.to_be_bytes());
    packet[2..4].copy_from_slice(&0u16.to_be_bytes());
    packet[4..6].copy_from_slice(&1u16.to_be_bytes());
    packet[HEADER_LEN..HEADER_LEN + dns_name.len()].copy_from_slice(&dns_name);
    let after_name = HEADER_LEN + dns_name.len();
    packet[after_name..after_name + 2].copy_from_slice(&dns_protocol::TYPE_A.to_be_bytes());
    packet[after_name + 2..after_name + 4].copy_from_slice(&dns_protocol::CLASS_IN.to_be_bytes());
    let query = query_from_packet(&packet);

    let answers = [record_with_rdata(
        "www.example.com",
        dns_protocol::TYPE_A,
        120,
        &[0xc0, 0xa8, 0x00, 0x01],
    )];
    let response = DnsResponse::new_response(0x1234, true, &answers, &[], &[], Some(&query));
    assert!(response.io_buffer().is_some());
    assert!(response.is_valid());
    assert_eq!(written_bytes(&response), response_data);
}

#[test]
fn single_quad_a_record_answer() {
    let response_data: &[u8] = &[
        0x12, 0x34, 0x84, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x03, 0x77, 0x77,
        0x77, 0x07, 0x65, 0x78, 0x61, 0x6d, 0x70, 0x6c, 0x65, 0x03, 0x63, 0x6f, 0x6d, 0x00, 0x00,
        0x1c, 0x00, 0x01, 0x00, 0x00, 0x00, 0x78, 0x00, 0x10, 0xfd, 0x12, 0x34, 0x56, 0x78, 0x9a,
        0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01,
    ];
    let rdata: [u8; 16] = [
        0xfd, 0x12, 0x34, 0x56, 0x78, 0x9a, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x01,
    ];
    let answers = [record_with_rdata(
        "www.example.com",
        dns_protocol::TYPE_AAAA,
        120,
        &rdata,
    )];
    let response = DnsResponse::new_response(0x1234, true, &answers, &[], &[], None);
    assert!(response.io_buffer().is_some());
    assert!(response.is_valid());
    assert_eq!(written_bytes(&response), response_data);
}

#[test]
fn single_a_record_answer_with_question_and_nsec_additional_record() {
    let response_data: &[u8] = &[
        0x12, 0x34, 0x84, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x03, 0x77, 0x77,
        0x77, 0x07, 0x65, 0x78, 0x61, 0x6d, 0x70, 0x6c, 0x65, 0x03, 0x63, 0x6f, 0x6d, 0x00, 0x00,
        0x01, 0x00, 0x01, 0x03, 0x77, 0x77, 0x77, 0x07, 0x65, 0x78, 0x61, 0x6d, 0x70, 0x6c, 0x65,
        0x03, 0x63, 0x6f, 0x6d, 0x00, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x78, 0x00, 0x04,
        0xc0, 0xa8, 0x00, 0x01, 0x03, 0x77, 0x77, 0x77, 0x07, 0x65, 0x78, 0x61, 0x6d, 0x70, 0x6c,
        0x65, 0x03, 0x63, 0x6f, 0x6d, 0x00, 0x00, 0x2f, 0x00, 0x01, 0x00, 0x00, 0x00, 0x78, 0x00,
        0x05, 0xc0, 0x0c, 0x00, 0x01, 0x40,
    ];
    let dns_name = dns_names_util::dotted_name_to_network("www.example.com", false).expect("valid");
    let query = TestQuery::from_question(0x1234, &dns_name, dns_protocol::TYPE_A);
    let answers = [record_with_rdata(
        "www.example.com",
        dns_protocol::TYPE_A,
        120,
        &[0xc0, 0xa8, 0x00, 0x01],
    )];
    let additional = [record_with_rdata(
        "www.example.com",
        dns_protocol::TYPE_NSEC,
        120,
        &[0xc0, 0x0c, 0x00, 0x01, 0x40],
    )];
    let response =
        DnsResponse::new_response(0x1234, true, &answers, &[], &additional, Some(&query));
    assert!(response.io_buffer().is_some());
    assert!(response.is_valid());
    assert_eq!(written_bytes(&response), response_data);
}

#[test]
fn two_answers_with_a_and_quad_a_records() {
    let response_data: &[u8] = &[
        0x12, 0x34, 0x84, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x03, 0x77, 0x77,
        0x77, 0x07, 0x65, 0x78, 0x61, 0x6d, 0x70, 0x6c, 0x65, 0x03, 0x63, 0x6f, 0x6d, 0x00, 0x00,
        0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x78, 0x00, 0x04, 0xc0, 0xa8, 0x00, 0x01, 0x07, 0x65,
        0x78, 0x61, 0x6d, 0x70, 0x6c, 0x65, 0x03, 0x6f, 0x72, 0x67, 0x00, 0x00, 0x1c, 0x00, 0x01,
        0x00, 0x00, 0x00, 0x3c, 0x00, 0x10, 0xfd, 0x12, 0x34, 0x56, 0x78, 0x9a, 0x00, 0x01, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01,
    ];
    let rdata2: [u8; 16] = [
        0xfd, 0x12, 0x34, 0x56, 0x78, 0x9a, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x01,
    ];
    let answers = [
        record_with_rdata(
            "www.example.com",
            dns_protocol::TYPE_A,
            120,
            &[0xc0, 0xa8, 0x00, 0x01],
        ),
        record_with_rdata("example.org", dns_protocol::TYPE_AAAA, 60, &rdata2),
    ];
    let response = DnsResponse::new_response(0x1234, true, &answers, &[], &[], None);
    assert!(response.io_buffer().is_some());
    assert!(response.is_valid());
    assert_eq!(written_bytes(&response), response_data);
}

#[test]
fn answer_with_authority_record() {
    let response_data: &[u8] = &[
        0x12, 0x35, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x03, 0x77, 0x77,
        0x77, 0x07, 0x65, 0x78, 0x61, 0x6d, 0x70, 0x6c, 0x65, 0x03, 0x63, 0x6f, 0x6d, 0x00, 0x00,
        0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x78, 0x00, 0x04, 0xc0, 0xa8, 0x00, 0x01,
    ];
    let authority = [record_with_rdata(
        "www.example.com",
        dns_protocol::TYPE_A,
        120,
        &[0xc0, 0xa8, 0x00, 0x01],
    )];
    let response = DnsResponse::new_response(0x1235, true, &[], &authority, &[], None);
    assert!(response.io_buffer().is_some());
    assert!(response.is_valid());
    assert_eq!(written_bytes(&response), response_data);
}

#[test]
fn answer_with_rcode() {
    let response_data: &[u8] = &[
        0x12, 0x12, 0x80, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    ];
    let options = ResponseOptions {
        rcode: dns_protocol::RCODE_NXDOMAIN,
        ..ResponseOptions::default()
    };
    let response = DnsResponse::with_options(0x1212, false, &[], &[], &[], None, options);
    assert!(response.io_buffer().is_some());
    assert!(response.is_valid());
    assert_eq!(written_bytes(&response), response_data);
    assert_eq!(dns_protocol::RCODE_NXDOMAIN, response.rcode());
}

#[test]
fn aaaa_question_and_cname_answer() {
    let dns_name = dns_names_util::dotted_name_to_network("www.example.com", false).expect("valid");
    let answers = [record_with_rdata(
        "www.example.com",
        dns_protocol::TYPE_CNAME,
        120,
        &dns_name,
    )];
    let query = TestQuery::from_question(114, &dns_name, dns_protocol::TYPE_AAAA);
    let response = DnsResponse::new_response(114, true, &answers, &[], &[], Some(&query));
    assert!(response.is_valid());
}

#[test]
fn written_response_can_be_parsed() {
    let answers = [record_with_rdata(
        "www.example.com",
        dns_protocol::TYPE_A,
        120,
        &[0xc0, 0xa8, 0x00, 0x01],
    )];
    let additional = [record_with_rdata(
        "www.example.com",
        dns_protocol::TYPE_NSEC,
        120,
        &[0xc0, 0x0c, 0x00, 0x01, 0x04],
    )];
    let response = DnsResponse::new_response(0x1234, true, &answers, &[], &additional, None);
    assert!(response.io_buffer().is_some());
    assert!(response.is_valid());
    assert_eq!(response.id(), Some(0x1234));
    assert_eq!(1, response.answer_count());
    assert_eq!(1, response.additional_answer_count());

    let mut parser = response.parser();
    let mut parsed = DnsResourceRecord::default();
    assert!(parser.read_record(&mut parsed));
    assert_eq!(answers[0].name, parsed.name);
    assert_eq!(answers[0].r#type, parsed.r#type);
    assert_eq!(answers[0].klass, parsed.klass);
    assert_eq!(answers[0].ttl, parsed.ttl);
    assert_eq!(answers[0].owned_rdata.as_slice(), parsed.rdata());

    assert!(parser.read_record(&mut parsed));
    assert_eq!(additional[0].name, parsed.name);
    assert_eq!(additional[0].r#type, parsed.r#type);
    assert_eq!(additional[0].klass, parsed.klass);
    assert_eq!(additional[0].ttl, parsed.ttl);
    assert_eq!(additional[0].owned_rdata.as_slice(), parsed.rdata());
}

#[test]
fn create_empty_no_data_response() {
    // The C++ passes `as_byte_span("...")`, which keeps the terminating zero of
    // the string literal, so the name has one zero byte more than its labels.
    let response = DnsResponse::create_empty_no_data_response::<TestQuery>(
        4,
        true,
        b"\x04name\x04test\x00\x00",
        dns_protocol::TYPE_A,
    );
    assert!(response.is_valid());
    assert_eq!(response.id(), Some(4));
    assert_ne!(response.flags() & dns_protocol::FLAG_AA, 0);
    assert_eq!(response.question_count(), 1);
    assert_eq!(response.answer_count(), 0);
    assert_eq!(response.authority_count(), 0);
    assert_eq!(response.additional_answer_count(), 0);
    assert_eq!(response.qtypes(), &[dns_protocol::TYPE_A][..]);
    assert_eq!(response.dotted_qnames(), &[b"name.test".to_vec()][..]);
}

#[test]
fn opt_record_with_root_name_field() {
    let response_data: &[u8] = &[
        0x00, 0x01, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x29,
        0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0xde, 0xad, 0xbe, 0xef,
    ];
    let rdata: [u8; 4] = [0xde, 0xad, 0xbe, 0xef];
    let opt_record = build_test_opt_record(0x1000, 0, &rdata);
    let response = DnsResponse::new_response(0x0001, false, &[], &[], &[opt_record], None);
    assert!(response.io_buffer().is_some());
    assert!(response.is_valid());
    assert_eq!(written_bytes(&response), response_data);
}

#[test]
fn malformed_then_valid_no_tail_accumulated() {
    let malformed: &[u8] = &[
        0x00, 0x00, 0x81, 0x80, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x6e, 0x61,
        0x6d, 0x65, 0x04, 0x74, 0x65, 0x73, 0x74, 0x00, 0x00, 0x01, 0x00, 0x01, 0x03, 0x62, 0x61,
        0x64,
    ];
    let valid: &[u8] = &[
        0x00, 0x01, 0x81, 0x80, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x6e, 0x61,
        0x6d, 0x65, 0x04, 0x74, 0x65, 0x73, 0x74, 0x00, 0x00, 0x01, 0x00, 0x01,
    ];
    // The shared buffer can only be filled once, so the valid packet is read
    // into a buffer of its own. The C++ reloads one buffer.
    let mut malformed_response =
        DnsResponse::from_io_buffer(shared_buffer(malformed), malformed.len());
    assert!(!malformed_response.init_parse_without_query(malformed.len()));
    assert!(!malformed_response.is_valid());

    let mut response = DnsResponse::from_io_buffer(shared_buffer(valid), valid.len());
    assert!(response.init_parse_without_query(valid.len()));
    assert!(response.is_valid());
    assert_eq!(response.qtypes().len(), 1);
    assert_eq!(response.dotted_qnames().len(), 1);
    assert_eq!(response.qtypes(), &[dns_protocol::TYPE_A][..]);
    assert_eq!(response.dotted_qnames(), &[b"name.test".to_vec()][..]);
}

#[test]
fn no_dangling_ptr_on_move_assignment() {
    // In Rust a moved-from value cannot be used, so only the values that
    // remain are checked.
    let data: &[u8] = &[1, 2, 3, 4];
    let mut record1 = DnsResourceRecord::default();
    record1.set_owned_rdata(data);
    let mut record2 = DnsResourceRecord::default();
    assert!(record2.rdata().is_empty());
    record2 = record1;
    assert_eq!(record2.rdata(), data);
    assert_eq!(record2.owned_rdata, data.to_vec());
}

#[test]
fn no_dangling_ptr_on_move_constructor() {
    let data: &[u8] = &[1, 2, 3, 4];
    let mut record1 = DnsResourceRecord::default();
    record1.set_owned_rdata(data);
    let record2 = record1;
    assert_eq!(record2.rdata(), data);
}
