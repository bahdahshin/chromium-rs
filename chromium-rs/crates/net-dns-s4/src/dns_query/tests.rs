// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/dns_query_unittest.cc`.

use chromium_base::feature::FeatureList;
use net_base_s3::features::USE_STRUCTURED_DNS_ERRORS;
use net_base_s4::io_buffer::{IOBuffer, IOBufferWithSize};
use net_dns_14::dns_protocol::{TYPE_A, TYPE_AAAA};
use net_dns_14::opt_record_rdata::{EdeOpt, Opt, OptRecordRdata, UnknownOpt};
use net_http_s2::dns_names_util::dotted_name_to_network;

use super::{DnsQuery, PaddingStrategy};

/// The QNAME of `www.example.com`, in DNS format. It includes the zero label.
const QNAME: &[u8] = b"\x03www\x07example\x03com\x00";

fn features_with_structured_errors() -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&USE_STRUCTURED_DNS_ERRORS, true);
    features
}

/// The feature is off, as `DnsQueryStructuredErrorsDisabledTest` sets it.
fn features_without_structured_errors() -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(&USE_STRUCTURED_DNS_ERRORS, false);
    features
}

/// Copies `data` into a new buffer, parses it as a query, and returns the query
/// with the result of `parse`.
fn parse_raw_packet(data: &[u8]) -> (DnsQuery, bool) {
    let mut packet = IOBufferWithSize::new(data.len());
    for (dst, src) in packet.span_mut().iter_mut().zip(data.iter()) {
        *dst = *src;
    }
    let mut query = DnsQuery::from_buffer(packet);
    let ok = query.parse(data.len());
    (query, ok)
}

/// The buffer bytes of `query`, from the start.
fn buffer_bytes(query: &DnsQuery) -> &[u8] {
    query.io_buffer().span()
}

#[test]
fn constructor() {
    let query_data: &[u8] = &[
        // Header
        0xbe, 0xef, 0x01, 0x00, // Flags -- set RD (recursion desired) bit.
        0x00, 0x01, // Set QDCOUNT (question count) to 1, all the rest are 0.
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, // Question
        0x03, b'w', b'w', b'w', // QNAME: www.example.com in DNS format.
        0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'c', b'o', b'm', 0x00, 0x00,
        0x01, // QTYPE: A query.
        0x00, 0x01, // QCLASS: IN class.
    ];

    let q1 = DnsQuery::new(
        0xbeef,
        QNAME,
        TYPE_A,
        None,
        PaddingStrategy::None,
        &features_without_structured_errors(),
    );
    assert_eq!(Some(TYPE_A), q1.qtype());
    assert_eq!(query_data, buffer_bytes(&q1));
    assert_eq!(Some(QNAME), q1.qname());
    assert_eq!(Some(&query_data[12..33]), q1.question());
}

#[test]
fn copies_are_independent() {
    let q1 = DnsQuery::new(
        26,
        QNAME,
        TYPE_AAAA,
        None,
        PaddingStrategy::None,
        &features_without_structured_errors(),
    );
    let mut q2 = q1.clone();
    assert_eq!(q1.id(), q2.id());
    assert_eq!(buffer_bytes(&q1), buffer_bytes(&q2));

    // Changing the copy does not change the original.
    assert!(q2.set_flags(0));
    assert_ne!(buffer_bytes(&q1), buffer_bytes(&q2));
    assert_eq!(0x01, buffer_bytes(&q1)[2]);
    assert_eq!(0x00, buffer_bytes(&q2)[2]);
}

#[test]
fn clone() {
    let features = features_without_structured_errors();
    let q1 = DnsQuery::new(0, QNAME, TYPE_A, None, PaddingStrategy::None, &features);
    assert_eq!(Some(0), q1.id());

    let q2 = q1.clone_with_new_id(42).expect("query has a header");
    assert_eq!(Some(42), q2.id());
    assert_eq!(q1.io_buffer().size(), q2.io_buffer().size());
    assert_eq!(q1.qtype(), q2.qtype());
    assert_eq!(q1.question(), q2.question());
}

