// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/prefs`, and of files from
//! `components/country_codes`, `components/performance_manager/scenario_api`
//! and `components/unexportable_keys`.
//!
//! ## Files covered
//!
//! Fully ported (every function, constant and type):
//!
//! - `components/prefs/pref_store.h`, `pref_store.cc`
//! - `components/prefs/pref_value_map.h`, `pref_value_map.cc`
//! - `components/prefs/pref_registry.h`, `pref_registry.cc`
//! - `components/prefs/pref_registry_simple.h`, `pref_registry_simple.cc`
//! - `components/prefs/pref_filter.h`
//! - `components/prefs/pref_observer.h`
//! - `components/prefs/writeable_pref_store.h`, `writeable_pref_store.cc`
//! - `components/prefs/persistent_pref_store.h`, `persistent_pref_store.cc`
//! - `components/prefs/pref_value_store.h` (its `.cc` is also ported, though it
//!   is not in this slice)
//! - `components/performance_manager/scenario_api/performance_scenarios.h`,
//!   except `SharedAtomicRef`, which is `missing` in `PORTED.tsv`
//! - `components/unexportable_keys/background_task_priority.h`, `.cc`
//! - `components/unexportable_keys/service_error.h`, `.cc`
//! - `components/unexportable_keys/unexportable_key_id.h`
//! - `components/unexportable_keys/unexportable_key_service.h`
//!
//! Partly ported:
//!
//! - `components/prefs/json_pref_store.h`, `json_pref_store.cc`
//! - `components/performance_manager/scenario_api/performance_scenarios.cc`
//! - `components/country_codes/country_codes.h`, `country_codes.cc`
//!   (the Windows, Apple and Android code is not ported)
//!
//! ## Not ported
//!
//! - `components/prefs/json_pref_store.cc`: preloading reads the files in
//!   `preload_prefs`, on the calling thread, not on a thread pool. So the
//!   `WaitableEvent` and the cancellation of a read that is running are not
//!   needed, and not ported. The preload states, the cache and the work item
//!   are ported as `PreloadedEntry`, `PreloadWorkItem` and `PreloadCache`. The
//!   cache is per thread, not process-wide.
//! - `components/prefs/json_pref_store.h`: `get_writer` returns this crate's
//!   [`important_file_writer`] stand-in, not `base::ImportantFileWriter`.
//! - `components/performance_manager/scenario_api/performance_scenarios.cc`:
//!   the shared memory is in `performance_scenario_memory.h`, which is not in
//!   this crate. The [`performance_scenarios::ScenarioMemory`] trait stands for
//!   it, and the caller supplies it. `get_loading_scenario` and
//!   `get_input_scenario` read the value once. C++ returns an atomic that
//!   stays live.
//! - `components/performance_manager/scenario_api/performance_scenario_memory_forward.h`:
//!   the forward declarations are the [`performance_scenarios::ScenarioMemory`]
//!   trait.
//! - `components/prefs/pref_registry_simple.cc`: `RegisterLanguageTagPref` takes
//!   a [`pref_registry_simple::LanguageTag`] value from the caller, which gives
//!   the tag string. The C++ class validates and canonicalizes the tag, and that
//!   is not ported.
//! - `components/country_codes/country_codes.cc`: the Windows, Apple and Android
//!   versions of `GetCurrentCountryID` and `GeoIDToCountryID`, marked
//!   `other-system`.
//!
//! Stand-ins that are not ports, and do not count: [`default_pref_store`] for
//! `DefaultPrefStore`, [`important_file_writer`] for `base::ImportantFileWriter`,
//! and the `PrefNotifier` interface declared in [`pref_value_store`].
//!
//! ## Tests not ported
//!
//! - `components/performance_manager/scenario_api/performance_scenarios_unittest.cc`:
//!   it tests the lookups in the real shared memory, which is not ported. The
//!   lookups are tested here with a fake [`performance_scenarios::ScenarioMemory`].
//! - `components/prefs/json_pref_store_unittest.cc`: six of the preload tests
//!   have Rust counterparts in `json_pref_store.rs`, and so does
//!   `missing_file_is_a_no_file_error`. The other tests are not ported yet.
//!   They run on a task environment in three commit modes, read and check
//!   files in a temp directory, and use the lossy-write and callback paths,
//!   `PrefService` filters and the feature list. The `json_pref_store.rs`
//!   module has no harness for them yet.
//! - `components/prefs/pref_value_store_unittest.cc`: its 13 tests have Rust
//!   counterparts in `pref_value_store.rs`, which has 15 tests.
//! - `components/prefs/pref_registry_unittest.cc`: `GetRegisteredPrefType` is
//!   tested in `pref_registry.rs` through `register_preference`, not through
//!   `PrefRegistrySimple::RegisterStringPref` and `RegisterTimePref`.
//! - `components/unexportable_keys/unexportable_key_id_unittest.cc`: the
//!   `ExplicitConversionFromBase` check that the implicit conversion does not
//!   compile is a `static_assert` in C++. Rust has no implicit conversions, so
//!   the test only checks the explicit conversion. The `DefaultConstructor`
//!   tests check the random token from [`unexportable_key_id::new_signing_key_id`]
//!   and [`unexportable_key_id::new_attestation_key_id`]. `Default` gives the
//!   null token.
//! - `components/prefs/persistent_pref_store_unittest.cc`: the helper checks
//!   the reply runs on the sequence. That is tested by
//!   `commit_runs_synchronous_callback_now_and_reply_later`.
//!
//! ## Differences from the C++
//!
//! - `PrefStore::get_value` returns a copy of the value, not a pointer, since
//!   stores keep their values in `RefCell`s. The methods take `&self`.
//! - `GetMutableValue` takes a closure that changes the value.
//! - `OnPrefRegistered` is a hook set with `PrefRegistry::set_registration_hook`,
//!   since Rust has no subclass override.
//! - `PrefService` is not in this crate. Filters and observers receive it as
//!   `&dyn Any`.
//! - `PersistentPrefStore::commit_pending_write` takes the task queue for its
//!   reply. `JsonPrefStore` posts to its own queue, which is the sequence here.
//! - `ClearWithPrefix` removes keys up to `prefix` followed by `'\x7f'`, which is
//!   `CHAR_MAX` on x86 targets. Other targets use another byte.
//! - `PrefValueStore::new` takes a [`pref_value_store::PrefStores`] struct and an
//!   `Rc<dyn PrefNotifier>`, and returns an `Rc`, so each store can refer back to it.
//! - `ServiceError`, `BackgroundTaskPriority`, `UnexportableSigningKeyId`,
//!   `UnexportableAttestationKeyId` and `AttestationStatement` are the types
//!   generated from the Mojo definition. The Rust orphan rule does not allow
//!   `From` between two types from another crate, so `attestation_key_id_from`
//!   is a function.
//! - `unexportable_key_service` trait methods take `&self` and a boxed callback.
//!   Methods named `from_wrapped_*` keep the C++ name.
//! - `CountryId` and the locale: the locale comes from `LC_ALL`, `LC_MESSAGES` or
//!   `LANG`, as `setlocale(LC_MESSAGES, nullptr)` gives after `setlocale(LC_ALL, "")`.
//! - `ReadResult` is a plain struct, not nested in `JsonPrefStore`.
//! - `DCHECK`s are `debug_assert!`s.
//! - `PrefValueStore` keeps no `pref_types_` map, since the C++ never reads it.
//! - `DefaultPrefStore` and `ImportantFileWriter` are small stand-ins, see above.
//!

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub use chromium_base::value::{Dict, List, Value};

