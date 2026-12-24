// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Parsed DNS records, ported from `net/dns/record_parsed.{h,cc}`.
//!
//! A `RecordParsed` is a DNS resource record where the rdata has been parsed
//! into a data structure.

use chromium_base::feature::FeatureList;
use chromium_base::time::Time;

use crate::dns_protocol::{
    MDNS_CLASS_MASK, TYPE_A, TYPE_AAAA, TYPE_CNAME, TYPE_HTTPS, TYPE_NSEC, TYPE_OPT, TYPE_PTR,
    TYPE_SRV, TYPE_TXT,
};
use crate::opt_record_rdata::OptRecordRdata;
use crate::record_rdata::{KnownRecordRdata, RecordRdata};

/// A DNS resource record before its rdata is parsed. This is the C++
/// `DnsResourceRecord`, which is in `dns_response.h`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DnsResourceRecord {
    /// The name, in dotted form.
    pub name: String,
    pub record_type: u16,
    pub klass: u16,
    pub ttl: u32,
    /// The raw rdata bytes.
    pub rdata: Vec<u8>,
}

/// Reads records from a DNS message. This is the part of C++
/// `DnsRecordParser` that `RecordParsed` uses. The message format is not part
/// of this crate.
pub trait DnsRecordParser {
    /// Reads the next resource record. Returns `None` if it cannot be read.
    fn read_record(&mut self) -> Option<DnsResourceRecord>;
}

/// Parses the rdata of the record types that are not in this crate (A, AAAA,
/// CNAME, PTR, SRV, TXT, NSEC and HTTPS). The caller supplies it.
pub trait RdataFactory {
    /// Parses `rdata` for `record_type`. Only called for the record types listed
    /// in [`RECOGNIZED_TYPES`] other than OPT. Returns `None` if the rdata is
    /// malformed.
    fn create(
        &self,
        record_type: u16,
        rdata: &[u8],
        parser: &dyn DnsRecordParser,
    ) -> Option<Box<dyn RecordRdata>>;
}

/// The record types that have a parsed rdata type. A record of one of these
/// types with malformed rdata is dropped. Other types keep their rdata unparsed
/// (`None`). OPT is parsed by this crate.
pub const RECOGNIZED_TYPES: [u16; 8] = [
    TYPE_A, TYPE_AAAA, TYPE_CNAME, TYPE_PTR, TYPE_SRV, TYPE_TXT, TYPE_NSEC, TYPE_HTTPS,
];

/// A parsed record. C++ `RecordParsed`. It is immutable once created.
pub struct RecordParsed {
    /// In dotted form.
    name: String,
    record_type: u16,
    klass: u16,
    ttl: u32,
    rdata: Option<Box<dyn RecordRdata>>,
    time_created: Time,
}

impl RecordParsed {
    fn new(
        name: String,
        record_type: u16,
        klass: u16,
        ttl: u32,
        rdata: Option<Box<dyn RecordRdata>>,
        time_created: Time,
    ) -> Self {
        Self {
            name,
            record_type,
            klass,
            ttl,
            rdata,
            time_created,
        }
    }

