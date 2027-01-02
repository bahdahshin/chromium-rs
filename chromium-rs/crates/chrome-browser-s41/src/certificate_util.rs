// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/attestation/certificate_util.{h,cc}`.
//!
//! The C++ reads PEM with `bssl::PEMTokenizer` and parses X.509 with
//! `net::X509Certificate`. Both belong to BoringSSL and to the certificate
//! code, which no crate here provides. They are the [`CertificateParser`]
//! trait, which the caller supplies. The logic that decides the status is
//! all here.

use chromium_base::time::{Clock, Time, TimeDelta};

/// The status of a certificate chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CertificateExpiryStatus {
    Valid,
    ExpiringSoon,
    Expired,
    InvalidPemChain,
    InvalidX509,
}

/// Reads the PEM blocks and the X.509 validity of a certificate.
pub trait CertificateParser {
    /// The DER bytes of each `CERTIFICATE` block of `chain`, in order. The
    /// blocks that are not certificates are skipped, as the PEM tokenizer does.
    fn pem_certificates(&self, chain: &str) -> Vec<Vec<u8>>;

    /// The end of the validity period of the certificate in `der`. `None` if
    /// the certificate does not parse. A parsed certificate may still have a
    /// null expiry time, which the caller treats as invalid.
    fn valid_expiry(&self, der: &[u8]) -> Option<Time>;
}

/// Checks the certificates of a PEM chain against `now`. A certificate that
/// expires within `expiry_threshold` is expiring soon. An expired certificate
/// wins over the others, and an expiring one over invalid ones.
pub fn check_certificate_expiry(
    parser: &dyn CertificateParser,
    clock: &dyn Clock,
    certificate_chain: &str,
    expiry_threshold: TimeDelta,
) -> CertificateExpiryStatus {
    let mut is_expiring_soon = false;
    let mut invalid_certificate_found = false;
    let mut any_certificate_found = false;
    for der in parser.pem_certificates(certificate_chain) {
        any_certificate_found = true;
        let valid_expiry = match parser.valid_expiry(&der) {
            Some(expiry) if !expiry.is_null() => expiry,
            // In theory this should not happen but in practice parsing X.509 can
            // be brittle, and it depends on which module parses the certificate.
            _ => {
                invalid_certificate_found = true;
                continue;
            }
        };
        let current_time = clock.now();
        if current_time > valid_expiry {
            // Found valid expired token, other tokens can be ignored.
            return CertificateExpiryStatus::Expired;
        }
        if current_time + expiry_threshold > valid_expiry {
            // Check this flag after the loop to not to loose possible expired tokens.
            is_expiring_soon = true;
        }
    }
    if is_expiring_soon {
        // Found at least one expiring soon token and can ignore invalid tokens.
        return CertificateExpiryStatus::ExpiringSoon;
    }
    if invalid_certificate_found {
        return CertificateExpiryStatus::InvalidX509;
    }
    if !any_certificate_found {
        return CertificateExpiryStatus::InvalidPemChain;
    }
    CertificateExpiryStatus::Valid
}

