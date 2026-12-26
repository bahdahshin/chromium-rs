// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/signed_certificate_timestamp.h` and
//! `net/cert/signed_certificate_timestamp.cc`.
//!
//! The C++ class is reference counted, and a list holds `scoped_refptr`s. Here
//! a list holds `Arc`s, see [`SctList`]. The C++ enums `Version` and `Origin`
//! are not closed: `static_cast` accepts any integer read from a pickle. So
//! [`Version`] and [`Origin`] keep the raw integer, with the C++ values as
//! associated constants.

use std::sync::Arc;

use chromium_base::pickle::{Pickle, PickleIterator};
use chromium_base::time::{Time, TimeDelta};
use net_base_s2::hash_value::SHA256HashValue;

/// The type of a log entry, `SignedEntryData::Type`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum EntryType {
    /// `LOG_ENTRY_TYPE_X509`.
    #[default]
    X509 = 0,
    /// `LOG_ENTRY_TYPE_PRECERT`.
    Precert = 1,
}

/// The data that a log signs, `SignedEntryData`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SignedEntryData {
    pub entry_type: EntryType,
    pub leaf_certificate: Vec<u8>,
    pub issuer_key_hash: SHA256HashValue,
    pub tbs_certificate: Vec<u8>,
}

impl SignedEntryData {
    /// Clears the data, as `SignedEntryData::Reset`. The issuer key hash is not
    /// cleared, as in C++.
    pub fn reset(&mut self) {
        self.entry_type = EntryType::X509;
        self.leaf_certificate.clear();
        self.tbs_certificate.clear();
    }
}

/// A signature, `DigitallySigned`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DigitallySigned {
    /// The TLS signature scheme, such as `SSL_SIGN_RSA_PKCS1_SHA256`.
    pub signature_scheme: u16,
    pub signature_data: Vec<u8>,
}

impl DigitallySigned {
    /// Returns true if the signature scheme is `other_signature_scheme`.
    pub fn signature_parameters_match(&self, other_signature_scheme: u16) -> bool {
        self.signature_scheme == other_signature_scheme
    }
}

/// The version of an SCT, `SignedCertificateTimestamp::Version`. Only `V1` is
/// defined. Other values are kept as read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Version(pub i32);

impl Version {
    pub const V1: Version = Version(0);
}

/// Where an SCT came from, `SignedCertificateTimestamp::Origin`. Other values
/// are kept as read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Origin(pub i32);

impl Origin {
    pub const SCT_EMBEDDED: Origin = Origin(0);
    pub const SCT_FROM_TLS_EXTENSION: Origin = Origin(1);
    pub const SCT_FROM_OCSP_RESPONSE: Origin = Origin(2);
    pub const SCT_ORIGIN_MAX: Origin = Origin(3);
}

/// A signed certificate timestamp, `SignedCertificateTimestamp`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SignedCertificateTimestamp {
    pub version: Version,
    pub log_id: Vec<u8>,
    pub timestamp: Time,
    pub extensions: Vec<u8>,
    pub signature: DigitallySigned,
    pub origin: Origin,
    pub log_description: Vec<u8>,
}

/// A list of SCTs, `SCTList`.
pub type SctList = Vec<Arc<SignedCertificateTimestamp>>;

/// The order of SCTs, `SignedCertificateTimestamp::LessThan`.
#[derive(Clone, Copy, Debug, Default)]
pub struct LessThan;

impl LessThan {
    /// Returns true if `lhs` sorts before `rhs`. Two entries that are the same
    /// object are never less than each other. The fields are compared in the
    /// order of the C++ code.
    pub fn call(
        &self,
        lhs: &Arc<SignedCertificateTimestamp>,
        rhs: &Arc<SignedCertificateTimestamp>,
    ) -> bool {
        if Arc::ptr_eq(lhs, rhs) {
            return false;
        }
        if lhs.signature.signature_data != rhs.signature.signature_data {
            return lhs.signature.signature_data < rhs.signature.signature_data;
        }
        if lhs.log_id != rhs.log_id {
            return lhs.log_id < rhs.log_id;
        }
        if lhs.timestamp != rhs.timestamp {
            return lhs.timestamp < rhs.timestamp;
        }
        if lhs.extensions != rhs.extensions {
            return lhs.extensions < rhs.extensions;
        }
        if lhs.origin != rhs.origin {
            return lhs.origin.0 < rhs.origin.0;
        }
        lhs.version.0 < rhs.version.0
    }
}

