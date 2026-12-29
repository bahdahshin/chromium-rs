// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/mdns_cache.h` and `net/dns/mdns_cache.cc`.
//!
//! [`MDnsCache`] keeps the mDNS records that were read from the network. It
//! tracks their expiration times, never returns an expired record, and removes
//! expired records when [`MDnsCache::cleanup_records`] is called.
//!
//! The C++ cache owns its records through `unique_ptr`, and hands out raw
//! pointers. Here the records are `Rc<RecordParsed>`. A caller that keeps a
//! record keeps it valid after the cache has removed it, and identity is
//! checked with `Rc::as_ptr`.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta};
use net_dns_14::dns_protocol::TYPE_PTR;
use net_dns_14::record_parsed::RecordParsed;
use net_dns_s4::record_conversion::PtrRdata;

/// `kDefaultEntryLimit`: the cache is cleared above this many records.
const DEFAULT_ENTRY_LIMIT: usize = 100_000;

/// `kZeroTTLSeconds`: the effective TTL of a record with a nominal TTL of zero.
/// It allows time for hosts to send updated records, as in RFC 6762 Section
/// 10.1.
const ZERO_TTL_SECONDS: i64 = 1;

/// `MDnsCache::Key`: the key of the record map. It is a 3-tuple of the lowercase
/// name, type and optional value, ordered in that order. This allows a query
/// for all records of one name and type, and also a unique record of one name,
/// type and value.
///
/// The derived order compares the fields in declaration order, which is the
/// C++ `std::tie(name_lowercase_, type_, optional_)` order.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key {
    name_lowercase: String,
    type_: u32,
    optional: String,
}

impl Key {
    /// `Key(type, name, optional)`. The name is lowercased with ASCII rules.
    pub fn new(type_: u32, name: &str, optional: &str) -> Self {
        Self {
            name_lowercase: name.to_ascii_lowercase(),
            type_,
            optional: optional.to_owned(),
        }
    }

    /// `type()`.
    pub fn type_(&self) -> u32 {
        self.type_
    }

    /// `name_lowercase()`.
    pub fn name_lowercase(&self) -> &str {
        &self.name_lowercase
    }

    /// `optional()`.
    pub fn optional(&self) -> &str {
        &self.optional
    }

    /// `Key::CreateFor(record)`: the cache key of `record`.
    pub fn create_for(record: &RecordParsed) -> Self {
        Self::new(
            u32::from(record.record_type()),
            record.name(),
            &get_optional_field_for_record(record),
        )
    }
}

/// `MDnsCache::UpdateType`: what happened when a record was stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateType {
    /// The record was not in the cache.
    RecordAdded,
    /// The record was in the cache with different data.
    RecordChanged,
    /// The record was removed. `UpdateDnsRecord` never returns this.
    RecordRemoved,
    /// The record was in the cache with the same data, or it was a goodbye
    /// packet for a record that is not in the cache.
    NoChange,
}

/// `MDnsCache`: the mDNS records, with their expiration.
pub struct MDnsCache {
    /// `mdns_cache_`.
    mdns_cache: BTreeMap<Key, Rc<RecordParsed>>,
    /// `next_expiration_`: a time at or before the next expiration. `Time()`
    /// when the cache is empty.
    next_expiration: Time,
    /// `entry_limit_`.
    entry_limit: usize,
}

impl Default for MDnsCache {
    fn default() -> Self {
        Self::new()
    }
}

impl MDnsCache {
    /// `MDnsCache()`: an empty cache with the default entry limit.
    pub fn new() -> Self {
        Self {
            mdns_cache: BTreeMap::new(),
            next_expiration: Time::default(),
            entry_limit: DEFAULT_ENTRY_LIMIT,
        }
    }