#[test]
fn edns0() {
    let query_data: &[u8] = &[
        // Header
        0xbe, 0xef, 0x01, 0x00, // Flags -- set RD (recursion desired) bit.
        // Set QDCOUNT (question count) and ARCOUNT (additional count) to 1.
        0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, // Question
        0x03, b'w', b'w', b'w', // QNAME: www.example.com in DNS format.
        0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'c', b'o', b'm', 0x00, 0x00,
        0x01, // QTYPE: A query.
        0x00, 0x01, // QCLASS: IN class.
        // Additional
        0x00, // QNAME: empty (root domain)
        0x00, 0x29, // TYPE: OPT
        0x10, 0x00, // CLASS: max UDP payload size
        0x00, 0x00, 0x00, 0x00, // TTL: rcode, version and flags
        0x00, 0x08, // RDATA length
        0x00, 0xFF, // OPT code
        0x00, 0x04, // OPT data size
        0xDE, 0xAD, 0xBE, 0xEF, // OPT data
    ];

    let mut opt_rdata = OptRecordRdata::default();
    let data = [0xde, 0xad, 0xbe, 0xef];
    let unknown = UnknownOpt::create_for_testing(255, &data).expect("code 255 is unknown");
    opt_rdata.add_opt(Opt::Unknown(unknown));

    let q1 = DnsQuery::new(
        0xbeef,
        QNAME,
        TYPE_A,
        Some(&opt_rdata),
        PaddingStrategy::None,
        &features_without_structured_errors(),
    );
    assert_eq!(Some(TYPE_A), q1.qtype());
    assert_eq!(query_data, buffer_bytes(&q1));
    assert_eq!(Some(&query_data[12..33]), q1.question());
}

/// RDATA longer than 65535 bytes: the RDLENGTH field holds the low 16 bits of
/// the length, as the C++ `WriteU16BigEndian` writes it.
#[test]
fn opt_rdata_length_is_cut_to_16_bits() {
    // Two options of 40000 bytes of data make RDATA of 80008 bytes.
    let mut opt_rdata = OptRecordRdata::default();
    let data = vec![0u8; 40_000];
    for _ in 0..2 {
        let unknown = UnknownOpt::create_for_testing(255, &data).expect("code 255 is unknown");
        opt_rdata.add_opt(Opt::Unknown(unknown));
    }
    assert_eq!(80_008, opt_rdata.buf().len());

    let query = DnsQuery::new(
        0,
        QNAME,
        TYPE_A,
        Some(&opt_rdata),
        PaddingStrategy::None,
        &features_without_structured_errors(),
    );
    // The header and the question take 33 bytes. The OPT record starts with
    // its root name, TYPE, CLASS and TTL, 9 bytes, so RDLENGTH is at 42.
    let bytes = buffer_bytes(&query);
    assert_eq!(&[0x38, 0x88], &bytes[42..44]);
    assert_eq!(33 + 9 + 2 + 80_008, bytes.len());
}

#[test]
fn block_128_padding() {
    let query = DnsQuery::new(
        46,
        QNAME,
        TYPE_AAAA,
        None,
        PaddingStrategy::BlockLength128,
        &features_without_structured_errors(),
    );
    // Query is expected to be short and fit in a single 128-byte padded block.
    assert_eq!(128, query.io_buffer().size());

    // Ensure created query still parses as expected.
    let mut parsed_query = DnsQuery::from_buffer(query.io_buffer().clone());
    assert!(parsed_query.parse(query.io_buffer().span().len()));
    assert_eq!(Some(QNAME), parsed_query.qname());
    assert_eq!(Some(TYPE_AAAA), parsed_query.qtype());
}

#[test]
fn block_128_padding_long_name() {
    let qname = dotted_name_to_network(
        "really.long.domain.name.that.will.push.us.past.the.128.byte.block.\
         size.because.it.would.be.nice.to.test.something.realy.long.like.\
         that.com",
        false,
    )
    .expect("name is valid");

    let query = DnsQuery::new(
        112,
        &qname,
        TYPE_AAAA,
        None,
        PaddingStrategy::BlockLength128,
        &features_without_structured_errors(),
    );
    // Query is expected to pad into a second 128-byte block.
    assert_eq!(256, query.io_buffer().size());
    assert_eq!(Some(qname.as_slice()), query.qname());

    // Ensure created query still parses as expected.
    let mut parsed_query = DnsQuery::from_buffer(query.io_buffer().clone());
    assert!(parsed_query.parse(query.io_buffer().span().len()));
    assert_eq!(Some(qname.as_slice()), parsed_query.qname());
    assert_eq!(Some(TYPE_AAAA), parsed_query.qtype());
}

