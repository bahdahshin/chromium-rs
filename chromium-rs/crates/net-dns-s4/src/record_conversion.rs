// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Connects the DNS message reader and the record rdata of `net-dns-s3` with
//! the `RecordParsed` of `net-dns-14`, for the mDNS client.
//!
//! `RecordParsed::create_from` of `net-dns-14` reads records through its own
//! `DnsRecordParser` trait, which only returns a copy of the rdata. Names in
//! rdata (PTR, SRV, CNAME) are compressed, and their pointers are offsets into
//! the packet. So this module keeps the packet, and gives the rdata parsers of
//! `net-dns-s3` the slice of the packet that holds each record's rdata.
//!
//! In C++ `RecordParsed::CreateFrom` takes the rdata from `DnsRecordParser`
//! directly, which keeps a pointer into the packet. The same record gets the
//! same parsed data here.

use std::any::Any;
use std::cell::Cell;

use net_disk_cache_s5::https_record_rdata as https;
use net_dns_14::dns_protocol::{
    TYPE_A, TYPE_AAAA, TYPE_CNAME, TYPE_HTTPS, TYPE_NSEC, TYPE_PTR, TYPE_SRV, TYPE_TXT,
};
use net_dns_14::record_parsed::{
    DnsRecordParser as RecordParsedParser, DnsResourceRecord as RecordParsedRecord, RdataFactory,
};
use net_dns_14::record_rdata::{KnownRecordRdata, RecordRdata};
use net_dns_s3::dns_response::{DnsRecordParser, DnsResourceRecord};
use net_dns_s3::record_rdata as ns_rdata;

/// Records the place of the rdata of the record that was read last, so that
/// the rdata parsers can read names in it. The rdata is a part of `packet`.
pub struct PacketContext<'a> {
    packet: &'a [u8],
    /// The offset and length in `packet` of the rdata of the last record read.
    last_rdata: Cell<Option<(usize, usize)>>,
}

impl<'a> PacketContext<'a> {
    /// Creates the context for `packet`.
    pub fn new(packet: &'a [u8]) -> Self {
        Self {
            packet,
            last_rdata: Cell::new(None),
        }
    }

    /// The rdata of the last record read, as a part of the packet.
    fn last_rdata(&self, rdata: &[u8]) -> Option<&'a [u8]> {
        let (offset, length) = self.last_rdata.get()?;
        let end = offset.checked_add(length)?;
        let data = self.packet.get(offset..end)?;
        if data != rdata {
            return None;
        }
        Some(data)
    }
}

/// Reads the records of a packet, as `DnsRecordParser` of `net-dns-14` needs.
pub struct PacketRecordReader<'a, 'c> {
    parser: DnsRecordParser<'a>,
    context: &'c PacketContext<'a>,
}

impl<'a, 'c> PacketRecordReader<'a, 'c> {
    /// Reads from `parser`, which must read the packet of `context`.
    pub fn new(parser: DnsRecordParser<'a>, context: &'c PacketContext<'a>) -> Self {
        Self { parser, context }
    }

    /// The offset of the next record in the packet. C++ `GetOffset()`.
    pub fn offset(&self) -> usize {
        self.parser.offset()
    }
}

impl RecordParsedParser for PacketRecordReader<'_, '_> {
    /// Reads the next record. A record whose name is not UTF-8 is read, so the
    /// reader moves past it, but `None` is returned. `RecordParsed` keeps names
    /// as `String`.
    fn read_record(&mut self) -> Option<RecordParsedRecord> {
        let mut record = DnsResourceRecord::default();
        if !self.parser.read_record(&mut record) {
            return None;
        }
        let rdata = record.rdata();
        let offset_and_length = (rdata.as_ptr() as usize)
            .checked_sub(self.context.packet.as_ptr() as usize)
            .map(|start| (start, rdata.len()));
        self.context.last_rdata.set(offset_and_length);
        let rdata = rdata.to_vec();
        let name = String::from_utf8(record.name).ok()?;
        Some(RecordParsedRecord {
            name,
            record_type: record.r#type,
            klass: record.klass,
            ttl: record.ttl,
            rdata,
        })
    }
}

/// Parses the rdata of a record. It reads the packet through `names`, so that
/// compressed names in the rdata are found.
pub struct PacketRdataFactory<'a, 'c> {
    context: &'c PacketContext<'a>,
    names: DnsRecordParser<'a>,
}

impl<'a, 'c> PacketRdataFactory<'a, 'c> {
    /// Creates the factory for the packet of `context`.
    pub fn new(context: &'c PacketContext<'a>) -> Self {
        Self {
            context,
            names: DnsRecordParser::new(context.packet, 0, 0),
        }
    }
}

