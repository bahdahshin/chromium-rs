// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests with the inputs and expected values of the C++ unit tests. The
//! primitives are the reference implementations in `reference.rs`, so the
//! expected values are compared with real output.

use crate::evp::KeyCodec;
use crate::hash::{self, HashKind};
use crate::kdf::{Pbkdf2HmacSha1Params, ScryptParams};
use crate::pem::{PemDecoder, PemToken};
use crate::primitives::{HashState, HmacState, Primitives};
use crate::reference;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use third_party_api::crypto::SecureRandom;

fn hex(text: &str) -> Vec<u8> {
    chromium_base::strings::hex_decode(text).unwrap_or_default()
}

fn arr16(text: &str) -> [u8; 16] {
    let mut out = [0; 16];
    for (dst, src) in out.iter_mut().zip(hex(text)) {
        *dst = src;
    }
    out
}

/// True if `f` panics. The C++ tests use death tests for the same cases.
fn panics(f: impl FnOnce()) -> bool {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_err()
}

/// key, iv or counter, input, output
type CipherVector = (Vec<u8>, [u8; 16], Vec<u8>, Vec<u8>);

/// The primitives of the tests. Every call is made by the reference
/// implementation in `reference.rs`.
struct Fake;

/// The hash and MAC states compute the digest with the reference
/// implementation, so the C++ vectors are checked against real digests.
struct FakeHash {
    kind: HashKind,
    data: Vec<u8>,
}

impl HashState for FakeHash {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }
    fn finish(&mut self) -> Vec<u8> {
        reference::digest(reference::Alg::from(self.kind), &self.data)
    }
    fn digest_size(&self) -> usize {
        hash::digest_size_for_hash_kind(self.kind)
    }
    fn clone_state(&self) -> Box<dyn HashState> {
        Box::new(FakeHash {
            kind: self.kind,
            data: self.data.clone(),
        })
    }
}

struct FakeHmac {
    kind: HashKind,
    key: Vec<u8>,
    data: Vec<u8>,
}

impl HmacState for FakeHmac {
    fn update(&mut self, data: &[u8]) {
        self.data.extend_from_slice(data);
    }
    fn finish(&mut self) -> Vec<u8> {
        reference::hmac(reference::Alg::from(self.kind), &self.key, &self.data)
    }
}

impl Primitives for Fake {
    fn hash_start(&self, kind: HashKind) -> Box<dyn HashState> {
        Box::new(FakeHash {
            kind,
            data: Vec::new(),
        })
    }

    fn hmac_start(&self, kind: HashKind, key: &[u8]) -> Box<dyn HmacState> {
        Box::new(FakeHmac {
            kind,
            key: key.to_vec(),
            data: Vec::new(),
        })
    }

    fn hkdf(
        &self,
        kind: HashKind,
        secret: &[u8],
        salt: &[u8],
        info: &[u8],
        out: &mut [u8],
    ) -> bool {
        let okm = reference::hkdf(reference::Alg::from(kind), secret, salt, info, out.len());
        out.copy_from_slice(&okm);
        true
    }

    fn pbkdf2_hmac_sha1(
        &self,
        password: &[u8],
        salt: &[u8],
        iterations: u32,
        out: &mut [u8],
    ) -> bool {
        let okm = reference::pbkdf2_hmac_sha1(password, salt, iterations, out.len());
        out.copy_from_slice(&okm);
        true
    }

    fn scrypt(&self, password: &[u8], salt: &[u8], params: &ScryptParams, out: &mut [u8]) -> bool {
        match reference::scrypt(
            password,
            salt,
            params.cost,
            params.block_size,
            params.parallelization,
            out.len(),
        ) {
            Some(bytes) => {
                out.copy_from_slice(&bytes);
                true
            }
            None => false,
        }
    }

    fn aes_cbc_encrypt(&self, key: &[u8], iv: &[u8; 16], plaintext: &[u8]) -> Vec<u8> {
        reference::aes_cbc_encrypt(key, iv, plaintext).expect("the crate checks the key size")
    }

    fn aes_cbc_decrypt(&self, key: &[u8], iv: &[u8; 16], ciphertext: &[u8]) -> Option<Vec<u8>> {
        reference::aes_cbc_decrypt(key, iv, ciphertext)
    }

    fn aes_ctr(&self, key: &[u8], counter: &[u8; 16], input: &[u8], output: &mut [u8]) -> bool {
        match reference::aes_ctr(key, counter, input) {
            Some(bytes) => {
                output.copy_from_slice(&bytes);
                true
            }
            None => false,
        }
    }

    fn clear_errors(&self) {}
}

/// Fills each byte with its index plus one, so the output is not trivial.
/// The operating system's random bytes, as `base::RandBytes` gives them.
struct OsRandom;

impl SecureRandom for OsRandom {
    fn fill(&self, out: &mut [u8]) {
        use std::io::Read;
        let mut source = std::fs::File::open("/dev/urandom").expect("open /dev/urandom");
        source.read_exact(out).expect("read /dev/urandom");
    }
}

fn is_trivial(bytes: &[u8]) -> bool {
    bytes
        .first()
        .is_none_or(|first| bytes.iter().all(|b| b == first))
}

fn a_repeated(count: usize) -> Vec<u8> {
    vec![b'a'; count]
}

// ---- sha2_unittest.cc ----

#[test]
fn sha256_empty() {
    let fake = Fake;
    assert_eq!(
        crate::sha2::sha256_hash(&fake, &[]).to_vec(),
        hex("e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855")
    );
}