#[test]
fn single_question_for_type_a_record() {
    let query_data: &[u8] = &[
        0x12, 0x34, // ID
        0x00, 0x00, // flags
        0x00, 0x01, // number of questions
        0x00, 0x00, // number of answer rr
        0x00, 0x00, // number of name server rr
        0x00, 0x00, // number of additional rr
        0x03, b'w', b'w', b'w', 0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'c', b'o',
        b'm', 0x00, // null label
        0x00, 0x01, // type A Record
        0x00, 0x01, // class IN
    ];
    let (query, ok) = parse_raw_packet(query_data);
    assert!(ok);
    assert_eq!(Some(0x1234), query.id());
    assert_eq!(Some(QNAME), query.qname());
    assert_eq!(Some(TYPE_A), query.qtype());
}

#[test]
fn single_question_for_type_aaaa_record() {
    let query_data: &[u8] = &[
        0x12, 0x34, // ID
        0x00, 0x00, // flags
        0x00, 0x01, // number of questions
        0x00, 0x00, // number of answer rr
        0x00, 0x00, // number of name server rr
        0x00, 0x00, // number of additional rr
        0x03, b'w', b'w', b'w', 0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'c', b'o',
        b'm', 0x00, // null label
        0x00, 0x1c, // type AAAA Record
        0x00, 0x01, // class IN
    ];
    let (query, ok) = parse_raw_packet(query_data);
    assert!(ok);
    assert_eq!(Some(0x1234), query.id());
    assert_eq!(Some(QNAME), query.qname());
    assert_eq!(Some(TYPE_AAAA), query.qtype());
}

const QUERY_TRUNCATED_QUESTION: &[u8] = &[
    0x12, 0x34, // ID
    0x00, 0x00, // flags
    0x00, 0x02, // number of questions
    0x00, 0x00, // number of answer rr
    0x00, 0x00, // number of name server rr
    0x00, 0x00, // number of additional rr
    0x03, b'w', b'w', b'w', 0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'c', b'o', b'm',
    0x00, // null label
    0x00, 0x01, // type A Record
    0x00, // class IN, truncated
];

const QUERY_TWO_QUESTIONS: &[u8] = &[
    0x12, 0x34, // ID
    0x00, 0x00, // flags
    0x00, 0x02, // number of questions
    0x00, 0x00, // number of answer rr
    0x00, 0x00, // number of name server rr
    0x00, 0x00, // number of additional rr
    0x03, b'w', b'w', b'w', 0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'c', b'o', b'm',
    0x00, // null label
    0x00, 0x01, // type A Record
    0x00, 0x01, // class IN
    0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'o', b'r', b'g',
    0x00, // null label
    0x00, 0x1c, // type AAAA Record
    0x00, 0x01, // class IN
];

const QUERY_INVALID_DNS_DOMAIN_NAME_1: &[u8] = &[
    0x12, 0x34, // ID
    0x00, 0x00, // flags
    0x00, 0x01, // number of questions
    0x00, 0x00, // number of answer rr
    0x00, 0x00, // number of name server rr
    0x00, 0x00, // number of additional rr
    0x02, b'w', b'w', b'w', // wrong label length
    0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'c', b'o', b'm',
    0x00, // null label
    0x00, 0x01, // type A Record
    0x00, 0x01, // class IN
];

const QUERY_INVALID_DNS_DOMAIN_NAME_2: &[u8] = &[
    0x12, 0x34, // ID
    0x00, 0x00, // flags
    0x00, 0x01, // number of questions
    0x00, 0x00, // number of answer rr
    0x00, 0x00, // number of name server rr
    0x00, 0x00, // number of additional rr
    0xc0, 0x02, // illegal name pointer
    0x00, 0x01, // type A Record
    0x00, 0x01, // class IN
];

