// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/crl_set.{h,cc}`: a CRLSet lists revoked serial numbers of
//! certificates, by the SHA-256 of the SubjectPublicKeyInfo of their issuer. It
//! also lists blocked SPKIs, limited subjects and interception keys.
//!
//! The C++ global feature state is passed in as a [`FeatureList`]. Every function
//! that hashes takes a [`Primitives`] for the SHA-256 that BoringSSL does in C++.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::strings::base64_decode;
use chromium_base::time::Clock;
use chromium_base::value::{Dict, JsonOptions, List, Value};
use crypto_s1::primitives::Primitives;
use crypto_s1::sha2::sha256_hash;
use net_base_s3::features::CRL_SET_COMPACT_SERIALS;

use crate::cert_verify_proc_blocklist::{KNOWN_INTERCEPTION_LIST, SPKI_BLOCK_LIST};

/// `CRLSet::Result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrlSetResult {
    /// The certificate should be rejected.
    Revoked,
    /// The CRL for the certificate is not included in the set.
    Unknown,
    /// The certificate is not listed.
    Good,
}

/// `CRLSet::kMaxInlineSerialLength`. Serials of up to this many bytes are kept in
/// [`CompactSerials`] entries, and longer ones in its overflow list.
pub const MAX_INLINE_SERIAL_LENGTH: usize = 20;

/// The length of a SHA-256 hash, `SHA256HashValue`.
const SHA256_LENGTH: usize = 32;

/// `kCurrentFileVersion`: the version of the file format that is implemented.
const CURRENT_FILE_VERSION: i32 = 0;

/// The most serials that one issuer record may hold (`num_serials` sanity check).
const MAX_SERIALS_PER_RECORD: u32 = 32 * 1024 * 1024;

/// One entry of [`CompactSerials`]: `[length byte][serial bytes, zero padded]`.
pub type CompactEntry = [u8; MAX_INLINE_SERIAL_LENGTH + 1];

/// `CRLSet::CRLList`: revoked serial numbers by issuer SPKI hash.
pub type CrlList = HashMap<Vec<u8>, Vec<Vec<u8>>>;

/// `CRLSet::CompactSerials`: the serials of one issuer, stored compactly.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompactSerials {
    /// Sorted, without duplicates (`base::flat_set`).
    pub entries: BTreeSet<CompactEntry>,
    /// Serials longer than [`MAX_INLINE_SERIAL_LENGTH`], in file order.
    pub overflow: Vec<Vec<u8>>,
}

impl CompactSerials {
    /// `CompactSerials(entries, overflow)`. The entries are sorted and de-duplicated.
    pub fn new(entries: Vec<CompactEntry>, overflow: Vec<Vec<u8>>) -> Self {
        Self {
            entries: entries.into_iter().collect(),
            overflow,
        }
    }

    /// `CompactSerials::MakeEntry`. The serial must have at most
    /// [`MAX_INLINE_SERIAL_LENGTH`] bytes (`DCHECK_LE`).
    pub fn make_entry(serial: &[u8]) -> CompactEntry {
        debug_assert!(serial.len() <= MAX_INLINE_SERIAL_LENGTH);
        let mut entry = [0u8; MAX_INLINE_SERIAL_LENGTH + 1];
        entry[0] = serial.len() as u8;
        for (dst, src) in entry[1..].iter_mut().zip(serial) {
            *dst = *src;
        }
        entry
    }

    /// `CompactSerials::Contains`.
    pub fn contains(&self, serial: &[u8]) -> bool {
        if serial.len() > MAX_INLINE_SERIAL_LENGTH {
            return self.overflow.iter().any(|s| s.as_slice() == serial);
        }
        self.entries.contains(&Self::make_entry(serial))
    }

    /// `CompactSerials::size`: the entries plus the overflow serials.
    pub fn size(&self) -> usize {
        self.entries.len() + self.overflow.len()
    }
}