    /// `UpdateDnsRecord(record)`: stores `record`, and returns whether it was
    /// added, changed or not changed.
    ///
    /// A goodbye packet (TTL zero) for a record that is not in the cache is
    /// ignored.
    pub fn update_dns_record(&mut self, record: Rc<RecordParsed>) -> UpdateType {
        let cache_key = Key::create_for(&record);

        // Ignore "goodbye" packets for records not in cache.
        if record.ttl() == 0 && !self.mdns_cache.contains_key(&cache_key) {
            return UpdateType::NoChange;
        }

        let mut new_expiration = get_effective_expiration(&record);
        if self.next_expiration != Time::default() {
            new_expiration = new_expiration.min(self.next_expiration);
        }

        let update_type = match self.mdns_cache.get(&cache_key) {
            None => UpdateType::RecordAdded,
            Some(existing) => {
                if record.ttl() != 0 && !record.is_equal(existing, true) {
                    UpdateType::RecordChanged
                } else {
                    UpdateType::NoChange
                }
            }
        };

        self.mdns_cache.insert(cache_key, record);
        self.next_expiration = new_expiration;
        update_type
    }

    /// `LookupKey(key)`: the record with `key`, or `None`.
    pub fn lookup_key(&self, key: &Key) -> Option<Rc<RecordParsed>> {
        self.mdns_cache.get(key).cloned()
    }

    /// `FindDnsRecords(type, name, records, now)`: the records of name `name`
    /// and type `type_`, in key order. Expired records are not returned. A type
    /// of zero matches every type with that name.
    pub fn find_dns_records(&self, type_: u32, name: &str, now: Time) -> Vec<Rc<RecordParsed>> {
        let name_lowercase = name.to_ascii_lowercase();
        let mut results = Vec::new();
        for (key, record) in self.mdns_cache.range(Key::new(type_, name, "")..) {
            if key.name_lowercase != name_lowercase || (type_ != 0 && key.type_ != type_) {
                break;
            }

            // Records are deleted only upon request.
            if now >= get_effective_expiration(record) {
                continue;
            }

            results.push(Rc::clone(record));
        }
        results
    }

    /// `CleanupRecords(now, record_removed_callback)`: removes the expired
    /// records, and calls `record_removed_callback` for each of them, in key
    /// order. The callback sees the record while it is still in the cache, as
    /// in C++. It must not use the cache.
    ///
    /// Every record is removed when the cache is overfilled. Returns at once,
    /// with no change, when no record has expired yet.
    pub fn cleanup_records(
        &mut self,
        now: Time,
        mut record_removed_callback: impl FnMut(&RecordParsed),
    ) {
        // Known gap (crbug.com/41449550): overfill pruning is a bulk clearing of
        // everything, not a smarter policy.
        let clear_cache = self.is_cache_overfilled();

        // `next_expiration_` is at or before the next expiration. This lets
        // clients call CleanupRecords eagerly.
        if now < self.next_expiration && !clear_cache {
            return;
        }

        let mut next_expiration = Time::default();
        let mut removed_keys = Vec::new();
        for (key, record) in &self.mdns_cache {
            let expiration = get_effective_expiration(record);
            if clear_cache || now >= expiration {
                record_removed_callback(record);
                removed_keys.push(key.clone());
            } else if next_expiration == Time::default() || expiration < next_expiration {
                next_expiration = expiration;
            }
        }

        for key in &removed_keys {
            self.mdns_cache.remove(key);
        }
        self.next_expiration = next_expiration;
    }

    /// `next_expiration()`: a time at or before the next expiration. It is
    /// updated by [`MDnsCache::cleanup_records`] and
    /// [`MDnsCache::update_dns_record`]. `Time()` when the cache is empty.
    pub fn next_expiration(&self) -> Time {
        self.next_expiration
    }