#[test]
fn fails_invalid_queries() {
    for testcase in [
        QUERY_TRUNCATED_QUESTION,
        QUERY_TWO_QUESTIONS,
        QUERY_INVALID_DNS_DOMAIN_NAME_1,
        QUERY_INVALID_DNS_DOMAIN_NAME_2,
    ] {
        let (_query, ok) = parse_raw_packet(testcase);
        assert!(!ok);
    }
}

/// The 12-byte header used by the long-name tests: ID 0x6f15, one question.
const LONG_NAME_HEADER: &[u8] = &[
    0x6f, 0x15, // ID
    0x00, 0x00, // FLAGS
    0x00, 0x01, // 1 question
    0x00, 0x00, // 0 answers
    0x00, 0x00, // 0 authority records
    0x00, 0x00, // 0 additional records
];

/// The header used by the too-long-name tests: ID 0x5f15, one question.
const TOO_LONG_NAME_HEADER: &[u8] = &[
    0x5f, 0x15, // ID
    0x00, 0x00, // FLAGS
    0x00, 0x01, // 1 question
    0x00, 0x00, // 0 answers
    0x00, 0x00, // 0 authority records
    0x00, 0x00, // 0 additional records
];

/// TYPE=A and CLASS=IN.
const TYPE_A_CLASS_IN: &[u8] = &[0x00, 0x01, 0x00, 0x01];

#[test]
fn parses_long_name() {
    let mut data: Vec<u8> = LONG_NAME_HEADER.to_vec();
    let mut long_name: Vec<u8> = Vec::new();
    // 255 - 10 = 245, so i runs over 0, 10, ..., 240.
    for _ in (0..=245u32).step_by(10) {
        long_name.extend_from_slice(b"\x09loongname");
    }
    let remaining = u8::try_from(255 - long_name.len() - 1).unwrap_or(0);
    long_name.push(remaining);
    long_name.extend(std::iter::repeat_n(b'a', usize::from(remaining)));
    assert!(long_name.len() <= 255);
    long_name.push(0);
    data.extend_from_slice(&long_name);
    data.extend_from_slice(TYPE_A_CLASS_IN);

    let (_query, ok) = parse_raw_packet(&data);
    assert!(ok);
}

// Tests against incorrect name length validation, which is anti-pattern #3 from
// the "NAME:WRECK" report:
// https://www.forescout.com/company/resources/namewreck-breaking-and-fixing-dns-implementations/
#[test]
fn fails_too_long_name() {
    let mut data: Vec<u8> = TOO_LONG_NAME_HEADER.to_vec();
    let mut long_name: Vec<u8> = Vec::new();
    for _ in (0..=255u32).step_by(10) {
        long_name.extend_from_slice(b"\x09loongname");
    }
    assert!(long_name.len() > 255);
    long_name.push(0);
    data.extend_from_slice(&long_name);
    data.extend_from_slice(TYPE_A_CLASS_IN);

    let (_query, ok) = parse_raw_packet(&data);
    assert!(!ok);
}

// Tests against incorrect name length validation, which is anti-pattern #3 from
// the "NAME:WRECK" report:
// https://www.forescout.com/company/resources/namewreck-breaking-and-fixing-dns-implementations/
#[test]
fn fails_too_long_single_label_name() {
    let mut data: Vec<u8> = TOO_LONG_NAME_HEADER.to_vec();
    let mut long_name: Vec<u8> = vec![255];
    long_name.extend(std::iter::repeat_n(b'a', 255));
    assert!(long_name.len() > 255);
    long_name.push(0);
    data.extend_from_slice(&long_name);
    data.extend_from_slice(TYPE_A_CLASS_IN);

    let (_query, ok) = parse_raw_packet(&data);
    assert!(!ok);
}

// Test that a query cannot be parsed with a name extending past the end of the
// data.
// Tests against incorrect name length validation, which is anti-pattern #3 from
// the "NAME:WRECK" report:
// https://www.forescout.com/company/resources/namewreck-breaking-and-fixing-dns-implementations/
#[test]
fn fails_nonended_name() {
    let data: &[u8] = &[
        0x5f, 0x15, // ID
        0x00, 0x00, // FLAGS
        0x00, 0x01, // 1 question
        0x00, 0x00, // 0 answers
        0x00, 0x00, // 0 authority records
        0x00, 0x00, // 0 additional records
        // Nonended name.
        0x03, b'w', b'w', b'w', 0x06, b'g', b'o', b'o', b'g', b'l', b'e', 0x06, b't', b'e', b's',
        b't',
    ];
    let (_query, ok) = parse_raw_packet(data);
    assert!(!ok);
}

