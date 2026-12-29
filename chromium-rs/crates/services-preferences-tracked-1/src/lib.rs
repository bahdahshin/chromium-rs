// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `services/preferences/tracked`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## Ported files
//!
//! - `device_id.h`, `device_id_stub.cc` (the Linux and ChromeOS version)
//! - `features.h`, `features.cc` (all features except the Windows one)
//! - `hash_store_contents.h`
//! - `dictionary_hash_store_contents.h`, `dictionary_hash_store_contents.cc`
//! - `pref_hash_store.h`, `pref_hash_store.cc`
//! - `pref_hash_calculator.h`, `pref_hash_calculator.cc`
//! - `interceptable_pref_filter.h`, `interceptable_pref_filter.cc`
//! - `pref_hash_filter.h`, `pref_hash_filter.cc` ([`pref_hash_filter`])
//! - `tracked_atomic_preference.h`, `tracked_atomic_preference.cc`
//! - `tracked_split_preference.h`, `tracked_split_preference.cc`
//! - `tracked_preference_helper.h`, `tracked_preference_helper.cc`
//!
//! `pref_hash_store_transaction.h` is not in this slice. Its interface is in
//! [`pref_hash_store_transaction`], because `PrefHashStore::begin_transaction`
//! returns it.
//!
//! `tracked_preference.h` is an interface that `services-device-s2` also has.
//! It is in [`tracked_preference`] with the same shape, because
//! `services-device-s2` depends on this crate. The `pref_names.cc` and
//! `tracked_preference_histogram_names.cc` constants that this crate uses are
//! copied into [`pref_names`] and [`tracked_preference_histogram_names`] for
//! the same reason.
//!
//! ## Not ported
//!
//! - `features.cc`: `kRejectWeakCiphertext` is only compiled on Windows.
//! - `device_id_mac.cc`, `device_id_win.cc`: other systems.
//! - `pref_hash_calculator.cc`: the Windows enterprise check in
//!   `ValidateHmac` and the weak ciphertext check in `ValidateEncryptedHash`.
//!   Both are `IS_WIN` only.
//! - `pref_hash_filter.cc`: the Windows entries of `GetDeprecatedPrefs()`.
//!   The list is empty on Linux and ChromeOS.
//! - `registry_hash_store_contents_win.*`, `temp_scoped_dir_cleaner.h`: not in
//!   this slice.
//!
//! ## Tests not ported
//!
//! - `pref_hash_calculator_unittest.cc`: the `IS_WIN` tests
//!   `EnterpriseDevice` and `WeakHash` are not ported, because they are only
//!   compiled on Windows. The other tests are in `pref_hash_calculator.rs`.
//!   Their cipher is the test-only stand-in for AES-256-GCM in
//!   `test_cipher.rs`, since no crate has a GCM implementation for tests. The
//!   HMAC values are the real ones.
//! - `device_id_unittest.cc` is ported in `device_id.rs`.
//! - `dictionary_hash_store_contents_unittest.cc` is ported in
//!   `dictionary_hash_store_contents.rs`.
//! - `interceptable_pref_filter_unittest.cc` is ported in
//!   `interceptable_pref_filter.rs`.
//! - `pref_hash_filter_unittest.cc`: all 40 `TEST_P` tests are ported. The 27
//!   `PrefHashFilterTest` tests are in `pref_hash_filter/ported_basic.rs`, and
//!   the 13 `PrefHashFilterEncryptedTest` tests are in
//!   `pref_hash_filter/encrypted.rs`. The fixture of the C++ file is in
//!   `pref_hash_filter/fixture.rs`. The C++ tests that return early for
//!   `NO_ENFORCEMENT` run once, for `ENFORCE_ON_LOAD`.
//!   The OSCrypt of the tests has one key with a fixed tag, which is given at
//!   once (`OsCryptMode::Sync`) or from a task of the task queue
//!   (`OsCryptMode::Async`). The C++ helper uses random keys. A
//!   `PrefService` cannot be subclassed here, so `ClearPref` is observed through
//!   a `PrefObserver`: a change after which the value is gone is a clear.
//! - `pref_hash_filter/tests.rs` holds two tests of the filter's own behaviour
//!   that are not from the C++ file.
//!
//!
//! ## Differences from the C++
//!
//! - `PrefHashCalculator` and the hash functions take the cryptographic
//!   primitives as an `Rc<dyn Primitives>`, from `crypto-s1`.
//! - `PrefHashStore` overloads are methods with different names: `_dict`
//!   suffix for the `DictValue` overloads.
//! - `DictionaryHashStoreContents::get_split_pref_authenticators` returns
//!   `None` if a value under the split path is not a string. No partial map is
//!   returned.
//! - Output parameters of the C++ are return values here (`Option`).
//! - `DictionaryHashStoreContents` borrows its storage: `&mut Dict`.
//! - `base::DictValue` is `chromium_base::value::Dict`.
//! - `InterceptablePrefFilter` has no `AsWeakPtr`. The filter lives in an
//!   `Rc<RefCell<_>>`, and [`interceptable_pref_filter::filter_on_load_shared`]
//!   holds a `Weak` to it. A `PrefFilter` is used through
//!   `SharedInterceptableFilter`, which implements `PrefFilter`.
//!   `filter_on_load_shared` runs the post callback after the borrow of the
//!   filter has ended, so the callback may call into the filter.
//! - `PrefHashFilter::new` returns `Rc<RefCell<PrefHashFilter>>`. The
//!   `PrefService` is given to `set_pref_service` as a `&Weak<PrefService>`
//!   in an `&dyn Any`; any other type clears it.
//! - Histograms are recorded into a [`Histograms`] that the caller passes in.
//!   The C++ records them through global functions.
//! - `TrackedPreferenceHelper::new` has no `pref_path` parameter. The C++
//!   constructor takes one and stores it, but the C++ helper never reads it.
//! - `DeferredSequencedTaskRunner` is [`pref_hash_filter::DeferredTasks`].
//! - [`PrefHashFilter`] reads the system wall clock for the reset time and the
//!   flush time, as `base::Time::Now()` does. The task queue has no wall clock.
//! - `DeferredEncryptorRevalidation` makes its changes to the live PrefService
//!   (`Set` and `ClearPref` of the corrected values) after the loop over the
//!   tracked preferences, and then the reset list and the flush time. The C++
//!   makes each change inside its loop. The results are the same, unless a
//!   later preference depends on the live PrefService state.
//! - The transactions borrow the `protection` entry of the store contents.
//!   [`pref_hash_filter`] moves it out of the dictionary while a transaction
//!   runs, so a tracked preference must not have a path under `protection`.
//! - `tracked_paths_` is a `BTreeMap`, not an `absl::flat_hash_map`, so the
//!   order of the preferences is by path.
//! - `DeferredEncryptorRevalidation` returns its changes to the live
//!   PrefService, and they are made after the filter is no longer borrowed.
//!   A change of the PrefService can call back into the filter. The callback
//!   for testing runs at the same point, and it runs before the post callback
//!   of `FinalizeFilterOnLoad` when there is no deferred task.
//! - `FlushToExternalStore` skips a split authenticator, or an entry, that is
//!   not a string. The C++ expects a string there.
//! - `TrackedPreference::EnforceAndReport` takes the external validation
//!   transaction as an `Option`, as the C++ takes a possibly null pointer.

pub mod device_id;
pub mod dictionary_hash_store_contents;
pub mod features;
pub mod hash_store_contents;
pub mod interceptable_pref_filter;
pub mod pref_hash_calculator;
pub mod pref_hash_filter;
pub mod pref_hash_store;
pub mod pref_hash_store_transaction;
pub mod pref_names;
pub mod tracked_atomic_preference;
pub mod tracked_preference;
pub mod tracked_preference_helper;
pub mod tracked_preference_histogram_names;
pub mod tracked_split_preference;

#[cfg(test)]
mod test_cipher;