/// The name of a status, as it is written in logs and in the policy reports.
pub fn certificate_expiry_status_to_string(status: CertificateExpiryStatus) -> String {
    match status {
        CertificateExpiryStatus::Valid => "Valid",
        CertificateExpiryStatus::ExpiringSoon => "ExpiringSoon",
        CertificateExpiryStatus::Expired => "Expired",
        CertificateExpiryStatus::InvalidPemChain => "InvalidPemChain",
        CertificateExpiryStatus::InvalidX509 => "InvalidX509",
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use chromium_base::strings::{base64_decode, base64_encode};
    use chromium_base::time::{Clock, TestClock, Time, TimeDelta};

    use super::*;

    const ONE_DAY: TimeDelta = TimeDelta::from_days(1);
    const ONE_DAY_BEFORE: TimeDelta = TimeDelta::from_days(-1);
    const EXPIRY_THRESHOLD: TimeDelta = ONE_DAY;

    /// A fake certificate: its DER bytes are the text `EXPIRY:<micros>`, where
    /// the microseconds are the time of its expiry since the Unix epoch. Only the validity is checked
    /// by the code under test, so the fake does not need a real signature.
    struct FakeParser;

    impl CertificateParser for FakeParser {
        fn pem_certificates(&self, chain: &str) -> Vec<Vec<u8>> {
            const BEGIN: &str = "-----BEGIN CERTIFICATE-----";
            const END: &str = "-----END CERTIFICATE-----";
            let mut blocks = Vec::new();
            let mut rest = chain;
            while let Some(begin) = rest.find(BEGIN) {
                let after_begin = &rest[begin + BEGIN.len()..];
                let Some(end) = after_begin.find(END) else {
                    break;
                };
                let body: String = after_begin[..end]
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .collect();
                // A body that is not base64 is not a block.
                if let Some(der) = base64_decode(&body) {
                    blocks.push(der);
                }
                rest = &after_begin[end + END.len()..];
            }
            blocks
        }

        fn valid_expiry(&self, der: &[u8]) -> Option<Time> {
            let text = std::str::from_utf8(der).ok()?;
            let micros: i64 = text.strip_prefix("EXPIRY:")?.parse().ok()?;
            Some(Time::UNIX_EPOCH + TimeDelta::from_micros(micros))
        }
    }

    /// A PEM certificate that expires `expiry` after `now`.
    fn fake_certificate_pem(now: Time, expiry: TimeDelta) -> String {
        let micros = ((now + expiry) - Time::UNIX_EPOCH).in_micros();
        let der = format!("EXPIRY:{micros}");
        format!(
            "-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n",
            base64_encode(der.as_bytes())
        )
    }

    fn check(clock: &TestClock, chain: &str) -> CertificateExpiryStatus {
        check_certificate_expiry(&FakeParser, clock, chain, EXPIRY_THRESHOLD)
    }

    #[test]
    fn certificate_valid() {
        let clock = TestClock::default();
        let valid = fake_certificate_pem(clock.now(), TimeDelta::from_days(2));
        assert_eq!(check(&clock, &valid), CertificateExpiryStatus::Valid);
    }

    #[test]
    fn certificate_expires_soon() {
        let clock = TestClock::default();
        let expiring = fake_certificate_pem(clock.now(), TimeDelta::from_hours(12));
        assert_eq!(
            check(&clock, &expiring),
            CertificateExpiryStatus::ExpiringSoon
        );
    }

    #[test]
    fn intermediate_certificate_expires_soon() {
        let clock = TestClock::default();
        let valid = fake_certificate_pem(clock.now(), TimeDelta::from_days(2));
        let expiring = fake_certificate_pem(clock.now(), TimeDelta::from_hours(12));
        let chain = format!("{valid}{expiring}{valid}");
        assert_eq!(check(&clock, &chain), CertificateExpiryStatus::ExpiringSoon);
    }

    #[test]
    fn certificate_expired() {
        let clock = TestClock::default();
        let expired = fake_certificate_pem(clock.now(), ONE_DAY_BEFORE);
        assert_eq!(check(&clock, &expired), CertificateExpiryStatus::Expired);
    }

    #[test]
    fn intermediate_certificate_expired() {
        let clock = TestClock::default();
        let valid = fake_certificate_pem(clock.now(), TimeDelta::from_days(2));
        let expired = fake_certificate_pem(clock.now(), ONE_DAY_BEFORE);
        let chain = format!("{valid}{expired}{valid}");
        assert_eq!(check(&clock, &chain), CertificateExpiryStatus::Expired);
    }

    #[test]
    fn certificate_empty() {
        let clock = TestClock::default();
        assert_eq!(check(&clock, ""), CertificateExpiryStatus::InvalidPemChain);
    }

    #[test]
    fn certificate_invalid_pem_chain() {
        let clock = TestClock::default();
        assert_eq!(
            check(&clock, "invalid_pem"),
            CertificateExpiryStatus::InvalidPemChain
        );
    }

    #[test]
    fn certificate_invalid_x509() {
        // A PEM block whose body is base64 of base64 text. Its DER bytes are
        // not an X.509 certificate.
        let clock = TestClock::default();
        let not_x509_certificate = concat!(
            "-----BEGIN CERTIFICATE-----\n",
            "Vm0wd2QyUXlWa1pOVldoVFYwZDRWVll3WkRSV1JteFZVMjA1VjFadGVEQmFWVll3WVd4YWMx",
            "TnNiRlZXYkhCUVdWZHplRll5VGtWUwpiSEJPVWpKb1RWZFhkR0ZUTWs1eVRsWmtZUXBTYlZK",
            "d1ZXcEtiMDFzWkZkV2JVWlVZbFpHTTFSc1dsZFZaM0JwVTBWS2RsWkdZM2hpCk1rbDRWMnhX",
            "VkdGc1NsaFpiRnBIVGtaYVNFNVZkRmRhTTBKd1ZteGFkMVpXWkZobFIzUnBDazFXY0VoV01X",
            "aHpZV3hLV1ZWc1ZscGkKUm5Cb1dsZDRXbVZWTlZkYVIyaFdWMFZLVlZacVFsZFRNVnBYV2ta",
            "b2JGSXpVbGREYlVwWFYydG9WMDF1VW5aWmExcExZMnMxVjFScwpjRmdLVTBWS1dWWnRjRWRq",
            "TWs1elYyNVNVRll5YUZkV01GWkxWbXhhVlZGc1pGUk5Wa3BJVmpKNGIyRnNTbGxWYkVKRVlr",
            "VndWbFZ0CmVHOVdNVWw2WVVkb1dGWnNjRXhXTUZwWFpGWk9jd3BhUjJkTFdWUkNkMDVzV2to",
            "TlZGSmFWbTFTUjFSV1ZsZFdNa3BKVVd4a1YwMUcKV2t4V01uaGhWMGRXU0dSRk9WTk5WWEJa",
            "Vm1wR2IySXhXblJTV0hCV1lrWktSVmxZY0VkbGJGbDVDbU5GVGxkTlZtdzJWbGMxWVZkdApS",
            "WGhqUlhSaFZucEdTRlZ0TVZOU2QzQmhVbTFPVEZkWGVGWmtNbEY0VjJ0V1UySkhVbFpVVjNS",
            "M1pXeFdXR1ZHWkZWaVJYQmFWa2QwCk5GSkdjRFlLVFVSc1JGcDZNRGxEWnowOUNnPT0K\n",
            "-----END CERTIFICATE-----\n",
        );
        assert_eq!(
            check(&clock, not_x509_certificate),
            CertificateExpiryStatus::InvalidX509
        );
    }

    #[test]
    fn certificate_with_null_expiry_is_invalid() {
        struct NullExpiryParser;
        impl CertificateParser for NullExpiryParser {
            fn pem_certificates(&self, _chain: &str) -> Vec<Vec<u8>> {
                vec![vec![1]]
            }
            fn valid_expiry(&self, _der: &[u8]) -> Option<Time> {
                Some(Time::default())
            }
        }
        let clock = TestClock::default();
        assert_eq!(
            check_certificate_expiry(&NullExpiryParser, &clock, "x", EXPIRY_THRESHOLD),
            CertificateExpiryStatus::InvalidX509
        );
    }

    #[test]
    fn status_to_string() {
        assert_eq!(
            certificate_expiry_status_to_string(CertificateExpiryStatus::Valid),
            "Valid"
        );
        assert_eq!(
            certificate_expiry_status_to_string(CertificateExpiryStatus::ExpiringSoon),
            "ExpiringSoon"
        );
        assert_eq!(
            certificate_expiry_status_to_string(CertificateExpiryStatus::Expired),
            "Expired"
        );
        assert_eq!(
            certificate_expiry_status_to_string(CertificateExpiryStatus::InvalidPemChain),
            "InvalidPemChain"
        );
        assert_eq!(
            certificate_expiry_status_to_string(CertificateExpiryStatus::InvalidX509),
            "InvalidX509"
        );
    }
}