// Test that a query cannot be parsed with a name without final null
// termination. Parsing should assume the name has not ended and find the first
// byte of the TYPE field instead, making the actual type unparsable.
// Tests against incorrect name null termination, which is anti-pattern #4 from
// the "NAME:WRECK" report:
// https://www.forescout.com/company/resources/namewreck-breaking-and-fixing-dns-implementations/
#[test]
fn fails_name_without_terminator() {
    let data: &[u8] = &[
        0x5f, 0x15, // ID
        0x00, 0x00, // FLAGS
        0x00, 0x01, // 1 question
        0x00, 0x00, // 0 answers
        0x00, 0x00, // 0 authority records
        0x00, 0x00, // 0 additional records
        // Name without termination.
        0x03, b'w', b'w', b'w', 0x06, b'g', b'o', b'o', b'g', b'l', b'e', 0x04, b't', b'e', b's',
        b't', // TYPE=A
        0x00, 0x01, // CLASS=IN
        0x00, 0x01,
    ];
    let (_query, ok) = parse_raw_packet(data);
    assert!(!ok);
}

#[test]
fn fails_query_with_no_questions() {
    let data: &[u8] = &[
        0x5f, 0x15, // ID
        0x00, 0x00, // FLAGS
        0x00, 0x00, // 0 questions
        0x00, 0x00, // 0 answers
        0x00, 0x00, // 0 authority records
        0x00, 0x00, // 0 additional records
    ];
    let (_query, ok) = parse_raw_packet(data);
    assert!(!ok);
}

#[test]
fn fails_query_with_multiple_questions() {
    let data: &[u8] = &[
        0x5f, 0x15, // ID
        0x00, 0x00, // FLAGS
        0x00, 0x02, // 2 questions
        0x00, 0x00, // 0 answers
        0x00, 0x00, // 0 authority records
        0x00, 0x00, // 0 additional records
        // www.google.test
        0x03, b'w', b'w', b'w', 0x06, b'g', b'o', b'o', b'g', b'l', b'e', 0x04, b't', b'e', b's',
        b't', 0x00, 0x00, 0x01, // TYPE=A
        0x00, 0x01, // CLASS=IN
        // www.google.test
        0x03, b'w', b'w', b'w', 0x06, b'g', b'o', b'o', b'g', b'l', b'e', 0x04, b't', b'e', b's',
        b't', 0x00, 0x00, 0x1c, // TYPE=AAAA
        0x00, 0x01, // CLASS=IN
    ];
    let (_query, ok) = parse_raw_packet(data);
    assert!(!ok);
}

// Test that if more questions are at the end of the buffer than the number of
// questions claimed in the query header, the extra questions are safely
// ignored.
#[test]
fn ignores_extra_question() {
    let data: &[u8] = &[
        0x5f, 0x15, // ID
        0x00, 0x00, // FLAGS
        0x00, 0x01, // 1 question
        0x00, 0x00, // 0 answers
        0x00, 0x00, // 0 authority records
        0x00, 0x00, // 0 additional records
        // www.google.test
        0x03, b'w', b'w', b'w', 0x06, b'g', b'o', b'o', b'g', b'l', b'e', 0x04, b't', b'e', b's',
        b't', 0x00, 0x00, 0x01, // TYPE=A
        0x00, 0x01, // CLASS=IN
        // www.google.test
        0x03, b'w', b'w', b'w', 0x06, b'g', b'o', b'o', b'g', b'l', b'e', 0x04, b't', b'e', b's',
        b't', 0x00, 0x00, 0x1c, // TYPE=AAAA
        0x00, 0x01, // CLASS=IN
    ];
    let (query, ok) = parse_raw_packet(data);
    assert!(ok);
    let expected_qname: &[u8] = b"\x03www\x06google\x04test\x00";
    assert_eq!(Some(expected_qname), query.qname());
    assert_eq!(Some(TYPE_A), query.qtype());
}