    /// Reads one record from `parser` and parses its rdata. Returns `None` if the
    /// record cannot be read, or if its rdata is malformed for a recognized type.
    /// `features` controls the OPT parsing (see `OptRecordRdata::create`).
    pub fn create_from(
        parser: &mut dyn DnsRecordParser,
        factory: &dyn RdataFactory,
        features: &FeatureList,
        time_created: Time,
    ) -> Option<RecordParsed> {
        let record = parser.read_record()?;

        let mut unrecognized_type = false;
        let rdata: Option<Box<dyn RecordRdata>> = if record.record_type == TYPE_OPT {
            OptRecordRdata::create(&record.rdata, features)
                .map(|rdata| Box::new(rdata) as Box<dyn RecordRdata>)
        } else if RECOGNIZED_TYPES.contains(&record.record_type) {
            factory.create(record.record_type, &record.rdata, &*parser)
        } else {
            // The C++ code logs this at DVLOG(1). An unknown type is not an error.
            unrecognized_type = true;
            None
        };

        // A recognized type with malformed rdata makes the whole record malformed.
        if rdata.is_none() && !unrecognized_type {
            return None;
        }

        Some(RecordParsed::new(
            record.name,
            record.record_type,
            record.klass,
            record.ttl,
            rdata,
            time_created,
        ))
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn record_type(&self) -> u16 {
        self.record_type
    }

    pub fn klass(&self) -> u16 {
        self.klass
    }

    pub fn ttl(&self) -> u32 {
        self.ttl
    }

    pub fn time_created(&self) -> Time {
        self.time_created
    }

    /// Returns the rdata as `T`, or `None` if the type is not `T::TYPE`. C++
    /// `rdata<T>()`. The C++ code `DCHECK`s that the rdata is present for a
    /// known type. This returns `None` in that case instead.
    pub fn rdata<T: KnownRecordRdata>(&self) -> Option<&T> {
        if T::TYPE != self.record_type {
            return None;
        }
        self.rdata
            .as_deref()
            .and_then(|rdata| rdata.as_any().downcast_ref::<T>())
    }

    /// Returns the rdata without a known type. C++ `rdata_for_testing()`.
    pub fn rdata_for_testing(&self) -> Option<&dyn RecordRdata> {
        self.rdata.as_deref()
    }

    /// Checks if two records have the same data. Ignores `time_created` and
    /// `ttl`. If `is_mdns` is true, ignores the top bit of the class (the cache
    /// flush bit).
    pub fn is_equal(&self, other: &RecordParsed, is_mdns: bool) -> bool {
        let mut klass = self.klass;
        let mut other_klass = other.klass;
        if is_mdns {
            klass &= MDNS_CLASS_MASK;
            other_klass &= MDNS_CLASS_MASK;
        }

        // Both records must have rdata, or neither must. Only then are the rdata
        // compared, as in the C++ `!!rdata_ == !!other->rdata_` check.
        let rdata_equal = match (&self.rdata, &other.rdata) {
            (Some(rdata), Some(other_rdata)) => rdata.is_equal(&**other_rdata),
            (None, None) => true,
            _ => false,
        };

        self.name == other.name
            && klass == other_klass
            && self.record_type == other.record_type
            && rdata_equal
    }
}

#[cfg(test)]
mod tests {
    use std::any::Any;

    use super::*;
    use crate::dns_protocol::{TYPE_CNAME, TYPE_PTR};
    use crate::opt_record_rdata::OptRecordRdata;

    /// The C++ `kT1ResponseDatagram` from `net/dns/dns_test_util.h`. The answer
    /// is a CNAME for ghs.l.google.com, then an A record.
    const T1_RESPONSE_DATAGRAM: [u8; 87] = [
        0x00, 0x01, 0x81, 0x80, 0x00, 0x01, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x0a, 0x63, 0x6f,
        0x64, 0x65, 0x72, 0x65, 0x76, 0x69, 0x65, 0x77, 0x08, 0x63, 0x68, 0x72, 0x6f, 0x6d, 0x69,
        0x75, 0x6d, 0x03, 0x6f, 0x72, 0x67, 0x00, 0x00, 0x01, 0x00, 0x01, 0xc0, 0x0c, 0x00, 0x05,
        0x00, 0x01, 0x00, 0x01, 0x41, 0x75, 0x00, 0x12, 0x03, 0x67, 0x68, 0x73, 0x01, 0x6c, 0x06,
        0x67, 0x6f, 0x6f, 0x67, 0x6c, 0x65, 0x03, 0x63, 0x6f, 0x6d, 0x00, 0xc0, 0x35, 0x00, 0x01,
        0x00, 0x01, 0x00, 0x00, 0x01, 0x0b, 0x00, 0x04, 0x40, 0xe9, 0xa9, 0x79,
    ];
    /// The C++ `kT1RecordCount`: one CNAME and one A record.
    const T1_RECORD_COUNT: u32 = 2;
    /// The C++ `kT1CanonName`.
    const T1_CANON_NAME: &str = "ghs.l.google.com";
    /// The C++ `sizeof(dns_protocol::Header)`.
    const HEADER_SIZE: usize = 12;

