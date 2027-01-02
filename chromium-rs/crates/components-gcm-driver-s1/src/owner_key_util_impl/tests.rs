// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`super::OwnerKeyUtilImpl`]. Port of
//! `owner_key_util_impl_unittest.cc`.

use std::cell::RefCell;

use super::{NssKeyOps, OwnerKeyUtilImpl, KEY_SIZE_IN_BITS, RSA_PUBLIC_EXPONENT};
use components_page_content_annotations_s1::owner_key_util::OwnerKeyUtil;

/// A private key of the fake NSS.
#[derive(Debug)]
struct FakeKey {
    is_rsa: bool,
}

/// A fake of the NSS calls. It records the generation parameters, and it finds
/// a key only for the public key info `INFO`.
#[derive(Default)]
struct FakeNss {
    generated_with: RefCell<Vec<(u16, u64)>>,
    found_is_rsa: bool,
}

const INFO: &[u8] = b"public key info";

impl NssKeyOps for FakeNss {
    type Slot = ();
    type Key = FakeKey;

    fn generate_rsa_key_pair(
        &self,
        _slot: &(),
        key_size_in_bits: u16,
        public_exponent: u64,
    ) -> Option<FakeKey> {
        self.generated_with
            .borrow_mut()
            .push((key_size_in_bits, public_exponent));
        Some(FakeKey { is_rsa: true })
    }

    fn find_private_key_from_public_key_info(
        &self,
        public_key_info: &[u8],
        _slot: &(),
    ) -> Option<FakeKey> {
        (public_key_info == INFO).then_some(FakeKey {
            is_rsa: self.found_is_rsa,
        })
    }

    fn is_rsa_private_key(&self, key: &FakeKey) -> bool {
        key.is_rsa
    }
}

/// 2048-bit RSA public key for testing.
const TEST_KEY_DATA: &[u8] = &[
    0x30, 0x82, 0x01, 0x22, 0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01,
    0x01, 0x05, 0x00, 0x03, 0x82, 0x01, 0x0f, 0x00, 0x30, 0x82, 0x01, 0x0a, 0x02, 0x82, 0x01, 0x01,
    0x00, 0xe8, 0x39, 0x11, 0xd0, 0x98, 0x52, 0x4f, 0xf7, 0x18, 0xd1, 0xbf, 0x98, 0x06, 0xae, 0x7a,
    0x7c, 0xd7, 0x6f, 0x02, 0x54, 0x37, 0x4e, 0xcd, 0xa6, 0x27, 0x8e, 0xf7, 0x82, 0x1d, 0xde, 0x3d,
    0xf5, 0x6b, 0xa4, 0xe5, 0x6b, 0x0c, 0xf0, 0x39, 0xe5, 0xd9, 0x53, 0xe7, 0x6b, 0x6d, 0xa1, 0xc7,
    0xdf, 0x92, 0xb7, 0xb0, 0x14, 0x4d, 0x4e, 0x7d, 0x27, 0xd4, 0xf7, 0x35, 0xae, 0xc7, 0x3d, 0x13,
    0x74, 0x23, 0x8c, 0xda, 0xf1, 0x94, 0xbb, 0x2e, 0x06, 0x0d, 0x55, 0xe2, 0x29, 0xf1, 0xfb, 0x4a,
    0x2a, 0xb2, 0x40, 0x62, 0x59, 0x21, 0x39, 0xf9, 0xd2, 0x1e, 0x12, 0xe1, 0x33, 0xab, 0x7e, 0xa9,
    0x23, 0x06, 0x1b, 0x03, 0x90, 0xbd, 0x60, 0x30, 0x0c, 0xda, 0x7f, 0x99, 0x6c, 0xd7, 0xd4, 0xe9,
    0xc9, 0xe6, 0xea, 0x7b, 0x47, 0x4c, 0x53, 0xe1, 0xe9, 0x62, 0xe4, 0xa4, 0x6c, 0xbc, 0xa2, 0xe0,
    0xbe, 0xf3, 0xe5, 0x5e, 0x19, 0xe0, 0x94, 0xd3, 0x01, 0x97, 0x2a, 0x8d, 0x21, 0x2f, 0xa7, 0xc5,
    0x74, 0xa9, 0xd0, 0x23, 0x9e, 0x9a, 0x87, 0x68, 0xe5, 0x96, 0x51, 0xb1, 0xe2, 0x06, 0xa5, 0xe0,
    0xaa, 0x73, 0xf3, 0xeb, 0xaf, 0x8c, 0xaf, 0xb2, 0x34, 0x8a, 0x44, 0xec, 0x5e, 0x84, 0x5f, 0x8c,
    0xa4, 0x90, 0xf7, 0x89, 0xf4, 0xc1, 0x73, 0x93, 0x08, 0x7e, 0x1a, 0x16, 0x65, 0x44, 0xff, 0x2d,
    0x4e, 0x62, 0xbf, 0x32, 0x81, 0xec, 0xcf, 0xc1, 0xac, 0x3e, 0x0b, 0xd4, 0xc1, 0xe1, 0x7d, 0x15,
    0x09, 0xd7, 0xd8, 0xe8, 0xba, 0x3e, 0x76, 0xb2, 0x3f, 0x1d, 0x31, 0x5b, 0x20, 0x6e, 0xe1, 0x73,
    0xc5, 0x58, 0x46, 0xf5, 0x24, 0xdc, 0xe7, 0x95, 0xb4, 0xf0, 0x27, 0x4b, 0x15, 0x18, 0x5c, 0x95,
    0xfe, 0x21, 0x04, 0x68, 0xe7, 0xde, 0x16, 0x66, 0x60, 0xd7, 0xda, 0xc5, 0x5b, 0xda, 0x0f, 0xfa,
    0x41, 0x02, 0x03, 0x01, 0x00, 0x01,
];