// Test that the query fails to parse if it does not contain the number of
// questions claimed in the query header.
// Tests against incorrect record count field validation, which is anti-pattern
// #5 from the "NAME:WRECK" report:
// https://www.forescout.com/company/resources/namewreck-breaking-and-fixing-dns-implementations/
#[test]
fn fails_query_with_missing_question() {
    let data: &[u8] = &[
        0x5f, 0x15, // ID
        0x00, 0x00, // FLAGS
        0x00, 0x01, // 1 question
        0x00, 0x00, // 0 answers
        0x00, 0x00, // 0 authority records
        0x00, 0x00, // 0 additional records
    ];
    let (_query, ok) = parse_raw_packet(data);
    assert!(!ok);
}

// Test that DnsQuery parsing disallows name compression pointers (which should
// never be useful when only single-question queries are parsed).
// Indirectly tests against incorrect name compression pointer validation, which
// is anti-pattern #6 from the "NAME:WRECK" report:
// https://www.forescout.com/company/resources/namewreck-breaking-and-fixing-dns-implementations/
#[test]
fn fails_query_with_name_pointer() {
    let data: &[u8] = &[
        0x5f, 0x15, // ID
        0x00, 0x00, // FLAGS
        0x00, 0x01, // 1 question
        0x00, 0x00, // 0 answers
        0x00, 0x00, // 0 authority records
        0x00, 0x00, // 0 additional records
        // Name with pointer to byte 29
        0x03, b'w', b'w', b'w', 0x06, b'g', b'o', b'o', b'g', b'l', b'e', 0xc0, 0x1d, 0x00,
        0x01, // TYPE=A
        0x00, 0x01, // CLASS=IN
        0x04, b't', b'e', b's', b't', 0x00, // Byte 29 (name pointer destination): test.
    ];
    let (_query, ok) = parse_raw_packet(data);
    assert!(!ok);
}

#[test]
fn extended_dns_error_request() {
    let features = features_with_structured_errors();
    let query_data: &[u8] = &[
        // Header
        0xbe, 0xef, 0x01, 0x00, // Flags -- set RD (recursion desired) bit.
        // Set QDCOUNT (question count) and ARCOUNT (additional count) to 1.
        0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, // Question
        0x03, b'w', b'w', b'w', // QNAME: www.example.com in DNS format.
        0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'c', b'o', b'm', 0x00, 0x00,
        0x01, // QTYPE: A query.
        0x00, 0x01, // QCLASS: IN class.
        // Additional
        0x00, // QNAME: empty (root domain)
        0x00, 0x29, // TYPE: OPT
        0x10, 0x00, // CLASS: max UDP payload size
        0x00, 0x00, 0x00, 0x00, // TTL: rcode, version and flags
        0x00, 0x06, // RDATA length
        0x00, 0x0f, // OPT code for EDE
        0x00, 0x02, // OPT data size
        0x00, 0x00, // EDE Info Code "Other Error" (0)
    ];
    let q1 = DnsQuery::new(
        0xbeef,
        QNAME,
        TYPE_A,
        None,
        PaddingStrategy::None,
        &features,
    );
    assert_eq!(query_data, buffer_bytes(&q1));
}

// Upstream note (crbug.com/396483553): remove this test once DnsQuery
// no longer takes an `opt_rdata` parameter.
#[test]
fn no_duplicate_ede() {
    let features = features_with_structured_errors();
    let query_data: &[u8] = &[
        // Header
        0xbe, 0xef, 0x01, 0x00, // Flags -- set RD (recursion desired) bit.
        // Set QDCOUNT (question count) and ARCOUNT (additional count) to 1.
        0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, // Question
        0x03, b'w', b'w', b'w', // QNAME: www.example.com in DNS format.
        0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'c', b'o', b'm', 0x00, 0x00,
        0x01, // QTYPE: A query.
        0x00, 0x01, // QCLASS: IN class.
        // Additional
        0x00, // QNAME: empty (root domain)
        0x00, 0x29, // TYPE: OPT
        0x10, 0x00, // CLASS: max UDP payload size
        0x00, 0x00, 0x00, 0x00, // TTL: rcode, version and flags
        0x00, 0x06, // RDATA length (single EDE option)
        0x00, 0x0f, // OPT code for EDE
        0x00, 0x02, // OPT data size
        0x00, 0x00, // EDE Info Code "Other Error" (0)
    ];
    let mut opt_rdata = OptRecordRdata::default();
    opt_rdata.add_opt(Opt::Ede(EdeOpt::create_structured_errors_request()));
    let q1 = DnsQuery::new(
        0xbeef,
        QNAME,
        TYPE_A,
        Some(&opt_rdata),
        PaddingStrategy::None,
        &features,
    );
    assert_eq!(query_data, buffer_bytes(&q1));
}