/// `CRLSet`. Built by [`CrlSet::parse`] or the testing constructors, and shared
/// through an `Arc`.
#[derive(Clone, Debug, Default)]
pub struct CrlSet {
    sequence: u32,
    /// Seconds since the Unix epoch after which the set is stale, or 0.
    not_after: u64,
    /// Whether serials are stored in `compact_crls` (true) or `crls` (false).
    use_compact_serials: bool,
    /// Revoked serial numbers by issuer SPKI hash, when not compact.
    crls: CrlList,
    /// The same information as `crls`, when compact.
    compact_crls: HashMap<[u8; SHA256_LENGTH], CompactSerials>,
    /// Sorted SHA-256 hashes of SPKIs that are blocked everywhere.
    blocked_spkis: Vec<Vec<u8>>,
    /// Sorted SHA-256 hashes of SPKIs known to be used for interception.
    known_interception_spkis: Vec<Vec<u8>>,
    /// Subject hash (SHA-256 of the DER name) to the allowed SPKI hashes.
    limited_subjects: HashMap<Vec<u8>, Vec<Vec<u8>>>,
}

/// `CRLSet::Parse`'s header. The format is documented in the C++ `crl_set.cc`.
type Header = Dict;

/// One issuer record of the file: its parent SPKI hash and serials.
struct CrlRecord<'a> {
    parent_spki_hash: [u8; SHA256_LENGTH],
    serials: Vec<&'a [u8]>,
}

/// `ReadHeader`. Reads the length prefix and the JSON header from `data`, and
/// moves `data` past them. Returns `None` if the header is missing, is not valid
/// UTF-8 JSON, or is not a dictionary.
fn read_header(data: &mut &[u8]) -> Option<Header> {
    // Assumes little-endian.
    let (&len_bytes, rest) = data.split_first_chunk::<2>()?;
    let header_len = usize::from(u16::from_le_bytes(len_bytes));
    if rest.len() < header_len {
        return None;
    }
    let (header_bytes, rest) = rest.split_at(header_len);
    *data = rest;

    let text = std::str::from_utf8(header_bytes).ok()?;
    let options = JsonOptions {
        trailing_commas: true,
        ..JsonOptions::default()
    };
    match Value::from_json_with(text, options)? {
        Value::Dict(dict) => Some(dict),
        _ => None,
    }
}

/// `FindString`: `None` if the key is missing or is not a string.
fn find_string<'a>(header: &'a Header, key: &str) -> Option<&'a str> {
    header.get(key)?.as_str()
}

/// `FindInt`: `None` if the key is missing or is not an integer.
fn find_int(header: &Header, key: &str) -> Option<i32> {
    match header.get(key)? {
        Value::Int(n) => Some(*n),
        _ => None,
    }
}

/// `FindDouble`: integers are accepted too.
fn find_double(header: &Header, key: &str) -> Option<f64> {
    header.get(key)?.as_double()
}

/// `FindList`: `None` if the key is missing or is not a list.
fn find_list<'a>(header: &'a Header, key: &str) -> Option<&'a List> {
    header.get(key)?.as_list()
}

/// `FindDict`: `None` if the key is missing or is not a dictionary.
fn find_dict<'a>(header: &'a Header, key: &str) -> Option<&'a Dict> {
    header.get(key)?.as_dict()
}

/// `ReadCRL`. Reads one (parent SPKI hash, serials) record from the start of
/// `data` and moves `data` past it. Returns `None` if the record is incomplete or
/// has too many serials. The serials are in file order.
///
/// The count is checked against the data before anything is stored, so a damaged
/// count cannot make the reader use more memory than the data it has.
fn read_crl<'a>(data: &mut &'a [u8]) -> Option<CrlRecord<'a>> {
    let (&parent_spki_hash, rest) = data.split_first_chunk::<SHA256_LENGTH>()?;
    let (&num_bytes, rest) = rest.split_first_chunk::<4>()?;
    // Assumes little endian.
    let num_serials = u32::from_le_bytes(num_bytes);
    if num_serials > MAX_SERIALS_PER_RECORD {
        return None;
    }

    let mut cursor = rest;
    let mut serials = Vec::new();
    for _ in 0..num_serials {
        let (&serial_length, after_length) = cursor.split_first()?;
        let serial_length = usize::from(serial_length);
        if after_length.len() < serial_length {
            return None;
        }
        let (serial, after) = after_length.split_at(serial_length);
        serials.push(serial);
        cursor = after;
    }
    *data = cursor;

    Some(CrlRecord {
        parent_spki_hash,
        serials,
    })
}