    /// `RemoveRecord(record)`: removes `record` if it is the record the cache
    /// holds for its key. Returns the removed record, or `None`.
    pub fn remove_record(&mut self, record: &RecordParsed) -> Option<Rc<RecordParsed>> {
        let key = Key::create_for(record);
        let found = self.mdns_cache.get(&key)?;
        if std::ptr::eq(Rc::as_ptr(found), record) {
            return self.mdns_cache.remove(&key);
        }
        None
    }

    /// `IsCacheOverfilled()`: more records than the entry limit.
    pub fn is_cache_overfilled(&self) -> bool {
        self.mdns_cache.len() > self.entry_limit
    }

    /// `set_entry_limit_for_testing(entry_limit)`.
    pub fn set_entry_limit_for_testing(&mut self, entry_limit: usize) {
        self.entry_limit = entry_limit;
    }
}

/// `MDnsCache::GetEffectiveExpiration()`: the creation time plus the TTL. A
/// record with a TTL of zero gets a TTL of [`ZERO_TTL_SECONDS`], as RFC 6762
/// Section 10.1 explains.
fn get_effective_expiration(record: &RecordParsed) -> Time {
    let ttl = if record.ttl() != 0 {
        TimeDelta::from_secs(i64::from(record.ttl()))
    } else {
        TimeDelta::from_secs(ZERO_TTL_SECONDS)
    };
    record.time_created() + ttl
}

