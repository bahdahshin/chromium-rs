// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/kcer/helpers/pkcs12_validator.h` and `.cc`.
//!
//! The functions take the reader as [`Pkcs12Reader`] over a
//! [`Pkcs12Library`], so that the C++ logic runs on any library.
//!
//! C++ `LOG` calls are left out.

use std::collections::BTreeSet;

use super::pkcs12_reader::{
    CertData, KeyData, Pkcs12Library, Pkcs12Reader, Pkcs12ReaderStatusCode,
};
use crate::kcer::cert_cache::CertCache;
use crate::kcer::{CertDer, CertRef, Error};

/// `kPkcs12CertImportFailed`.
const PKCS12_CERT_IMPORT_FAILED: &str = "Chaps util cert import failed with ";
/// `kMaxAttemptUniqueNicknameCreation`.
const MAX_ATTEMPT_UNIQUE_NICKNAME_CREATION: usize = 100;
/// `kDefaultNickname`.
const DEFAULT_NICKNAME: &str = "Unknown org";

/// `AddUniqueIndex`. Adds " N" to `old_name` for a non-zero `unique_number`.
fn add_unique_index(old_name: &str, unique_number: usize) -> String {
    if unique_number == 0 {
        return old_name.to_string();
    }
    format!("{old_name} {unique_number}")
}

/// `MakeNicknameUnique`. The first of `nickname`, `nickname 1`, ... that is not
/// in `existing_nicknames`.
fn make_nickname_unique(
    existing_nicknames: &BTreeSet<&str>,
    nickname: &str,
) -> Result<String, Pkcs12ReaderStatusCode> {
    for unique_counter in 0..MAX_ATTEMPT_UNIQUE_NICKNAME_CREATION {
        let temp_nickname = add_unique_index(nickname, unique_counter);
        if !existing_nicknames.contains(temp_nickname.as_str()) {
            return Ok(temp_nickname);
        }
    }
    Err(Pkcs12ReaderStatusCode::Pkcs12ReachedMaxAttemptForUniqueness)
}

/// `GetFirstCertNicknameWithSubject`. The nickname of the first existing
/// certificate with the subject `required_subject_name` and a nickname.
fn get_first_cert_nickname_with_subject<L: Pkcs12Library>(
    existing_certs: &[CertRef],
    pkcs12_reader: &Pkcs12Reader<L>,
    required_subject_name: &[u8],
) -> Result<String, Pkcs12ReaderStatusCode> {
    for cert in existing_certs {
        let x509_cert = cert.get_x509_cert();
        let Some(x509) = pkcs12_reader
            .library()
            .d2i_x509(x509_cert.cert_buffer().bytes())
        else {
            continue;
        };
        let Ok(current_subject_name) = pkcs12_reader.get_subject_name_der(Some(&x509)) else {
            continue;
        };
        if current_subject_name != required_subject_name {
            continue;
        }
        if cert.get_nickname().is_empty() {
            continue;
        }
        return Ok(cert.get_nickname().to_string());
    }
    Err(Pkcs12ReaderStatusCode::Pkcs12NoNicknamesWasExtracted)
}

/// `MakePkcs12CertImportErrorMessage`.
pub fn make_pkcs12_cert_import_error_message(error_code: Pkcs12ReaderStatusCode) -> String {
    format!("{PKCS12_CERT_IMPORT_FAILED}{}", error_code as i32)
}

/// `ConvertPkcs12ParsingError`.
pub fn convert_pkcs12_parsing_error(status: Pkcs12ReaderStatusCode) -> Error {
    match status {
        Pkcs12ReaderStatusCode::Pkcs12WrongPassword => Error::Pkcs12WrongPassword,
        Pkcs12ReaderStatusCode::Pkcs12InvalidMac => Error::Pkcs12InvalidMac,
        Pkcs12ReaderStatusCode::Pkcs12InvalidFile => Error::InvalidPkcs12,
        Pkcs12ReaderStatusCode::Pkcs12UnsupportedFile => Error::FailedToParsePkcs12,
        _ => Error::FailedToParsePkcs12,
    }
}