/// `CopyHashListFromHeader`. Parses the base64-encoded hashes under `key`.
/// Returns `None` on error. A missing key, or one that is not a list, is not an
/// error: it gives an empty list.
fn copy_hash_list_from_header(header: &Header, key: &str) -> Option<Vec<Vec<u8>>> {
    let Some(list) = find_list(header, key) else {
        return Some(Vec::new());
    };
    let mut out = Vec::with_capacity(list.len());
    for item in list {
        let Value::String(text) = item else {
            return None;
        };
        out.push(base64_decode(text)?);
    }
    Some(out)
}

/// `CopyHashToHashesMapFromHeader`. Parses the map under `key` from the
/// base64-encoded subject hash to the base64-encoded allowed SPKI hashes. Returns
/// `None` on error. A missing key, or one that is not a dictionary, is not an
/// error: it gives an empty map.
fn copy_hash_to_hashes_map_from_header(
    header: &Header,
    key: &str,
) -> Option<HashMap<Vec<u8>, Vec<Vec<u8>>>> {
    let Some(dict) = find_dict(header, key) else {
        return Some(HashMap::new());
    };
    let mut out = HashMap::new();
    for (subject_hash_text, value) in dict {
        let Value::List(allowed) = value else {
            return None;
        };
        let mut allowed_spkis = Vec::with_capacity(allowed.len());
        for item in allowed {
            let Value::String(text) = item else {
                return None;
            };
            allowed_spkis.push(base64_decode(text)?);
        }
        let subject_hash = base64_decode(subject_hash_text)?;
        out.insert(subject_hash, allowed_spkis);
    }
    Some(out)
}

/// `CRLSet::CompactSerials` for a DER-encoded element: `[tag][length][content]`,
/// with the long form of the length for 128 bytes and more.
fn der_tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    let len = content.len();
    if len < 0x80 {
        out.push(len as u8);
    } else {
        let significant: Vec<u8> = len
            .to_be_bytes()
            .into_iter()
            .skip_while(|&b| b == 0)
            .collect();
        out.push(0x80 | significant.len() as u8);
        out.extend_from_slice(&significant);
    }
    out.extend_from_slice(content);
    out
}

/// The DER X.501 name of one common name: `SEQUENCE { SET { SEQUENCE { OID
/// 2.5.4.3, UTF8String } } }`, as `CRLSet::ForTesting` builds it with BoringSSL.
fn der_common_name_subject(common_name: &str) -> Vec<u8> {
    // 2.5.4.3, the common name.
    let oid = der_tlv(0x06, &[0x55, 0x04, 0x03]);
    let name = der_tlv(0x0c, common_name.as_bytes());
    let attribute = der_tlv(0x30, &[oid, name].concat());
    let set = der_tlv(0x31, &attribute);
    der_tlv(0x30, &set)
}

