// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/services/storage` and
//! `components/os_crypt/async`.
//!
//! ## C++ files covered
//!
//! - `components/services/storage/indexed_db/locks/partitioned_lock_id.{h,cc}`
//! - `components/services/storage/indexed_db/locks/partitioned_lock.{h,cc}`
//! - `components/services/storage/indexed_db/locks/partitioned_lock_manager.{h,cc}`
//! - `components/services/storage/indexed_db/scopes/varint_coding.{h,cc}`
//! - `components/services/storage/public/cpp/buckets/bucket_id.h`
//! - `components/services/storage/public/cpp/buckets/bucket_locator.{h,cc}`
//! - `components/services/storage/public/cpp/buckets/constants.{h,cc}`
//! - `components/services/storage/public/cpp/buckets/bucket_info.{h,cc}`
//! - `components/services/storage/public/cpp/buckets/bucket_init_params.{h,cc}`
//! - `components/services/storage/public/cpp/quota_error_or.h`
//! - `components/os_crypt/async/common/encryptor.{h,cc}`
//! - `components/os_crypt/async/browser/key_provider.h`
//! - `components/os_crypt/async/browser/os_crypt_async.{h,cc}`
//!
//! ## Not ported
//!
//! - Windows code in `encryptor.cc` (`CryptProtectMemory` and `CryptUnprotectMemory`
//!   around the key bytes). It is compiled only for Windows, so it is left out.
//!   `Encryptor::Key::encrypted_` does not exist here.
//! - The Mojo serialization constructors and traits (`EncryptorMojomTraits`, which is
//!   not in this slice). `Encryptor::Key::default_construct` and
//!   `Encryptor::default_construct` keep the C++ default-constructed state, but no
//!   serialization is done.
//! - `base::SupportsUserData`, which `PartitionedLockHolder` inherits from in C++.
//!   The holder does not carry user data.
//!
//! ## Tests not ported
//!
//! - `encryptor_unittest.cc`, `TraitsRoundTrip`: it round-trips through Mojo.
//! - `encryptor_unittest.cc`, `DecryptInvalid`: Windows only (`#if BUILDFLAG(IS_WIN)`).
//! - `os_crypt_async_unittest.cc`, `TestOSCryptAsyncInterface`,
//!   `TestEncryptorInterface`, `TestEncryptorIsEncryptionAvailable`,
//!   `TestEncryptorWithoutKeysInterface`: they use `TestOSCryptAsync` and
//!   `TestEncryptor`, which are in files outside this slice. The availability
//!   overrides they set are virtual methods of those test classes.
//!
//! ## Differences from the C++
//!
//! - Cryptography is not implemented here. `common::encryptor::Cipher` is a trait with
//!   the AES-256-GCM, AES-128-CBC and random-byte calls that the C++ takes from
//!   `crypto/`. The caller supplies an implementation. `third_party_api::crypto` has no
//!   AES-CBC or key-taking AEAD trait, so a trait is defined here.
//! - `OSCryptAsync::new` takes the `Cipher` and a `metrics::Histograms` handle. C++
//!   uses global functions for both. Key providers take `&self`, and keep their own
//!   state with interior mutability.
//! - `PartitionedLockManager::new` takes the `TaskQueue` that barrier callbacks are
//!   posted to. C++ uses the current default task runner, which chromium-base does not
//!   have.
//! - `PartitionedLockManager` takes a `LocksAcquiredCallback` that is always set.
//!   C++ allows a null callback, and cancelled callbacks are not detected.
//! - Locations are `std::panic::Location` values. `FROM_HERE` is `Location::caller()`.
//!   `Location::ToString` in C++ also prints the function name; here the debug string
//!   has only `file:line`.
//! - `base::IdType64` is not in chromium-base. `bucket_id::BucketId` uses a small
//!   stand-in with the same operations.
//! - Keys, bucket names and encrypted data are byte strings (`Vec<u8>`, `&[u8]`), as in
//!   C++. UTF-16 to UTF-8 conversion replaces invalid input with U+FFFD, as in
//!   `base::UTF16ToUTF8`. Rust's replacement rules decide how many U+FFFD appear.
//! - Errors from `base::expected` are `Result`. `CHECK` failures are `assert!` with a
//!   `# Panics` note. `DCHECK` failures are also `assert!`, so they are checked in
//!   release builds too.

pub mod indexed_db;
pub mod os_crypt_async;
pub mod storage;