/// `MDnsCache::GetOptionalFieldForRecord()`: the target of a PTR record. Most
/// records are unique for the cache, so the field is empty for them.
fn get_optional_field_for_record(record: &RecordParsed) -> String {
    match record.record_type() {
        TYPE_PTR => record
            .rdata::<PtrRdata>()
            .map(|rdata| rdata.ptrdomain().to_owned())
            .unwrap_or_default(),
        // Most records are considered unique for our purposes.
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use net_dns_14::dns_protocol::{TYPE_A, TYPE_AAAA, TYPE_CNAME, TYPE_PTR};
    use net_dns_s3::dns_response::DnsRecordParser;
    use net_dns_s4::record_conversion::{PacketContext, PacketRdataFactory, PacketRecordReader};

    use super::*;

    /// `kT1ResponseDatagram` from `net/dns/dns_test_util.h`: a CNAME for
    /// ghs.l.google.com, then the A record of codereview.chromium.org.
    const T1_RESPONSE_DATAGRAM: [u8; 87] = [
        0x00, 0x01, 0x81, 0x80, 0x00, 0x01, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x0a, 0x63, 0x6f,
        0x64, 0x65, 0x72, 0x65, 0x76, 0x69, 0x65, 0x77, 0x08, 0x63, 0x68, 0x72, 0x6f, 0x6d, 0x69,
        0x75, 0x6d, 0x03, 0x6f, 0x72, 0x67, 0x00, 0x00, 0x01, 0x00, 0x01, 0xc0, 0x0c, 0x00, 0x05,
        0x00, 0x01, 0x00, 0x01, 0x41, 0x75, 0x00, 0x12, 0x03, 0x67, 0x68, 0x73, 0x01, 0x6c, 0x06,
        0x67, 0x6f, 0x6f, 0x67, 0x6c, 0x65, 0x03, 0x63, 0x6f, 0x6d, 0x00, 0xc0, 0x35, 0x00, 0x01,
        0x00, 0x01, 0x00, 0x00, 0x01, 0x0b, 0x00, 0x04, 0x40, 0xe9, 0xa9, 0x79,
    ];

    /// `kT1RecordCount`: one CNAME and one A record.
    const T1_RECORD_COUNT: usize = 2;

    /// `sizeof(dns_protocol::Header)`.
    const HEADER_SIZE: usize = 12;

    const TEST_RESPONSES_DIFFERENT_ANSWERS: &[u8] = &[
        // Answer 1
        // ghs.l.google.com in DNS format.
        3, b'g', b'h', b's', 1, b'l', 6, b'g', b'o', b'o', b'g', b'l', b'e', 3, b'c', b'o', b'm',
        0x00, 0x00, 0x01, // TYPE is A.
        0x00, 0x01, // CLASS is IN.
        0, 0, 0, 53, // TTL (4 bytes) is 53 seconds.
        0, 4, // RDLENGTH is 4 bytes.
        74, 125, 95, 121, // RDATA is the IP: 74.125.95.121
        // Answer 2
        // Pointer to answer 1
        0xc0, 0x00, 0x00, 0x01, // TYPE is A.
        0x00, 0x01, // CLASS is IN.
        0, 0, 0, 53, // TTL (4 bytes) is 53 seconds.
        0, 4, // RDLENGTH is 4 bytes.
        74, 125, 95, 122, // RDATA is the IP: 74.125.95.122
    ];

    const TEST_RESPONSES_SAME_ANSWERS: &[u8] = &[
        // Answer 1
        // ghs.l.google.com in DNS format.
        3, b'g', b'h', b's', 1, b'l', 6, b'g', b'o', b'o', b'g', b'l', b'e', 3, b'c', b'o', b'm',
        0x00, 0x00, 0x01, // TYPE is A.
        0x00, 0x01, // CLASS is IN.
        0, 0, 0, 53, // TTL (4 bytes) is 53 seconds.
        0, 4, // RDLENGTH is 4 bytes.
        74, 125, 95, 121, // RDATA is the IP: 74.125.95.121
        // Answer 2
        // Pointer to answer 1
        0xc0, 0x00, 0x00, 0x01, // TYPE is A.
        0x00, 0x01, // CLASS is IN.
        0, 0, 0, 112, // TTL (4 bytes) is 112 seconds.
        0, 4, // RDLENGTH is 4 bytes.
        74, 125, 95, 121, // RDATA is the IP: 74.125.95.121
    ];

    const TEST_RESPONSE_TWO_RECORDS: &[u8] = &[
        // Answer 1
        // ghs.l.google.com in DNS format. (A)
        3, b'g', b'h', b's', 1, b'l', 6, b'g', b'o', b'o', b'g', b'l', b'e', 3, b'c', b'o', b'm',
        0x00, 0x00, 0x01, // TYPE is A.
        0x00, 0x01, // CLASS is IN.
        0, 0, 0, 53, // TTL (4 bytes) is 53 seconds.
        0, 4, // RDLENGTH is 4 bytes.
        74, 125, 95, 121, // RDATA is the IP: 74.125.95.121
        // Answer 2
        // ghs.l.google.com in DNS format. (AAAA)
        3, b'g', b'h', b's', 1, b'l', 6, b'g', b'o', b'o', b'g', b'l', b'e', 3, b'c', b'o', b'm',
        0x00, 0x00, 0x1c, // TYPE is AAA.
        0x00, 0x01, // CLASS is IN.
        0, 0, 0, 53, // TTL (4 bytes) is 53 seconds.
        0, 16, // RDLENGTH is 16 bytes.
        0x4a, 0x7d, 0x4a, 0x7d, 0x5f, 0x79, 0x5f, 0x79, 0x5f, 0x79, 0x5f, 0x79, 0x5f, 0x79, 0x5f,
        0x79,
    ];

    const TEST_RESPONSES_GOODBYE_PACKET: &[u8] = &[
        // Answer 1
        // ghs.l.google.com in DNS format. (Goodbye packet)
        3, b'g', b'h', b's', 1, b'l', 6, b'g', b'o', b'o', b'g', b'l', b'e', 3, b'c', b'o', b'm',
        0x00, 0x00, 0x01, // TYPE is A.
        0x00, 0x01, // CLASS is IN.
        0, 0, 0, 0, // TTL (4 bytes) is zero.
        0, 4, // RDLENGTH is 4 bytes.
        74, 125, 95, 121, // RDATA is the IP: 74.125.95.121
        // Answer 2
        // ghs.l.google.com in DNS format.
        3, b'g', b'h', b's', 1, b'l', 6, b'g', b'o', b'o', b'g', b'l', b'e', 3, b'c', b'o', b'm',
        0x00, 0x00, 0x01, // TYPE is A.
        0x00, 0x01, // CLASS is IN.
        0, 0, 0, 53, // TTL (4 bytes) is 53 seconds.
        0, 4, // RDLENGTH is 4 bytes.
        74, 125, 95, 121, // RDATA is the IP: 74.125.95.121
    ];

    const TEST_RESPONSES_DIFFERENT_CAPITALIZATION: &[u8] = &[
        // Answer 1
        // GHS.l.google.com in DNS format.
        3, b'G', b'H', b'S', 1, b'l', 6, b'g', b'o', b'o', b'g', b'l', b'e', 3, b'c', b'o', b'm',
        0x00, 0x00, 0x01, // TYPE is A.
        0x00, 0x01, // CLASS is IN.
        0, 0, 0, 53, // TTL (4 bytes) is 53 seconds.
        0, 4, // RDLENGTH is 4 bytes.
        74, 125, 95, 121, // RDATA is the IP: 74.125.95.121
        // Answer 2
        // ghs.l.GOOGLE.com in DNS format.
        3, b'g', b'h', b's', 1, b'l', 6, b'G', b'O', b'O', b'G', b'L', b'E', 3, b'c', b'o', b'm',
        0x00, 0x00, 0x01, // TYPE is A.
        0x00, 0x01, // CLASS is IN.
        0, 0, 0, 53, // TTL (4 bytes) is 53 seconds.
        0, 4, // RDLENGTH is 4 bytes.
        74, 125, 95, 122, // RDATA is the IP: 74.125.95.122
    ];

    /// Reads the records of `packet` with `DnsRecordParser` and
    /// `RecordParsed::CreateFrom`, one record for each entry of `times`. When
    /// `read_question` is set, the question is skipped first, as in the C++
    /// tests.
    fn parse_records(
        packet: &[u8],
        offset: usize,
        num_records: usize,
        read_question: bool,
        times: &[Time],
    ) -> Vec<RecordParsed> {
        let mut parser = DnsRecordParser::new(packet, offset, num_records);
        if read_question {
            let mut dotted_qname = Vec::new();
            let mut qtype = 0;
            assert!(parser.read_question(&mut dotted_qname, &mut qtype));
        }
        let context = PacketContext::new(packet);
        let factory = PacketRdataFactory::new(&context);
        let features = chromium_base::feature::FeatureList::default();
        let mut reader = PacketRecordReader::new(parser, &context);
        times
            .iter()
            .map(|&time| {
                RecordParsed::create_from(&mut reader, &factory, &features, time)
                    .expect("test record")
            })
            .collect()
    }

    fn t1_parse(times: &[Time]) -> Vec<RecordParsed> {
        parse_records(
            &T1_RESPONSE_DATAGRAM,
            HEADER_SIZE,
            T1_RECORD_COUNT,
            true,
            times,
        )
    }

    fn results_names(results: &[Rc<RecordParsed>]) -> Vec<String> {
        results.iter().map(|r| r.name().to_owned()).collect()
    }

    fn default_time() -> Time {
        Time::from_time_t(1234)
    }

    /// Test a single insert, corresponding lookup, and unsuccessful lookup.
    #[test]
    fn insert_lookup_single() {
        let mut records = t1_parse(&[default_time(), default_time()]).into_iter();
        let mut cache = MDnsCache::new();
        let record1 = Rc::new(records.next().expect("record1"));
        let record2 = Rc::new(records.next().expect("record2"));
        assert_eq!(cache.update_dns_record(record1), UpdateType::RecordAdded);
        assert_eq!(cache.update_dns_record(record2), UpdateType::RecordAdded);

        let results = cache.find_dns_records(u32::from(TYPE_A), "ghs.l.google.com", default_time());
        assert_eq!(1, results.len());
        assert_eq!(default_time(), results[0].time_created());
        assert_eq!("ghs.l.google.com", results[0].name());

        let results =
            cache.find_dns_records(u32::from(TYPE_PTR), "ghs.l.google.com", default_time());
        assert_eq!(0, results.len());
    }

    /// Test that records expire when their ttl has passed.
    #[test]
    fn expiration() {
        let mut records = t1_parse(&[default_time(), default_time()]).into_iter();
        let mut cache = MDnsCache::new();
        let record1 = Rc::new(records.next().expect("record1"));
        let ttl1 = TimeDelta::from_secs(i64::from(record1.ttl()));
        let record2 = Rc::new(records.next().expect("record2"));
        let ttl2 = TimeDelta::from_secs(i64::from(record2.ttl()));
        let record_to_be_deleted = Rc::clone(&record2);

        assert_eq!(cache.update_dns_record(record1), UpdateType::RecordAdded);
        assert_eq!(cache.update_dns_record(record2), UpdateType::RecordAdded);

        let results = cache.find_dns_records(u32::from(TYPE_A), "ghs.l.google.com", default_time());
        assert_eq!(1, results.len());
        assert_eq!(default_time() + ttl2, cache.next_expiration());

        let results =
            cache.find_dns_records(u32::from(TYPE_A), "ghs.l.google.com", default_time() + ttl2);
        assert_eq!(0, results.len());

        let mut removed = Vec::new();
        cache.cleanup_records(default_time() + ttl2, |record| {
            removed.push(std::ptr::from_ref(record));
        });
        assert_eq!(vec![Rc::as_ptr(&record_to_be_deleted)], removed);

        // To make sure that we've indeed removed them from the map, check no funny
        // business happens once they're deleted for good.
        assert_eq!(default_time() + ttl1, cache.next_expiration());
        let results =
            cache.find_dns_records(u32::from(TYPE_A), "ghs.l.google.com", default_time() + ttl2);
        assert_eq!(0, results.len());
    }

    /// A new record replacing one with the same identity causes a "record
    /// changed" event.
    #[test]
    fn record_change() {
        let mut records = parse_records(
            TEST_RESPONSES_DIFFERENT_ANSWERS,
            0,
            2,
            false,
            &[default_time(), default_time()],
        )
        .into_iter();
        let mut cache = MDnsCache::new();
        let record1 = Rc::new(records.next().expect("record1"));
        let record2 = Rc::new(records.next().expect("record2"));
        assert_eq!(cache.update_dns_record(record1), UpdateType::RecordAdded);
        assert_eq!(cache.update_dns_record(record2), UpdateType::RecordChanged);
    }

    /// A new record replacing an otherwise identical one causes a "no change"
    /// event.
    #[test]
    fn record_no_change() {
        let mut records = parse_records(
            TEST_RESPONSES_SAME_ANSWERS,
            0,
            2,
            false,
            &[default_time(), default_time() + TimeDelta::from_secs(1)],
        )
        .into_iter();
        let mut cache = MDnsCache::new();
        let record1 = Rc::new(records.next().expect("record1"));
        let record2 = Rc::new(records.next().expect("record2"));
        assert_eq!(cache.update_dns_record(record1), UpdateType::RecordAdded);
        assert_eq!(cache.update_dns_record(record2), UpdateType::NoChange);
    }

    /// The next expiration time is updated properly on record insertion.
    #[test]
    fn record_preempt_expiration_time() {
        let mut records = parse_records(
            TEST_RESPONSES_SAME_ANSWERS,
            0,
            2,
            false,
            &[default_time(), default_time()],
        )
        .into_iter();
        let mut cache = MDnsCache::new();
        let record1 = Rc::new(records.next().expect("record1"));
        let record2 = Rc::new(records.next().expect("record2"));
        let ttl1 = TimeDelta::from_secs(i64::from(record1.ttl()));
        let ttl2 = TimeDelta::from_secs(i64::from(record2.ttl()));

        assert_eq!(Time::default(), cache.next_expiration());
        assert_eq!(cache.update_dns_record(record2), UpdateType::RecordAdded);
        assert_eq!(default_time() + ttl2, cache.next_expiration());
        assert_eq!(cache.update_dns_record(record1), UpdateType::NoChange);
        assert_eq!(default_time() + ttl1, cache.next_expiration());
    }

    /// Goodbye packets are not added when the record is not cached, and remove
    /// the records once they expire.
    #[test]
    fn goodbye_packet() {
        let mut records = parse_records(
            TEST_RESPONSES_GOODBYE_PACKET,
            0,
            2,
            false,
            &[default_time(), default_time()],
        )
        .into_iter();
        let record_goodbye = Rc::new(records.next().expect("goodbye"));
        let record_hello = Rc::new(records.next().expect("hello"));
        let record_goodbye2 = Rc::new(
            parse_records(
                TEST_RESPONSES_GOODBYE_PACKET,
                0,
                2,
                false,
                &[default_time()],
            )
            .into_iter()
            .next()
            .expect("goodbye2"),
        );
        let ttl = TimeDelta::from_secs(i64::from(record_hello.ttl()));

        let mut cache = MDnsCache::new();
        assert_eq!(Time::default(), cache.next_expiration());
        assert_eq!(
            cache.update_dns_record(record_goodbye),
            UpdateType::NoChange
        );
        assert_eq!(Time::default(), cache.next_expiration());

        assert_eq!(
            cache.update_dns_record(record_hello),
            UpdateType::RecordAdded
        );
        assert_eq!(default_time() + ttl, cache.next_expiration());

        assert_eq!(
            cache.update_dns_record(record_goodbye2),
            UpdateType::NoChange
        );
        assert_eq!(
            default_time() + TimeDelta::from_secs(1),
            cache.next_expiration()
        );
    }

    #[test]
    fn any_rr_type() {
        let mut records = parse_records(
            TEST_RESPONSE_TWO_RECORDS,
            0,
            2,
            false,
            &[default_time(), default_time()],
        )
        .into_iter();
        let mut cache = MDnsCache::new();
        let record1 = Rc::new(records.next().expect("record1"));
        let record2 = Rc::new(records.next().expect("record2"));
        assert_eq!(cache.update_dns_record(record1), UpdateType::RecordAdded);
        assert_eq!(cache.update_dns_record(record2), UpdateType::RecordAdded);

        let results = cache.find_dns_records(0, "ghs.l.google.com", default_time());
        assert_eq!(2, results.len());
        assert_eq!(default_time(), results[0].time_created());
        assert_eq!(
            vec!["ghs.l.google.com", "ghs.l.google.com"],
            results_names(&results)
        );
        let types = [results[0].record_type(), results[1].record_type()];
        assert_eq!(Some(&TYPE_A), types.iter().min());
        assert_eq!(Some(&TYPE_AAAA), types.iter().max());
    }

    #[test]
    fn remove_record() {
        let mut records = t1_parse(&[default_time()]).into_iter();
        let mut cache = MDnsCache::new();
        let record1 = Rc::new(records.next().expect("record1"));
        assert_eq!(cache.update_dns_record(record1), UpdateType::RecordAdded);

        let results = cache.find_dns_records(
            u32::from(TYPE_CNAME),
            "codereview.chromium.org",
            default_time(),
        );
        assert_eq!(1, results.len());

        let record_out = cache.remove_record(&results[0]).expect("removed");
        assert!(std::ptr::eq(
            Rc::as_ptr(&record_out),
            Rc::as_ptr(&results[0])
        ));

        let results = cache.find_dns_records(
            u32::from(TYPE_CNAME),
            "codereview.chromium.org",
            default_time(),
        );
        assert_eq!(0, results.len());
    }

    #[test]
    fn is_cache_overfilled() {
        let mut records = parse_records(
            TEST_RESPONSE_TWO_RECORDS,
            0,
            2,
            false,
            &[default_time(), default_time()],
        )
        .into_iter();
        let mut cache = MDnsCache::new();
        let record1 = Rc::new(records.next().expect("record1"));
        let record1_ptr = Rc::as_ptr(&record1);
        let record2 = Rc::new(records.next().expect("record2"));

        cache.set_entry_limit_for_testing(1);
        assert_eq!(cache.update_dns_record(record1), UpdateType::RecordAdded);
        assert!(!cache.is_cache_overfilled());
        assert_eq!(cache.update_dns_record(record2), UpdateType::RecordAdded);
        assert!(cache.is_cache_overfilled());

        let a_key = Key::new(u32::from(TYPE_A), "ghs.l.google.com", "");
        let a_record = cache.lookup_key(&a_key).expect("A record");
        let removed = cache.remove_record(&a_record).expect("removed");
        assert!(std::ptr::eq(Rc::as_ptr(&removed), record1_ptr));
        assert!(!cache.is_cache_overfilled());
    }

    /// Everything is removed on `cleanup_records` when the cache is overfilled.
    #[test]
    fn clear_on_overfilled_cleanup() {
        let mut records = parse_records(
            TEST_RESPONSE_TWO_RECORDS,
            0,
            2,
            false,
            &[default_time(), default_time()],
        )
        .into_iter();
        let mut cache = MDnsCache::new();
        let record1 = Rc::new(records.next().expect("record1"));
        let record1_ptr = Rc::as_ptr(&record1);
        let record2 = Rc::new(records.next().expect("record2"));
        let record2_ptr = Rc::as_ptr(&record2);

        cache.set_entry_limit_for_testing(1);
        assert_eq!(cache.update_dns_record(record1), UpdateType::RecordAdded);
        assert_eq!(cache.update_dns_record(record2), UpdateType::RecordAdded);
        assert!(cache.is_cache_overfilled());

        // Expect everything to be removed on CleanupRecords() with overfilled cache.
        let mut removed = Vec::new();
        cache.cleanup_records(default_time(), |record| {
            removed.push(std::ptr::from_ref(record));
        });
        // Map order: the A record (type 1) comes before the AAAA record (type 28).
        assert_eq!(vec![record1_ptr, record2_ptr], removed);
        assert!(!cache.is_cache_overfilled());

        let results = cache.find_dns_records(u32::from(TYPE_A), "ghs.l.google.com", default_time());
        assert!(results.is_empty());
        let results =
            cache.find_dns_records(u32::from(TYPE_AAAA), "ghs.l.google.com", default_time());
        assert!(results.is_empty());
    }

    #[test]
    fn case_insensitive() {
        let mut records = parse_records(
            TEST_RESPONSES_DIFFERENT_CAPITALIZATION,
            0,
            2,
            false,
            &[default_time(), default_time()],
        )
        .into_iter();
        let mut cache = MDnsCache::new();
        let record1 = Rc::new(records.next().expect("record1"));
        let record2 = Rc::new(records.next().expect("record2"));
        assert_eq!(cache.update_dns_record(record1), UpdateType::RecordAdded);
        assert_eq!(cache.update_dns_record(record2), UpdateType::RecordChanged);

        let results = cache.find_dns_records(0, "ghs.l.google.com", default_time());
        assert_eq!(1, results.len());
        assert_eq!("ghs.l.GOOGLE.com", results[0].name());

        let results2 = cache.find_dns_records(0, "GHS.L.google.COM", default_time());
        let ptrs = |v: &[Rc<RecordParsed>]| v.iter().map(Rc::as_ptr).collect::<Vec<_>>();
        assert_eq!(ptrs(&results), ptrs(&results2));
    }
}