impl CrlSet {
    /// `CRLSet::Parse`. Parses the bytes of a CRLSet file. On success returns the
    /// new set. Whether serials are stored compactly is decided here, from the
    /// [`CRL_SET_COMPACT_SERIALS`] feature in `features`.
    pub fn parse(data: &[u8], features: &FeatureList) -> Option<Arc<Self>> {
        let mut data = data;
        let header = read_header(&mut data)?;

        if find_string(&header, "ContentType") != Some("CRLSet") {
            return None;
        }
        if find_int(&header, "Version") != Some(CURRENT_FILE_VERSION) {
            return None;
        }
        let sequence = find_int(&header, "Sequence")?;

        // NotAfter is optional for now.
        let not_after = find_double(&header, "NotAfter").unwrap_or(0.0);
        if not_after < 0.0 {
            return None;
        }

        let mut crl_set = Self {
            // Negative values wrap, as `static_cast<uint32_t>` does.
            sequence: sequence as u32,
            // Truncates, as `static_cast<uint64_t>` does. Values out of
            // range saturate.
            not_after: not_after as u64,
            ..Self::default()
        };
        if !data.is_empty() {
            crl_set.use_compact_serials = features.is_enabled(&CRL_SET_COMPACT_SERIALS);
        }

        while !data.is_empty() {
            let record = read_crl(&mut data)?;
            if crl_set.use_compact_serials {
                let mut entries = Vec::new();
                let mut overflow = Vec::new();
                for serial in record.serials {
                    if serial.len() > MAX_INLINE_SERIAL_LENGTH {
                        overflow.push(serial.to_vec());
                    } else {
                        entries.push(CompactSerials::make_entry(serial));
                    }
                }
                crl_set.compact_crls.insert(
                    record.parent_spki_hash,
                    CompactSerials::new(entries, overflow),
                );
            } else {
                let serials = record.serials.iter().map(|s| s.to_vec()).collect();
                crl_set
                    .crls
                    .insert(record.parent_spki_hash.to_vec(), serials);
            }
        }

        crl_set.blocked_spkis = copy_hash_list_from_header(&header, "BlockedSPKIs")?;
        crl_set.limited_subjects = copy_hash_to_hashes_map_from_header(&header, "LimitedSubjects")?;
        crl_set.known_interception_spkis =
            copy_hash_list_from_header(&header, "KnownInterceptionSPKIs")?;
        let blocked_interception_spkis =
            copy_hash_list_from_header(&header, "BlockedInterceptionSPKIs")?;

        // The BlockedInterceptionSPKIs are in both lists. They are sent as a
        // separate list, so that less data goes over the wire.
        crl_set
            .blocked_spkis
            .extend(blocked_interception_spkis.iter().cloned());
        crl_set
            .known_interception_spkis
            .extend(blocked_interception_spkis);

        // The static block lists, from cert_verify_proc_blocklist.inc.
        crl_set
            .blocked_spkis
            .extend(SPKI_BLOCK_LIST.iter().map(|hash| hash.to_vec()));
        crl_set
            .known_interception_spkis
            .extend(KNOWN_INTERCEPTION_LIST.iter().map(|hash| hash.to_vec()));

        // Sort, as these are binary searched.
        crl_set.blocked_spkis.sort();
        crl_set.known_interception_spkis.sort();

        Some(Arc::new(crl_set))
    }

    /// `CRLSet::CheckSPKI`. Checks whether `spki_hash`, the SHA-256 of an SPKI, is
    /// blocked.
    pub fn check_spki(&self, spki_hash: &[u8]) -> CrlSetResult {
        if self
            .blocked_spkis
            .binary_search_by(|hash| hash.as_slice().cmp(spki_hash))
            .is_ok()
        {
            return CrlSetResult::Revoked;
        }
        CrlSetResult::Good
    }

    /// `CRLSet::CheckSerial`. Checks the DER-encoded `serial_number` against the
    /// serials of the issuer whose SPKI hash is `issuer_spki_hash`.
    pub fn check_serial(&self, serial_number: &[u8], issuer_spki_hash: &[u8]) -> CrlSetResult {
        // A negative serial number. The process that generates CRL sets rejects
        // certificates with negative serial numbers, so the status is unknown.
        if serial_number.first().is_some_and(|&b| b & 0x80 != 0) {
            return CrlSetResult::Unknown;
        }

        // Remove any leading zero bytes, keeping at least one byte.
        let mut serial = serial_number;
        while let Some((&0x00, rest)) = serial.split_first() {
            if rest.is_empty() {
                break;
            }
            serial = rest;
        }

        if self.use_compact_serials {
            let Ok(spki_hash) = <[u8; SHA256_LENGTH]>::try_from(issuer_spki_hash) else {
                return CrlSetResult::Unknown;
            };
            let Some(compact) = self.compact_crls.get(&spki_hash) else {
                return CrlSetResult::Unknown;
            };
            return if compact.contains(serial) {
                CrlSetResult::Revoked
            } else {
                CrlSetResult::Good
            };
        }

        let Some(issuer_serials) = self.crls.get(issuer_spki_hash) else {
            return CrlSetResult::Unknown;
        };
        if issuer_serials.iter().any(|s| s.as_slice() == serial) {
            return CrlSetResult::Revoked;
        }
        CrlSetResult::Good
    }

