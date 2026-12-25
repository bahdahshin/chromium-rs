// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/dns/dns_names_util.h` and `.cc`: converting, validating and
//! comparing DNS names.
//!
//! Dotted names are `&str`. Names in network wire format are bytes, and the
//! functions that read them take `&[u8]` or a [`Reader`]. A name read from the
//! wire may hold any bytes, so [`network_to_dotted_name`] returns `Vec<u8>`.

use std::cmp::Ordering;

use chromium_base::bytes::Reader;
use net_base_s1::ip_address::{parse_url_hostname_to_address, IPAddress};
use net_base_s1::url_util::{host_string_is_localhost, is_canonicalized_host_compliant};
use third_party_api::icu::Idna;
use url_4::component::Component;
use url_s1::url_canon::{CanonHostInfo, CanonOutput, Family};
use url_s3::url_canon_host::canonicalize_host_verbose;

// The DNS limits of `net/dns/public/dns_protocol.h`. That file is not ported
// yet, so the values are repeated here.
/// `dns_protocol::kMaxNameLength`.
const MAX_NAME_LENGTH: usize = 255;
/// `dns_protocol::kMaxLabelLength`.
const MAX_LABEL_LENGTH: usize = 63;
/// `dns_protocol::kLabelMask`.
const LABEL_MASK: u8 = 0xc0;
/// `dns_protocol::kLabelPointer`.
const LABEL_POINTER: u8 = 0xc0;

/// Returns true iff `dotted_form_name` is acceptable to be encoded as a DNS
/// name. That is, it is non-empty and fits the size limitations. It must also
/// match the structure of dot-separated labels, each non-empty and within the
/// size limitations, with an optional dot at the end.
///
/// No validation is done of the characters within a label. See
/// [`is_canonicalized_host_compliant`] for that.
pub fn is_valid_dns_name(dotted_form_name: &str) -> bool {
    dotted_name_to_network(dotted_form_name, false).is_some()
}

/// Like [`is_valid_dns_name`], but also rejects IP addresses (with or without
/// brackets) and localhost, as such names are not suitable for DNS queries or
/// record names.
pub fn is_valid_dns_record_name(dotted_form_name: &str) -> bool {
    let mut ip_address = IPAddress::default();
    is_valid_dns_name(dotted_form_name)
        && !host_string_is_localhost(dotted_form_name)
        && !ip_address.assign_from_ip_literal(dotted_form_name)
        && !parse_url_hostname_to_address(dotted_form_name, &mut ip_address)
}

/// Converts a dotted-form DNS name to network wire format. Returns `None` if
/// the input cannot be converted (see [`is_valid_dns_name`]). If
/// `require_valid_internet_hostname` is true, also returns `None` unless the
/// input is a valid internet hostname (see [`is_canonicalized_host_compliant`]).
pub fn dotted_name_to_network(
    dotted_form_name: &str,
    require_valid_internet_hostname: bool,
) -> Option<Vec<u8>> {
    // The full check of `IsCanonicalizedHostCompliant()` is stricter than the
    // checks below, so it is done first.
    if require_valid_internet_hostname && !is_canonicalized_host_compliant(dotted_form_name) {
        return None;
    }

    let bytes = dotted_form_name.as_bytes();
    let mut name: Vec<u8> = Vec::with_capacity(MAX_NAME_LENGTH);

    let mut iter = 0usize;
    while iter < bytes.len() {
        let pos = bytes[iter..]
            .iter()
            .position(|&b| b == b'.')
            .map_or(bytes.len(), |offset| iter + offset);
        let labellen = pos - iter;
        // Empty labels are not allowed (http://crbug.com/456391).
        if labellen == 0 {
            return None;
        }
        // The `2` counts the length byte and the terminating zero byte.
        if name.len() + labellen + 2 > MAX_NAME_LENGTH || labellen > MAX_LABEL_LENGTH {
            return None;
        }
        // `labellen` is at most 63 here, so the cast is exact.
        name.push(labellen as u8);
        name.extend_from_slice(&bytes[iter..pos]);
        if pos == bytes.len() {
            break;
        }
        iter = pos + 1;
    }

    // Empty names, such as "" and ".", are not valid.
    if name.is_empty() {
        return None;
    }
    // The root label, of length zero.
    name.push(0);
    Some(name)
}

/// Converts a domain in DNS wire format to a dotted string, without the dot at
/// the end. Returns `None` on malformed input.
///
/// If `require_complete` is true, input is malformed if it has no terminating
/// zero-length label. If false, the standard terminating label is assumed.
///
/// DNS name compression (RFC 1035, section 4.1.4) is malformed here. To read a
/// compressed name from a DNS message, use `DnsRecordParser::ReadName()`.
///
/// The labels may hold any bytes, so the result is bytes, not a string.
pub fn network_to_dotted_name(span: &[u8], require_complete: bool) -> Option<Vec<u8>> {
    network_to_dotted_name_from_reader(&mut Reader::new(span), require_complete)
}