/// Generates a rdata type of this module, which wraps the rdata type of
/// `net-dns-s3`.
macro_rules! wrapped_rdata {
    ($name:ident, $inner:ty, $record_type:expr) => {
        /// The rdata of the record type, parsed. See [`RdataFactory`].
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub struct $name {
            inner: $inner,
        }

        impl $name {
            /// The parsed data.
            pub fn inner(&self) -> &$inner {
                &self.inner
            }
        }

        impl RecordRdata for $name {
            fn is_equal(&self, other: &dyn RecordRdata) -> bool {
                other
                    .as_any()
                    .downcast_ref::<Self>()
                    .is_some_and(|other| self.inner == other.inner)
            }

            fn rtype(&self) -> u16 {
                $record_type
            }

            fn as_any(&self) -> &dyn Any {
                self
            }
        }

        impl KnownRecordRdata for $name {
            const TYPE: u16 = $record_type;
        }
    };
}

wrapped_rdata!(ARecordRdata, ns_rdata::ARecordRdata, TYPE_A);
wrapped_rdata!(AaaaRecordRdata, ns_rdata::AAAARecordRdata, TYPE_AAAA);
wrapped_rdata!(CnameRecordRdata, ns_rdata::CnameRecordRdata, TYPE_CNAME);
wrapped_rdata!(SrvRecordRdata, ns_rdata::SrvRecordRdata, TYPE_SRV);
wrapped_rdata!(TxtRecordRdata, ns_rdata::TxtRecordRdata, TYPE_TXT);
wrapped_rdata!(NsecRecordRdata, ns_rdata::NsecRecordRdata, TYPE_NSEC);
wrapped_rdata!(HttpsRecordRdata, https::HttpsRecordRdata, TYPE_HTTPS);

impl NsecRecordRdata {
    /// `GetBit`: true if the bitmap of the NSEC record says that `rrtype`
    /// exists.
    pub fn get_bit(&self, rrtype: u16) -> bool {
        self.inner.get_bit(usize::from(rrtype))
    }
}

/// The rdata of a PTR record. The target name is kept as a string, because
/// the cache uses it as a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PtrRdata {
    ptrdomain: String,
}

impl PtrRdata {
    /// The target name, in dotted form.
    pub fn ptrdomain(&self) -> &str {
        &self.ptrdomain
    }
}

impl RecordRdata for PtrRdata {
    fn is_equal(&self, other: &dyn RecordRdata) -> bool {
        other
            .as_any()
            .downcast_ref::<Self>()
            .is_some_and(|other| self.ptrdomain == other.ptrdomain)
    }

    fn rtype(&self) -> u16 {
        TYPE_PTR
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl KnownRecordRdata for PtrRdata {
    const TYPE: u16 = TYPE_PTR;
}

impl RdataFactory for PacketRdataFactory<'_, '_> {
    /// Parses `rdata`, which is the rdata of the record that was read last.
    /// Returns `None` if the rdata is malformed, or if its name is not UTF-8.
    fn create(
        &self,
        record_type: u16,
        rdata: &[u8],
        _parser: &dyn RecordParsedParser,
    ) -> Option<Box<dyn RecordRdata>> {
        let data = self.context.last_rdata(rdata)?;
        let names = &self.names;
        match record_type {
            TYPE_A => ns_rdata::ARecordRdata::create(data, names)
                .map(|inner| Box::new(ARecordRdata { inner }) as Box<dyn RecordRdata>),
            TYPE_AAAA => ns_rdata::AAAARecordRdata::create(data, names)
                .map(|inner| Box::new(AaaaRecordRdata { inner }) as Box<dyn RecordRdata>),
            TYPE_CNAME => ns_rdata::CnameRecordRdata::create(data, names)
                .map(|inner| Box::new(CnameRecordRdata { inner }) as Box<dyn RecordRdata>),
            TYPE_PTR => {
                let inner = ns_rdata::PtrRecordRdata::create(data, names)?;
                let ptrdomain = String::from_utf8(inner.ptrdomain().to_vec()).ok()?;
                Some(Box::new(PtrRdata { ptrdomain }) as Box<dyn RecordRdata>)
            }
            TYPE_SRV => ns_rdata::SrvRecordRdata::create(data, names)
                .map(|inner| Box::new(SrvRecordRdata { inner }) as Box<dyn RecordRdata>),
            TYPE_TXT => ns_rdata::TxtRecordRdata::create(data, names)
                .map(|inner| Box::new(TxtRecordRdata { inner }) as Box<dyn RecordRdata>),
            TYPE_NSEC => ns_rdata::NsecRecordRdata::create(data, names)
                .map(|inner| Box::new(NsecRecordRdata { inner }) as Box<dyn RecordRdata>),
            TYPE_HTTPS => https::HttpsRecordRdata::parse(data)
                .map(|inner| Box::new(HttpsRecordRdata { inner }) as Box<dyn RecordRdata>),
            _ => None,
        }
    }
}