    /// The same response, with the first record's CLASS having the mDNS cache
    /// flush bit set.
    const T1_RESPONSE_WITH_CACHE_FLUSH_BIT: [u8; 53] = [
        0x0a, b'c', b'o', b'd', b'e', b'r', b'e', b'v', b'i', b'e', b'w', 0x08, b'c', b'h', b'r',
        b'o', b'm', b'i', b'u', b'm', 0x03, b'o', b'r', b'g', 0x00, 0x00,
        0x05, // TYPE is CNAME.
        0x80, 0x01, // CLASS is IN with the cache flush bit set.
        0x00, 0x01, 0x24, 0x74, // TTL.
        0x00, 0x12, // RDLENGTH is 18 bytes.
        // ghs.l.google.com in DNS format.
        0x03, b'g', b'h', b's', 0x01, b'l', 0x06, b'g', b'o', b'o', b'g', b'l', b'e', 0x03, b'c',
        b'o', b'm', 0x00,
    ];

    /// A message reader for these tests. It reads names with compression, as
    /// the real `DnsRecordParser` does. The real parser is not in this crate.
    struct FakeParser<'a> {
        message: &'a [u8],
        pos: usize,
        records_left: u32,
    }

    impl<'a> FakeParser<'a> {
        fn new(message: &'a [u8], offset: usize, records: u32) -> Self {
            Self {
                message,
                pos: offset,
                records_left: records,
            }
        }

        /// Skips the question, as `ReadQuestion` does.
        fn read_question(&mut self) {
            read_name(self.message, &mut self.pos).expect("question name");
            self.pos += 4;
        }
    }