/// Like [`network_to_dotted_name`], but reads from `reader`. On success the
/// reader is left after the name. On failure its position is not defined.
pub fn network_to_dotted_name_from_reader(
    reader: &mut Reader<'_>,
    require_complete: bool,
) -> Option<Vec<u8>> {
    let mut ret: Vec<u8> = Vec::new();
    let mut octets_read: usize = 0;
    while !reader.remaining().is_empty() {
        // Compression is not allowed: it needs the context of a whole message.
        if reader.remaining()[0] & LABEL_MASK == LABEL_POINTER {
            return None;
        }

        let mut label: &[u8] = &[];
        if !read_u8_length_prefixed(reader, &mut label) {
            return None;
        }

        // The final zero-length label is not counted against the limit.
        if !label.is_empty() {
            octets_read += label.len() + 1;
        }

        if label.len() > MAX_LABEL_LENGTH {
            return None;
        }
        if octets_read > MAX_NAME_LENGTH {
            return None;
        }

        if label.is_empty() {
            return Some(ret);
        }

        if !ret.is_empty() {
            ret.push(b'.');
        }
        ret.extend_from_slice(label);
    }

    if require_complete {
        return None;
    }

    // Without the terminating label there is nothing more to check against the
    // limit, as that label does not count.
    Some(ret)
}

/// Reads a length-prefixed region: a one-byte big-endian length `L`, then `L`
/// bytes. On success `out` is set to those `L` bytes, and the reader is moved
/// past them. Fails if the length cannot be read or is more than the bytes
/// remaining. On failure the reader stays where it was.
pub fn read_u8_length_prefixed<'a>(reader: &mut Reader<'a>, out: &mut &'a [u8]) -> bool {
    let mut inner = reader.clone();
    let Some(len) = inner.u8() else {
        return false;
    };
    let Some(bytes) = inner.read(usize::from(len)) else {
        return false;
    };
    *out = bytes;
    *reader = inner;
    true
}

/// Like [`read_u8_length_prefixed`], with a two-byte big-endian length.
pub fn read_u16_length_prefixed<'a>(reader: &mut Reader<'a>, out: &mut &'a [u8]) -> bool {
    let mut inner = reader.clone();
    let Some(len) = inner.u16_be() else {
        return false;
    };
    let Some(bytes) = inner.read(usize::from(len)) else {
        return false;
    };
    *out = bytes;
    *reader = inner;
    true
}

/// Canonicalizes `name` as a URL hostname if it can. If it cannot (typically
/// because it is not a valid URL hostname), returns `name` unchanged, since it
/// may still be a valid DNS name.
///
/// `idna` is the IDNA service that `url::CanonicalizeHostVerbose` gets from
/// ICU in C++.
pub fn url_canonicalize_name_if_able(idna: &dyn Idna, name: &str) -> String {
    let bytes = name.as_bytes();
    let mut output = CanonOutput::new();
    let mut host_info = CanonHostInfo::default();
    canonicalize_host_verbose(
        idna,
        bytes,
        &Component::new(0, bytes.len() as i32),
        &mut output,
        &mut host_info,
    );

    if host_info.family == Family::Broken {
        return name.to_string();
    }

    let canonicalized = output.data().get(..output.length()).unwrap_or(&[]);
    String::from_utf8_lossy(canonicalized).into_owned()
}

/// `std::map`-compatible comparison of two domain names, in dotted or wire
/// format. Names compare case-insensitively for ASCII.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DomainNameComparator;

impl DomainNameComparator {
    /// True iff `lhs` is before `rhs` in the strict weak ordering.
    ///
    /// This works for dotted and wire names. Valid wire names have labels of
    /// at most 63 bytes, so a length byte is never a capital letter ('A' is
    /// 65) and cannot change the order.
    pub fn less(&self, lhs: &[u8], rhs: &[u8]) -> bool {
        compare_case_insensitive_ascii(lhs, rhs) == Ordering::Less
    }
}

/// `base::CompareCaseInsensitiveASCII`. Bytes are compared as unsigned values
/// after ASCII lowercasing. If one is a prefix of the other, the shorter one
/// comes first.
fn compare_case_insensitive_ascii(a: &[u8], b: &[u8]) -> Ordering {
    for (&x, &y) in a.iter().zip(b.iter()) {
        let lower_a = x.to_ascii_lowercase();
        let lower_b = y.to_ascii_lowercase();
        if lower_a != lower_b {
            return lower_a.cmp(&lower_b);
        }
    }
    a.len().cmp(&b.len())
}
