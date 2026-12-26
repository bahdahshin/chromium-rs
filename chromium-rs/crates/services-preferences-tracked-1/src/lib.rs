// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `services/preferences/tracked`.
//!
//! ## State
//!
//! This crate has not been accepted, because the main filter is not ported.
//!
//! ## Ported files
//!
//! - `device_id.h`, `device_id_stub.cc` (the Linux and ChromeOS version)
//! - `features.h`, `features.cc` (all features except the Windows one)
//! - `hash_store_contents.h`
//! - `dictionary_hash_store_contents.h`, `dictionary_hash_store_contents.cc`
//! - `pref_hash_store.h`, `pref_hash_store.cc`
//! - `pref_hash_calculator.h`, `pref_hash_calculator.cc`
//!
//! `pref_hash_store_transaction.h` is not in this slice. Its interface is in
//! [`pref_hash_store_transaction`], because `PrefHashStore::begin_transaction`
//! returns it.
//!
//! ## Not ported
//!
//! - `interceptable_pref_filter.h` and `.cc`: `FinalizeFilterOnLoad` is called
//!   through a callback that keeps a weak reference to the filter. The
//!   `PrefFilter` trait in `components-prefs-s1` takes `&mut self`, so the
//!   owner must provide that reference. The owner is not in this slice.
//! - `pref_hash_filter.h` and `.cc`: the filter needs `PrefService`,
//!   `PrefRegistrySimple`, the UMA histograms and the tracked preference
//!   helpers, and is not ported yet.
//! - `features.cc`: `kRejectWeakCiphertext` is only compiled on Windows.
//! - `device_id_mac.cc`, `device_id_win.cc`: other systems.
//! - `pref_hash_calculator.cc`: the Windows enterprise check in
//!   `ValidateHmac` and the weak ciphertext check in `ValidateEncryptedHash`.
//!   Both are `IS_WIN` only.
//! - `registry_hash_store_contents_win.*`, `temp_scoped_dir_cleaner.h`: not in
//!   this slice.
//!
//! ## Tests not ported
//!
//! - `pref_hash_calculator_unittest.cc`: every test. They compare HMAC and
//!   SHA-256 values. No crate has a `Primitives` implementation, so the values
//!   cannot be computed here.
//! - `device_id_unittest.cc` is ported in `device_id.rs`.
//! - `dictionary_hash_store_contents_unittest.cc` is ported in
//!   `dictionary_hash_store_contents.rs`.
//! - `interceptable_pref_filter_unittest.cc` and `pref_hash_filter_unittest.cc`:
//!   their files are not ported.
//!
//! ## Differences from the C++
//!
//! - `PrefHashCalculator` and the hash functions take the cryptographic
//!   primitives as an `Rc<dyn Primitives>`, from `crypto-s1`.
//! - `PrefHashStore` overloads are methods with different names: `_dict`
//!   suffix for the `DictValue` overloads.
//! - Output parameters of the C++ are return values here (`Option`).
//! - `DictionaryHashStoreContents` borrows its storage: `&mut Dict`.
//! - `base::DictValue` is `chromium_base::value::Dict`.

pub mod device_id;
pub mod dictionary_hash_store_contents;
pub mod features;
pub mod hash_store_contents;
pub mod pref_hash_calculator;
pub mod pref_hash_store;
pub mod pref_hash_store_transaction;
