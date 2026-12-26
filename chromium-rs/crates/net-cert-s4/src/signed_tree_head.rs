// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cert/signed_tree_head.h` and `net/cert/signed_tree_head.cc`:
//! the Signed Tree Head of RFC 6962, section 3.5.

use chromium_base::strings::hex_encode;
use chromium_base::time::Time;
use net_cert_s2::signed_certificate_timestamp::DigitallySigned;

/// `net::ct::kSthRootHashLength`.
pub const STH_ROOT_HASH_LENGTH: usize = 32;

/// `SignedTreeHead::Version`. RFC 6962 section 3.2. The only version is V1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SignedTreeHeadVersion {
    #[default]
    V1 = 0,
}

/// `net::ct::SignedTreeHead`.
#[derive(Clone, Debug, Default)]
pub struct SignedTreeHead {
    pub version: SignedTreeHeadVersion,
    pub timestamp: Time,
    pub tree_size: u64,
    pub sha256_root_hash: [u8; STH_ROOT_HASH_LENGTH],
    pub signature: DigitallySigned,
    /// Added in RFC6962-bis, Appendix A. Needed to identify which log this STH
    /// belongs to. It is raw bytes, as the C++ `std::string` is.
    pub log_id: Vec<u8>,
}

impl SignedTreeHead {
    /// `SignedTreeHead(Version, Time, uint64_t, span, DigitallySigned, string)`.
    pub fn new(
        version: SignedTreeHeadVersion,
        timestamp: Time,
        tree_size: u64,
        sha256_root_hash: [u8; STH_ROOT_HASH_LENGTH],
        signature: DigitallySigned,
        log_id: &[u8],
    ) -> Self {
        Self {
            version,
            timestamp,
            tree_size,
            sha256_root_hash,
            signature,
            log_id: log_id.to_vec(),
        }
    }

    /// `PrintTo`: writes the tree head as the C++ does, in the same layout.
    /// The timestamp is written as UTC with microseconds, as `operator<<(Time)`
    /// does.
    pub fn print_to(&self) -> String {
        format!(
            "{{\n\t\"version\": {},\n\t\"timestamp\": {},\n\t\"tree_size\": {},\n\t\"sha256_root_hash\": \"{}\",\n\t\"log_id\": \"{}\"\n}}",
            self.version as i32,
            format_time_as_cpp(self.timestamp),
            self.tree_size,
            hex_encode(&self.sha256_root_hash),
            hex_encode(&self.log_id),
        )
    }
}

impl PartialEq for SignedTreeHead {
    /// `operator==`: compares the version, timestamp, tree size and log ID,
    /// then the root hash, then the signature. The signature scheme is compared
    /// with `SignatureParametersMatch`, and the signature data is compared as
    /// bytes.
    fn eq(&self, rhs: &Self) -> bool {
        self.version == rhs.version
            && self.timestamp == rhs.timestamp
            && self.tree_size == rhs.tree_size
            && self.log_id == rhs.log_id
            && self.sha256_root_hash == rhs.sha256_root_hash
            && self
                .signature
                .signature_parameters_match(rhs.signature.signature_scheme)
            && self.signature.signature_data == rhs.signature.signature_data
    }
}

impl Eq for SignedTreeHead {}

/// Formats `time` as `operator<<(std::ostream&, Time)` does:
/// `YYYY-MM-DD hh:mm:ss.uuuuuu UTC`. The microseconds are the remainder of the
/// microseconds since the Windows epoch, as in C++.
fn format_time_as_cpp(time: Time) -> String {
    // The offset between the Windows epoch and the Unix epoch is a whole
    // number of seconds, so the microseconds since the Unix epoch have the same
    // remainder.
    let micros_since_unix = (time - Time::UNIX_EPOCH).in_micros();
    let micros_per_second: i64 = 1_000_000;
    let seconds = micros_since_unix.div_euclid(micros_per_second);
    // C++ takes the remainder of the microseconds since the Windows epoch,
    // which is never negative. The offset is a whole number of seconds, so
    // the Euclidean remainder is the same for times before 1970.
    let micro_part = micros_since_unix.rem_euclid(micros_per_second);
    let days = seconds.div_euclid(86_400);
    let secs_of_day = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:06} UTC",
        year,
        month,
        day,
        secs_of_day / 3600,
        (secs_of_day % 3600) / 60,
        secs_of_day % 60,
        micro_part
    )
}

/// Converts days since 1970-01-01 to (year, month, day) in the proleptic
/// Gregorian calendar.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    fn sth(scheme: u16, data: &[u8]) -> SignedTreeHead {
        SignedTreeHead::new(
            SignedTreeHeadVersion::V1,
            Time::UNIX_EPOCH,
            7,
            [3; STH_ROOT_HASH_LENGTH],
            DigitallySigned {
                signature_scheme: scheme,
                signature_data: data.to_vec(),
            },
            b"log",
        )
    }

    #[test]
    fn equality_compares_fields() {
        let a = sth(0x0403, b"sig");
        assert_eq!(a, sth(0x0403, b"sig"));
        assert_ne!(a, sth(0x0403, b"other"));
        assert_ne!(a, sth(0x0804, b"sig"));
        let mut b = sth(0x0403, b"sig");
        b.tree_size = 8;
        assert_ne!(a, b);
        let mut c = sth(0x0403, b"sig");
        c.log_id = b"LOG".to_vec();
        assert_ne!(a, c);
        let mut d = sth(0x0403, b"sig");
        d.sha256_root_hash[0] = 4;
        assert_ne!(a, d);
    }

    #[test]
    fn print_to_uses_cpp_layout() {
        let text = sth(0x0403, b"sig").print_to();
        assert_eq!(
            "{\n\t\"version\": 0,\n\t\"timestamp\": 1970-01-01 00:00:00.000000 UTC,\n\t\"tree_size\": 7,\n\t\"sha256_root_hash\": \"0303030303030303030303030303030303030303030303030303030303030303\",\n\t\"log_id\": \"6C6F67\"\n}",
            text
        );
    }

    #[test]
    fn print_to_before_unix_epoch_has_positive_microseconds() {
        let mut sth = sth(0x0403, b"sig");
        sth.timestamp = Time::UNIX_EPOCH - TimeDelta::from_millis(500);
        let text = sth.print_to();
        assert!(
            text.contains("\"timestamp\": 1969-12-31 23:59:59.500000 UTC,"),
            "{text}"
        );
    }

    #[test]
    fn civil_dates() {
        assert_eq!((1970, 1, 1), civil_from_days(0));
        assert_eq!((2000, 2, 29), civil_from_days(11_016));
    }
}
