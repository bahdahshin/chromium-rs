// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of the slice `services-on-device-model-s3`.
//!
//! ## State
//!
//! This crate has not been accepted, because the sync manager and the loader
//! of the on-device model library are not ported.
//!
//! ## Files ported
//!
//! - `services/preferences/public/cpp/dictionary_value_update.h` and `.cc`:
//!   [`dictionary_value_update`].
//! - `services/preferences/public/cpp/scoped_pref_update.h` and `.cc`:
//!   [`scoped_pref_update`].
//!
//! The dotted-path functions of `base::DictValue` that these files use are in
//! the private module `dotted_path`.
//!
//! ## Not ported
//!
//! - `services/on_device_model/ml/chrome_ml.h` and `chrome_ml.cc`. They load the
//!   ChromeML library and call its functions. The GPU headers they need
//!   (`gpu/config/gpu_info_collector.h`, `gpu/config/gpu_util.h`) are not in any
//!   crate.
//! - `services/on_device_model/ml/gpu_blocklist.h` and `gpu_blocklist.cc`. They
//!   need `gpu/config/gpu_info.h`, `gpu_util.h` and `webgpu_blocklist_impl.h`,
//!   which no crate has.
//! - `components/sync/engine/cycle/sync_cycle.h` and `sync_cycle.cc`. They are
//!   still to be ported in this crate. Their dependency `SyncCycleContext` is
//!   ported in `components-sync-s12` (`cycle::sync_cycle_context`).
//! - `components/sync/engine/sync_scheduler.h`, `sync_manager_impl.h` and
//!   `sync_manager_impl.cc`, `sync_manager_factory.h` and `.cc`. They depend on
//!   the sync engine, which is not ported in this crate.
//!
//! ## Tests not ported
//!
//! - `components/sync/engine/sync_manager_impl_unittest.cc`: `BasicConfiguration`
//!   and `ShouldSetHasPendingInvalidations`. Both run `SyncManagerImpl::Init`
//!   and `ConfigureSyncer` or `SetHasPendingInvalidations`, and expect calls on a
//!   `SyncScheduler` that the test factory returns. `SyncManagerImpl.cc` and
//!   `sync_scheduler.h` are in this slice but not yet ported here, so the tests
//!   have no code to run against. They are not ported in this round.
//! - The two preference files have no C++ unit tests. The tests in this crate
//!   were written from the C++ code.
//!
//! ## Differences from the C++
//!
//! - `ScopedDictionaryPrefUpdate::get` takes a closure, which receives the
//!   `DictionaryValueUpdate`, instead of returning it. The view cannot then
//!   outlive the update.
//! - The pref service is reached through the trait
//!   `scoped_pref_update::UserPrefDictStore`. The C++ accessor,
//!   `PrefService::GetMutableUserPref`, is `pub(crate)` in `components-prefs-s2`,
//!   so this crate cannot implement the trait for `PrefService` yet.
//! - Where C++ returns a pointer that may be null, the Rust returns an `Option`.
//!   `Get*` functions with an out parameter return `Option<T>`.
//! - `DictionaryValueUpdate::SetDictionary` and
//!   `SetDictionaryWithoutPathExpansion` return `Option`. Their C++ counterparts
//!   return the object directly. Here they return `None` when a path piece on
//!   the way is not a dictionary, and nothing is set.
//! - `SetString` with a `std::u16string` is `set_string_utf16`, which replaces
//!   invalid UTF-16 with U+FFFD, as the C++ conversion does.
//! - Path pieces are trimmed of ASCII whitespace only, as
//!   `base::SplitStringPiece` with `TRIM_WHITESPACE` does for a `std::string`.
//! - `DictionaryValueUpdate::empty` is `is_empty`, and `size` is `size`.
//! - `ScopedDictionaryPrefUpdate::get` calls its closure with an empty
//!   dictionary, and reports nothing, when the pref service has no value to
//!   give. The C++ `Get` has no such case.

pub mod dictionary_value_update;
mod dotted_path;
pub mod scoped_pref_update;