impl SignedCertificateTimestamp {
    /// Writes the SCT to `pickle`, as `SignedCertificateTimestamp::Persist`.
    pub fn persist(&self, pickle: &mut Pickle) {
        pickle.write_int(self.version.0);
        pickle.write_string(&self.log_id);
        pickle.write_i64(self.timestamp.since_origin().in_micros());
        pickle.write_string(&self.extensions);
        // The hash algorithm is the high byte of the scheme, and the signature
        // algorithm is the low byte.
        pickle.write_int(i32::from(self.signature.signature_scheme >> 8));
        pickle.write_int(i32::from(self.signature.signature_scheme & 0xff));
        pickle.write_string(&self.signature.signature_data);
        pickle.write_int(self.origin.0);
        pickle.write_string(&self.log_description);
    }

    /// Reads an SCT written by [`persist`](Self::persist). Returns `None` if the
    /// data is short, or if a hash or signature algorithm is not a byte.
    /// `CreateFromPickle` returns the same `nullptr`.
    pub fn create_from_pickle(iter: &mut PickleIterator<'_>) -> Option<Arc<Self>> {
        let version = iter.read_int()?;
        let log_id = iter.read_string()?.to_vec();
        let timestamp = iter.read_i64()?;
        let extensions = iter.read_string()?.to_vec();
        let hash_algorithm = iter.read_int()?;
        let sig_algorithm = iter.read_int()?;
        let signature_data = iter.read_string()?.to_vec();
        let origin = iter.read_int()?;
        let log_description = iter.read_string()?.to_vec();
        if !(0..=0xff).contains(&hash_algorithm) || !(0..=0xff).contains(&sig_algorithm) {
            return None;
        }
        // The C++ code shifts an int, then casts it to uint16_t. Both values are
        // bytes here, so the result is the same.
        let signature_scheme = ((hash_algorithm << 8) | sig_algorithm) as u16;
        Some(Arc::new(SignedCertificateTimestamp {
            version: Version(version),
            log_id,
            timestamp: Time::from_origin(TimeDelta::from_micros(timestamp)),
            extensions,
            signature: DigitallySigned {
                signature_scheme,
                signature_data,
            },
            origin: Origin(origin),
            log_description,
        }))
    }
}

impl net_ssl_s1::signed_certificate_timestamp_and_status::SignedCertificateTimestamp
    for SignedCertificateTimestamp
{
}

#[cfg(test)]
mod tests {
    /// A change to an SCT that makes it differ from the one before it.
    type Mutation = Box<dyn Fn(&mut SignedCertificateTimestamp)>;

    use super::*;

    fn sample() -> SignedCertificateTimestamp {
        SignedCertificateTimestamp {
            version: Version::V1,
            log_id: vec![1, 2, 3],
            timestamp: Time::from_origin(TimeDelta::from_micros(1_234_567)),
            extensions: vec![9],
            signature: DigitallySigned {
                signature_scheme: 0x0403,
                signature_data: vec![0xAA, 0xBB],
            },
            origin: Origin::SCT_FROM_TLS_EXTENSION,
            log_description: b"log".to_vec(),
        }
    }

    #[test]
    fn persist_round_trip() {
        let sct = sample();
        let mut pickle = Pickle::new();
        sct.persist(&mut pickle);
        let mut iter = pickle.iter();
        let back = SignedCertificateTimestamp::create_from_pickle(&mut iter);
        assert_eq!(back.as_deref(), Some(&sct));
    }