pub mod background_task_priority;
pub mod country_codes;
pub mod default_pref_store;
pub mod dotted_path;
pub mod important_file_writer;
pub mod json_pref_store;
pub mod performance_scenario_memory_forward;
pub mod performance_scenarios;
pub mod persistent_pref_store;
pub mod pref_filter;
pub mod pref_observer;
pub mod pref_registry;
pub mod pref_registry_simple;
pub mod pref_store;
pub mod pref_value_map;
pub mod pref_value_store;
pub mod service_error;
pub mod unexportable_key_id;
pub mod unexportable_key_service;
pub mod writeable_pref_store;

/// `base::Value::Type`, without the binary type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueType {
    None,
    Bool,
    Int,
    Double,
    String,
    List,
    Dict,
}

impl ValueType {
    /// The type of `value`.
    pub fn of(value: &Value) -> Self {
        match value {
            Value::Null => Self::None,
            Value::Bool(_) => Self::Bool,
            Value::Int(_) => Self::Int,
            Value::Double(_) => Self::Double,
            Value::String(_) => Self::String,
            Value::List(_) => Self::List,
            Value::Dict(_) => Self::Dict,
        }
    }
}

/// Whether two values have the same type.
pub(crate) fn same_type(a: &Value, b: &Value) -> bool {
    ValueType::of(a) == ValueType::of(b)
}