#[test]
fn block_128_padding_ede() {
    let features = features_with_structured_errors();
    let query_data_prefix: &[u8] = &[
        // Header
        0xbe, 0xef, 0x01, 0x00, // Flags -- set RD (recursion desired) bit.
        // Set QDCOUNT (question count) and ARCOUNT (additional count) to 1.
        0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, // Question
        0x03, b'w', b'w', b'w', // QNAME: www.example.com in DNS format.
        0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'c', b'o', b'm', 0x00, 0x00,
        0x1c, // QTYPE: AAAA query.
        0x00, 0x01, // QCLASS: IN class.
        // Additional
        0x00, // QNAME: empty (root domain)
        0x00, 0x29, // TYPE: OPT
        0x10, 0x00, // CLASS: max UDP payload size
        0x00, 0x00, 0x00, 0x00, // TTL: rcode, version and flags
        0x00, 0x54, // RDATA length
        0x00, 0x0f, // OPT code for EDE
        0x00, 0x02, // OPT data size
        0x00, 0x00, // EDE Info Code "Other Error" (0)
        0x00, 0x0c, // OPT code for Padding
        0x00, 0x4a, // Padding length to pad up to 128 bytes
    ];
    let query = DnsQuery::new(
        0xbeef,
        QNAME,
        TYPE_AAAA,
        None,
        PaddingStrategy::BlockLength128,
        &features,
    );
    // Query is expected to be short and fit in a single 128-byte padded block.
    assert_eq!(128, query.io_buffer().size());
    assert_eq!(
        query_data_prefix,
        query.io_buffer().first(query_data_prefix.len())
    );

    // Ensure created query still parses as expected.
    let mut parsed_query = DnsQuery::from_buffer(query.io_buffer().clone());
    assert!(parsed_query.parse(query.io_buffer().span().len()));
    assert_eq!(Some(QNAME), parsed_query.qname());
    assert_eq!(Some(TYPE_AAAA), parsed_query.qtype());
}

#[test]
fn block_128_padding_no_ede() {
    let features = features_without_structured_errors();
    let query_data_prefix: &[u8] = &[
        // Header
        0xbe, 0xef, 0x01, 0x00, // Flags -- set RD (recursion desired) bit.
        // Set QDCOUNT (question count) and ARCOUNT (additional count) to 1.
        0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, // Question
        0x03, b'w', b'w', b'w', // QNAME: www.example.com in DNS format.
        0x07, b'e', b'x', b'a', b'm', b'p', b'l', b'e', 0x03, b'c', b'o', b'm', 0x00, 0x00,
        0x1c, // QTYPE: AAAA query.
        0x00, 0x01, // QCLASS: IN class.
        // Additional
        0x00, // QNAME: empty (root domain)
        0x00, 0x29, // TYPE: OPT
        0x10, 0x00, // CLASS: max UDP payload size
        0x00, 0x00, 0x00, 0x00, // TTL: rcode, version and flags
        0x00, 0x54, // RDATA length
        0x00, 0x0c, // OPT code for Padding
        0x00, 0x50, // Padding length to pad up to 128 bytes (no EDE present)
    ];
    let query = DnsQuery::new(
        0xbeef,
        QNAME,
        TYPE_AAAA,
        None,
        PaddingStrategy::BlockLength128,
        &features,
    );
    assert_eq!(128, query.io_buffer().size());
    assert_eq!(
        query_data_prefix,
        query.io_buffer().first(query_data_prefix.len())
    );

    // Ensure created query still parses as expected.
    let mut parsed_query = DnsQuery::from_buffer(query.io_buffer().clone());
    assert!(parsed_query.parse(query.io_buffer().span().len()));
    assert_eq!(Some(QNAME), parsed_query.qname());
    assert_eq!(Some(TYPE_AAAA), parsed_query.qtype());
}