    #[test]
    fn create_from_pickle_rejects_wide_algorithm() {
        let mut pickle = Pickle::new();
        pickle.write_int(0);
        pickle.write_string(b"id");
        pickle.write_i64(0);
        pickle.write_string(b"");
        // A hash algorithm above one byte.
        pickle.write_int(0x100);
        pickle.write_int(1);
        pickle.write_string(b"");
        pickle.write_int(0);
        pickle.write_string(b"");
        let mut iter = pickle.iter();
        assert!(SignedCertificateTimestamp::create_from_pickle(&mut iter).is_none());
    }

    #[test]
    fn create_from_pickle_fails_on_short_data() {
        let mut pickle = Pickle::new();
        pickle.write_int(0);
        let mut iter = pickle.iter();
        assert!(SignedCertificateTimestamp::create_from_pickle(&mut iter).is_none());
    }

    #[test]
    fn signature_scheme_is_split_into_bytes() {
        let sct = sample();
        let mut pickle = Pickle::new();
        sct.persist(&mut pickle);
        let mut iter = pickle.iter();
        let back = SignedCertificateTimestamp::create_from_pickle(&mut iter);
        assert_eq!(back.map(|s| s.signature.signature_scheme), Some(0x0403));
    }

    #[test]
    fn less_than_orders_by_signature_first() {
        let a = Arc::new(sample());
        let mut other = sample();
        other.signature.signature_data = vec![0xAA, 0xCC];
        let b = Arc::new(other);
        let less = LessThan;
        assert!(less.call(&a, &b));
        assert!(!less.call(&b, &a));
        // The same object is never less than itself.
        assert!(!less.call(&a, &a));
    }

    #[test]
    fn less_than_compares_each_field_in_turn() {
        let base = sample();
        let cases: Vec<Mutation> = vec![
            Box::new(|s| s.log_id = vec![1, 2, 4]),
            Box::new(|s| s.timestamp = Time::from_origin(TimeDelta::from_micros(2_000_000))),
            Box::new(|s| s.extensions = vec![10]),
            Box::new(|s| s.origin = Origin::SCT_FROM_OCSP_RESPONSE),
            Box::new(|s| s.version = Version(1)),
        ];
        for change in cases {
            let a = Arc::new(base.clone());
            let mut changed = base.clone();
            change(&mut changed);
            let b = Arc::new(changed);
            assert!(LessThan.call(&a, &b));
            assert!(!LessThan.call(&b, &a));
        }
    }

    #[test]
    fn pickles_and_unpickles_mldsa_scheme() {
        let mut sct = sample();
        // SSL_SIGN_ML_DSA_65, whose two bytes are split by Persist.
        sct.signature.signature_scheme = 0x0905;
        let mut pickle = Pickle::new();
        sct.persist(&mut pickle);
        let mut iter = pickle.iter();
        let back = SignedCertificateTimestamp::create_from_pickle(&mut iter);
        assert_eq!(back.map(|s| s.signature.signature_scheme), Some(0x0905));
    }

    #[test]
    fn scts_with_different_origins_are_ordered() {
        let mut other = sample();
        other.origin = Origin::SCT_FROM_TLS_EXTENSION;
        let mut mine = sample();
        mine.origin = Origin::SCT_FROM_OCSP_RESPONSE;
        let a = Arc::new(mine);
        let b = Arc::new(other);
        assert!(LessThan.call(&b, &a) || LessThan.call(&a, &b));
    }

    #[test]
    fn signature_parameters_match() {
        let sig = DigitallySigned {
            signature_scheme: 0x0401,
            signature_data: vec![],
        };
        assert!(sig.signature_parameters_match(0x0401));
        assert!(!sig.signature_parameters_match(0x0403));
    }

    #[test]
    fn reset_clears_entry_data_but_not_hash() {
        let mut entry = SignedEntryData {
            entry_type: EntryType::Precert,
            leaf_certificate: vec![1],
            issuer_key_hash: [7; 32],
            tbs_certificate: vec![2],
        };
        entry.reset();
        assert_eq!(entry.entry_type, EntryType::X509);
        assert!(entry.leaf_certificate.is_empty());
        assert!(entry.tbs_certificate.is_empty());
        assert_eq!(entry.issuer_key_hash, [7; 32]);
    }
}
