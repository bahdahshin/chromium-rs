// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of net/dns/public/dns_query_type.h and dns_query_type.cc.

use std::fmt;

/// `net::DnsQueryType`: a DNS query type for HostResolver requests.
/// See the IANA DNS parameters registry. Values 6 and 8 were experiments and
/// are not used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum DnsQueryType {
    #[default]
    Unspecified = 0,
    A = 1,
    Aaaa = 2,
    Txt = 3,
    Ptr = 4,
    Srv = 5,
    Https = 7,
}

/// `DnsQueryType::MAX`: the highest value.
pub const DNS_QUERY_TYPE_MAX: DnsQueryType = DnsQueryType::Https;

impl DnsQueryType {
    /// The numeric DNS type of the query.
    pub fn value(self) -> u8 {
        self as u8
    }
}

/// `kDnsQueryTypes`: the name of each query type, as in the C++ map.
pub const DNS_QUERY_TYPES: [(DnsQueryType, &str); 7] = [
    (DnsQueryType::Unspecified, "UNSPECIFIED"),
    (DnsQueryType::A, "A"),
    (DnsQueryType::Aaaa, "AAAA"),
    (DnsQueryType::Txt, "TXT"),
    (DnsQueryType::Ptr, "PTR"),
    (DnsQueryType::Srv, "SRV"),
    (DnsQueryType::Https, "HTTPS"),
];

/// `base::EnumSet<DnsQueryType, UNSPECIFIED, MAX>`: a set of query types,
/// stored as a bit mask over the values 0 to 7.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct DnsQueryTypeSet(u16);

impl DnsQueryTypeSet {
    /// Creates an empty set.
    pub fn new() -> Self {
        Self(0)
    }

    /// Creates a set with the given types.
    pub fn from_types(types: &[DnsQueryType]) -> Self {
        let mut set = Self::new();
        for &t in types {
            set.put(t);
        }
        set
    }

    /// `EnumSet::empty()`.
    pub fn is_empty(&self) -> bool {
        self.0 == 0
    }

    /// `EnumSet::size()`.
    pub fn len(&self) -> usize {
        self.0.count_ones() as usize
    }

    /// `EnumSet::Has()`.
    pub fn has(&self, t: DnsQueryType) -> bool {
        self.0 & (1 << t.value()) != 0
    }

    /// `EnumSet::HasAll()`: true iff every type in `types` is present.
    pub fn has_all(&self, types: &[DnsQueryType]) -> bool {
        types.iter().all(|&t| self.has(t))
    }

    /// `EnumSet::Put()`.
    pub fn put(&mut self, t: DnsQueryType) {
        self.0 |= 1 << t.value();
    }

    /// `EnumSet::Remove()`.
    pub fn remove(&mut self, t: DnsQueryType) {
        self.0 &= !(1 << t.value());
    }

    /// `EnumSet::Clear()`.
    pub fn clear(&mut self) {
        self.0 = 0;
    }

    /// The types in the set, in increasing order.
    pub fn iter(&self) -> impl Iterator<Item = DnsQueryType> + '_ {
        DNS_QUERY_TYPES
            .iter()
            .map(|(t, _)| *t)
            .filter(|t| self.has(*t))
    }
}

impl fmt::Debug for DnsQueryTypeSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

/// `net::IsAddressType`: true iff `dns_query_type` is an address-resulting
/// type, convertible to and from `AddressFamily`. UNSPECIFIED counts as an
/// address type, because HostResolver treats it as A and/or AAAA.
pub fn is_address_type(dns_query_type: DnsQueryType) -> bool {
    matches!(
        dns_query_type,
        DnsQueryType::Unspecified | DnsQueryType::A | DnsQueryType::Aaaa
    )
}

/// `net::HasAddressType`: true iff `dns_query_types` contains A or AAAA.
/// The set must not be empty and must not contain UNSPECIFIED. The C++ DCHECKs
/// on those are not checked here; the result is the same as the release build.
pub fn has_address_type(dns_query_types: DnsQueryTypeSet) -> bool {
    dns_query_types.has(DnsQueryType::A) || dns_query_types.has(DnsQueryType::Aaaa)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_types() {
        assert!(is_address_type(DnsQueryType::Unspecified));
        assert!(is_address_type(DnsQueryType::A));
        assert!(is_address_type(DnsQueryType::Aaaa));
        assert!(!is_address_type(DnsQueryType::Txt));
        assert!(!is_address_type(DnsQueryType::Https));
    }

    #[test]
    fn has_address_type_checks_a_and_aaaa() {
        assert!(has_address_type(DnsQueryTypeSet::from_types(&[
            DnsQueryType::A
        ])));
        assert!(has_address_type(DnsQueryTypeSet::from_types(&[
            DnsQueryType::Aaaa,
            DnsQueryType::Https
        ])));
        assert!(!has_address_type(DnsQueryTypeSet::from_types(&[
            DnsQueryType::Https
        ])));
    }

    #[test]
    fn set_operations() {
        let mut set = DnsQueryTypeSet::new();
        assert!(set.is_empty());
        set.put(DnsQueryType::Https);
        set.put(DnsQueryType::A);
        assert!(set.has(DnsQueryType::A));
        assert!(!set.has(DnsQueryType::Aaaa));
        assert!(set.has_all(&[DnsQueryType::A, DnsQueryType::Https]));
        assert!(!set.has_all(&[DnsQueryType::A, DnsQueryType::Aaaa]));
        assert_eq!(set.len(), 2);
        assert_eq!(
            set.iter().collect::<Vec<_>>(),
            vec![DnsQueryType::A, DnsQueryType::Https]
        );
        set.remove(DnsQueryType::A);
        assert!(!set.has(DnsQueryType::A));
        set.clear();
        assert!(set.is_empty());
    }

    #[test]
    fn names_and_values() {
        assert_eq!(DNS_QUERY_TYPE_MAX.value(), 7);
        assert_eq!(DNS_QUERY_TYPES[2], (DnsQueryType::Aaaa, "AAAA"));
        assert_eq!(DNS_QUERY_TYPES[6], (DnsQueryType::Https, "HTTPS"));
    }
}