/// `GetNickname`. Returns the nickname for `cert`: the nickname of a certificate
/// with the same subject if one exists, else a unique version of the label of
/// `cert`, or of the default nickname.
pub fn get_nickname<L: Pkcs12Library>(
    existing_certs: &[CertRef],
    existing_nicknames: &BTreeSet<&str>,
    cert: &L::X509,
    pkcs12_reader: &Pkcs12Reader<L>,
) -> Result<String, Pkcs12ReaderStatusCode> {
    let required_subject = pkcs12_reader.get_subject_name_der(Some(cert))?;

    // A certificate with the same subject that has a nickname is reused.
    let already_used_nickname = match get_first_cert_nickname_with_subject(
        existing_certs,
        pkcs12_reader,
        &required_subject,
    ) {
        Ok(nickname) => Some(nickname),
        Err(Pkcs12ReaderStatusCode::Pkcs12NoNicknamesWasExtracted) => None,
        Err(status) => return Err(status),
    };
    if let Some(nickname) = already_used_nickname {
        if !nickname.is_empty() {
            return Ok(nickname);
        }
    }

    // No certificate with the same subject was found, so the nickname comes
    // from the certificate. A failure to read the label gives the default.
    let mut nickname = pkcs12_reader.get_label(Some(cert)).unwrap_or_default();
    if nickname.is_empty() {
        nickname = DEFAULT_NICKNAME.to_string();
    }
    make_nickname_unique(existing_nicknames, &nickname)
}