#[test]
fn sha256_test1() {
    let expected = hex("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    let fake = Fake;
    assert_eq!(crate::sha2::sha256_hash(&fake, b"abc").to_vec(), expected);
}

#[test]
fn sha256_test1_string() {
    let expected = hex("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    let fake = Fake;
    let hash = crate::sha2::sha256_hash_string(&fake, b"abc");
    assert_eq!(hash.len(), crate::sha2::SHA256_LENGTH);
    assert_eq!(hash, expected);
}

#[test]
fn sha256_test2() {
    let input = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
    let expected = hex("248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
    let fake = Fake;
    assert_eq!(crate::sha2::sha256_hash(&fake, input).to_vec(), expected);
}

#[test]
fn sha256_test3() {
    let input = a_repeated(1_000_000);
    let expected = hex("cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
    let fake = Fake;
    assert_eq!(crate::sha2::sha256_hash(&fake, &input).to_vec(), expected);
}

// ---- hash_unittest.cc ----

#[test]
fn hash_sha256_fips_short_message() {
    let message = hex("0a27847cdc98bd6f62220b046edd762b");
    let expected = hex("80c25ec1600587e7f28b18b1b18e3cdc89928e39cab3bc25e4d4a4c139bcedc4");
    let fake = Fake;
    assert_eq!(hash::sha256(&fake, &message).to_vec(), expected);
}

#[test]
fn hash_sha384() {
    let message = hex("e1bb967b5d379a4aa39050274d09bd93");
    let expected = hex(concat!(
        "3b04f96965ad2fbabd4df25d5d8c95589d069c312ee48539090b2d7b495d2446",
        "c31eb2b8f8ffb3012bdce065323d9f48"
    ));
    let fake = Fake;
    let mut digest = [0; 48];
    hash::hash_into(&fake, HashKind::Sha384, &message, &mut digest);
    assert_eq!(digest.to_vec(), expected);
}

#[test]
fn hash_sha512() {
    let message = hex("cd67bd4054aaa3baa0db178ce232fd5a");
    let expected = hex(concat!(
        "0d8521f8f2f3900332d1a1a55c60ba81d04d28dfe8c504b6328ae787925fe018",
        "8f2ba91c3a9f0c1653c4bf0ada356455ea36fd31f8e73e3951cad4ebba8c6e04"
    ));
    let fake = Fake;
    assert_eq!(hash::sha512(&fake, &message).to_vec(), expected);
}

#[test]
fn hash_wrong_digest_size_dies() {
    let input = [0u8; 16];
    let fake = Fake;
    let mut small = [0u8; 16];
    let mut big = [0u8; 128];
    assert!(panics(|| hash::hash_into(
        &fake,
        HashKind::Sha256,
        &input,
        &mut small
    )));
    assert!(panics(|| hash::hash_into(
        &fake,
        HashKind::Sha256,
        &input,
        &mut big
    )));
    assert!(panics(|| hash::hash_into(
        &fake,
        HashKind::Sha256,
        b"input",
        &mut small
    )));
    assert!(panics(|| hash::hash_into(
        &fake,
        HashKind::Sha256,
        b"input",
        &mut big
    )));
}

#[test]
fn hash_use_after_finish_dies() {
    let fake = Fake;
    let mut hasher = hash::Hasher::new(&fake, HashKind::Sha256);
    hasher.update(&[]);
    let mut result = [0u8; 32];
    hasher.finish(&mut result);
    assert!(panics(|| hasher.update(&[])));
    assert!(panics(|| hasher.finish(&mut result)));
}

#[test]
fn hash_string_view_hash() {
    let expected = hex("dffd6021bb2bd5b0af676290809ec3a53191dd81c7f70a4b28688a362182986f");
    let fake = Fake;
    assert_eq!(hash::sha256(&fake, b"Hello, World!").to_vec(), expected);
}

#[test]
fn hash_digest_sizes() {
    assert_eq!(hash::digest_size_for_hash_kind(HashKind::Sha256), 32);
    assert_eq!(hash::digest_size_for_hash_kind(HashKind::Sha384), 48);
    assert_eq!(hash::digest_size_for_hash_kind(HashKind::Sha512), 64);
}

// ---- hmac_unittest.cc ----

#[test]
fn hmac_one_shot_sha256() {
    let expected = hex("773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe");
    let fake = Fake;
    let (key, data) = (vec![0xaa; 20], vec![0xdd; 50]);
    let result = crate::hmac::sign_sha256(&fake, &key, &data);
    assert_eq!(result.to_vec(), expected);
    assert!(crate::hmac::verify_sha256(&fake, &key, &data, &result));
    let mut bad = result;
    bad[0] ^= 0x01;
    assert!(!crate::hmac::verify_sha256(&fake, &key, &data, &bad));
}

#[test]
fn hmac_one_shot_sha384() {
    let expected = hex(concat!(
        "88062608d3e6ad8a0aa2ace014c8a86f0aa635d947ac9febe83ef4e55966144b",
        "2a5ab39dc13814b94e3ab6e101a34f27"
    ));
    let fake = Fake;
    let (key, data) = (vec![0xaa; 20], vec![0xdd; 50]);
    let mut result = [0u8; 48];
    crate::hmac::sign(&fake, HashKind::Sha384, &key, &data, &mut result);
    assert_eq!(result.to_vec(), expected);
    assert!(crate::hmac::verify(
        &fake,
        HashKind::Sha384,
        &key,
        &data,
        &result
    ));
    result[0] ^= 0x01;
    assert!(!crate::hmac::verify(
        &fake,
        HashKind::Sha384,
        &key,
        &data,
        &result
    ));
}

#[test]
fn hmac_one_shot_sha512() {
    let expected = hex(concat!(
        "fa73b0089d56a284efb0f0756c890be9b1b5dbdd8ee81a3655f83e33b2279d39",
        "bf3e848279a722c806b485a47e67c807b946a337bee8942674278859e13292fb"
    ));
    let fake = Fake;
    let (key, data) = (vec![0xaa; 20], vec![0xdd; 50]);
    let result = crate::hmac::sign_sha512(&fake, &key, &data);
    assert_eq!(result.to_vec(), expected);
    assert!(crate::hmac::verify_sha512(&fake, &key, &data, &result));
    let mut bad = result;
    bad[0] ^= 0x01;
    assert!(!crate::hmac::verify_sha512(&fake, &key, &data, &bad));
}

#[test]
fn hmac_one_shot_wrong_length_dies() {
    let fake = Fake;
    let key = [0u8; 32];
    let data = [0u8; 32];
    let mut small = [0u8; 16];
    let mut big = [0u8; 128];
    assert!(panics(|| crate::hmac::sign(
        &fake,
        HashKind::Sha256,
        &key,
        &data,
        &mut small
    )));
    assert!(panics(|| crate::hmac::sign(
        &fake,
        HashKind::Sha256,
        &key,
        &data,
        &mut big
    )));
    assert!(panics(|| {
        let _ = crate::hmac::verify(&fake, HashKind::Sha256, &key, &data, &small);
    }));
    assert!(panics(|| {
        let _ = crate::hmac::verify(&fake, HashKind::Sha256, &key, &data, &big);
    }));
}

#[test]
fn hmac_streaming_sha512() {
    let expected = hex(concat!(
        "fa73b0089d56a284efb0f0756c890be9b1b5dbdd8ee81a3655f83e33b2279d39",
        "bf3e848279a722c806b485a47e67c807b946a337bee8942674278859e13292fb"
    ));
    let fake = Fake;
    let key = vec![0xaa; 20];
    let (data1, data2) = (vec![0xdd; 32], vec![0xdd; 18]);
    let mut signer = crate::hmac::HmacSigner::new(&fake, HashKind::Sha512, &key);
    signer.update(&data1);
    signer.update(&data2);
    let result = signer.finish();
    assert_eq!(result, expected);
    let mut verifier = crate::hmac::HmacVerifier::new(&fake, HashKind::Sha512, &key);
    verifier.update(&data1);
    verifier.update(&data2);
    assert!(verifier.finish(&result));
}

// ---- hash_unittest.cc (HashFile) ----

/// A file opened from the disk, as `base::File` is in C++. A file that could not
/// be opened is not valid.
struct DiskFile(Option<std::fs::File>);

impl hash::FileLike for DiskFile {
    fn is_valid(&self) -> bool {
        self.0.is_some()
    }
    fn read_at_current_pos(&mut self, buffer: &mut [u8]) -> Option<usize> {
        use std::io::Read;
        self.0.as_mut()?.read(buffer).ok()
    }
}

fn test_data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

#[test]
fn hash_file_success() {
    let fake = Fake;
    let cases = [
        (
            HashKind::Sha256,
            "f286954f1cd9bf768df3ce4184dfe19b463ab20e8152c73c6cb8fa626122832f",
        ),
        (
            HashKind::Sha512,
            concat!(
                "99348f3093f3cc287c781019c854e0101f3c7f4b88b8a15621f75dae99970950",
                "63be3003154c7966b0a97e611729e2cabee706f7ce5d0d6605d71392fa941948"
            ),
        ),
    ];
    for (kind, hash_hex) in cases {
        let mut file = DiskFile(std::fs::File::open(test_data("plain-text.txt")).ok());
        let mut digest = vec![0; hash::digest_size_for_hash_kind(kind)];
        assert!(hash::hash_file(&fake, kind, &mut file, &mut digest));
        assert_eq!(digest, hex(hash_hex));
    }
}

#[test]
fn hash_file_failure() {
    let fake = Fake;
    let mut file = DiskFile(std::fs::File::open(test_data("does-not-exist")).ok());
    let mut buffer = [0u8; 64];
    buffer[0] = 1;
    assert!(!hash::hash_file(
        &fake,
        HashKind::Sha256,
        &mut file,
        &mut buffer
    ));
    assert!(buffer.iter().all(|&v| v == 0));
}

// ---- kdf_unittest.cc ----

#[test]
fn kdf_pbkdf2_hmac_sha1_known_answers() {
    let cases = [
        (1u32, "0c60c80f961f0e71f3a9b524af6012062fe037a6"),
        (2u32, "ea6c014dc72d6f8ccd1ed92ace1d41f0d8de8957"),
    ];
    let fake = Fake;
    for (iterations, result) in cases {
        let mut key = [0u8; 20];
        crate::kdf::pbkdf2_hmac_sha1(
            &fake,
            &Pbkdf2HmacSha1Params { iterations },
            b"password",
            b"salt",
            &mut key,
            crate::subtle_passkey::SubtlePassKey::for_testing(),
        );
        assert_eq!(key.to_vec(), hex(result));
    }
}

#[test]
fn kdf_scrypt_known_answers() {
    let expected = hex(concat!(
        "fdbabe1c9d3472007856e7190d01e9fe7c6ad7cbc8237830e77376634b373162",
        "2eaf30d92e22a3886ff109279d9830dac727afb94a83ee6d8360cbdfa2cc0640"
    ));
    let fake = Fake;
    let params = ScryptParams {
        cost: 1024,
        block_size: 8,
        parallelization: 16,
        max_memory_bytes: 0,
    };
    let mut key = [0u8; 64];
    crate::kdf::scrypt(
        &fake,
        &params,
        b"password",
        b"NaCl",
        &mut key,
        crate::subtle_passkey::SubtlePassKey::for_testing(),
    );
    assert_eq!(key.to_vec(), expected);
}

#[test]
fn kdf_invalid_scrypt_parameters() {
    let fake = Fake;
    let params = ScryptParams {
        cost: 1023,
        block_size: 8,
        parallelization: 16,
        max_memory_bytes: 0,
    };
    let mut key = [0u8; 64];
    assert!(panics(|| crate::kdf::scrypt(
        &fake,
        &params,
        b"password",
        b"NaCl",
        &mut key,
        crate::subtle_passkey::SubtlePassKey::for_testing()
    )));
}

#[test]
fn kdf_hkdf_sha256_known_answer() {
    let secret = vec![0x0b; 22];
    let salt = hex("000102030405060708090a0b0c");
    let info = hex("f0f1f2f3f4f5f6f7f8f9");
    let expected = hex(concat!(
        "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf",
        "34007208d5b887185865"
    ));
    let fake = Fake;
    let mut out = [0u8; 42];
    crate::kdf::hkdf(&fake, HashKind::Sha256, &secret, &salt, &info, &mut out);
    assert_eq!(out.to_vec(), expected);
    let array = crate::kdf::hkdf_array::<42>(&fake, HashKind::Sha256, &secret, &salt, &info);
    assert_eq!(array.to_vec(), expected);
}

// ---- aes_cbc_unittest.cc ----

const CBC_KEY_128: &str = "2b7e151628aed2a6abf7158809cf4f3c";
const CBC_IV: &str = "000102030405060708090a0b0c0d0e0f";
const CBC_PT_64: &str = concat!(
    "6bc1bee22e409f96e93d7e117393172a",
    "ae2d8a571e03ac9c9eb76fac45af8e51",
    "30c81c46a35ce411e5fbc1191a0a52ef",
    "f69f2445df4f9b17ad2b417be66c3710"
);
const CBC_CT_64: &str = concat!(
    "7649abac8119b246cee98e9b12e9197d",
    "5086cb9b507219ee95db113a917678b2",
    "73bed6b8e3c1743b7116e69e22229516",
    "3ff1caa1681fac09120eca307586e1a7",
    "8cb82807230e1321d3fae00d18cc2012"
);

fn cbc_cases() -> Vec<CipherVector> {
    vec![
        (
            hex(CBC_KEY_128),
            arr16(CBC_IV),
            hex(CBC_PT_64),
            hex(CBC_CT_64),
        ),
        (
            hex("603deb1015ca71be2b73aef0857d77811f352c073b6108d72d9810a30914dff4"),
            arr16(CBC_IV),
            hex(concat!(
                "6bc1bee22e409f96e93d7e117393172a",
                "ae2d8a571e03ac9c9eb76fac45af8e51",
                "30c81c46a35ce411e5fbc1191a0a52ef",
                "f69f2445df4f9b17ad2b417be6"
            )),
            hex(concat!(
                "f58c4c04d6e5f1ba779eabfb5f7bfbd6",
                "9cfc4e967edb808d679f777bc6702c7d",
                "39f23369a9d9bacfa530e26304231461",
                "c9aaf02a6a54e9e242ccbf48c59daca6"
            )),
        ),
    ]
}

#[test]
fn aes_cbc_known_answers() {
    let cases = cbc_cases();
    let fake = Fake;
    for (key, iv, plaintext, ciphertext) in &cases {
        let computed = crate::aes_cbc::encrypt(&fake, key, iv, plaintext);
        assert_eq!(&computed, ciphertext);
        let decrypted = crate::aes_cbc::decrypt(&fake, key, iv, &computed);
        assert_eq!(decrypted.as_ref(), Some(plaintext));
    }
}

#[test]
fn aes_cbc_decrypt_failure() {
    let (key, iv) = (hex(CBC_KEY_128), arr16(CBC_IV));
    let plaintext = hex(CBC_PT_64);
    let fake = Fake;
    let mut ciphertext = crate::aes_cbc::encrypt(&fake, &key, &iv, &plaintext);
    let last = ciphertext.len() - 1;
    ciphertext[last] ^= 0x01;
    assert!(crate::aes_cbc::decrypt(&fake, &key, &iv, &ciphertext).is_none());
}

#[test]
fn aes_cbc_wrong_key_size_dies() {
    let fake = Fake;
    let iv = [0u8; 16];
    let data = [0u8; 16];
    assert!(panics(|| {
        let _ = crate::aes_cbc::encrypt(&fake, &[0; 8], &iv, &data);
    }));
    assert!(panics(|| {
        let _ = crate::aes_cbc::encrypt(&fake, &[0; 24], &iv, &data);
    }));
    assert!(panics(|| {
        let _ = crate::aes_cbc::decrypt(&fake, &[0; 8], &iv, &data);
    }));
    assert!(panics(|| {
        let _ = crate::aes_cbc::decrypt(&fake, &[0; 24], &iv, &data);
    }));
}

// ---- aes_ctr_unittest.cc ----

fn ctr_key() -> Vec<u8> {
    hex("ff00ee11dd22cc33bb44aa5599668877")
}
fn ctr_counter() -> [u8; 16] {
    arr16("0123456789abcdef0123456789abcdef")
}

#[test]
fn aes_ctr_known_answers() {
    let (key, counter) = (ctr_key(), ctr_counter());
    let plaintext = hex("0a0b0c0d0e");
    let ciphertext = hex("d707484f58");
    let fake = Fake;
    let mut out_ct = [0u8; 5];
    crate::aes_ctr::encrypt(&fake, &key, &counter, &plaintext, &mut out_ct);
    let mut out_pt = [0u8; 5];
    crate::aes_ctr::decrypt(&fake, &key, &counter, &out_ct, &mut out_pt);
    assert_eq!(out_pt.to_vec(), plaintext);
    assert_eq!(out_ct.to_vec(), ciphertext);
}

#[test]
fn aes_ctr_in_place_copies_input() {
    let (key, counter) = (ctr_key(), ctr_counter());
    let plaintext = hex("0a0b0c0d0e");
    let ciphertext = hex("d707484f58");
    let fake = Fake;
    // C++ encrypts in place. Rust needs a copy of the input.
    let mut in_place = [0x0a, 0x0b, 0x0c, 0x0d, 0x0e];
    let input = in_place;
    crate::aes_ctr::encrypt(&fake, &key, &counter, &input, &mut in_place);
    assert_eq!(in_place.to_vec(), ciphertext);
    let input = in_place;
    crate::aes_ctr::decrypt(&fake, &key, &counter, &input, &mut in_place);
    assert_eq!(in_place.to_vec(), plaintext);
}

#[test]
fn aes_ctr_mismatched_buffer_sizes_die() {
    let (key, counter) = (ctr_key(), ctr_counter());
    let fake = Fake;
    let input = [0u8; 5];
    let mut small = [0u8; 4];
    let mut large = [0u8; 6];
    assert!(panics(|| crate::aes_ctr::encrypt(
        &fake, &key, &counter, &input, &mut small
    )));
    assert!(panics(|| crate::aes_ctr::encrypt(
        &fake, &key, &counter, &input, &mut large
    )));
    assert!(panics(|| crate::aes_ctr::decrypt(
        &fake, &key, &counter, &input, &mut small
    )));
    assert!(panics(|| crate::aes_ctr::decrypt(
        &fake, &key, &counter, &input, &mut large
    )));
}

// ---- secure_hash_unittest.cc ----

fn secure_hash_fake() -> Fake {
    Fake
}

fn secure_hash_params() -> [(crate::secure_hash::Algorithm, HashKind, usize); 2] {
    [
        (crate::secure_hash::Algorithm::Sha256, HashKind::Sha256, 32),
        (crate::secure_hash::Algorithm::Sha512, HashKind::Sha512, 64),
    ]
}

#[test]
fn secure_hash_test_update() {
    let fake = secure_hash_fake();
    for (algorithm, kind, length) in secure_hash_params() {
        let input = a_repeated(500_000);
        let mut output = vec![0; length];
        let mut ctx = crate::secure_hash::create(&fake, algorithm);
        ctx.update(&input);
        ctx.update(&input);
        ctx.finish(&mut output);
        let expected = match kind {
            HashKind::Sha512 => hex("e718483d0ce769644e2e42c7bc15b4638e1f98b13b2044285632a803afa973ebde0ff244877ea60a4cb0432ce577c31beb009c5c2c49aa2e4eadb217ad8cc09b"),
            _ => hex("cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"),
        };
        assert_eq!(output, expected);
    }
}

#[test]
fn secure_hash_test_clone() {
    let fake = secure_hash_fake();
    let input1 = a_repeated(10001);
    let input2 = vec![b'd'; 10001];
    let expected_1 = [
        hex("0cab99a058600ffaad1292d0c53c0548ebaf88dd1d01030345705f018a813909"),
        hex("ea03b2233229c8878633a370c7b240eaefd955e2b379d6b33f5eff89fd867b10e2c13b2ff52980a0b0f9cf47a7ff73acd2669e53789fc6077ab7091fa43b1800"),
    ];
    let expected_12 = [
        hex("4c8e265ac3851f1fa5041cc788531cc7804715fb47ff72b12837b04d6e222e4d"),
        hex("416d468d8a843df943ace64d5b60d71ab1e62dd3e697af6f34978f01d41506fa69480e240d988476d2954c1602fd71d425b38ff260a30edbe98732fcf32d0a28"),
    ];
    for (index, (algorithm, _, length)) in secure_hash_params().into_iter().enumerate() {
        let mut ctx1 = crate::secure_hash::create(&fake, algorithm);
        ctx1.update(&input1);
        let mut ctx2 = ctx1.clone_box();
        let mut ctx3 = ctx2.clone_box();
        ctx1.update(&input2);
        let mut output1 = vec![0; length];
        ctx1.finish(&mut output1);
        ctx2.update(&input2);
        let mut output2 = vec![0; length];
        ctx2.finish(&mut output2);
        assert_eq!(output1, output2);
        assert_eq!(output1, expected_12[index]);
        let mut output3 = vec![0; length];
        ctx3.finish(&mut output3);
        assert_eq!(output3, expected_1[index]);
    }
}

#[test]
fn secure_hash_test_length() {
    let fake = secure_hash_fake();
    for (algorithm, _, length) in secure_hash_params() {
        let ctx = crate::secure_hash::create(&fake, algorithm);
        assert_eq!(ctx.get_hash_length(), length);
    }
}

#[test]
fn secure_hash_equality() {
    let fake = secure_hash_fake();
    let input1 = a_repeated(10001);
    let input2 = vec![b'd'; 10001];
    for (algorithm, _, length) in secure_hash_params() {
        let mut ctx1 = crate::secure_hash::create(&fake, algorithm);
        ctx1.update(&input1);
        ctx1.update(&input2);
        let mut output1 = vec![0; length];
        ctx1.finish(&mut output1);
        let mut ctx2 = crate::secure_hash::create(&fake, algorithm);
        let mut concatenated = input1.clone();
        concatenated.extend_from_slice(&input2);
        ctx2.update(&concatenated);
        let mut output2 = vec![0; length];
        ctx2.finish(&mut output2);
        assert_eq!(output1, output2);
    }
}

// ---- random_unittest.cc ----

#[test]
fn random_rand_bytes() {
    let mut bytes = [0u8; 16];
    crate::random::rand_bytes(&OsRandom, &mut bytes);
    assert!(!is_trivial(&bytes));
}

#[test]
fn random_rand_bytes_as_vector() {
    let vector = crate::random::rand_bytes_as_vector(&OsRandom, 16);
    assert_eq!(vector.len(), 16);
    assert!(!is_trivial(&vector));
}

#[test]
fn random_rand_bytes_as_array() {
    let array = crate::random::rand_bytes_as_array::<16>(&OsRandom);
    assert!(!is_trivial(&array));
}

// ---- process_bound_string_unittest.cc ----

fn check_default<T: Copy + Default + PartialEq + std::fmt::Debug>() {
    let value = crate::process_bound_string::ProcessBound::<T>::default();
    assert!(value.empty());
    assert_eq!(value.size(), 0);
    assert!(value.value().is_empty());
    assert!(value.secure_value().is_empty());
    assert!(!value.is_encrypted());
}

#[test]
fn process_bound_default_constructed() {
    check_default::<u8>();
    check_default::<u32>();
    check_default::<u16>();
}

fn check_test_cases<T: Copy + Default + PartialEq + std::fmt::Debug + From<u8>>() {
    for length in [0usize, 1, 15, 16, 17] {
        let value: Vec<T> = (0..length)
            .map(|i| T::from(b'0' + u8::try_from(i % 10).unwrap_or(0)))
            .collect();
        let bound = crate::process_bound_string::ProcessBound::new(&value, true);
        assert_eq!(bound.value(), value);
    }
}

#[test]
fn process_bound_test_cases() {
    check_test_cases::<u8>();
    check_test_cases::<u32>();
    check_test_cases::<u16>();
}

#[test]
fn process_bound_copy() {
    use crate::process_bound_string::ProcessBound;
    let str1 = ProcessBound::<u8>::new(b"hello", true);
    let str2 = str1.clone();
    assert_eq!(str2.value(), str1.value());
    assert_eq!(str1.value(), b"hello");
    assert_eq!(str2.is_encrypted(), str1.is_encrypted());
    let mut str3 = ProcessBound::<u8>::new(b"longer initial value", true);
    assert_eq!(str3.size(), 20);
    str3 = str1.clone();
    assert_eq!(str3.value(), b"hello");
    assert_eq!(str3.size(), 5);
    assert_eq!(str3.is_encrypted(), str1.is_encrypted());
    let mut unencrypted1 = ProcessBound::<u8>::new(b"unencrypted secret", false);
    assert_eq!(unencrypted1.size(), 18);
    let unencrypted2 = ProcessBound::<u8>::new(b"other", false);
    unencrypted1 = unencrypted2.clone();
    assert_eq!(unencrypted1.value(), b"other");
    assert_eq!(unencrypted1.size(), 5);
    assert!(!unencrypted1.is_encrypted());
    // Self-copy: the C++ operator checks `this != &other` and keeps the value.
    str3 = str3.clone();
    assert_eq!(str3.value(), b"hello");
    assert_eq!(str3.size(), 5);
    assert_eq!(str3.is_encrypted(), str1.is_encrypted());
}

#[test]
fn process_bound_move() {
    use crate::process_bound_string::ProcessBound;
    let mut str1 = ProcessBound::<u8>::new(b"hello", true);
    let was_encrypted = str1.is_encrypted();
    // Move constructor.
    let mut str2 = std::mem::take(&mut str1);
    assert_eq!(str2.value(), b"hello");
    assert_eq!(str2.size(), 5);
    assert!(!str2.empty());
    assert_eq!(str2.is_encrypted(), was_encrypted);
    assert!(str1.empty());
    assert_eq!(str1.size(), 0);
    assert!(str1.value().is_empty());
    assert!(str1.secure_value().is_empty());
    assert!(!str1.is_encrypted());
    // Move assignment over a value that is not empty.
    let mut str3 = ProcessBound::<u8>::new(b"world", true);
    assert_eq!(str3.value(), b"world");
    str3 = std::mem::take(&mut str2);
    assert_eq!(str3.value(), b"hello");
    assert_eq!(str3.size(), 5);
    assert!(!str3.empty());
    assert_eq!(str3.is_encrypted(), was_encrypted);
    assert!(str2.empty());
    assert_eq!(str2.size(), 0);
    assert!(str2.value().is_empty());
    assert!(str2.secure_value().is_empty());
    assert!(!str2.is_encrypted());
    // Move assignment over an unencrypted value.
    let mut unencrypted_dst = ProcessBound::<u8>::new(b"unencrypted destination", false);
    let mut unencrypted_src = ProcessBound::<u8>::new(b"unencrypted source", false);
    assert_eq!(unencrypted_dst.value(), b"unencrypted destination");
    unencrypted_dst = std::mem::take(&mut unencrypted_src);
    assert_eq!(unencrypted_dst.value(), b"unencrypted source");
    assert!(!unencrypted_dst.is_encrypted());
    assert!(unencrypted_src.empty());
    // Self-move: the C++ operator checks `this != &other` and keeps the value.
    // Moving the value out and back in is the same move as `str3 = str3`.
    let moved_out = str3;
    str3 = std::convert::identity(moved_out);
    assert_eq!(str3.value(), b"hello");
    assert_eq!(str3.size(), 5);
    assert!(!str3.empty());
    assert_eq!(str3.is_encrypted(), was_encrypted);
}

#[test]
fn process_bound_unencrypted() {
    let bound = crate::process_bound_string::ProcessBound::<u8>::new(b"hello", false);
    assert!(!bound.is_encrypted());
    assert_eq!(bound.value(), b"hello");
    assert_eq!(bound.secure_value().as_slice(), b"hello");
}

thread_local! {
    static LAST_DEALLOCATED: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[derive(Default)]
struct RecordDeallocatedBytes;

impl crate::process_bound_string::DeallocateObserver<u8> for RecordDeallocatedBytes {
    fn observe(&self, items: &[u8]) {
        LAST_DEALLOCATED.with(|last| *last.borrow_mut() = items.to_vec());
    }
}

#[test]
fn secure_allocator_zeroes_memory_before_deallocate() {
    use crate::process_bound_string::SecureBuffer;
    LAST_DEALLOCATED.with(|last| last.borrow_mut().clear());
    {
        let secret: SecureBuffer<u8, RecordDeallocatedBytes> =
            SecureBuffer::from_vec(vec![b's'; 64]);
        assert_eq!(secret.as_slice()[0], b's');
    }
    let last = LAST_DEALLOCATED.with(|last| last.borrow().clone());
    assert!(last.len() >= 64);
    assert!(last.iter().all(|byte| *byte == 0));
}

// ---- nss_util_unittest.cc ----

/// A platform with fixed environment, home directory and directories.
#[derive(Default)]
struct FakePlatform {
    env: BTreeMap<String, String>,
    home: Option<PathBuf>,
    dirs: RefCell<Vec<PathBuf>>,
}

impl crate::platform::Platform for FakePlatform {
    fn env_var(&self, name: &str) -> Option<String> {
        self.env.get(name).cloned()
    }
    fn home_dir(&self) -> Option<PathBuf> {
        self.home.clone()
    }
    fn is_chromeos(&self) -> bool {
        false
    }
    fn directory_exists(&self, path: &Path) -> bool {
        self.dirs.borrow().iter().any(|dir| dir == path)
    }
    fn create_directory(&self, path: &Path) -> bool {
        self.dirs.borrow_mut().push(path.to_path_buf());
        true
    }
}

#[test]
fn nss_prtime_conversion() {
    use crate::nss_util::{base_time_to_prtime, prtime_to_base_time};
    use chromium_base::time::Time;
    let epoch_micros = Time::UNIX_EPOCH.since_origin().in_micros();
    assert_eq!(prtime_to_base_time(0), Time::UNIX_EPOCH);
    assert_eq!(base_time_to_prtime(Time::UNIX_EPOCH), 0);
    // 2011-12-10 02:52:19.342 UTC, in microseconds since 1970.
    let pr_time: i64 = 1_323_485_539_342_000;
    let base = prtime_to_base_time(pr_time);
    assert_eq!(base.since_origin().in_micros(), pr_time + epoch_micros);
    assert_eq!(base_time_to_prtime(base), pr_time);
}

#[test]
fn nss_use_classic_folder_if_exists() {
    let home = PathBuf::from("/home/u");
    let platform = FakePlatform {
        home: Some(home.clone()),
        dirs: RefCell::new(vec![home.join(".pki/nssdb")]),
        ..Default::default()
    };
    assert_eq!(
        crate::nss_util::get_default_nss_config_directory(&platform),
        home.join(".pki/nssdb")
    );
}

#[test]
fn nss_use_xdg_data_folder() {
    let home = PathBuf::from("/home/u");
    let xdg = home.join(".FROM_ENV-local/share");
    let platform = FakePlatform {
        home: Some(home.clone()),
        env: BTreeMap::from([(
            "XDG_DATA_HOME".to_string(),
            xdg.to_string_lossy().into_owned(),
        )]),
        ..Default::default()
    };
    assert_eq!(
        crate::nss_util::get_default_nss_config_directory(&platform),
        xdg.join("pki/nssdb")
    );
}

#[test]
fn nss_use_xdg_data_folder_fallback() {
    let home = PathBuf::from("/home/u");
    let platform = FakePlatform {
        home: Some(home.clone()),
        env: BTreeMap::from([("XDG_DATA_HOME".to_string(), String::new())]),
        ..Default::default()
    };
    assert_eq!(
        crate::nss_util::get_default_nss_config_directory(&platform),
        home.join(".local/share/pki/nssdb")
    );
}

#[test]
fn nss_xdg_data_folder_strips_only_trailing_separators() {
    // FilePath::StripTrailingSeparators removes the separators at the end and
    // nothing else: a doubled or dotted component in the middle stays.
    let platform = FakePlatform {
        home: Some(PathBuf::from("/home/u")),
        env: BTreeMap::from([("XDG_DATA_HOME".to_string(), "/data//x/./y//".to_string())]),
        ..Default::default()
    };
    assert_eq!(
        crate::nss_util::get_default_nss_config_directory(&platform),
        PathBuf::from("/data//x/./y/pki/nssdb")
    );
    let root = FakePlatform {
        home: Some(PathBuf::from("/home/u")),
        env: BTreeMap::from([("XDG_DATA_HOME".to_string(), "///".to_string())]),
        ..Default::default()
    };
    assert_eq!(
        crate::nss_util::get_default_nss_config_directory(&root),
        PathBuf::from("/pki/nssdb")
    );
}

#[test]
fn nss_password_func_cancel_and_nul() {
    struct Delegate(&'static str, bool);
    impl crate::nss_crypto_module_delegate::CryptoModuleBlockingPasswordDelegate for Delegate {
        fn request_password(&self, _slot: &str, _retry: bool, cancelled: &mut bool) -> String {
            *cancelled = self.1;
            self.0.to_string()
        }
    }
    assert_eq!(
        crate::nss_util::pkcs11_password_func(None, "slot", false),
        None
    );
    let cancel = Delegate("x", true);
    assert_eq!(
        crate::nss_util::pkcs11_password_func(Some(&cancel), "slot", false),
        None
    );
    let nul = Delegate("ab\0cd", false);
    assert_eq!(
        crate::nss_util::pkcs11_password_func(Some(&nul), "slot", false),
        Some("ab".to_string())
    );
}

// ---- pem_unittest.cc ----

/// Reads the `-----BEGIN type-----` blocks of `text` whose body is base64. The
/// tests use it as the PEM decoder, since BoringSSL's decoder is not ported.
fn pem_blocks(text: &[u8]) -> Vec<PemToken> {
    let Ok(text) = std::str::from_utf8(text) else {
        return Vec::new();
    };
    let mut blocks = Vec::new();
    let mut current: Option<(String, String)> = None;
    for line in text.lines() {
        if let Some(name) = line
            .strip_prefix("-----BEGIN ")
            .and_then(|rest| rest.strip_suffix("-----"))
        {
            current = Some((name.to_string(), String::new()));
        } else if let Some(name) = line
            .strip_prefix("-----END ")
            .and_then(|rest| rest.strip_suffix("-----"))
        {
            if let Some((begin, body)) = current.take() {
                if begin == name {
                    if let Some(data) = chromium_base::strings::base64_decode(&body) {
                        blocks.push(PemToken { name: begin, data });
                    }
                }
            }
        } else if let Some((_, body)) = current.as_mut() {
            body.push_str(line.trim());
        }
    }
    blocks
}

struct TestPemDecoder;

impl PemDecoder for TestPemDecoder {
    fn decode(&self, text: &[u8], allowed_types: &[&str]) -> Vec<PemToken> {
        pem_blocks(text)
            .into_iter()
            .filter(|block| allowed_types.contains(&block.name.as_str()))
            .collect()
    }

    fn decode_single(&self, text: &[u8], allowed_type: &str) -> Option<Vec<u8>> {
        let mut found = pem_blocks(text)
            .into_iter()
            .filter(|block| block.name == allowed_type);
        let first = found.next()?;
        if found.next().is_some() {
            return None;
        }
        Some(first.data)
    }
}

#[test]
fn pem_single_message() {
    let result = crate::pem::single_message_from_file(
        &TestPemDecoder,
        &test_data("one-message.pem"),
        "SINGLE MESSAGE",
    );
    assert_eq!(result, Some(b"crypto test data single message".to_vec()));
}

#[test]
fn pem_multiple_messages() {
    let result = crate::pem::messages_from_file(
        &TestPemDecoder,
        &test_data("three-messages.pem"),
        &["TYPE ONE"],
    );
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].data, b"crypto test data message one");
    assert_eq!(result[1].data, b"crypto test data message three");
}

#[test]
fn pem_no_messages() {
    let file = test_data("not-pem.txt");
    assert!(crate::pem::messages_from_file(&TestPemDecoder, &file, &["BLOCK"]).is_empty());
    assert_eq!(
        crate::pem::single_message_from_file(&TestPemDecoder, &file, "BLOCK"),
        None
    );
}

// ---- evp_unittest.cc ----

/// Returns the length of the DER SEQUENCE at the front of `input`, if it is one
/// that fits in `input`. Keys are SEQUENCEs, so this is the outer structure of
/// the fixtures.
fn der_sequence_len(input: &[u8]) -> Option<usize> {
    let (&tag, rest) = input.split_first()?;
    if tag != 0x30 {
        return None;
    }
    let (&first, rest) = rest.split_first()?;
    let (len, header) = if first < 0x80 {
        (usize::from(first), 2)
    } else {
        let count = usize::from(first & 0x7f);
        if count == 0 || count > 4 {
            return None;
        }
        let bytes = rest.get(..count)?;
        let len = bytes
            .iter()
            .fold(0usize, |acc, byte| (acc << 8) | usize::from(*byte));
        (len, 2 + count)
    };
    let total = header.checked_add(len)?;
    (total <= input.len()).then_some(total)
}

/// Reads one key from the front of `input`, which is then moved past it.
fn parse_der_key(input: &mut &[u8]) -> Option<Vec<u8>> {
    let len = der_sequence_len(input)?;
    let (key, rest) = input.split_at(len);
    *input = rest;
    Some(key.to_vec())
}

/// A key codec that keeps keys as their DER bytes, which is enough to check the
/// logic of the crate around the codec.
struct DerCodec;

impl KeyCodec for DerCodec {
    type Key = Vec<u8>;

    fn parse_public_key(&self, input: &mut &[u8]) -> Option<Vec<u8>> {
        parse_der_key(input)
    }

    fn parse_private_key(&self, input: &mut &[u8]) -> Option<Vec<u8>> {
        parse_der_key(input)
    }

    fn marshal_public_key(&self, key: &Vec<u8>) -> Option<Vec<u8>> {
        Some(key.clone())
    }

    fn marshal_private_key(&self, key: &Vec<u8>) -> Option<Vec<u8>> {
        Some(key.clone())
    }
}

/// `EVPTest.PublicKeyRoundTrip`, with the RSA-2048 public key of `test_support.cc`.
#[test]
fn evp_public_key_round_trip() {
    let bytes: &[u8] = include_bytes!("../tests/data/rsa2048_public.der");
    let key = crate::evp::public_key_from_bytes(&DerCodec, bytes);
    let Some(key) = key else {
        panic!("the RSA-2048 public key must parse");
    };
    assert_eq!(crate::evp::public_key_to_bytes(&DerCodec, &key), bytes);
    let mut trailing = bytes.to_vec();
    trailing.push(0);
    assert_eq!(
        crate::evp::public_key_from_bytes(&DerCodec, &trailing),
        None
    );
}

/// `EVPTest.PrivateKeyRoundTrip`, with the RSA-2048 private key of `test_support.cc`.
#[test]
fn evp_private_key_round_trip() {
    let bytes: &[u8] = include_bytes!("../tests/data/rsa2048_private.der");
    let key = crate::evp::private_key_from_bytes(&DerCodec, bytes);
    let Some(key) = key else {
        panic!("the RSA-2048 private key must parse");
    };
    assert_eq!(crate::evp::private_key_to_bytes(&DerCodec, &key), bytes);
    let mut trailing = bytes.to_vec();
    trailing.push(0);
    assert_eq!(
        crate::evp::private_key_from_bytes(&DerCodec, &trailing),
        None
    );
}
