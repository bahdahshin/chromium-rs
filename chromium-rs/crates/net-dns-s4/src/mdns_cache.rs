// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/mdns_cache.{h,cc}`: the records that the mDNS client has
//! read from the network, keyed by name, type and (for PTR records) the target
//! name.
//!
//! The C++ cache keeps raw pointers to its records, and callers keep them
//! while the cache is changed. Here the records are shared with `Rc`, so a
//! record that a caller holds stays valid after it has been removed.

use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::time::{Time, TimeDelta};
use net_dns_14::dns_protocol::TYPE_PTR;
use net_dns_14::record_parsed::RecordParsed;

use crate::record_conversion::PtrRdata;

/// `kDefaultEntryLimit`.
const DEFAULT_ENTRY_LIMIT: usize = 100_000;

/// `kZeroTTLSeconds`: a record with a TTL of zero expires one second after it
/// was created.
const ZERO_TTL_SECONDS: i64 = 1;

/// `MDnsCache::Key`. Keys are ordered by lowercase name, then type, then the
/// optional field, as in C++.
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

    /// The type of the record.
    pub fn type_(&self) -> u32 {
        self.type_
    }

    /// The name in ASCII lowercase.
    pub fn name_lowercase(&self) -> &str {
        &self.name_lowercase
    }

    /// The optional field. For PTR records it is the target name.
    pub fn optional(&self) -> &str {
        &self.optional
    }

    /// `Key::CreateFor`: the key of `record`.
    pub fn create_for(record: &RecordParsed) -> Self {
        Self::new(
            u32::from(record.record_type()),
            record.name(),
            &get_optional_field_for_record(record),
        )
    }
}

/// `MDnsCache::UpdateType`: what changed when a record was stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateType {
    RecordAdded,
    RecordChanged,
    RecordRemoved,
    NoChange,
}

/// The records that the mDNS client has read, with their expiration.
pub struct MDnsCache {
    mdns_cache: BTreeMap<Key, Rc<RecordParsed>>,
    /// The first time at which a record expires. `Time()` when there are no
    /// records.
    next_expiration: Time,
    /// The number of records above which the cache is cleared.
    entry_limit: usize,
}

impl Default for MDnsCache {
    fn default() -> Self {
        Self::new()
    }
}

impl MDnsCache {
    pub fn new() -> Self {
        Self {
            mdns_cache: BTreeMap::new(),
            next_expiration: Time::default(),
            entry_limit: DEFAULT_ENTRY_LIMIT,
        }
    }

    /// Stores `record`, and returns what changed. A record with a TTL of zero
    /// that is not in the cache is not stored.
    pub fn update_dns_record(&mut self, record: RecordParsed) -> UpdateType {
        let cache_key = Key::create_for(&record);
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
        self.mdns_cache.insert(cache_key, Rc::new(record));
        self.next_expiration = new_expiration;
        update_type
    }

    /// The record with `key`, if there is one.
    pub fn lookup_key(&self, key: &Key) -> Option<Rc<RecordParsed>> {
        self.mdns_cache.get(key).cloned()
    }

    /// The records of name `name` and type `type_`, in key order. A type of
    /// zero matches every type. Records that have expired at `now` are left
    /// out.
    pub fn find_dns_records(&self, type_: u32, name: &str, now: Time) -> Vec<Rc<RecordParsed>> {
        let name_lowercase = name.to_ascii_lowercase();
        let mut results = Vec::new();
        for (key, record) in self.mdns_cache.range(Key::new(type_, name, "")..) {
            if key.name_lowercase != name_lowercase || (type_ != 0 && key.type_ != type_) {
                break;
            }
            if now >= get_effective_expiration(record) {
                continue;
            }
            results.push(Rc::clone(record));
        }
        results
    }

    /// The first step of `MDnsCache::CleanupRecords` at `now`: the keys of the
    /// records that it removes, in key order. Nothing is removed. Returns
    /// `None` when C++ returns early, which leaves the next expiration as it is.
    ///
    /// The records are all removed when the cache is overfilled. The caller
    /// then does what the C++ callback does for each key, in this order: it
    /// looks the record up with [`MDnsCache::lookup_key`], runs its callback
    /// while the record is still cached, and removes it with
    /// [`MDnsCache::erase_for_cleanup`]. Last, it calls
    /// [`MDnsCache::finish_cleanup`].
    pub fn cleanup_keys(&self, now: Time) -> Option<Vec<Key>> {
        let clear_cache = self.is_cache_overfilled();
        if now < self.next_expiration && !clear_cache {
            return None;
        }
        Some(
            self.mdns_cache
                .iter()
                .filter(|(_, record)| clear_cache || now >= get_effective_expiration(record))
                .map(|(key, _)| key.clone())
                .collect(),
        )
    }

    /// Removes the record of `key` during a cleanup that
    /// [`MDnsCache::cleanup_keys`] started.
    pub fn erase_for_cleanup(&mut self, key: &Key) -> Option<Rc<RecordParsed>> {
        self.mdns_cache.remove(key)
    }

    /// The last step of a cleanup: the next expiration becomes the first
    /// expiration of the records that are left.
    pub fn finish_cleanup(&mut self) {
        let mut next_expiration = Time::default();
        for record in self.mdns_cache.values() {
            let expiration = get_effective_expiration(record);
            if next_expiration == Time::default() || expiration < next_expiration {
                next_expiration = expiration;
            }
        }
        self.next_expiration = next_expiration;
    }

    /// The first time at which a record expires, or `Time()` if there is none.
    pub fn next_expiration(&self) -> Time {
        self.next_expiration
    }

    /// Removes `record`, if it is the record that the cache holds for its key.
    /// Returns the removed record, as in C++ `RemoveRecord`.
    pub fn remove_record(&mut self, record: &RecordParsed) -> Option<Rc<RecordParsed>> {
        let key = Key::create_for(record);
        let found = self.mdns_cache.get(&key)?;
        if std::ptr::eq(Rc::as_ptr(found), record) {
            self.mdns_cache.remove(&key)
        } else {
            None
        }
    }

    /// True if the cache holds more records than its limit.
    pub fn is_cache_overfilled(&self) -> bool {
        self.mdns_cache.len() > self.entry_limit
    }

    /// `set_entry_limit_for_testing`.
    pub fn set_entry_limit_for_testing(&mut self, entry_limit: usize) {
        self.entry_limit = entry_limit;
    }
}

/// `MDnsCache::GetOptionalFieldForRecord`: the target of a PTR record, and the
/// empty string for other records.
fn get_optional_field_for_record(record: &RecordParsed) -> String {
    if record.record_type() == TYPE_PTR {
        if let Some(rdata) = record.rdata::<PtrRdata>() {
            return rdata.ptrdomain().to_owned();
        }
    }
    // Most records are considered unique for our purposes.
    String::new()
}

/// `MDnsCache::GetEffectiveExpiration`: the creation time plus the TTL. A zero
/// TTL counts as one second.
fn get_effective_expiration(record: &RecordParsed) -> Time {
    let ttl_seconds = if record.ttl() != 0 {
        i64::from(record.ttl())
    } else {
        ZERO_TTL_SECONDS
    };
    record.time_created() + TimeDelta::from_secs(ttl_seconds)
}