/// `ValidateAndPrepareCertData`. Takes the certificates of a PKCS#12 file and
/// adds to `valid_certs_data` those that belong to `key_data` and are not yet
/// installed.
///
/// The certificates are taken from the end, as `sk_X509_pop` does. The nickname
/// is taken from `cert_nickname` after it is used, so a later certificate gets
/// a nickname only if the previous one left it empty, see the C++.
pub fn validate_and_prepare_cert_data<L: Pkcs12Library>(
    cert_cache: &CertCache,
    pkcs12_reader: &Pkcs12Reader<L>,
    certs: Option<Vec<L::X509>>,
    key_data: &KeyData<L::PKey>,
    valid_certs_data: &mut Vec<CertData<L::X509>>,
) -> Pkcs12ReaderStatusCode {
    let Some(mut certs) = certs else {
        return Pkcs12ReaderStatusCode::CertificateDataMissed;
    };
    if key_data.key.is_none() {
        return Pkcs12ReaderStatusCode::KeyDataMissed;
    }

    let existing_certs = cert_cache.get_all_certs();
    let existing_nicknames: BTreeSet<&str> = existing_certs
        .iter()
        .map(|cert| cert.get_nickname())
        .collect();

    let mut already_imported_cert_counter = 0usize;

    // Normal case if there is one private key and one certificate in pkcs12, but
    // it might be the whole chain included. All certs that are not directly
    // related to the key will be filtered out.
    let mut cert_nickname = String::new();
    while let Some(cert) = certs.pop() {
        let cert_der_bytes = match pkcs12_reader.get_der_encoded_cert(Some(&cert)) {
            Ok(der) => der,
            Err(status) => return status,
        };
        let cert_der_typed = CertDer(cert_der_bytes);

        if cert_cache.find_cert(cert_der_typed.value()).is_some() {
            // The certificate is already installed, so it is skipped.
            already_imported_cert_counter += 1;
            continue;
        }

        if pkcs12_reader.check_relation(key_data, Some(&cert)).is_err() {
            // Not directly related to the key, or the check failed: skipped.
            continue;
        }

        if cert_nickname.is_empty() {
            match get_nickname(&existing_certs, &existing_nicknames, &cert, pkcs12_reader) {
                Ok(nickname) => cert_nickname = nickname,
                Err(_) => continue,
            }
        }

        valid_certs_data.push(CertData {
            x509: cert,
            nickname: std::mem::take(&mut cert_nickname),
            cert_der: cert_der_typed,
        });
    }

    if !valid_certs_data.is_empty() {
        return Pkcs12ReaderStatusCode::Success;
    }
    if already_imported_cert_counter > 0 {
        return Pkcs12ReaderStatusCode::AlreadyExists;
    }
    Pkcs12ReaderStatusCode::Pkcs12NoValidCertificatesFound
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kcer::helpers::pkcs12_reader::test_support::{
        ec_key, rsa_key, FakeLibrary, FakePKey, FakeX509,
    };
    use crate::kcer::{Cert, Pkcs11Id};
    use std::sync::Arc;

    fn reader() -> Pkcs12Reader<FakeLibrary> {
        Pkcs12Reader::new(FakeLibrary::new())
    }

    fn key_data(key: FakePKey) -> KeyData<FakePKey> {
        KeyData {
            key: Some(key),
            cka_id_value: Vec::new(),
        }
    }

    /// A certificate with the DER bytes `der`, the subject `subject`, the common
    /// name `cn`, and the public key `public_key`.
    fn cert(der: &[u8], subject: &[u8], cn: &[u8], public_key: FakePKey) -> FakeX509 {
        FakeX509 {
            der: der.to_vec(),
            subject: Some(subject.to_vec()),
            common_name: Some(cn.to_vec()),
            public_key: Some(public_key),
            ..FakeX509::default()
        }
    }

    /// A certificate in the cache. Its subject is its DER bytes, see the fake.
    fn cached(der: &[u8], nickname: &str) -> CertRef {
        Arc::new(Cert::new(
            crate::kcer::Token::User,
            Pkcs11Id::default(),
            nickname.to_string(),
            Arc::new(
                crate::kcer::helpers::pkcs12_reader::test_support::FakeX509Certificate::new(der),
            ),
        ))
    }

    fn run(
        cache: &CertCache,
        certs: Vec<FakeX509>,
        key: &KeyData<FakePKey>,
        valid: &mut Vec<CertData<FakeX509>>,
    ) -> Pkcs12ReaderStatusCode {
        validate_and_prepare_cert_data(cache, &reader(), Some(certs), key, valid)
    }

    #[test]
    fn rsa_success() {
        let key = key_data(rsa_key(Some(vec![1]), b"k"));
        let leaf = cert(b"leaf", b"subj", b"Leaf", rsa_key(Some(vec![1]), b"k"));
        let mut valid = Vec::new();
        let status = run(&CertCache::new(), vec![leaf], &key, &mut valid);
        assert_eq!(status, Pkcs12ReaderStatusCode::Success);
        assert_eq!(valid.len(), 1);
        assert_eq!(valid[0].nickname, "Leaf");
        assert_eq!(valid[0].cert_der.value(), b"leaf");
    }

    #[test]
    fn ec_success() {
        let key = key_data(ec_key(Some(vec![4, 9]), b"k"));
        let leaf = cert(b"leaf", b"subj", b"Ec", ec_key(Some(vec![4, 9]), b"k"));
        let mut valid = Vec::new();
        let status = run(&CertCache::new(), vec![leaf], &key, &mut valid);
        assert_eq!(status, Pkcs12ReaderStatusCode::Success);
        assert_eq!(valid[0].nickname, "Ec");
    }

    #[test]
    fn unrelated_cert() {
        let key = key_data(rsa_key(Some(vec![1]), b"k"));
        let other = cert(b"other", b"subj", b"Other", rsa_key(Some(vec![1]), b"x"));
        let mut valid = Vec::new();
        let status = run(&CertCache::new(), vec![other], &key, &mut valid);
        assert_eq!(
            status,
            Pkcs12ReaderStatusCode::Pkcs12NoValidCertificatesFound
        );
        assert!(valid.is_empty());

        // The other way round: an EC key, and an RSA certificate.
        let ec = key_data(ec_key(Some(vec![4, 9]), b"e"));
        let rsa_cert = cert(b"rsa", b"subj", b"Rsa", rsa_key(Some(vec![1]), b"r"));
        let status = run(&CertCache::new(), vec![rsa_cert], &ec, &mut valid);
        assert_eq!(
            status,
            Pkcs12ReaderStatusCode::Pkcs12NoValidCertificatesFound
        );
        assert!(valid.is_empty());
    }

    #[test]
    fn cert_exists() {
        let cache = CertCache::from_certs(&[cached(b"leaf", "installed")]);
        let key = key_data(rsa_key(Some(vec![1]), b"k"));
        let leaf = cert(b"leaf", b"subj", b"Leaf", rsa_key(Some(vec![1]), b"k"));
        let mut valid = Vec::new();
        let status = run(&cache, vec![leaf], &key, &mut valid);
        assert_eq!(status, Pkcs12ReaderStatusCode::AlreadyExists);
        assert!(valid.is_empty());
    }

    #[test]
    fn nickname_from_existing_cert_with_same_subject() {
        let cache = CertCache::from_certs(&[cached(b"old", "existing")]);
        let key = key_data(rsa_key(Some(vec![1]), b"k"));
        // The subject of the new certificate is the DER of the cached one.
        let leaf = cert(b"new", b"old", b"Other", rsa_key(Some(vec![1]), b"k"));
        let mut valid = Vec::new();
        let status = run(&cache, vec![leaf], &key, &mut valid);
        assert_eq!(status, Pkcs12ReaderStatusCode::Success);
        assert_eq!(valid[0].nickname, "existing");
    }

    #[test]
    fn unique_nickname_gets_a_number() {
        let cache = CertCache::from_certs(&[cached(b"x", "Leaf")]);
        let key = key_data(rsa_key(Some(vec![1]), b"k"));
        let leaf = cert(b"leaf", b"new", b"Leaf", rsa_key(Some(vec![1]), b"k"));
        let mut valid = Vec::new();
        let status = run(&cache, vec![leaf], &key, &mut valid);
        assert_eq!(status, Pkcs12ReaderStatusCode::Success);
        assert_eq!(valid[0].nickname, "Leaf 1");
    }

    #[test]
    fn unique_nickname_gives_up_after_100_tries() {
        let mut names = vec!["Leaf".to_string()];
        names.extend((1..100).map(|n| format!("Leaf {n}")));
        let set: BTreeSet<&str> = names.iter().map(String::as_str).collect();
        assert_eq!(
            make_nickname_unique(&set, "Leaf"),
            Err(Pkcs12ReaderStatusCode::Pkcs12ReachedMaxAttemptForUniqueness)
        );
        assert_eq!(make_nickname_unique(&set, "Other"), Ok("Other".to_string()));
    }

    #[test]
    fn default_nickname_when_label_is_missing() {
        let key = key_data(rsa_key(Some(vec![1]), b"k"));
        let leaf = FakeX509 {
            der: b"leaf".to_vec(),
            subject: Some(b"subj".to_vec()),
            common_name: None,
            public_key: Some(rsa_key(Some(vec![1]), b"k")),
            ..FakeX509::default()
        };
        let mut valid = Vec::new();
        let status = run(&CertCache::new(), vec![leaf], &key, &mut valid);
        assert_eq!(status, Pkcs12ReaderStatusCode::Success);
        assert_eq!(valid[0].nickname, DEFAULT_NICKNAME);
    }

    #[test]
    fn missing_certs_or_key() {
        let key = key_data(rsa_key(Some(vec![1]), b"k"));
        let mut valid = Vec::new();
        assert_eq!(
            validate_and_prepare_cert_data(&CertCache::new(), &reader(), None, &key, &mut valid),
            Pkcs12ReaderStatusCode::CertificateDataMissed
        );
        let no_key = KeyData::<FakePKey>::default();
        assert_eq!(
            validate_and_prepare_cert_data(
                &CertCache::new(),
                &reader(),
                Some(Vec::new()),
                &no_key,
                &mut valid
            ),
            Pkcs12ReaderStatusCode::KeyDataMissed
        );
    }

    #[test]
    fn cert_without_der_stops_with_its_status() {
        let key = key_data(rsa_key(Some(vec![1]), b"k"));
        let broken = cert(b"", b"subj", b"Leaf", rsa_key(Some(vec![1]), b"k"));
        let mut valid = Vec::new();
        assert_eq!(
            run(&CertCache::new(), vec![broken], &key, &mut valid),
            Pkcs12ReaderStatusCode::Pkcs12CertDerFailed
        );
    }

    #[test]
    fn certificates_are_taken_from_the_end() {
        let key = key_data(rsa_key(Some(vec![1]), b"k"));
        let first = cert(b"first", b"s1", b"One", rsa_key(Some(vec![1]), b"k"));
        let last = cert(b"last", b"s2", b"Two", rsa_key(Some(vec![1]), b"k"));
        let mut valid = Vec::new();
        let status = run(&CertCache::new(), vec![first, last], &key, &mut valid);
        assert_eq!(status, Pkcs12ReaderStatusCode::Success);
        assert_eq!(valid[0].cert_der.value(), b"last");
        assert_eq!(valid[0].nickname, "Two");
        assert_eq!(valid[1].cert_der.value(), b"first");
        assert_eq!(valid[1].nickname, "One");
    }

    #[test]
    fn existing_valid_entries_count_as_success() {
        let key = key_data(rsa_key(Some(vec![1]), b"k"));
        let mut valid = vec![CertData {
            x509: cert(b"earlier", b"s0", b"Zero", rsa_key(Some(vec![1]), b"k")),
            nickname: "earlier".to_string(),
            cert_der: crate::kcer::CertDer(b"earlier".to_vec()),
        }];
        let unrelated = cert(b"other", b"s1", b"Other", rsa_key(Some(vec![1]), b"x"));
        let status = validate_and_prepare_cert_data(
            &CertCache::new(),
            &reader(),
            Some(vec![unrelated]),
            &key,
            &mut valid,
        );
        assert_eq!(status, Pkcs12ReaderStatusCode::Success);
        assert_eq!(valid.len(), 1);
    }

    #[test]
    fn import_error_message_and_error_conversion() {
        assert_eq!(
            make_pkcs12_cert_import_error_message(Pkcs12ReaderStatusCode::Pkcs12InvalidMac),
            "Chaps util cert import failed with 37"
        );
        assert_eq!(
            convert_pkcs12_parsing_error(Pkcs12ReaderStatusCode::Pkcs12WrongPassword),
            Error::Pkcs12WrongPassword
        );
        assert_eq!(
            convert_pkcs12_parsing_error(Pkcs12ReaderStatusCode::Pkcs12UnsupportedFile),
            Error::FailedToParsePkcs12
        );
        assert_eq!(
            convert_pkcs12_parsing_error(Pkcs12ReaderStatusCode::Pkcs12InvalidFile),
            Error::InvalidPkcs12
        );
    }
}
