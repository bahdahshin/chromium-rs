// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports `net/base/ip_address.h` and `net/base/ip_address.cc`: the byte
//! sequence [`IPAddressBytes`], the address [`IPAddress`], and the functions
//! on IP literals, CIDR blocks, prefixes and DNS64 prefixes.
//!
//! `CHECK`s in the C++ are not aborts here. Where a caller passes something
//! the C++ would abort on, the Rust function returns `None`, `false` or the
//! input unchanged, and the function says so. `DCHECK`s become `debug_assert!`.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};

use chromium_base::strings::trim_ascii_whitespace;
use chromium_base::value::Value;
use url_s1::url_canon::{CanonOutput, Family};
use url_s3::url_canon_ip::{
    append_ipv4_address, append_ipv6_address, ipv4_address_to_number, ipv6_address_to_number,
};

/// The prefix of an IPv4-mapped IPv6 address.
/// <https://tools.ietf.org/html/rfc4291#section-2.5.5.2>
const IPV4_MAPPED_PREFIX: [u8; 12] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF];

/// The most bytes an address can hold.
const MAX_BYTES: usize = 16;

/// Reserved IPv4 ranges, from the IANA special registry. Some are merged.
const RESERVED_IPV4_RANGES: [([u8; 4], usize); 14] = [
    ([0, 0, 0, 0], 8),
    ([10, 0, 0, 0], 8),
    ([100, 64, 0, 0], 10),
    ([127, 0, 0, 0], 8),
    ([169, 254, 0, 0], 16),
    ([172, 16, 0, 0], 12),
    ([192, 0, 0, 0], 24),
    ([192, 0, 2, 0], 24),
    ([192, 88, 99, 0], 24),
    ([192, 168, 0, 0], 16),
    ([198, 18, 0, 0], 15),
    ([198, 51, 100, 0], 24),
    ([203, 0, 113, 0], 24),
    ([224, 0, 0, 0], 3),
];

/// The public IPv6 ranges. Anything else is reserved, apart from the IPv4
/// ranges above, which are checked for IPv4-mapped addresses.
const PUBLIC_IPV6_RANGES: [([u8; 2], usize); 2] = [([0x20, 0], 3), ([0xff, 0], 8)];

/// The bytes of `slice` in `range`, or nothing if the range is out of bounds.
fn sub(slice: &[u8], range: std::ops::Range<usize>) -> &[u8] {
    slice.get(range).unwrap_or(&[])
}

/// Parses `text` as `1*DIGIT`, the `ParseIntFormat::NON_NEGATIVE` format of
/// `net::ParseUint32` (`net/base/parse_number.cc`). It is not in a crate yet,
/// so it is written here. Leading zeros are allowed, and overflow fails.
fn parse_uint32_non_negative(text: &str) -> Option<u32> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.bytes().try_fold(0u32, |value, b| {
        value.checked_mul(10)?.checked_add(u32::from(b - b'0'))
    })
}

/// Splits a CIDR literal at its `/`, trimming the whitespace of each part.
/// Returns `None` unless there are exactly two parts. This is
/// `base::SplitStringPiece` with `TRIM_WHITESPACE` and `SPLIT_WANT_ALL`.
fn split_cidr_parts(cidr_literal: &str) -> Option<(&str, &str)> {
    let mut parts = cidr_literal.split('/').map(trim_ascii_whitespace);
    let first = parts.next()?;
    let second = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    Some((first, second))
}

/// Returns true if the first `prefix_length_in_bits` bits of `ip_address` and
/// `ip_prefix` are equal. Callers must give addresses at least that long. If
/// they are not, this returns false.
fn ip_address_prefix_check(
    ip_address: &IPAddressBytes,
    ip_prefix: &[u8],
    prefix_length_in_bits: usize,
) -> bool {
    // Compare all the bytes that fall entirely within the prefix.
    let whole_bytes = prefix_length_in_bits / 8;
    let (Some(address_head), Some(prefix_head)) = (
        ip_address.span().get(..whole_bytes),
        ip_prefix.get(..whole_bytes),
    ) else {
        return false;
    };
    if address_head != prefix_head {
        return false;
    }
    // If the prefix is not a multiple of 8 bits, one more byte is partly masked.
    let remaining_bits = prefix_length_in_bits % 8;
    if remaining_bits != 0 {
        let mask = 0xFFu8 << (8 - remaining_bits);
        let (Some(&address_byte), Some(&prefix_byte)) = (
            ip_address.span().get(whole_bytes),
            ip_prefix.get(whole_bytes),
        ) else {
            return false;
        };
        if (address_byte & mask) != (prefix_byte & mask) {
            return false;
        }
    }
    true
}

/// Sets the byte at `index`, if it is in the storage.
fn set_byte(bytes: &mut IPAddressBytes, index: usize, value: u8) {
    if let Some(slot) = bytes.bytes.get_mut(index) {
        *slot = value;
    }
}

/// `CreateIPMask`: writes a mask with `prefix_length_in_bits` ones into
/// `ip_address`, which becomes `ip_address_length` bytes long. Returns false if
/// the length is not 4 or 16, or if the prefix is longer than the address.
fn create_ip_mask(
    ip_address: &mut IPAddressBytes,
    prefix_length_in_bits: usize,
    ip_address_length: usize,
) -> bool {
    if ip_address_length != IPAddress::IPV4_ADDRESS_SIZE
        && ip_address_length != IPAddress::IPV6_ADDRESS_SIZE
    {
        return false;
    }
    if prefix_length_in_bits > ip_address_length * 8 {
        return false;
    }
    ip_address.resize(ip_address_length);
    let mut index = 0usize;
    // Set all fully masked bytes.
    let entire_bytes = prefix_length_in_bits / 8;
    for _ in 0..entire_bytes {
        set_byte(ip_address, index, 0xff);
        index += 1;
    }
    // If the prefix is not a multiple of 8 bits, one more byte is partly masked.
    let remaining_bits = prefix_length_in_bits % 8;
    if remaining_bits != 0 {
        set_byte(ip_address, index, 0xFFu8 << (8 - remaining_bits));
        index += 1;
    }
    // Zero out the other bytes.
    let bytes_remaining = ip_address_length - entire_bytes - usize::from(remaining_bits != 0);
    for _ in 0..bytes_remaining {
        set_byte(ip_address, index, 0);
        index += 1;
    }
    true
}

/// `IsPubliclyRoutableIPv4`: false if the address is in a reserved IPv4 range.
fn is_publicly_routable_ipv4(ip_address: &IPAddressBytes) -> bool {
    debug_assert_eq!(IPAddress::IPV4_ADDRESS_SIZE, ip_address.size());
    RESERVED_IPV4_RANGES
        .iter()
        .all(|(address, prefix_length_in_bits)| {
            !ip_address_prefix_check(ip_address, address, *prefix_length_in_bits)
        })
}

/// `IsPubliclyRoutableIPv6`: true if the address is in a public IPv6 range, or
/// is an IPv4-mapped address whose IPv4 address is publicly routable.
fn is_publicly_routable_ipv6(ip_address: &IPAddressBytes) -> bool {
    debug_assert_eq!(IPAddress::IPV6_ADDRESS_SIZE, ip_address.size());
    if PUBLIC_IPV6_RANGES
        .iter()
        .any(|(prefix, bits)| ip_address_prefix_check(ip_address, prefix, *bits))
    {
        return true;
    }
    let address = IPAddress::new(ip_address.span());
    if address.is_ipv4_mapped_ipv6() {
        return match convert_ipv4_mapped_ipv6_to_ipv4(&address) {
            Some(ipv4) => is_publicly_routable_ipv4(ipv4.bytes()),
            None => false,
        };
    }
    false
}

/// `ParseCIDRBlockCheckPrefix`: parses the prefix length of a CIDR block. It
/// must be a non-negative number, and no longer than the address.
fn parse_cidr_block_check_prefix(
    ip_address: &IPAddress,
    number_of_bits_literal: &str,
) -> Option<usize> {
    let number_of_bits =
        usize::try_from(parse_uint32_non_negative(number_of_bits_literal)?).ok()?;
    if number_of_bits > ip_address.size() * 8 {
        return None;
    }
    Some(number_of_bits)
}

/// Helpers for the functions that are in the `internal` namespace of the C++
/// header.
pub mod internal {
    use super::{ipv4_address_to_number, ipv6_address_to_number, Family, IPAddressBytes};

    /// `ParseIPLiteralToBytes`: parses an IPv4 or IPv6 literal into `bytes`.
    /// Returns true if it is a valid literal. An IPv6 literal is any literal
    /// with a colon. On failure `bytes` may hold partial output, and the caller
    /// must not use it.
    #[must_use]
    pub fn parse_ip_literal_to_bytes(ip_literal: &str, bytes: &mut IPAddressBytes) -> bool {
        // An IPv4 literal has no colon. If it has one, it must be IPv6.
        if ip_literal.contains(':') {
            // The C++ adds the brackets with `StrCat`. `url::IPv6AddressToNumber`
            // expects them, so they are added here.
            let mut host_with_brackets = String::with_capacity(ip_literal.len() + 2);
            host_with_brackets.push('[');
            host_with_brackets.push_str(ip_literal);
            host_with_brackets.push(']');
            bytes.resize(16);
            return ipv6_address_to_number(host_with_brackets.as_bytes(), bytes.span_mut());
        }
        // Otherwise the literal is IPv4.
        bytes.resize(4);
        let mut num_components = 0i32;
        let family =
            ipv4_address_to_number(ip_literal.as_bytes(), bytes.span_mut(), &mut num_components);
        family == Family::Ipv4
    }
}