    /// `CRLSet::CheckSubject`. Checks the DER-encoded X.501 `encoded_subject` and
    /// the SPKI hash of its certificate. The subject is hashed with `primitives`.
    pub fn check_subject(
        &self,
        primitives: &dyn Primitives,
        encoded_subject: &[u8],
        spki_hash: &[u8],
    ) -> CrlSetResult {
        let digest = sha256_hash(primitives, encoded_subject);
        let Some(allowed) = self.limited_subjects.get(digest.as_slice()) else {
            return CrlSetResult::Good;
        };
        if allowed.iter().any(|allowed_hash| spki_hash == allowed_hash) {
            return CrlSetResult::Good;
        }
        CrlSetResult::Revoked
    }

    /// `CRLSet::IsKnownInterceptionKey`. Returns true if `spki_hash`, the SHA-256
    /// of an SPKI, is known to be used for interception.
    pub fn is_known_interception_key(&self, spki_hash: &[u8]) -> bool {
        self.known_interception_spkis
            .binary_search_by(|hash| hash.as_slice().cmp(spki_hash))
            .is_ok()
    }

    /// `CRLSet::IsExpired`. Returns true if the current time of `clock` is past the
    /// NotAfter time of the set.
    pub fn is_expired(&self, clock: &dyn Clock) -> bool {
        if self.not_after == 0 {
            return false;
        }
        let now = clock.now().to_time_t() as u64;
        now > self.not_after
    }

    /// `CRLSet::sequence`.
    pub fn sequence(&self) -> u32 {
        self.sequence
    }

    /// `CRLSet::CrlsForTesting`. Only valid when compact serials are disabled.
    ///
    /// # Panics
    ///
    /// Panics if compact serials are enabled (`CHECK`).
    pub fn crls_for_testing(&self) -> &CrlList {
        assert!(
            !self.use_compact_serials,
            "crls_for_testing needs non-compact serials"
        );
        &self.crls
    }

    /// `CRLSet::NumSerialsForTesting`: the number of revoked serials of the issuer,
    /// in either storage form.
    pub fn num_serials_for_testing(&self, issuer_spki_hash: &[u8]) -> usize {
        if self.use_compact_serials {
            let Ok(spki_hash) = <[u8; SHA256_LENGTH]>::try_from(issuer_spki_hash) else {
                return 0;
            };
            return self
                .compact_crls
                .get(&spki_hash)
                .map_or(0, CompactSerials::size);
        }
        self.crls.get(issuer_spki_hash).map_or(0, Vec::len)
    }

    /// `CRLSet::BuiltinCRLSet`. The default set, used when no set is available
    /// from the network. It holds the static block list.
    pub fn builtin_crl_set(features: &FeatureList) -> Option<Arc<Self>> {
        // A header of 49 bytes, in the format of `ReadHeader`.
        const BUILTIN: &[u8] = b"\x31\x00{\"ContentType\":\"CRLSet\",\"Sequence\":0,\"Version\":0}";
        Self::parse(BUILTIN, features)
    }

