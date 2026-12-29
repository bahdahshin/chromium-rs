// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use super::*;
use crate::dns_response::DnsRecordParser;

#[test]
fn parse_srv_record() {
    // These are just the rdata portions of the DNS records, rather than
    // complete records, but it works well enough for this test.
    let record: [u8; 35] = [
        0x00, 0x01, 0x00, 0x02, 0x00, 0x50, 0x03, b'w', b'w', b'w', 0x06, b'g', b'o', b'o', b'g',
        b'l', b'e', 0x03, b'c', b'o', b'm', 0x00, 0x01, 0x01, 0x01, 0x02, 0x01, 0x03, 0x04, b'w',
        b'w', b'w', b'2', 0xc0, 0x0a, // Pointer to "google.com".
    ];
    let parser = DnsRecordParser::new(&record, 0, 0);
    let (record1_span, record2_span) = record.split_at(22);
    let record1_obj = SrvRecordRdata::create(record1_span, &parser).expect("valid");
    assert_eq!(1, record1_obj.priority());
    assert_eq!(2, record1_obj.weight());
    assert_eq!(80, record1_obj.port());
    assert_eq!(b"www.google.com", record1_obj.target());

    let record2_obj = SrvRecordRdata::create(record2_span, &parser).expect("valid");
    assert_eq!(257, record2_obj.priority());
    assert_eq!(258, record2_obj.weight());
    assert_eq!(259, record2_obj.port());
    assert_eq!(b"www2.google.com", record2_obj.target());

    assert!(record1_obj.is_equal(&record1_obj));
    assert!(!record1_obj.is_equal(&record2_obj));
}

#[test]
fn parse_a_record() {
    let record = [0x7F, 0x00, 0x00, 0x01]; // 127.0.0.1
    let parser = DnsRecordParser::new(&record, 0, 0);
    let record_obj = ARecordRdata::create(&record, &parser).expect("valid");
    assert_eq!("127.0.0.1", record_obj.address().to_string());
    assert!(record_obj.is_equal(&record_obj));
}

#[test]
fn parse_aaaa_record() {
    let record: [u8; 16] = [
        0x12, 0x34, 0x56, 0x78, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x09, // 1234:5678::9
    ];
    let parser = DnsRecordParser::new(&record, 0, 0);
    let record_obj = AAAARecordRdata::create(&record, &parser).expect("valid");
    assert_eq!("1234:5678::9", record_obj.address().to_string());
    assert!(record_obj.is_equal(&record_obj));
}

#[test]
fn parse_cname_record() {
    let record: [u8; 16] = [
        0x03, b'w', b'w', b'w', 0x06, b'g', b'o', b'o', b'g', b'l', b'e', 0x03, b'c', b'o', b'm',
        0x00,
    ];
    let parser = DnsRecordParser::new(&record, 0, 0);
    let record_obj = CnameRecordRdata::create(&record, &parser).expect("valid");
    assert_eq!(b"www.google.com", record_obj.cname());
    assert!(record_obj.is_equal(&record_obj));
}

#[test]
fn parse_ptr_record() {
    let record: [u8; 16] = [
        0x03, b'w', b'w', b'w', 0x06, b'g', b'o', b'o', b'g', b'l', b'e', 0x03, b'c', b'o', b'm',
        0x00,
    ];
    let parser = DnsRecordParser::new(&record, 0, 0);
    let record_obj = PtrRecordRdata::create(&record, &parser).expect("valid");
    assert_eq!(b"www.google.com", record_obj.ptrdomain());
    assert!(record_obj.is_equal(&record_obj));
}

#[test]
fn parse_txt_record() {
    let record: [u8; 15] = [
        0x03, b'w', b'w', b'w', 0x06, b'g', b'o', b'o', b'g', b'l', b'e', 0x03, b'c', b'o', b'm',
    ];
    let parser = DnsRecordParser::new(&record, 0, 0);
    let record_obj = TxtRecordRdata::create(&record, &parser).expect("valid");
    let expected: Vec<Vec<u8>> = vec![b"www".to_vec(), b"google".to_vec(), b"com".to_vec()];
    assert_eq!(expected, record_obj.texts());
    assert!(record_obj.is_equal(&record_obj));
}

#[test]
fn empty_txt_record_is_invalid() {
    // Create a record parser for an empty packet. Good enough for this test
    // since the TXT record parser does not use `parser`.
    let parser = DnsRecordParser::new(&[], 0, 0);
    assert!(TxtRecordRdata::create(&[], &parser).is_none());
}

#[test]
fn parse_nsec_record() {
    // These are just the rdata portions of the DNS records, rather than
    // complete records, but it works well enough for this test.
    let record: [u8; 20] = [
        0x03, b'w', b'w', b'w', 0x06, b'g', b'o', b'o', b'g', b'l', b'e', 0x03, b'c', b'o', b'm',
        0x00, 0x00, 0x02, 0x40, 0x01,
    ];
    let parser = DnsRecordParser::new(&record, 0, 0);
    let record_obj = NsecRecordRdata::create(&record, &parser).expect("valid");
    assert_eq!(16, record_obj.bitmap_length());
    assert!(!record_obj.get_bit(0));
    assert!(record_obj.get_bit(1));
    for i in 2..15 {
        assert!(!record_obj.get_bit(i));
    }
    assert!(record_obj.get_bit(15));
    assert!(record_obj.is_equal(&record_obj));
}

#[test]
fn create_nsec_record_with_empty_bitmap_returns_none() {
    // The bitmap is 0 bytes long.
    let record: [u8; 18] = [
        0x03, b'w', b'w', b'w', 0x06, b'g', b'o', b'o', b'g', b'l', b'e', 0x03, b'c', b'o', b'm',
        0x00, 0x00, 0x00,
    ];
    let parser = DnsRecordParser::new(&record, 0, 0);
    assert!(NsecRecordRdata::create(&record, &parser).is_none());
}

#[test]
fn create_nsec_record_with_oversized_bitmap_returns_none() {
    // The bitmap is 33 bytes long. RFC 3845, section 2.1.2, allows 32 at most.
    let mut record = vec![
        0x03, b'w', b'w', b'w', 0x06, b'g', b'o', b'o', b'g', b'l', b'e', 0x03, b'c', b'o', b'm',
        0x00, 0x00, 0x21,
    ];
    record.extend_from_slice(&[0u8; 33]);
    let parser = DnsRecordParser::new(&record, 0, 0);
    assert!(NsecRecordRdata::create(&record, &parser).is_none());
}

#[test]
fn has_valid_size_checks_known_types() {
    assert!(has_valid_size(&[0; 6], dns_protocol::TYPE_SRV));
    assert!(!has_valid_size(&[0; 5], dns_protocol::TYPE_SRV));
    assert!(has_valid_size(&[0; 4], dns_protocol::TYPE_A));
    assert!(!has_valid_size(&[0; 5], dns_protocol::TYPE_A));
    assert!(has_valid_size(&[0; 16], dns_protocol::TYPE_AAAA));
    assert!(!has_valid_size(&[0; 15], dns_protocol::TYPE_AAAA));
    assert!(has_valid_size(&[0; 3], dns_protocol::TYPE_HTTPS));
    assert!(!has_valid_size(&[0; 2], dns_protocol::TYPE_HTTPS));
    // Types whose size is not checked are valid at any size.
    assert!(has_valid_size(&[], dns_protocol::TYPE_CNAME));
    assert!(has_valid_size(&[], 0xffff));
}