/// Helper class to represent the sequence of bytes in an IP address.
///
/// A `Vec<u8>` would be simpler but allocates. This is a fixed array of 16
/// bytes with a length. Only the first `size()` bytes are part of the address,
/// so the bytes after that may hold old values. Equality and ordering only look
/// at the first `size()` bytes.
#[derive(Clone, Copy, Default)]
pub struct IPAddressBytes {
    /// The storage. Only `bytes[..size]` is the address.
    bytes: [u8; MAX_BYTES],
    /// The number of bytes of the address: 0, 4 or 16 for a valid address.
    size: u8,
}

impl IPAddressBytes {
    /// An empty sequence of bytes.
    pub fn new() -> Self {
        Self::default()
    }

    /// `IPAddressBytes(span)`: a sequence with the copy of `data`. Returns an
    /// empty sequence if `data` is longer than 16 bytes, where the C++ aborts.
    pub fn from_span(data: &[u8]) -> Self {
        let mut result = Self::new();
        result.assign(data);
        result
    }

    /// `Assign`: copies `data` into this object. Returns false, and changes
    /// nothing, if `data` is longer than 16 bytes. The C++ aborts there.
    pub fn assign(&mut self, data: &[u8]) -> bool {
        if data.len() > MAX_BYTES {
            return false;
        }
        self.size = u8::try_from(data.len()).unwrap_or(0);
        for (slot, value) in self.bytes.iter_mut().zip(data) {
            *slot = *value;
        }
        true
    }

    /// The number of bytes in the address.
    pub fn size(&self) -> usize {
        usize::from(self.size)
    }

    /// `Resize`: sets the size to `size`. The storage is not cleared, and the
    /// bytes beyond the old size keep their values. A size over 16 is capped.
    pub fn resize(&mut self, size: usize) {
        debug_assert!(size <= MAX_BYTES);
        self.size = u8::try_from(size.min(MAX_BYTES)).unwrap_or(0);
    }

    /// True if the size is 0.
    pub fn empty(&self) -> bool {
        self.size == 0
    }

    /// The whole storage, which is 16 bytes long.
    pub fn data(&self) -> &[u8; MAX_BYTES] {
        &self.bytes
    }

    /// The whole storage, which is 16 bytes long, for writing.
    pub fn data_mut(&mut self) -> &mut [u8; MAX_BYTES] {
        &mut self.bytes
    }

    /// `begin()` and `end()`: the bytes of the address, in order.
    pub fn iter(&self) -> std::slice::Iter<'_, u8> {
        self.span().iter()
    }

    /// The address as a slice of `size()` bytes.
    pub fn span(&self) -> &[u8] {
        sub(&self.bytes, 0..self.size())
    }

    /// The address as a mutable slice of `size()` bytes.
    pub fn span_mut(&mut self) -> &mut [u8] {
        let size = self.size();
        self.bytes.get_mut(..size).unwrap_or(&mut [])
    }

    /// `back()`: the last byte, or `None` if the address is empty.
    pub fn back(&self) -> Option<&u8> {
        self.span().last()
    }

    /// `push_back`: appends `value` and grows the size by one. If the storage is
    /// full, the C++ fails a `DCHECK`, and this does nothing.
    pub fn push_back(&mut self, value: u8) {
        debug_assert!(self.size() < MAX_BYTES);
        let size = self.size();
        if let Some(slot) = self.bytes.get_mut(size) {
            *slot = value;
            self.size += 1;
        }
    }

    /// `Append`: appends `data` to the end. Returns false, and changes nothing,
    /// if there is not enough room. The C++ aborts there.
    pub fn append(&mut self, data: &[u8]) -> bool {
        let size = self.size();
        if data.len() > MAX_BYTES - size {
            return false;
        }
        for (slot, value) in self.bytes.iter_mut().skip(size).zip(data) {
            *slot = *value;
        }
        self.size += u8::try_from(data.len()).unwrap_or(0);
        true
    }

    /// `operator[]`: the byte at `pos`, or `None` if `pos` is past the size.
    pub fn get(&self, pos: usize) -> Option<&u8> {
        self.span().get(pos)
    }

    /// `operator[]` for writing: the byte at `pos`, or `None` if `pos` is past
    /// the size.
    pub fn get_mut(&mut self, pos: usize) -> Option<&mut u8> {
        let size = self.size();
        if pos < size {
            self.bytes.get_mut(pos)
        } else {
            None
        }
    }

    /// `EstimateMemoryUsage`: the heap memory held. The address is an inline
    /// array, so this is 0. The C++ tracing estimate is not kept.
    pub fn estimate_memory_usage(&self) -> usize {
        0
    }
}

impl PartialEq for IPAddressBytes {
    /// `operator==`: equal if the sizes and the first `size()` bytes are equal.
    fn eq(&self, other: &Self) -> bool {
        self.span() == other.span()
    }
}

impl Eq for IPAddressBytes {}

impl PartialOrd for IPAddressBytes {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for IPAddressBytes {
    /// `operator<`: a shorter address is less. Two addresses of the same length
    /// compare their bytes.
    fn cmp(&self, other: &Self) -> Ordering {
        self.size
            .cmp(&other.size)
            .then_with(|| self.span().cmp(other.span()))
    }
}

impl Hash for IPAddressBytes {
    /// `AbslHashValue`: hashes the first `size()` bytes.
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.span().hash(state);
    }
}

impl fmt::Debug for IPAddressBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.span()).finish()
    }
}

/// Represents an IP address. It supports IPv4 and IPv6 addresses. It can also
/// hold a Bluetooth address, which is 6 bytes.
///
/// A default value is an empty, invalid address.
#[derive(Clone, Copy, Default, Debug)]
pub struct IPAddress {
    ip_address: IPAddressBytes,
}

impl IPAddress {
    /// The size in bytes of an IPv4 address.
    pub const IPV4_ADDRESS_SIZE: usize = 4;
    /// The size in bytes of an IPv6 address.
    pub const IPV6_ADDRESS_SIZE: usize = 16;

    /// `FromValue`: parses a string value as an IP literal. Returns `None` if
    /// the value is not a string, or is not a valid literal.
    pub fn from_value(value: &Value) -> Option<IPAddress> {
        value.as_str().and_then(IPAddress::from_ip_literal)
    }

    /// `FromIPLiteral`: parses an IPv4 or IPv6 literal. Returns `None` on error.
    pub fn from_ip_literal(ip_literal: &str) -> Option<IPAddress> {
        let mut address = IPAddress::default();
        if !address.assign_from_ip_literal(ip_literal) {
            return None;
        }
        debug_assert!(address.is_valid());
        Some(address)
    }

    /// `IPAddress(IPAddressBytes)`: copies the address. The copy is an
    /// `IPAddressBytes`, so the bytes after its size are not part of it.
    pub fn from_ip_address_bytes(address: IPAddressBytes) -> IPAddress {
        IPAddress {
            ip_address: address,
        }
    }

    /// `IPAddress(span)`: copies `address`, which is in network byte order. An
    /// input longer than 16 bytes gives an empty address, where the C++ aborts.
    pub fn new(address: &[u8]) -> IPAddress {
        IPAddress {
            ip_address: IPAddressBytes::from_span(address),
        }
    }

    /// `IPAddress(b0, b1, b2, b3)`: an IPv4 address from its 4 bytes.
    pub fn from_ipv4(b0: u8, b1: u8, b2: u8, b3: u8) -> IPAddress {
        IPAddress::new(&[b0, b1, b2, b3])
    }

    /// `IPAddress(b0, ..., b15)`: an IPv6 address from its 16 bytes.
    pub fn from_ipv6(bytes: [u8; 16]) -> IPAddress {
        IPAddress::new(&bytes)
    }

    /// True if the address has 4 bytes.
    pub fn is_ipv4(&self) -> bool {
        self.ip_address.size() == Self::IPV4_ADDRESS_SIZE
    }

    /// True if the address has 16 bytes.
    pub fn is_ipv6(&self) -> bool {
        self.ip_address.size() == Self::IPV6_ADDRESS_SIZE
    }

    /// True if the address is IPv4 or IPv6. This only checks the length.
    pub fn is_valid(&self) -> bool {
        self.is_ipv4() || self.is_ipv6()
    }

    /// True if the address is not in a range that IANA reserves for local
    /// networks. Works for IPv4 and IPv6. IPv4-mapped IPv6 addresses are
    /// publicly routable if their IPv4 address is.
    pub fn is_publicly_routable(&self) -> bool {
        if self.is_ipv4() {
            is_publicly_routable_ipv4(&self.ip_address)
        } else if self.is_ipv6() {
            is_publicly_routable_ipv6(&self.ip_address)
        } else {
            true
        }
    }

    /// True if the address is a multicast address: `224.0.0.0/4`,
    /// `::ffff:224.0.0.0/100` or `ff00::/8`.
    pub fn is_multicast(&self) -> bool {
        // 224.0.0.0/4
        if self.is_ipv4() {
            let first_byte = self.byte(0);
            return (224..=239).contains(&first_byte);
        }
        // ::ffff:224.0.0.0/100
        if self.is_ipv4_mapped_ipv6() {
            let first_byte = self.byte(12);
            return (224..=239).contains(&first_byte);
        }
        // ff00::/8
        if self.is_ipv6() {
            return self.byte(0) == 0xff;
        }
        false
    }

    /// True if the address is zero, such as `0.0.0.0`. An empty address is not.
    pub fn is_zero(&self) -> bool {
        self.ip_address.span().iter().all(|&x| x == 0) && !self.empty()
    }

    /// True if the address is an IPv4-mapped IPv6 address.
    pub fn is_ipv4_mapped_ipv6(&self) -> bool {
        self.is_ipv6() && ip_address_starts_with(self, &IPV4_MAPPED_PREFIX)
    }