    /// `CRLSet::ForTesting`. Returns a set for tests. If `is_expired` is true,
    /// [`CrlSet::is_expired`] returns true for it. If `issuer_spki` is given, the
    /// set covers certificates issued by that SPKI. A non-empty `serial_number` (a
    /// DER-encoded serial) is revoked by `issuer_spki`. If `utf8_common_name` is not
    /// empty, certificates whose subject is only that common name are revoked,
    /// unless their SPKI hash is in `acceptable_spki_hashes_for_cn`.
    ///
    /// The subject name is hashed with `primitives`. The C++ returns null if the
    /// BoringSSL encoder fails. The encoder here cannot fail, so this returns a set.
    pub fn for_testing(
        features: &FeatureList,
        primitives: &dyn Primitives,
        is_expired: bool,
        issuer_spki: Option<&[u8; SHA256_LENGTH]>,
        serial_number: &[u8],
        utf8_common_name: &str,
        acceptable_spki_hashes_for_cn: &[Vec<u8>],
    ) -> Arc<Self> {
        let mut subject_hash = Vec::new();
        if !utf8_common_name.is_empty() {
            let subject = der_common_name_subject(utf8_common_name);
            subject_hash = sha256_hash(primitives, &subject).to_vec();
        }

        let mut crl_set = Self {
            sequence: 0,
            ..Self::default()
        };
        if is_expired {
            crl_set.not_after = 1;
        }
        crl_set.use_compact_serials = features.is_enabled(&CRL_SET_COMPACT_SERIALS);

        if let Some(issuer) = issuer_spki {
            let mut serials: Vec<Vec<u8>> = Vec::new();
            if let Some(&first) = serial_number.first() {
                // The DER form may have a leading 0x00 that marks a positive
                // INTEGER. The stored form does not have it, as `check_serial`
                // strips it. Only one such byte is possible, and the next byte
                // then has its high bit set.
                debug_assert_eq!(first & 0x80, 0);
                let mut serial = serial_number.to_vec();
                if first == 0x00 {
                    serial = serial_number.get(1..).unwrap_or_default().to_vec();
                    debug_assert!(serial.first().is_some_and(|&b| b & 0x80 != 0));
                }
                serials.push(serial);
            }

            if crl_set.use_compact_serials {
                let mut entries = Vec::new();
                let mut overflow = Vec::new();
                for serial in &serials {
                    if serial.len() > MAX_INLINE_SERIAL_LENGTH {
                        overflow.push(serial.clone());
                    } else {
                        entries.push(CompactSerials::make_entry(serial));
                    }
                }
                crl_set
                    .compact_crls
                    .entry(*issuer)
                    .or_insert_with(|| CompactSerials::new(entries, overflow));
            } else {
                crl_set.crls.entry(issuer.to_vec()).or_insert(serials);
            }
        }

        if !subject_hash.is_empty() {
            crl_set
                .limited_subjects
                .insert(subject_hash, acceptable_spki_hashes_for_cn.to_vec());
        }

        Arc::new(crl_set)
    }

    /// `CRLSet::EmptyCRLSetForTesting`: a valid set with nothing in it.
    pub fn empty_crl_set_for_testing(
        features: &FeatureList,
        primitives: &dyn Primitives,
    ) -> Arc<Self> {
        Self::for_testing(features, primitives, false, None, &[], "", &[])
    }

    /// `CRLSet::ExpiredCRLSetForTesting`: an expired set with nothing in it.
    pub fn expired_crl_set_for_testing(
        features: &FeatureList,
        primitives: &dyn Primitives,
    ) -> Arc<Self> {
        Self::for_testing(features, primitives, true, None, &[], "", &[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn make_entry_pads_with_zeros_and_stores_length() {
        let entry = CompactSerials::make_entry(&[0x01, 0x02]);
        assert_eq!(entry[0], 2);
        assert_eq!(&entry[1..3], &[0x01, 0x02]);
        assert!(entry[3..].iter().all(|&b| b == 0));
    }

    #[test]
    fn der_long_form_length() {
        let content = vec![0x41; 200];
        let tlv = der_tlv(0x04, &content);
        assert_eq!(&tlv[..3], &[0x04, 0x81, 200]);
        assert_eq!(tlv.len(), 3 + 200);
    }
}
