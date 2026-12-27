// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of the slice `services-on-device-model-s3`.
//!
//! ## State
//!
//! This crate has not been accepted, because the part of the sync manager that
//! connects data types and the loader of the on-device model library are not
//! ported.
//!
//! ## Files ported
//!
//! - `services/preferences/public/cpp/dictionary_value_update.h` and `.cc`:
//!   [`dictionary_value_update`].
//! - `services/preferences/public/cpp/scoped_pref_update.h` and `.cc`:
//!   [`scoped_pref_update`].
//! - `components/sync/engine/cycle/sync_cycle.h` and `.cc`: [`sync_cycle`].
//! - `components/sync/engine/sync_scheduler.h`: the interface
//!   [`sync_scheduler::SyncScheduler`] and [`sync_scheduler::Mode`].
//! - `components/sync/engine/sync_manager_impl.h` and `.cc`:
//!   [`sync_manager_impl::SyncManagerImpl`], except
//!   `GetDataTypeConnectorProxy`, see below.
//! - `components/sync/engine/sync_manager_factory.h` and `.cc`:
//!   [`sync_manager_factory::SyncManagerFactory`].
//! - `services/on_device_model/ml/gpu_blocklist.h` and `.cc`:
//!   [`gpu_blocklist`]. The GPU library is behind traits.
//! - `services/on_device_model/ml/chrome_ml.h`: [`chrome_ml::ChromeML`], the
//!   forwarders over the function table. `chrome_ml.cc` is partly ported, see
//!   below.
//!
//! The dotted-path functions of `base::DictValue` that the preference files use
//! are in the private module `dotted_path`.
//!
//! ## Not ported
//!
//! - `SyncManagerImpl::GetDataTypeConnectorProxy` (`sync_manager_impl.cc`). The
//!   C++ `DataTypeConnectorProxy` posts to the registry through a weak pointer to
//!   a connector behind a mutex. [`sync_manager_impl::DataTypeRegistryPort`] does
//!   not give that, so the proxy is missing. `GetDataTypeConnector` returns the
//!   registry port itself.
//! - The collaborators of [`sync_manager_impl`] are traits here:
//!   [`sync_manager_impl::ConnectionManagerPort`],
//!   [`sync_manager_impl::CycleContextPort`],
//!   [`sync_manager_impl::DataTypeRegistryPort`],
//!   [`sync_manager_impl::SyncEncryptionHandlerPort`] and
//!   [`sync_manager_impl::EngineComponentsPort`]. Only the fakes in the tests
//!   implement them. No adapter for the concrete types of the other slices is
//!   in this crate, so a sync manager built from the real engine is not yet
//!   possible.
//! - `services/on_device_model/ml/chrome_ml.cc`:
//!   - `ChromeML::Get`, `ChromeML::Create` and `ChromeML::CreateForTesting` with
//!     a library name load the native library. They also call
//!     `dawnProcSetProcs`, collect the GPU information and set the crash keys.
//!     No crate has these.
//!   - `GetConstraintFns` and the `Constraint*` functions call the llguidance
//!     library (`llg_*`), which no crate has.
//!   - The C callback tables `ChromeMLMetricsFns` and `ChromeMLConstraintFns`
//!     that `ChromeML::Create` installs. Their entries have no context, so they
//!     cannot reach a sink or the llguidance library, which the port takes as
//!     traits in [`chrome_ml_callbacks`]. The functions themselves are ported
//!     there: `FatalGpuErrorFn`, the three histogram recorders and the six
//!     `Constraint*` wrappers. Their crash keys, `LOG(ERROR)` and
//!     `SCOPED_CRASH_KEY` lines are not ported.
//!   - `GetConstraintFns` returns the static table of those C functions, so it is
//!     not ported with the table.
//!   - The file-level row of `chrome_ml.cc` is therefore missing.
//! - `gpu/config/gpu_info.h`, `gpu_info_collector.h`, `gpu_util.h` and
//!   `webgpu_blocklist_impl.h` are in no crate. [`gpu_blocklist`] takes what it
//!   calls from them as traits: [`gpu_blocklist::GpuInfo`],
//!   [`gpu_blocklist::GpuInfoCollector`] and [`gpu_blocklist::WebGpuBlocklist`].
//!   [`gpu_blocklist::WebGpuBlocklistReason`] has the four values that this file
//!   uses, with the numbers of `webgpu_blocklist_impl.h`.
//!
//! ## Tests not ported
//!
//! - `components/sync/engine/sync_manager_impl_unittest.cc`: both tests are
//!   ported, as `sync_manager_impl::tests::basic_configuration` and
//!   `should_set_has_pending_invalidations`. A third test checks the two
//!   notifications of `Init`.
//! - The two preference files have no C++ unit tests. The tests in this crate
//!   were written from the C++ code.
//! - `gpu_blocklist` has no C++ unit tests in the slice. Its tests were written
//!   from the C++ code, with fake GPU information, blocklist and adapter.
//! - `sync_cycle` and the forwarders of `chrome_ml` have no tests yet.
//!
//! ## Differences from the C++
//!
//! - `SyncManagerImpl` is used through `Rc<RefCell<SyncManagerImpl>>`, which
//!   `SyncManagerImpl::new` returns. The listeners hold a `Weak` to it, and
//!   they drop an event when the manager is already borrowed. The C++ code has
//!   no such case, since it runs on one sequence without re-entry.
//! - `SyncManagerImpl` does not implement
//!   `components_sync_s2::engine::sync_manager::SyncManager`. That trait's
//!   `init` takes `InitArgs` with a borrowed encryption handler, and its
//!   associated types cannot hold the handler. The port's `InitArgs` owns an
//!   `Rc` to the handler. The factory returns the concrete `SyncManagerImpl`.
//! - The engine components factory is `EngineComponentsPort`. It does not take
//!   the extensions activity, the debug info getter or the access token fetcher,
//!   which the real factory binds. It takes the listeners as shared objects,
//!   since `EngineComponentsFactory::build_context` takes one associated type
//!   for all of them, and the manager and the status tracker are two types.
//! - The `SyncCycleEvent` and `SyncStatus` notifications are sent by the status
//!   tracker's callback, which is a closure in `init`. The C++
//!   `NotifySyncStatusChanged` is that closure.
//! - `SyncManagerImpl::OnPassphraseRequired`, `OnPassphraseAccepted`,
//!   `OnTrustedVaultKeyRequired`, `OnTrustedVaultKeyAccepted`,
//!   `OnKeystoreKeysRequired` and `OnKeystoreKeysAccepted` are the default
//!   methods of [`sync_manager_impl::SyncEncryptionObserver`], which do nothing,
//!   as the C++ methods do.
//! - `OnCryptographerStateChanged` gets `can_encrypt` and the pending keys flag,
//!   not the cryptographer. `GetEncryptionHandler` and `GetDataTypeConnector`
//!   return `Option`, `None` before `Init`. The getters of the cache GUID,
//!   birthday and bag of chips return an empty string before `Init`.
//! - The `kSyncUsePropagatedAccessToken` feature is passed to
//!   `SyncManagerImpl::new` as a value. The CHECKs on it are `assert!`s.
//! - `DebugInfoEventListener` is registered as a `SyncManagerObserver`. The
//!   C++ class is also an encryption observer, and that role is not registered.
//! - `RecordRemoteInvalidation` for a type that is not connected drops the
//!   invalidation. The C++ `PendingInvalidationStatus::kDataTypeNotConnected`
//!   histogram is not recorded.
//! - The protocol event buffer is built from an empty command line, so it has
//!   the default size.
//! - The C++ destructor's `DCHECK(!initialized_)` is a `debug_assert!` in
//!   `Drop`.
//! - `sync_cycle`: the `SyncCycle::Delegate` methods take `&self`, since the
//!   delegate is shared by the cycles. An implementation that changes state uses
//!   interior mutability. `SyncCycle` owns its `StatusController` and its access
//!   token, and borrows the context and the delegate. `DVLOG` logging is not
//!   ported.
//! - `sync_scheduler`: `Mode::ConfigurationMode` and `Mode::NormalMode` are
//!   `CONFIGURATION_MODE` and `NORMAL_MODE`. The `base::OnceClosure` is a
//!   `Box<dyn FnOnce()>`.
//! - `gpu_blocklist`: the C++ reads the process-wide feature list and histogram
//!   sink. Here both are passed in. The crash keys `ChromeML-blocklist` and
//!   `ChromeML-device` are not set, and `LOG(ERROR)` is not ported. The
//!   blocklist string is read with `FeatureList::param` on the feature
//!   `OnDeviceModelPerformanceParams`, since `chromium-base` has no string
//!   `FeatureParam`. The cache is a `Mutex` static. The first-pass adapter
//!   information has `is_cpu_adapter` set to `false`.
//! - `chrome_ml`: `ChromeML` forwards to a copy of the function table. The
//!   table has no null entries, so the C++ `if (api_->Entry)` checks are not
//!   needed: the calls always happen, and `has_create_gpu_delegate` and
//!   `has_destroy_gpu_delegate` return `true`. A loader must reject a table with
//!   a missing entry. `fatal_error_fn` panics, as `NOTREACHED()` does, and does
//!   not set the crash key.
//! - The preference files: `ScopedDictionaryPrefUpdate::get` takes a closure,
//!   which receives the `DictionaryValueUpdate`, instead of returning it. The
//!   view cannot then outlive the update.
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
//! - `ScopedDictionaryPrefUpdate::get` returns `None`, and does not call its
//!   closure, when the pref service has no dictionary to give.

pub mod chrome_ml;
pub mod chrome_ml_callbacks;
pub mod dictionary_value_update;
mod dotted_path;
pub mod gpu_blocklist;
pub mod scoped_pref_update;
pub mod sync_cycle;
pub mod sync_manager_factory;
pub mod sync_manager_impl;
pub mod sync_scheduler;