    /// True if the address is `127.0.0.0/8` or `::1/128`.
    pub fn is_loopback(&self) -> bool {
        // 127.0.0.1/8
        if self.is_ipv4() {
            return self.byte(0) == 127;
        }
        // ::1
        if self.is_ipv6() {
            let leading = self.ip_address.span().get(..MAX_BYTES - 1).unwrap_or(&[]);
            if leading.iter().any(|&b| b != 0) {
                return false;
            }
            return self.ip_address.back() == Some(&1);
        }
        false
    }

    /// True if the address is `169.254.0.0/16`, `fe80::/10` or the IPv4-mapped
    /// form `::ffff:169.254.0.0/112`.
    pub fn is_link_local(&self) -> bool {
        // 169.254.0.0/16
        if self.is_ipv4() {
            return self.byte(0) == 169 && self.byte(1) == 254;
        }
        // ::ffff:169.254.0.0/112
        if self.is_ipv4_mapped_ipv6() {
            return self.byte(12) == 169 && self.byte(13) == 254;
        }
        // fe80::/10
        if self.is_ipv6() {
            return self.byte(0) == 0xFE && (self.byte(1) & 0xC0) == 0x80;
        }
        false
    }

    /// True if the address is a unique local IPv6 address, `fc00::/7`.
    pub fn is_unique_local_ipv6(&self) -> bool {
        self.is_ipv6() && (self.byte(0) & 0xFE) == 0xFC
    }

    /// The number of bytes in the address.
    pub fn size(&self) -> usize {
        self.ip_address.size()
    }

    /// True if the address is empty: it has no bytes.
    pub fn empty(&self) -> bool {
        self.ip_address.empty()
    }

    /// `AssignFromIPLiteral`: parses an IPv4 or IPv6 literal into this object.
    /// Returns false on failure, and then the address is empty.
    #[must_use]
    pub fn assign_from_ip_literal(&mut self, ip_literal: &str) -> bool {
        let success = internal::parse_ip_literal_to_bytes(ip_literal, &mut self.ip_address);
        if !success {
            self.ip_address.resize(0);
        }
        success
    }

    /// `bytes()`: the bytes of the address.
    pub fn bytes(&self) -> &IPAddressBytes {
        &self.ip_address
    }

    /// `CopyBytesToVector`: a new vector with the bytes of the address.
    pub fn copy_bytes_to_vector(&self) -> Vec<u8> {
        self.ip_address.span().to_vec()
    }

    /// `IPv4Localhost`: the address `127.0.0.1`.
    pub fn ipv4_localhost() -> IPAddress {
        IPAddress::from_ipv4(127, 0, 0, 1)
    }

    /// `IPv6Localhost`: the address `::1`.
    pub fn ipv6_localhost() -> IPAddress {
        IPAddress::from_ipv6([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1])
    }

    /// `AllZeros`: an address of `num_zero_bytes` zeros. Returns an empty
    /// address if `num_zero_bytes` is over 16, where the C++ aborts.
    pub fn all_zeros(num_zero_bytes: usize) -> IPAddress {
        if num_zero_bytes > MAX_BYTES {
            return IPAddress::default();
        }
        IPAddress::new(&[0u8; MAX_BYTES][..num_zero_bytes])
    }

    /// `IPv4AllZeros`: the address `0.0.0.0`.
    pub fn ipv4_all_zeros() -> IPAddress {
        IPAddress::all_zeros(Self::IPV4_ADDRESS_SIZE)
    }

    /// `IPv6AllZeros`: the address `::`.
    pub fn ipv6_all_zeros() -> IPAddress {
        IPAddress::all_zeros(Self::IPV6_ADDRESS_SIZE)
    }

    /// `CreateIPv4Mask`: sets `ip_address` to the IPv4 mask with
    /// `mask_prefix_length` leading ones. Returns false if the prefix is longer
    /// than 32 bits.
    pub fn create_ipv4_mask(ip_address: &mut IPAddress, mask_prefix_length: usize) -> bool {
        create_ip_mask(
            &mut ip_address.ip_address,
            mask_prefix_length,
            Self::IPV4_ADDRESS_SIZE,
        )
    }

    /// `CreateIPv6Mask`: sets `ip_address` to the IPv6 mask with
    /// `mask_prefix_length` leading ones. Returns false if the prefix is longer
    /// than 128 bits.
    pub fn create_ipv6_mask(ip_address: &mut IPAddress, mask_prefix_length: usize) -> bool {
        create_ip_mask(
            &mut ip_address.ip_address,
            mask_prefix_length,
            Self::IPV6_ADDRESS_SIZE,
        )
    }

    /// `ToValue`: the address as a string value. The address must be valid.
    pub fn to_value(&self) -> Value {
        debug_assert!(self.is_valid());
        Value::String(self.to_string())
    }

    /// `EstimateMemoryUsage`: the heap memory held. The bytes are inline, so
    /// this is 0. The C++ tracing estimate is not kept.
    pub fn estimate_memory_usage(&self) -> usize {
        self.ip_address.estimate_memory_usage()
    }

    /// The byte at `index`, or 0 if it is past the storage. Callers check the
    /// size first.
    fn byte(&self, index: usize) -> u8 {
        self.ip_address.data().get(index).copied().unwrap_or(0)
    }
}

impl PartialEq for IPAddress {
    fn eq(&self, other: &Self) -> bool {
        self.ip_address == other.ip_address
    }
}

impl Eq for IPAddress {}

impl PartialOrd for IPAddress {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for IPAddress {
    /// `operator<`: IPv4 sorts before IPv6, and the bytes are compared within
    /// the same length.
    fn cmp(&self, other: &Self) -> Ordering {
        self.ip_address.cmp(&other.ip_address)
    }
}

impl Hash for IPAddress {
    /// `AbslHashValue`: hashes the bytes of the address.
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.ip_address.hash(state);
    }
}

/// `ToString`: the canonical text of the address, such as `192.168.0.1` or
/// `::1`. Returns the empty string if the address is not valid.
impl fmt::Display for IPAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut output = CanonOutput::new();
        if self.is_ipv4() {
            append_ipv4_address(self.ip_address.span(), &mut output);
        } else if self.is_ipv6() {
            append_ipv6_address(self.ip_address.span(), &mut output);
        }
        let text = output.data().get(..output.length()).unwrap_or(&[]);
        f.write_str(&String::from_utf8_lossy(text))
    }
}

/// A list of IP addresses.
pub type IPAddressList = Vec<IPAddress>;

/// `IPAddressStartsWith`: true if `address` is at least as long as `prefix`
/// and its first bytes are `prefix`.
pub fn ip_address_starts_with(address: &IPAddress, prefix: &[u8]) -> bool {
    if address.size() < prefix.len() {
        return false;
    }
    address.bytes().span().get(..prefix.len()) == Some(prefix)
}

/// `IPAddressToStringWithPort`: the text of the address with its port, such as
/// `192.168.0.1:99` or `[::1]:80`. Returns the empty string for an invalid
/// address.
pub fn ip_address_to_string_with_port(address: &IPAddress, port: u16) -> String {
    let address_str = address.to_string();
    if address_str.is_empty() {
        return address_str;
    }
    if address.is_ipv6() {
        // IPv6 addresses contain colons, so they need brackets.
        return format!("[{address_str}]:{port}");
    }
    format!("{address_str}:{port}")
}

/// `ConvertIPv4ToIPv4MappedIPv6`: `192.168.0.1` becomes `::ffff:192.168.0.1`.
/// Returns `None` if `address` is not IPv4, where the C++ aborts.
pub fn convert_ipv4_to_ipv4_mapped_ipv6(address: &IPAddress) -> Option<IPAddress> {
    if !address.is_ipv4() {
        return None;
    }
    // IPv4-mapped addresses are formed by 80 bits of zeros, then 16 bits of
    // ones, then the 32-bit IPv4 address.
    let mut bytes = IPAddressBytes::new();
    bytes.append(&IPV4_MAPPED_PREFIX);
    bytes.append(address.bytes().span());
    Some(IPAddress::from_ip_address_bytes(bytes))
}

/// `ConvertIPv4MappedIPv6ToIPv4`: `::ffff:192.168.0.1` becomes `192.168.0.1`.
/// Returns `None` if `address` is not an IPv4-mapped IPv6 address, where the
/// C++ aborts.
pub fn convert_ipv4_mapped_ipv6_to_ipv4(address: &IPAddress) -> Option<IPAddress> {
    if !address.is_ipv4_mapped_ipv6() {
        return None;
    }
    Some(IPAddress::new(sub(
        address.bytes().span(),
        IPV4_MAPPED_PREFIX.len()..address.size(),
    )))
}

/// `IPAddressMatchesPrefix`: true if the first `prefix_length_in_bits` bits of
/// `ip_address` equal those of `ip_prefix`.
///
/// An IPv4 address and an IPv6 prefix, or the other way round, are compared as
/// IPv4-mapped IPv6 addresses. The C++ aborts if an address is invalid or the
/// prefix is longer than the prefix address. Here those cases return false.
pub fn ip_address_matches_prefix(
    ip_address: &IPAddress,
    ip_prefix: &IPAddress,
    prefix_length_in_bits: usize,
) -> bool {
    if !ip_address.is_valid() || !ip_prefix.is_valid() {
        return false;
    }
    if prefix_length_in_bits > ip_prefix.size() * 8 {
        return false;
    }
    // If an IPv4 address is compared with an IPv6 prefix, or the other way
    // round, convert the IPv4 one to IPv4-mapped IPv6 and compare again.
    if ip_address.size() != ip_prefix.size() {
        if ip_address.is_ipv4() {
            return match convert_ipv4_to_ipv4_mapped_ipv6(ip_address) {
                Some(mapped) => {
                    ip_address_matches_prefix(&mapped, ip_prefix, prefix_length_in_bits)
                }
                None => false,
            };
        }
        return match convert_ipv4_to_ipv4_mapped_ipv6(ip_prefix) {
            Some(mapped) => {
                ip_address_matches_prefix(ip_address, &mapped, 96 + prefix_length_in_bits)
            }
            None => false,
        };
    }
    ip_address_prefix_check(
        ip_address.bytes(),
        ip_prefix.bytes().span(),
        prefix_length_in_bits,
    )
}