/// A temporary directory that is removed on drop.
struct TempDir {
    path: std::path::PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "owner-key-util-impl-{}-{}",
            name,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn import_public_key() {
    let dir = TempDir::new("import");
    let key_file = dir.path.join("key");
    std::fs::write(&key_file, TEST_KEY_DATA).expect("write key");
    let util = OwnerKeyUtilImpl::new(key_file, FakeNss::default());

    assert!(util.is_public_key_present());
    let mut from_disk = util.import_public_key().expect("key imported");
    assert_eq!(from_disk.data(), TEST_KEY_DATA);
    assert!(from_disk.is_persisted());
}

#[test]
fn import_public_key_failed() {
    let dir = TempDir::new("failed");
    let key_file = dir.path.join("key");
    let util = OwnerKeyUtilImpl::new(key_file.clone(), FakeNss::default());

    // The file is missing, so the import fails.
    assert!(!util.is_public_key_present());
    assert!(util.import_public_key().is_none());

    // The file is empty, so the import fails as well.
    std::fs::write(&key_file, b"").expect("write empty key");
    assert!(util.is_public_key_present());
    assert!(util.import_public_key().is_none());
}

#[test]
fn generate_key_pair_uses_2048_bit_rsa_with_exponent_65537() {
    let dir = TempDir::new("generate");
    let util = OwnerKeyUtilImpl::new(dir.path.join("key"), FakeNss::default());

    assert!(util.generate_key_pair(&()).is_some());
    assert_eq!(KEY_SIZE_IN_BITS, 2048);
    assert_eq!(RSA_PUBLIC_EXPONENT, 65537);
    assert_eq!(*util.nss.generated_with.borrow(), vec![(2048, 65537)]);
}

#[test]
fn find_private_key_in_slot_returns_only_rsa_keys() {
    let dir = TempDir::new("find");
    let rsa = OwnerKeyUtilImpl::new(
        dir.path.join("key"),
        FakeNss {
            generated_with: RefCell::default(),
            found_is_rsa: true,
        },
    );
    assert!(rsa.find_private_key_in_slot(INFO, &()).is_some());
    // Another public key info has no key in the slot.
    assert!(rsa.find_private_key_in_slot(b"other", &()).is_none());

    let not_rsa = OwnerKeyUtilImpl::new(
        dir.path.join("key"),
        FakeNss {
            generated_with: RefCell::default(),
            found_is_rsa: false,
        },
    );
    // A key that is found but is not RSA is refused.
    assert!(not_rsa.find_private_key_in_slot(INFO, &()).is_none());
}