    impl DnsRecordParser for FakeParser<'_> {
        fn read_record(&mut self) -> Option<DnsResourceRecord> {
            if self.records_left == 0 {
                return None;
            }
            self.records_left -= 1;

            let name = read_name(self.message, &mut self.pos)?;
            let rest = self.message.get(self.pos..)?;
            let record_type = u16::from_be_bytes([*rest.first()?, *rest.get(1)?]);
            let klass = u16::from_be_bytes([*rest.get(2)?, *rest.get(3)?]);
            let ttl =
                u32::from_be_bytes([*rest.get(4)?, *rest.get(5)?, *rest.get(6)?, *rest.get(7)?]);
            let rdlength = usize::from(u16::from_be_bytes([*rest.get(8)?, *rest.get(9)?]));
            let rdata = rest.get(10..10 + rdlength)?.to_vec();
            self.pos += 10 + rdlength;
            Some(DnsResourceRecord {
                name,
                record_type,
                klass,
                ttl,
                rdata,
            })
        }
    }

    /// Reads a name at `*pos`, following compression pointers. Moves `*pos` past
    /// the name as it is in the message, not past any pointer target.
    fn read_name(message: &[u8], pos: &mut usize) -> Option<String> {
        let mut labels = Vec::new();
        let mut cur = *pos;
        let mut jumped = false;
        let mut hops = 0;
        loop {
            let len = *message.get(cur)?;
            if len == 0 {
                if !jumped {
                    *pos = cur + 1;
                }
                break;
            }
            if len & 0xC0 == 0xC0 {
                let low = *message.get(cur + 1)?;
                if !jumped {
                    *pos = cur + 2;
                    jumped = true;
                }
                hops += 1;
                if hops > 32 {
                    return None;
                }
                cur = usize::from(len & 0x3F) << 8 | usize::from(low);
                continue;
            }
            let label = message.get(cur + 1..cur + 1 + usize::from(len))?;
            labels.push(String::from_utf8_lossy(label).into_owned());
            cur += 1 + usize::from(len);
        }
        Some(labels.join("."))
    }

    /// Decodes an uncompressed name from rdata. Returns `None` if it is cut off.
    fn decode_name(rdata: &[u8]) -> Option<String> {
        let mut pos = 0;
        let name = read_name(rdata, &mut pos)?;
        (pos == rdata.len()).then_some(name)
    }

    #[derive(Debug)]
    struct Cname(String);

    impl KnownRecordRdata for Cname {
        const TYPE: u16 = TYPE_CNAME;
    }

    impl RecordRdata for Cname {
        fn is_equal(&self, other: &dyn RecordRdata) -> bool {
            other
                .as_any()
                .downcast_ref::<Cname>()
                .is_some_and(|other| other.0 == self.0)
        }
        fn rtype(&self) -> u16 {
            TYPE_CNAME
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    #[derive(Debug)]
    struct Ptr(String);

    impl RecordRdata for Ptr {
        fn is_equal(&self, other: &dyn RecordRdata) -> bool {
            other
                .as_any()
                .downcast_ref::<Ptr>()
                .is_some_and(|other| other.0 == self.0)
        }
        fn rtype(&self) -> u16 {
            TYPE_PTR
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    #[derive(Debug)]
    struct FakeA(Vec<u8>);

    impl RecordRdata for FakeA {
        fn is_equal(&self, other: &dyn RecordRdata) -> bool {
            other
                .as_any()
                .downcast_ref::<FakeA>()
                .is_some_and(|other| other.0 == self.0)
        }
        fn rtype(&self) -> u16 {
            TYPE_A
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    /// Parses CNAME, PTR and A rdata. Any other recognized type is not used by
    /// these tests.
    struct TestFactory;

    impl RdataFactory for TestFactory {
        fn create(
            &self,
            record_type: u16,
            rdata: &[u8],
            _parser: &dyn DnsRecordParser,
        ) -> Option<Box<dyn RecordRdata>> {
            match record_type {
                TYPE_CNAME => decode_name(rdata).map(|name| Box::new(Cname(name)) as _),
                TYPE_PTR => decode_name(rdata).map(|name| Box::new(Ptr(name)) as _),
                TYPE_A => Some(Box::new(FakeA(rdata.to_vec()))),
                _ => None,
            }
        }
    }

    fn create(parser: &mut FakeParser<'_>) -> Option<RecordParsed> {
        RecordParsed::create_from(
            parser,
            &TestFactory,
            &FeatureList::default(),
            Time::default(),
        )
    }

    #[test]
    fn parse_single_record() {
        let mut parser = FakeParser::new(&T1_RESPONSE_DATAGRAM, HEADER_SIZE, T1_RECORD_COUNT);
        parser.read_question();
        let record = create(&mut parser).expect("parses");

        assert_eq!("codereview.chromium.org", record.name());
        assert_eq!(TYPE_CNAME, record.record_type());
        assert_eq!(1, record.klass());
        let rdata = record.rdata::<Cname>().expect("CNAME rdata");
        assert_eq!(T1_CANON_NAME, rdata.0);
        // A different known type gives nothing. The C++ test checks SRV here.
        assert!(record.rdata::<OptRecordRdata>().is_none());
        assert!(record.is_equal(&record, true));
    }

    #[test]
    fn cache_flush_bit_compare() {
        let mut parser1 = FakeParser::new(&T1_RESPONSE_DATAGRAM, HEADER_SIZE, T1_RECORD_COUNT);
        parser1.read_question();
        let record1 = create(&mut parser1).expect("parses");

        let mut parser2 = FakeParser::new(&T1_RESPONSE_WITH_CACHE_FLUSH_BIT, 0, T1_RECORD_COUNT);
        let record2 = create(&mut parser2).expect("parses");

        assert!(!record1.is_equal(&record2, false));
        assert!(record1.is_equal(&record2, true));
        assert!(!record2.is_equal(&record1, false));
        assert!(record2.is_equal(&record1, true));
    }

    #[test]
    fn parse_unknown_rdata() {
        let mut message = Vec::new();
        message.extend_from_slice(b"\x03foo\x04test\x00"); // NAME="foo.test"
        message.extend_from_slice(&[0x00, 0x03]); // TYPE=MD, unrecognized.
        message.extend_from_slice(&[0x00, 0x01]); // CLASS=IN
        message.extend_from_slice(&[0x00, 0x00, 0x00, 0x1E]); // TTL=30 seconds
        message.extend_from_slice(&[0x00, 0x0C]); // RDLENGTH=12 bytes
        message.extend_from_slice(b"garbage data"); // RDATA

        let mut parser = FakeParser::new(&message, 0, 1);
        let record = create(&mut parser).expect("parses");

        assert_eq!(record.name(), "foo.test");
        assert_eq!(record.record_type(), 3);
        assert_eq!(record.klass(), 1);
        assert_eq!(record.ttl(), 30);
        assert!(record.rdata::<Cname>().is_none());
        assert!(record.rdata_for_testing().is_none());
    }

    #[test]
    fn equality_handles_unknown_rdata() {
        let mut message = Vec::new();
        message.extend_from_slice(b"\x03foo\x04test\x00"); // NAME="foo.test"
        message.extend_from_slice(&[0x00, 0x03]); // TYPE=MD, unrecognized.
        message.extend_from_slice(&[0x00, 0x01]); // CLASS=IN
        message.extend_from_slice(&[0x00, 0x00, 0x00, 0x1E]); // TTL=30 seconds
        message.extend_from_slice(&[0x00, 0x0C]); // RDLENGTH=12 bytes
        message.extend_from_slice(b"garbage data"); // RDATA
        message.extend_from_slice(b"\x03foo\x04test\x00"); // NAME="foo.test"
        message.extend_from_slice(&[0x00, 0x01]); // TYPE=A
        message.extend_from_slice(&[0x00, 0x01]); // CLASS=IN
        message.extend_from_slice(&[0x00, 0x00, 0x00, 0x1E]); // TTL=30 seconds
        message.extend_from_slice(&[0x00, 0x04]); // RDLENGTH=4 bytes
        message.extend_from_slice(&[0x08, 0x08, 0x08, 0x08]); // RDATA=8.8.8.8

        let mut parser = FakeParser::new(&message, 0, 2);
        let unknown_record = create(&mut parser).expect("parses");
        assert!(unknown_record.rdata_for_testing().is_none());
        let known_record = create(&mut parser).expect("parses");
        assert!(known_record.rdata_for_testing().is_some());

        assert!(unknown_record.is_equal(&unknown_record, false));
        assert!(unknown_record.is_equal(&unknown_record, true));
        assert!(known_record.is_equal(&known_record, false));
        assert!(known_record.is_equal(&known_record, true));
        assert!(!unknown_record.is_equal(&known_record, false));
        assert!(!unknown_record.is_equal(&known_record, true));
        assert!(!known_record.is_equal(&unknown_record, false));
        assert!(!known_record.is_equal(&unknown_record, true));
    }

    #[test]
    fn reject_malformed_rdata() {
        let mut message = Vec::new();
        message.extend_from_slice(b"\x03foo\x04test\x00"); // NAME="foo.test"
        message.extend_from_slice(&[0x00, 0x0C]); // TYPE=PTR
        message.extend_from_slice(&[0x00, 0x01]); // CLASS=IN
        message.extend_from_slice(&[0x00, 0x00, 0x00, 0x1F]); // TTL=31 seconds
        message.extend_from_slice(&[0x00, 0x01]); // RDLENGTH=1 byte
        message.extend_from_slice(&[0x01]); // RDATA=truncated name

        let mut parser = FakeParser::new(&message, 0, 1);
        assert!(create(&mut parser).is_none());
    }
}