/// `ParseCIDRBlock`: parses CIDR notation such as `10.10.3.1/20`, `a:b:c::/46`
/// or `::1/128`. On success, sets `ip_address` and `prefix_length_in_bits` and
/// returns true. On failure `ip_address` may hold a parsed address, and the
/// caller must not use it.
#[must_use]
pub fn parse_cidr_block(
    cidr_literal: &str,
    ip_address: &mut IPAddress,
    prefix_length_in_bits: &mut usize,
) -> bool {
    // The literal is `<IPv4 or IPv6 literal>/<number of bits>`.
    let Some((address_part, bits_part)) = split_cidr_parts(cidr_literal) else {
        return false;
    };
    if !ip_address.assign_from_ip_literal(address_part) {
        return false;
    }
    match parse_cidr_block_check_prefix(ip_address, bits_part) {
        Some(bits) => {
            *prefix_length_in_bits = bits;
            true
        }
        None => false,
    }
}

/// `ParseCIDRBlockNonStandardURLFormat`: like [`parse_cidr_block`], but an IPv6
/// address is in URL form, in brackets: `[::1]/128`. Returns the address, or
/// `None` on failure.
pub fn parse_cidr_block_non_standard_url_format(
    cidr_literal: &str,
    prefix_length_in_bits: &mut usize,
) -> Option<IPAddress> {
    // The literal is `<IPv4 literal>/<number of bits>` or `[<IPv6 literal>]/<bits>`.
    let (address_part, bits_part) = split_cidr_parts(cidr_literal)?;
    let mut ip_address = IPAddress::default();
    if !parse_url_hostname_to_address(address_part, &mut ip_address) {
        return None;
    }
    let bits = parse_cidr_block_check_prefix(&ip_address, bits_part)?;
    *prefix_length_in_bits = bits;
    Some(ip_address)
}

/// `ParseURLHostnameToAddress`: parses a URL host as an address. The host is an
/// IPv4 literal, or an IPv6 literal in brackets such as `[::1]`. Returns false
/// on failure. On failure `ip_address` may hold a partial value.
#[must_use]
pub fn parse_url_hostname_to_address(hostname: &str, ip_address: &mut IPAddress) -> bool {
    if hostname.len() >= 2 && hostname.starts_with('[') && hostname.ends_with(']') {
        // Strip the square brackets around an IPv6 literal.
        let ip_literal = sub_str(hostname, 1, hostname.len() - 1);
        return ip_address.assign_from_ip_literal(ip_literal) && ip_address.is_ipv6();
    }
    ip_address.assign_from_ip_literal(hostname) && ip_address.is_ipv4()
}

/// The part of `text` from byte `start` to byte `end`, or empty if the bounds
/// are not on character boundaries. The brackets are ASCII, so callers always
/// give boundaries.
fn sub_str(text: &str, start: usize, end: usize) -> &str {
    text.get(start..end).unwrap_or("")
}

/// `CommonPrefixLength`: the number of leading bits that `a1` and `a2` share.
/// The addresses must have the same size. Returns the size in bits if they are
/// equal.
pub fn common_prefix_length(a1: &IPAddress, a2: &IPAddress) -> usize {
    debug_assert_eq!(a1.size(), a2.size());
    for (i, &left) in a1.bytes().span().iter().enumerate() {
        let Some(&right) = a2.bytes().span().get(i) else {
            return i * 8;
        };
        let diff = left ^ right;
        if diff == 0 {
            continue;
        }
        return i * 8 + diff.leading_zeros() as usize;
    }
    a1.size() * 8
}

/// `MaskPrefixLength`: the number of leading ones in `mask`.
pub fn mask_prefix_length(mask: &IPAddress) -> usize {
    let mut all_ones = IPAddressBytes::new();
    all_ones.resize(mask.size());
    for slot in all_ones.span_mut() {
        *slot = 0xFF;
    }
    common_prefix_length(mask, &IPAddress::from_ip_address_bytes(all_ones))
}

/// The length of the NAT64/DNS64 translation prefix, from RFC 6052 section 2.2.
/// <https://www.rfc-editor.org/rfc/rfc6052#section-2.2>
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dns64PrefixLength {
    /// A 32-bit prefix.
    K32Bit,
    /// A 40-bit prefix.
    K40Bit,
    /// A 48-bit prefix.
    K48Bit,
    /// A 56-bit prefix.
    K56Bit,
    /// A 64-bit prefix.
    K64Bit,
    /// A 96-bit prefix.
    K96Bit,
    /// Not a known prefix length.
    KInvalid,
}

/// `ExtractPref64FromIpv4onlyArpaAAAA`: finds the NAT64 prefix of an IPv6
/// address, from the well-known `ipv4only.arpa` addresses `192.0.0.170` and
/// `192.0.0.171`. Returns `KInvalid` if they are not found. An address that is
/// not IPv6 gives `KInvalid` too, where the C++ fails a `DCHECK`.
pub fn extract_pref64_from_ipv4only_arpa_aaaa(address: &IPAddress) -> Dns64PrefixLength {
    debug_assert!(address.is_ipv6());
    let arpa0: [u8; 4] = [192, 0, 0, 170];
    let arpa1: [u8; 4] = [192, 0, 0, 171];
    let span = address.bytes().span();
    let is_arpa = |candidate: &[u8]| candidate == arpa0 || candidate == arpa1;

    if is_arpa(sub(span, 12..16)) {
        return Dns64PrefixLength::K96Bit;
    }
    if is_arpa(sub(span, 9..13)) {
        return Dns64PrefixLength::K64Bit;
    }
    // The IPv4 address of the 56-bit prefix is byte 7, then bytes 9 to 11.
    let mut ipv4 = IPAddressBytes::new();
    ipv4.append(sub(span, 7..8));
    ipv4.append(sub(span, 9..12));
    if is_arpa(ipv4.span()) {
        return Dns64PrefixLength::K56Bit;
    }
    // The IPv4 address of the 48-bit prefix is bytes 6 and 7, then 9 and 10.
    let mut ipv4 = IPAddressBytes::new();
    ipv4.append(sub(span, 6..8));
    ipv4.append(sub(span, 9..11));
    if is_arpa(ipv4.span()) {
        return Dns64PrefixLength::K48Bit;
    }
    // The IPv4 address of the 40-bit prefix is bytes 5 to 7, then byte 9.
    let mut ipv4 = IPAddressBytes::new();
    ipv4.append(sub(span, 5..8));
    ipv4.append(sub(span, 9..10));
    if is_arpa(ipv4.span()) {
        return Dns64PrefixLength::K40Bit;
    }
    if is_arpa(sub(span, 4..8)) {
        return Dns64PrefixLength::K32Bit;
    }
    Dns64PrefixLength::KInvalid
}

/// `ConvertIPv4ToIPv4EmbeddedIPv6`: embeds `ipv4_address` in `ipv6_address`
/// with the given prefix length. For example `192.168.0.1` with `64:ff9b::/96`
/// gives `64:ff9b::192.168.0.1`. With `KInvalid` it returns `ipv4_address`.
pub fn convert_ipv4_to_ipv4_embedded_ipv6(
    ipv4_address: &IPAddress,
    ipv6_address: &IPAddress,
    prefix_length: Dns64PrefixLength,
) -> IPAddress {
    debug_assert!(ipv4_address.is_ipv4());
    debug_assert!(ipv6_address.is_ipv6());
    const ZERO_BITS: [u8; 8] = [0; 8];
    let prefix = ipv6_address.bytes().span();
    let v4 = ipv4_address.bytes().span();
    let zeros = |n: usize| sub(&ZERO_BITS, 0..n);
    let mut bytes = IPAddressBytes::new();
    match prefix_length {
        Dns64PrefixLength::K96Bit => {
            bytes.append(sub(prefix, 0..12));
            bytes.append(v4);
        }
        Dns64PrefixLength::K64Bit => {
            bytes.append(sub(prefix, 0..8));
            bytes.append(zeros(1));
            bytes.append(v4);
            bytes.append(zeros(3));
        }
        Dns64PrefixLength::K56Bit => {
            bytes.append(sub(prefix, 0..7));
            bytes.append(sub(v4, 0..1));
            bytes.append(zeros(1));
            bytes.append(sub(v4, 1..4));
            bytes.append(zeros(4));
        }
        Dns64PrefixLength::K48Bit => {
            bytes.append(sub(prefix, 0..6));
            bytes.append(sub(v4, 0..2));
            bytes.append(zeros(1));
            bytes.append(sub(v4, 2..4));
            bytes.append(zeros(5));
        }
        Dns64PrefixLength::K40Bit => {
            bytes.append(sub(prefix, 0..5));
            bytes.append(sub(v4, 0..3));
            bytes.append(zeros(1));
            bytes.append(sub(v4, 3..4));
            bytes.append(zeros(6));
        }
        Dns64PrefixLength::K32Bit => {
            bytes.append(sub(prefix, 0..4));
            bytes.append(v4);
            bytes.append(zeros(8));
        }
        Dns64PrefixLength::KInvalid => return *ipv4_address,
    }
    IPAddress::from_ip_address_bytes(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `DumpIPAddress`: the bytes of an address as comma-separated numbers.
    fn dump_ip_address(address: &IPAddress) -> String {
        address
            .bytes()
            .iter()
            .map(|b| b.to_string())
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Parses a literal that the test expects to be valid.
    fn ip(literal: &str) -> IPAddress {
        let mut address = IPAddress::default();
        assert!(address.assign_from_ip_literal(literal), "{literal}");
        address
    }

    #[test]
    fn parse_uint32_rules() {
        let _serial = crate::test_serial();
        assert_eq!(parse_uint32_non_negative("0"), Some(0));
        assert_eq!(parse_uint32_non_negative("0003"), Some(3));
        assert_eq!(parse_uint32_non_negative("4294967295"), Some(u32::MAX));
        assert_eq!(parse_uint32_non_negative("4294967296"), None);
        assert_eq!(parse_uint32_non_negative(""), None);
        assert_eq!(parse_uint32_non_negative("-1"), None);
        assert_eq!(parse_uint32_non_negative("+1"), None);
    }

    #[test]
    fn ip_address_bytes_construct_empty() {
        let _serial = crate::test_serial();
        let bytes = IPAddressBytes::new();
        assert_eq!(0, bytes.size());
    }

    #[test]
    fn ip_address_bytes_construct_ipv4() {
        let _serial = crate::test_serial();
        let data = [192u8, 168, 1, 1];
        let bytes = IPAddressBytes::from_span(&data);
        assert_eq!(data.len(), bytes.size());
        let collected: Vec<u8> = bytes.iter().copied().collect();
        assert_eq!(collected, data);
    }

    #[test]
    fn ip_address_bytes_construct_ipv6() {
        let _serial = crate::test_serial();
        let data: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
        let bytes = IPAddressBytes::from_span(&data);
        assert_eq!(data.len(), bytes.size());
        let collected: Vec<u8> = bytes.iter().copied().collect();
        assert_eq!(collected, data);
    }

    #[test]
    fn ip_address_bytes_assign() {
        let _serial = crate::test_serial();
        let data = [192u8, 168, 1, 1];
        let mut copy = IPAddressBytes::new();
        assert!(copy.assign(&data));
        assert_eq!(IPAddressBytes::from_span(&data), copy);
    }

    #[test]
    fn ip_address_bytes_assign_too_long_fails() {
        let _serial = crate::test_serial();
        let mut bytes = IPAddressBytes::new();
        assert!(!bytes.assign(&[0u8; 17]));
        assert_eq!(0, bytes.size());
    }

    #[test]
    fn construct_ipv4() {
        let _serial = crate::test_serial();
        assert_eq!("127.0.0.1", IPAddress::ipv4_localhost().to_string());
        let ipv4_ctor = IPAddress::from_ipv4(192, 168, 1, 1);
        assert_eq!("192.168.1.1", ipv4_ctor.to_string());
    }

    #[test]
    fn is_ip_version() {
        let _serial = crate::test_serial();
        let ip_address1 = IPAddress::new(&[192, 168, 0, 1]);
        assert!(ip_address1.is_ipv4());
        assert!(!ip_address1.is_ipv6());

        let mut addr2 = [0u8; 16];
        addr2[..4].copy_from_slice(&[0xFE, 0xDC, 0xBA, 0x98]);
        let ip_address2 = IPAddress::new(&addr2);
        assert!(ip_address2.is_ipv6());
        assert!(!ip_address2.is_ipv4());

        let ip_address3 = IPAddress::default();
        assert!(!ip_address3.is_ipv6());
        assert!(!ip_address3.is_ipv4());
    }

    #[test]
    fn is_valid() {
        let _serial = crate::test_serial();
        let ip_address1 = IPAddress::new(&[192, 168, 0, 1]);
        assert!(ip_address1.is_valid());
        assert!(!ip_address1.empty());

        let mut addr2 = [0u8; 16];
        addr2[..4].copy_from_slice(&[0xFE, 0xDC, 0xBA, 0x98]);
        let ip_address2 = IPAddress::new(&addr2);
        assert!(ip_address2.is_valid());
        assert!(!ip_address2.empty());

        let ip_address3 = IPAddress::new(&[0xFE, 0xDC, 0xBA, 0x98, 0]);
        assert!(!ip_address3.is_valid());
        assert!(!ip_address3.empty());

        let ip_address4 = IPAddress::default();
        assert!(!ip_address4.is_valid());
        assert!(ip_address4.empty());
    }

    /// The expected result of each address in the IPv4 table.
    const IPV4_RESERVED_TABLE: &[(&str, bool)] = &[
        // 0.0.0.0/8
        ("0.0.0.0", true),
        ("0.255.255.255", true),
        // Unreserved block(s)
        ("1.0.0.0", false),
        ("9.255.255.255", false),
        // 10.0.0.0/8
        ("10.0.0.0", true),
        ("10.255.255.255", true),
        ("11.0.0.0", false),
        ("100.63.255.255", false),
        // 100.64.0.0/10
        ("100.64.0.0", true),
        ("100.127.255.255", true),
        ("100.128.0.0", false),
        ("126.255.255.255", false),
        // 127.0.0.0/8
        ("127.0.0.0", true),
        ("127.255.255.255", true),
        ("128.0.0.0", false),
        ("169.253.255.255", false),
        // 169.254.0.0/16
        ("169.254.0.0", true),
        ("169.254.255.255", true),
        ("169.255.0.0", false),
        ("172.15.255.255", false),
        // 172.16.0.0/12
        ("172.16.0.0", true),
        ("172.31.255.255", true),
        ("172.32.0.0", false),
        ("191.255.255.255", false),
        // 192.0.0.0/24 (including sub ranges)
        ("192.0.0.0", true),
        ("192.0.0.255", true),
        ("192.0.1.0", false),
        ("192.0.1.255", false),
        // 192.0.2.0/24
        ("192.0.2.0", true),
        ("192.0.2.255", true),
        ("192.0.3.0", false),
        ("192.31.195.255", false),
        // 192.31.196.0/24
        ("192.31.196.0", false),
        ("192.31.196.255", false),
        ("192.32.197.0", false),
        ("192.52.192.255", false),
        // 192.52.193.0/24
        ("192.52.193.0", false),
        ("192.52.193.255", false),
        ("192.52.194.0", false),
        ("192.88.98.255", false),
        // 192.88.99.0/24
        ("192.88.99.0", true),
        ("192.88.99.255", true),
        ("192.88.100.0", false),
        ("192.167.255.255", false),
        // 192.168.0.0/16
        ("192.168.0.0", true),
        ("192.168.255.255", true),
        ("192.169.0.0", false),
        ("192.175.47.255", false),
        // 192.175.48.0/24
        ("192.175.48.0", false),
        ("192.175.48.255", false),
        ("192.175.49.0", false),
        ("198.17.255.255", false),
        // 198.18.0.0/15
        ("198.18.0.0", true),
        ("198.19.255.255", true),
        ("198.20.0.0", false),
        ("198.51.99.255", false),
        // 198.51.100.0/24
        ("198.51.100.0", true),
        ("198.51.100.255", true),
        ("198.51.101.0", false),
        ("203.0.112.255", false),
        // 203.0.113.0/24
        ("203.0.113.0", true),
        ("203.0.113.255", true),
        ("203.0.114.0", false),
        ("223.255.255.255", false),
        // 224.0.0.0/8 - 255.0.0.0/8
        ("224.0.0.0", true),
        ("255.255.255.255", true),
    ];

    #[test]
    fn is_publicly_routable_ipv4() {
        let _serial = crate::test_serial();
        for (address_literal, is_reserved) in IPV4_RESERVED_TABLE {
            let address = ip(address_literal);
            assert!(address.is_valid());
            assert_eq!(
                !is_reserved,
                address.is_publicly_routable(),
                "{address_literal}"
            );
            // Check these IPv4 addresses when mapped to IPv6. This verifies the
            // unpacking of mapped addresses.
            let mapped_address = convert_ipv4_to_ipv4_mapped_ipv6(&address).unwrap_or_default();
            assert_eq!(
                !is_reserved,
                mapped_address.is_publicly_routable(),
                "{address_literal}"
            );
        }
    }

    /// The expected result of each address in the IPv6 table.
    const IPV6_RESERVED_TABLE: &[(&str, bool)] = &[
        // 0000::/8. ::ffff:/96 is tested as IPv4 above.
        ("0:0:0:0:0:0:0:0", true),
        ("ff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", true),
        // 0100::/8
        ("100:0:0:0:0:0:0:0", true),
        ("1ff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", true),
        // 0200::/7
        ("200:0:0:0:0:0:0:0", true),
        ("3ff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", true),
        // 0400::/6
        ("400:0:0:0:0:0:0:0", true),
        ("7ff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", true),
        // 0800::/5
        ("800:0:0:0:0:0:0:0", true),
        ("fff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", true),
        // 1000::/4
        ("1000:0:0:0:0:0:0:0", true),
        ("1fff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", true),
        // 2000::/3 (Global Unicast)
        ("2000:0:0:0:0:0:0:0", false),
        ("3fff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", false),
        // 4000::/3
        ("4000:0:0:0:0:0:0:0", true),
        ("5fff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", true),
        // 6000::/3
        ("6000:0:0:0:0:0:0:0", true),
        ("7fff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", true),
        // 8000::/3
        ("8000:0:0:0:0:0:0:0", true),
        ("9fff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", true),
        // c000::/3
        ("c000:0:0:0:0:0:0:0", true),
        ("dfff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", true),
        // e000::/4
        ("e000:0:0:0:0:0:0:0", true),
        ("efff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", true),
        // f000::/5
        ("f000:0:0:0:0:0:0:0", true),
        ("f7ff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", true),
        // f800::/6
        ("f800:0:0:0:0:0:0:0", true),
        ("fbff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", true),
        // fc00::/7
        ("fc00:0:0:0:0:0:0:0", true),
        ("fdff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", true),
        // fe00::/9
        ("fe00:0:0:0:0:0:0:0", true),
        ("fe7f:ffff:ffff:ffff:ffff:ffff:ffff:ffff", true),
        // fe80::/10
        ("fe80:0:0:0:0:0:0:0", true),
        ("febf:ffff:ffff:ffff:ffff:ffff:ffff:ffff", true),
        // fec0::/10
        ("fec0:0:0:0:0:0:0:0", true),
        ("feff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", true),
        // ff00::/8 (Multicast)
        ("ff00:0:0:0:0:0:0:0", false),
        ("ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", false),
    ];

    #[test]
    fn is_publicly_routable_ipv6() {
        let _serial = crate::test_serial();
        for (address_literal, is_reserved) in IPV6_RESERVED_TABLE {
            let address = ip(address_literal);
            assert_eq!(
                !is_reserved,
                address.is_publicly_routable(),
                "{address_literal}"
            );
        }
    }

    #[test]
    fn is_multicast() {
        let _serial = crate::test_serial();
        let cases: &[(&str, bool)] = &[
            ("224.0.0.1", true),
            ("239.255.255.255", true),
            ("223.255.255.255", false),
            ("240.0.0.0", false),
            ("ff02::1", true),
            ("fe80::1", false),
            ("::ffff:224.0.0.1", true),
            ("::ffff:239.255.255.255", true),
            ("::ffff:223.255.255.255", false),
            ("::ffff:240.0.0.0", false),
        ];
        for (literal, expected) in cases {
            assert_eq!(*expected, ip(literal).is_multicast(), "{literal}");
        }
        assert!(!IPAddress::default().is_multicast());
    }

    #[test]
    fn is_loopback() {
        let _serial = crate::test_serial();
        assert!(ip("127.0.0.1").is_loopback());
        assert!(!ip("128.0.0.1").is_loopback());
        assert!(ip("::1").is_loopback());
        assert!(!ip("::2").is_loopback());
        assert!(!ip("1::1").is_loopback());
        assert!(!IPAddress::default().is_loopback());
    }

    #[test]
    fn is_zero() {
        let _serial = crate::test_serial();
        assert!(IPAddress::new(&[0u8; 4]).is_zero());
        assert!(!IPAddress::new(&[10, 0, 0, 0]).is_zero());
        assert!(IPAddress::new(&[0u8; 16]).is_zero());
        let mut address4 = [0u8; 16];
        address4[0] = 10;
        assert!(!IPAddress::new(&address4).is_zero());
        assert!(!IPAddress::default().is_zero());
    }

    #[test]
    fn is_ipv4_mapped() {
        let _serial = crate::test_serial();
        assert!(!IPAddress::from_ipv4(192, 168, 0, 1).is_ipv4_mapped_ipv6());
        assert!(!IPAddress::ipv6_localhost().is_ipv4_mapped_ipv6());
        let mapped_address =
            IPAddress::from_ipv6([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 255, 1, 1, 0, 1]);
        assert!(mapped_address.is_ipv4_mapped_ipv6());
    }

    #[test]
    fn all_zeros() {
        let _serial = crate::test_serial();
        assert!(IPAddress::all_zeros(0).empty());
        assert_eq!(3, IPAddress::all_zeros(3).size());
        assert!(IPAddress::all_zeros(3).is_zero());
        assert_eq!("0.0.0.0", IPAddress::ipv4_all_zeros().to_string());
        assert_eq!("::", IPAddress::ipv6_all_zeros().to_string());
    }

    #[test]
    fn to_string_text() {
        let _serial = crate::test_serial();
        assert_eq!("0.0.0.0", IPAddress::ipv4_all_zeros().to_string());
        let address = IPAddress::from_ipv4(192, 168, 0, 1);
        assert_eq!("192.168.0.1", address.to_string());
        let address2 =
            IPAddress::from_ipv6([0xFE, 0xDC, 0xBA, 0x98, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!("fedc:ba98::", address2.to_string());
        // ToString() does not fail on invalid addresses.
        let address4 = IPAddress::new(&[0, 0]);
        assert_eq!("", address4.to_string());
        let address5 = IPAddress::default();
        assert_eq!("", address5.to_string());
    }

    #[test]
    fn ip_address_to_string_with_port_text() {
        let _serial = crate::test_serial();
        assert_eq!(
            "0.0.0.0:3",
            ip_address_to_string_with_port(&IPAddress::ipv4_all_zeros(), 3)
        );
        let address1 = IPAddress::from_ipv4(192, 168, 0, 1);
        assert_eq!(
            "192.168.0.1:99",
            ip_address_to_string_with_port(&address1, 99)
        );
        let address2 =
            IPAddress::from_ipv6([0xFE, 0xDC, 0xBA, 0x98, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(
            "[fedc:ba98::]:8080",
            ip_address_to_string_with_port(&address2, 8080)
        );
        // Does not fail on invalid addresses.
        assert_eq!(
            "",
            ip_address_to_string_with_port(&IPAddress::new(&[0, 0]), 8080)
        );
    }

    #[test]
    fn assign_from_ip_literal_fail_parse() {
        let _serial = crate::test_serial();
        let mut address = IPAddress::default();
        assert!(!address.assign_from_ip_literal("bad value"));
        assert!(!address.assign_from_ip_literal("bad:value"));
        assert!(!address.assign_from_ip_literal(""));
        assert!(!address.assign_from_ip_literal("192.168.0.1:30"));
        assert!(!address.assign_from_ip_literal(" 192.168.0.1 "));
        assert!(!address.assign_from_ip_literal("[::1]"));
    }

    #[test]
    fn assign_from_ip_literal_reset_on_failure() {
        let _serial = crate::test_serial();
        let mut address = IPAddress::ipv6_localhost();
        assert!(address.is_valid());
        assert!(!address.empty());
        assert!(!address.assign_from_ip_literal("bad value"));
        assert!(!address.is_valid());
        assert!(address.empty());
    }

    #[test]
    fn assign_from_ip_literal_ipv4() {
        let _serial = crate::test_serial();
        let mut address = IPAddress::default();
        assert!(address.assign_from_ip_literal("192.168.0.1"));
        assert_eq!("192,168,0,1", dump_ip_address(&address));
        assert_eq!("192.168.0.1", address.to_string());
    }

    #[test]
    fn assign_from_ip_literal_ipv6() {
        let _serial = crate::test_serial();
        let mut address = IPAddress::default();
        assert!(address.assign_from_ip_literal("1:abcd::3:4:ff"));
        assert_eq!(
            "0,1,171,205,0,0,0,0,0,0,0,3,0,4,0,255",
            dump_ip_address(&address)
        );
        assert_eq!("1:abcd::3:4:ff", address.to_string());
    }

    #[test]
    fn is_equal() {
        let _serial = crate::test_serial();
        let ip_address1 = ip("127.0.0.1");
        let ip_address2 = ip("2001:db8:0::42");
        let ip_address3 = ip("127.0.0.1");
        assert!(ip_address1 != ip_address2);
        assert!(ip_address1 == ip_address3);
    }

    #[test]
    fn less_than() {
        let _serial = crate::test_serial();
        let ip_address1 = ip("127.0.0.1");
        let ip_address2 = ip("2001:db8:0::42");
        assert!(ip_address1 < ip_address2);
        assert!(ip_address2 >= ip_address1);
        let ip_address3 = ip("127.0.0.1");
        assert!(ip_address1 >= ip_address3);
        assert!(ip_address3 >= ip_address1);
        let ip_address4 = ip("128.0.0.0");
        assert!(ip_address1 < ip_address4);
        assert!(ip_address4 >= ip_address1);
    }

    #[test]
    fn convert_ipv4_to_ipv4_mapped_ipv6_text() {
        let _serial = crate::test_serial();
        let ipv4_address = IPAddress::from_ipv4(192, 168, 0, 1);
        let ipv6_address = convert_ipv4_to_ipv4_mapped_ipv6(&ipv4_address).unwrap_or_default();
        assert_eq!(
            "0,0,0,0,0,0,0,0,0,0,255,255,192,168,0,1",
            dump_ip_address(&ipv6_address)
        );
        assert_eq!("::ffff:c0a8:1", ipv6_address.to_string());
    }

    #[test]
    fn convert_ipv4_mapped_ipv6_to_ipv4_text() {
        let _serial = crate::test_serial();
        let ipv4mapped_address = ip("::ffff:c0a8:1");
        let expected = IPAddress::from_ipv4(192, 168, 0, 1);
        let result = convert_ipv4_mapped_ipv6_to_ipv4(&ipv4mapped_address).unwrap_or_default();
        assert_eq!(expected, result);
    }

    #[test]
    fn ip_address_matches_prefix_table() {
        let _serial = crate::test_serial();
        let tests: &[(&str, usize, &str, bool)] = &[
            ("10.10.1.32", 27, "10.10.1.44", true),
            ("10.10.1.32", 27, "10.10.1.90", false),
            ("2001:db8::", 32, "2001:DB8:3:4::5", true),
            ("2001:db8::", 32, "2001:c8::", false),
            ("2001:db8::", 33, "192.168.0.1", false),
            ("::ffff:192.168.0.1", 112, "192.168.33.77", true),
            ("10.11.33.44", 16, "::ffff:0a0b:89", true),
            ("10.11.33.44", 16, "::ffff:10.12.33.44", false),
        ];
        for (cidr_literal, prefix_length_in_bits, ip_literal, expected) in tests {
            let ip_address = ip(ip_literal);
            let ip_prefix = ip(cidr_literal);
            assert_eq!(
                *expected,
                ip_address_matches_prefix(&ip_address, &ip_prefix, *prefix_length_in_bits),
                "{cidr_literal}, {ip_literal}"
            );
        }
    }

    #[test]
    fn parse_cidr_block_invalid() {
        let _serial = crate::test_serial();
        let bad_literals = [
            "foobar",
            "",
            "192.168.0.1",
            "::1",
            "/",
            "/1",
            "1",
            "192.168.1.1/-1",
            "192.168.1.1/33",
            "::1/-3",
            "a::3/129",
            "::1/x",
            "192.168.0.1//11",
            "192.168.1.1/+1",
            "192.168.1.1/ +1",
            "192.168.1.1/",
        ];
        for bad_literal in bad_literals {
            let mut ip_address = IPAddress::default();
            let mut prefix_length_in_bits = 0usize;
            assert!(!parse_cidr_block(
                bad_literal,
                &mut ip_address,
                &mut prefix_length_in_bits
            ));
        }
    }

    #[test]
    fn parse_cidr_block_valid() {
        let _serial = crate::test_serial();
        let mut ip_address = IPAddress::default();
        let mut prefix_length_in_bits = 0usize;
        assert!(parse_cidr_block(
            "192.168.0.1/11",
            &mut ip_address,
            &mut prefix_length_in_bits
        ));
        assert_eq!("192,168,0,1", dump_ip_address(&ip_address));
        assert_eq!(11, prefix_length_in_bits);

        assert!(parse_cidr_block(
            "::ffff:192.168.0.1/112",
            &mut ip_address,
            &mut prefix_length_in_bits
        ));
        assert_eq!(
            "0,0,0,0,0,0,0,0,0,0,255,255,192,168,0,1",
            dump_ip_address(&ip_address)
        );
        assert_eq!(112, prefix_length_in_bits);

        assert!(parse_cidr_block(
            "192.168.0.1/32",
            &mut ip_address,
            &mut prefix_length_in_bits
        ));
        assert_eq!("192,168,0,1", dump_ip_address(&ip_address));
        assert_eq!(32, prefix_length_in_bits);

        assert!(parse_cidr_block(
            "::1/128",
            &mut ip_address,
            &mut prefix_length_in_bits
        ));
        assert_eq!(
            "0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,1",
            dump_ip_address(&ip_address)
        );
        assert_eq!(128, prefix_length_in_bits);
    }

    #[test]
    fn parse_cidr_block_non_standard_url_format_invalid() {
        let _serial = crate::test_serial();
        let bad_literals = [
            "foobar",
            "",
            "192.168.0.1",
            "::1",
            "/",
            "/1",
            "1",
            "192.168.1.1/-1",
            "[192.168.1.1]/16",
            "::1/10",
        ];
        for bad_literal in bad_literals {
            let mut prefix_length_in_bits = 0usize;
            assert!(parse_cidr_block_non_standard_url_format(
                bad_literal,
                &mut prefix_length_in_bits
            )
            .is_none());
        }
    }

    #[test]
    fn parse_cidr_block_non_standard_url_format_valid() {
        let _serial = crate::test_serial();
        let mut prefix_length_in_bits = 0usize;
        let ip_address =
            parse_cidr_block_non_standard_url_format("192.168.0.1/11", &mut prefix_length_in_bits);
        let Some(ip_address) = ip_address else {
            panic!("expected an address");
        };
        assert_eq!("192,168,0,1", dump_ip_address(&ip_address));
        assert_eq!(11, prefix_length_in_bits);

        let ip_address = parse_cidr_block_non_standard_url_format(
            "[::ffff:192.168.0.1]/112",
            &mut prefix_length_in_bits,
        );
        let Some(ip_address) = ip_address else {
            panic!("expected an address");
        };
        assert_eq!(
            "0,0,0,0,0,0,0,0,0,0,255,255,192,168,0,1",
            dump_ip_address(&ip_address)
        );
        assert_eq!(112, prefix_length_in_bits);
    }

    #[test]
    fn parse_url_hostname_to_address_fail_parse() {
        let _serial = crate::test_serial();
        let mut address = IPAddress::default();
        assert!(!parse_url_hostname_to_address("bad value", &mut address));
        assert!(!parse_url_hostname_to_address("bad:value", &mut address));
        assert!(!parse_url_hostname_to_address("", &mut address));
        assert!(!parse_url_hostname_to_address(
            "192.168.0.1:30",
            &mut address
        ));
        assert!(!parse_url_hostname_to_address(
            " 192.168.0.1 ",
            &mut address
        ));
        assert!(!parse_url_hostname_to_address("::1", &mut address));
        assert!(!parse_url_hostname_to_address(
            "[192.169.0.1]",
            &mut address
        ));
        assert!(!parse_url_hostname_to_address("[]", &mut address));
    }

    #[test]
    fn parse_url_hostname_to_address_ipv4() {
        let _serial = crate::test_serial();
        let mut address = IPAddress::default();
        assert!(parse_url_hostname_to_address("192.168.0.1", &mut address));
        assert_eq!("192,168,0,1", dump_ip_address(&address));
        assert_eq!("192.168.0.1", address.to_string());
    }

    #[test]
    fn parse_url_hostname_to_address_ipv6() {
        let _serial = crate::test_serial();
        let mut address = IPAddress::default();
        assert!(parse_url_hostname_to_address(
            "[1:abcd::3:4:ff]",
            &mut address
        ));
        assert_eq!(
            "0,1,171,205,0,0,0,0,0,0,0,3,0,4,0,255",
            dump_ip_address(&address)
        );
        assert_eq!("1:abcd::3:4:ff", address.to_string());
    }

    #[test]
    fn ip_address_starts_with_prefixes() {
        let _serial = crate::test_serial();
        let ipv4_address = IPAddress::from_ipv4(192, 168, 10, 5);
        assert!(ip_address_starts_with(&ipv4_address, &[192, 168, 10]));
        assert!(ip_address_starts_with(&ipv4_address, &[192, 168, 10, 5]));
        assert!(!ip_address_starts_with(&ipv4_address, &[192, 168, 10, 10]));
        assert!(!ip_address_starts_with(
            &ipv4_address,
            &[192, 168, 10, 10, 0]
        ));

        let ipv6_address = ip("2a00:1450:400c:c09::64");
        assert!(ip_address_starts_with(
            &ipv6_address,
            &[42, 0, 20, 80, 64, 12, 12, 9]
        ));
        assert!(!ip_address_starts_with(
            &ipv6_address,
            &[41, 0, 20, 80, 64, 12, 12, 9, 0, 0, 0, 0, 0, 0, 100]
        ));
        assert!(ip_address_starts_with(
            &ipv6_address,
            &[42, 0, 20, 80, 64, 12, 12, 9, 0, 0, 0, 0, 0, 0, 0, 100]
        ));
        assert!(!ip_address_starts_with(
            &ipv6_address,
            &[42, 0, 20, 80, 64, 12, 12, 9, 0, 0, 0, 0, 0, 0, 0, 0]
        ));
        assert!(!ip_address_starts_with(
            &ipv6_address,
            &[42, 0, 20, 80, 64, 12, 12, 9, 0, 0, 0, 0, 0, 0, 0, 0, 10]
        ));
    }

    #[test]
    fn is_link_local() {
        let _serial = crate::test_serial();
        for literal in [
            "169.254.0.0",
            "169.254.100.1",
            "::ffff:169.254.0.0",
            "::ffff:169.254.100.1",
            "fe80::1",
            "fe81::1",
        ] {
            assert!(ip(literal).is_link_local(), "{literal}");
        }
        for literal in [
            "170.254.0.0",
            "169.255.0.0",
            "::169.254.0.0",
            "::fffe:169.254.0.0",
            "::ffff:169.255.0.0",
            "fec0::1",
        ] {
            assert!(!ip(literal).is_link_local(), "{literal}");
        }
    }

    #[test]
    fn is_unique_local_ipv6() {
        let _serial = crate::test_serial();
        for literal in ["fc00::1", "fc80::1", "fd00::1"] {
            assert!(ip(literal).is_unique_local_ipv6(), "{literal}");
        }
        for literal in ["fe00::1", "ff00::1", "252.0.0.1"] {
            assert!(!ip(literal).is_unique_local_ipv6(), "{literal}");
        }
    }

    #[test]
    fn extract_pref64_cases() {
        let _serial = crate::test_serial();
        let cases: &[(&[u8], Dns64PrefixLength)] = &[
            (
                &[0, 100, 255, 155, 0, 0, 0, 0, 0, 0, 0, 0, 192, 0, 0, 170],
                Dns64PrefixLength::K96Bit,
            ),
            (
                &[0, 100, 255, 155, 0, 0, 0, 0, 0, 0, 0, 0, 192, 0, 0, 171],
                Dns64PrefixLength::K96Bit,
            ),
            (
                &[32, 1, 13, 184, 1, 34, 3, 68, 0, 0, 0, 0, 192, 0, 0, 170],
                Dns64PrefixLength::K96Bit,
            ),
            (
                &[32, 1, 13, 184, 1, 34, 3, 68, 0, 192, 0, 0, 170, 0, 0, 0],
                Dns64PrefixLength::K64Bit,
            ),
            (
                &[32, 1, 13, 184, 1, 34, 3, 68, 0, 192, 0, 0, 171, 0, 0, 0],
                Dns64PrefixLength::K64Bit,
            ),
            (
                &[32, 1, 13, 184, 1, 34, 3, 192, 0, 0, 0, 170, 0, 0, 0, 0],
                Dns64PrefixLength::K56Bit,
            ),
            (
                &[32, 1, 13, 184, 1, 34, 3, 192, 0, 0, 0, 171, 0, 0, 0, 0],
                Dns64PrefixLength::K56Bit,
            ),
            (
                &[32, 1, 13, 184, 1, 34, 192, 0, 0, 0, 170, 0, 0, 0, 0, 0],
                Dns64PrefixLength::K48Bit,
            ),
            (
                &[32, 1, 13, 184, 1, 34, 192, 0, 0, 0, 171, 0, 0, 0, 0, 0],
                Dns64PrefixLength::K48Bit,
            ),
            (
                &[32, 1, 13, 184, 1, 192, 0, 0, 0, 170, 0, 0, 0, 0, 0, 0],
                Dns64PrefixLength::K40Bit,
            ),
            (
                &[32, 1, 13, 184, 1, 192, 0, 0, 0, 171, 0, 0, 0, 0, 0, 0],
                Dns64PrefixLength::K40Bit,
            ),
            (
                &[32, 1, 13, 184, 192, 0, 0, 170, 0, 0, 0, 0, 0, 0, 0, 0],
                Dns64PrefixLength::K32Bit,
            ),
            (
                &[32, 1, 13, 184, 192, 0, 0, 171, 0, 0, 0, 0, 0, 0, 0, 0],
                Dns64PrefixLength::K32Bit,
            ),
        ];
        for (bytes, expected) in cases {
            let address = IPAddress::new(bytes);
            assert_eq!(*expected, extract_pref64_from_ipv4only_arpa_aaaa(&address));
        }
    }

    #[test]
    fn convert_ipv4_to_ipv4_embedded_ipv6_cases() {
        let _serial = crate::test_serial();
        let ipv4_address = IPAddress::from_ipv4(192, 0, 2, 33);

        let wkp = IPAddress::new(&[0, 100, 255, 155, 0, 0, 0, 0, 0, 0, 0, 0, 192, 0, 0, 170]);
        let converted =
            convert_ipv4_to_ipv4_embedded_ipv6(&ipv4_address, &wkp, Dns64PrefixLength::K96Bit);
        assert_eq!(
            "0,100,255,155,0,0,0,0,0,0,0,0,192,0,2,33",
            dump_ip_address(&converted)
        );
        assert_eq!("64:ff9b::c000:221", converted.to_string());

        let prefix96 = IPAddress::new(&[32, 1, 13, 184, 1, 34, 3, 68, 0, 0, 0, 0, 0, 0, 0, 0]);
        let converted =
            convert_ipv4_to_ipv4_embedded_ipv6(&ipv4_address, &prefix96, Dns64PrefixLength::K96Bit);
        assert_eq!(
            "32,1,13,184,1,34,3,68,0,0,0,0,192,0,2,33",
            dump_ip_address(&converted)
        );
        assert_eq!("2001:db8:122:344::c000:221", converted.to_string());

        let converted =
            convert_ipv4_to_ipv4_embedded_ipv6(&ipv4_address, &prefix96, Dns64PrefixLength::K64Bit);
        assert_eq!(
            "32,1,13,184,1,34,3,68,0,192,0,2,33,0,0,0",
            dump_ip_address(&converted)
        );
        assert_eq!("2001:db8:122:344:c0:2:2100:0", converted.to_string());

        let prefix56 = IPAddress::new(&[32, 1, 13, 184, 1, 34, 3, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let converted =
            convert_ipv4_to_ipv4_embedded_ipv6(&ipv4_address, &prefix56, Dns64PrefixLength::K56Bit);
        assert_eq!(
            "32,1,13,184,1,34,3,192,0,0,2,33,0,0,0,0",
            dump_ip_address(&converted)
        );
        assert_eq!("2001:db8:122:3c0:0:221::", converted.to_string());

        let prefix48 = IPAddress::new(&[32, 1, 13, 184, 1, 34, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let converted =
            convert_ipv4_to_ipv4_embedded_ipv6(&ipv4_address, &prefix48, Dns64PrefixLength::K48Bit);
        assert_eq!(
            "32,1,13,184,1,34,192,0,0,2,33,0,0,0,0,0",
            dump_ip_address(&converted)
        );
        assert_eq!("2001:db8:122:c000:2:2100::", converted.to_string());

        let prefix40 = IPAddress::new(&[32, 1, 13, 184, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let converted =
            convert_ipv4_to_ipv4_embedded_ipv6(&ipv4_address, &prefix40, Dns64PrefixLength::K40Bit);
        assert_eq!(
            "32,1,13,184,1,192,0,2,0,33,0,0,0,0,0,0",
            dump_ip_address(&converted)
        );
        assert_eq!("2001:db8:1c0:2:21::", converted.to_string());

        let prefix32 = IPAddress::new(&[32, 1, 13, 184, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let converted =
            convert_ipv4_to_ipv4_embedded_ipv6(&ipv4_address, &prefix32, Dns64PrefixLength::K32Bit);
        assert_eq!(
            "32,1,13,184,192,0,2,33,0,0,0,0,0,0,0,0",
            dump_ip_address(&converted)
        );
        assert_eq!("2001:db8:c000:221::", converted.to_string());
    }

    #[test]
    fn roundtrip_address_through_value() {
        let _serial = crate::test_serial();
        let address = IPAddress::from_ipv4(1, 2, 3, 4);
        assert!(address.is_valid());
        let value = address.to_value();
        assert_eq!(IPAddress::from_value(&value), Some(address));
    }

    #[test]
    fn from_garbage_value() {
        let _serial = crate::test_serial();
        let value = Value::Int(123);
        assert_eq!(IPAddress::from_value(&value), None);
    }

    #[test]
    fn from_invalid_value() {
        let _serial = crate::test_serial();
        let value = Value::String("1.2.3.4.5".to_string());
        assert_eq!(IPAddress::from_value(&value), None);
    }

    #[test]
    fn ipv4_mask() {
        let _serial = crate::test_serial();
        let mut mask = IPAddress::default();
        assert!(!IPAddress::create_ipv4_mask(
            &mut mask,
            IPAddress::IPV6_ADDRESS_SIZE * 8
        ));
        assert!(!IPAddress::create_ipv4_mask(
            &mut mask,
            (IPAddress::IPV4_ADDRESS_SIZE + 1) * 8
        ));
        assert!(!IPAddress::create_ipv4_mask(
            &mut mask,
            IPAddress::IPV4_ADDRESS_SIZE * 8 + 1
        ));
        assert!(IPAddress::create_ipv4_mask(
            &mut mask,
            IPAddress::IPV4_ADDRESS_SIZE * 8
        ));
        assert_eq!("255.255.255.255", mask.to_string());
        for (bits, text) in [
            (31, "255.255.255.254"),
            (24, "255.255.255.0"),
            (23, "255.255.254.0"),
            (18, "255.255.192.0"),
            (16, "255.255.0.0"),
            (8, "255.0.0.0"),
            (1, "128.0.0.0"),
            (0, "0.0.0.0"),
        ] {
            assert!(IPAddress::create_ipv4_mask(&mut mask, bits));
            assert_eq!(text, mask.to_string());
        }
    }

    #[test]
    fn ipv6_mask() {
        let _serial = crate::test_serial();
        let mut mask = IPAddress::default();
        assert!(!IPAddress::create_ipv6_mask(
            &mut mask,
            IPAddress::IPV6_ADDRESS_SIZE * 8 + 1
        ));
        assert!(IPAddress::create_ipv6_mask(
            &mut mask,
            IPAddress::IPV6_ADDRESS_SIZE * 8
        ));
        assert_eq!("ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff", mask.to_string());
        for (bits, text) in [
            (112, "ffff:ffff:ffff:ffff:ffff:ffff:ffff:0"),
            (32, "ffff:ffff::"),
            (1, "8000::"),
            (0, "::"),
        ] {
            assert!(IPAddress::create_ipv6_mask(&mut mask, bits));
            assert_eq!(text, mask.to_string());
        }
    }

    #[test]
    fn verify_ip_address_created_at_compile_time() {
        let _serial = crate::test_serial();
        // The C++ builds these at compile time with `constexpr`.
        let ipv4 = ip("192.168.2.3");
        assert_eq!(ipv4.bytes().span(), [192u8, 168, 2, 3]);
        let ipv6 = ip("2001:0700:0300:1800::000f");
        assert_eq!(
            ipv6.bytes().span(),
            [0x20u8, 0x01, 0x07, 0x00, 0x03, 0x00, 0x18, 0x00, 0, 0, 0, 0, 0, 0, 0, 0x0f]
        );
    }

    #[test]
    fn common_prefix_length_cases() {
        let _serial = crate::test_serial();
        let ipv4_1 = IPAddress::from_ipv4(192, 168, 0, 1);
        assert_eq!(32, common_prefix_length(&ipv4_1, &ipv4_1));
        let ipv4_2 = IPAddress::from_ipv4(192, 168, 0, 2);
        assert_eq!(30, common_prefix_length(&ipv4_1, &ipv4_2));
        let ipv6_1 = ip("2001:db8::1");
        assert_eq!(128, common_prefix_length(&ipv6_1, &ipv6_1));
        let ipv6_2 = ip("2001:db8::2");
        assert_eq!(126, common_prefix_length(&ipv6_1, &ipv6_2));
    }
}
