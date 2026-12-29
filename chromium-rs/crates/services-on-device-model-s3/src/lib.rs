// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of part of the slice `services-on-device-model-s3`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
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
//!   forwarders over the function table, and `ChromeML::create`, `get` and
//!   `create_for_testing`. `chrome_ml.cc` is ported except the crash keys that
//!   the process sets, see below.
//!
//! The dotted-path functions of `base::DictValue` that the preference files use
//! are in the private module `dotted_path`.
//!
//! ## Not ported
//!
//! - `SyncManagerImpl::GetDataTypeConnectorProxy` (`sync_manager_impl.cc`). The
//!   C++ function returns a `DataTypeConnectorProxy`, which holds the sequenced
//!   task runner and a weak pointer to the registry. That class is in
//!   `components-sync-s10`. Its constructor takes a `RemotePoster` and a
//!   `Weak<Mutex<C>>`, so the connector must be `Send`. Here the registry is a
//!   `Box<dyn DataTypeRegistryPort>` owned by the manager, and the concrete
//!   `DataTypeRegistry` of `components-sync-s12` is `Rc`-based. Its
//!   `as_weak_ptr` gives a `Weak<RefCell<_>>`, which is neither `Mutex` nor
//!   `Send`, so it has no `Weak<Mutex<_>>` to give. A shared handle needs
//!   changes in those two crates and in the registry factory's return type,
//!   which this crate does not make. `GetDataTypeConnector` returns the registry
//!   port itself.
//! - The collaborators of [`sync_manager_impl`] are traits here:
//!   [`sync_manager_impl::ConnectionManagerPort`],
//!   [`sync_manager_impl::CycleContextPort`],
//!   [`sync_manager_impl::DataTypeRegistryPort`],
//!   [`sync_manager_impl::SyncEncryptionHandlerPort`] and
//!   [`sync_manager_impl::EngineComponentsPort`]. Only the fakes in the tests
//!   implement them. No adapter for the concrete types of the other slices is
//!   in this crate, so a sync manager built from the real engine is not yet
//!   possible.
//! - `services/on_device_model/ml/chrome_ml.cc`: the crash keys are not set by
//!   this crate. It calls the trait [`chrome_ml_callbacks::CrashLog`], which the
//!   process implements. Everything else is ported:
//!   - The keys of `SCOPED_CRASH_KEY_STRING1024` in `FatalGpuErrorFn` and
//!     `FatalErrorFn` are set through `CrashLog::set_crash_key`, with the same
//!     names, the same 1024-byte blocks and the same clearing order. No crate
//!     has the crash key API, so the process must implement the trait for them
//!     to be stored.
//!   - `gpu::SetKeysForCrashLogging` is `CrashLog::set_keys_for_gpu_info`. The
//!     fields that the C++ reads from `gpu::GPUInfo` are not in
//!     [`gpu_blocklist::GpuInfo`], so the implementation must read them itself.
//!   - The `LOG(ERROR)` lines are `CrashLog::log_error`, with the C++ text.
//!   - The library and Dawn calls are traits: [`chrome_ml::DawnProcs`] for
//!     `dawn::native::GetProcs` and `dawnProcSetProcs`, and
//!     `services_device_s2::chrome_ml_holder::NativeLibraryLoader` for the
//!     library. `ChromeML::create` takes them in a
//!     [`chrome_ml::ChromeMlEnvironment`], with the llguidance library as
//!     [`chrome_ml_callbacks::LlguidanceApi`].
//!   - The C callback tables are installed by `ChromeML::create`. Their entries
//!     are plain function pointers, so the sinks that they reach are process-wide
//!     statics that `create` sets, as the C++ callbacks reach the process-wide UMA
//!     recorder. The functions are in [`chrome_ml_callbacks`] and wrapped in
//!     `chrome_ml`.
//!   - `ChromeML::get` keeps its object per thread, not per process, because
//!     the holder owns a library that is not `Send`. The object is never
//!     dropped, as `base::NoDestructor` does.
//!   - `GetConstraintFns` returns the table with the llguidance wrappers. The
//!     C++ returns an empty table unless the build defines
//!     `ENABLE_ON_DEVICE_CONSTRAINTS`. The build files that set the flag are not
//!     in the source tree, so the table is taken as enabled.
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
//!   `should_set_has_pending_invalidations`. The module has five more tests
//!   that are not in the C++ file: `init_notifies_status_twice`,
//!   `encryption_handler_is_kept_after_shutdown`,
//!   `debug_info_listener_observes_the_encryption_handler`,
//!   `incoming_invalidation_for_unconnected_type_is_recorded` and
//!   `observer_removed_during_a_notification_is_not_called`.
//! - The two preference files have no C++ unit tests. The tests in this crate
//!   were written from the C++ code.
//! - `gpu_blocklist` has no C++ unit tests in the slice. Its tests were written
//!   from the C++ code, with fake GPU information, blocklist and adapter.
//!   The callbacks of `chrome_ml` and the table of `get_constraint_fns` are
//!   tested with fake sinks, and `ChromeML::create` and `get` with a loader that
//!   finds no library. `sync_cycle` and the forwarders of `chrome_ml` have no
//!   tests. No C++ test covers these functions in the slice.
//!
//! ## Differences from the C++
//!
//! - `SyncManagerImpl` is used through `Rc<RefCell<SyncManagerImpl>>`, which
//!   `SyncManagerImpl::new` returns. The listeners hold a `Weak` to it, and
//!   they drop an event when the manager is already borrowed. The C++ code has
//!   no such check.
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
//! - `DebugInfoEventListener` is registered as a `SyncManagerObserver` and as an
//!   encryption handler observer, in the order of the C++ `Init`, through
//!   [`sync_manager_impl::SyncEncryptionObserver`]. `ShutdownOnSyncThread`
//!   removes it first, as the C++ code does. The encryption observer trait has
//!   `_with` methods that take the verifier, the bootstrap token and the
//!   cryptographer, as the C++ observer does. A handler must call those `_with`
//!   methods for the listener to see the passphrase events and the cryptographer
//!   state. The short methods do not reach it. The cryptographer must be
//!   `'static`, as the `Cryptographer` type of `SyncEncryptionHandlerObserver`
//!   is. The manager reads the handler again from inside
//!   `on_cryptographer_state_changed`, so a handler must not hold a borrow of
//!   itself while it calls its observers.
//! - `ShutdownOnSyncThread` does not call an equivalent of
//!   `weak_ptr_factory_.InvalidateWeakPtrs()`. The manager removes its
//!   listeners instead: the server connection listener, the network connectivity
//!   observer and the encryption observers. The scheduler, the cycle context
//!   and the registry are dropped here. The engine event listeners were passed
//!   to the cycle context, so they stop being called only if that context
//!   releases them. Their forwarders hold a `Weak` to the manager, so a call
//!   that still arrives does nothing when the manager is borrowed or gone.
//! - `GetOriginFromReason` with `ConfigureReason::Unknown` panics, as the
//!   `NOTREACHED()` of the C++ does. That is fatal in every build.
//! - The observers of the manager are called as `base::ObserverList` calls
//!   them: an observer that is removed before its turn is skipped, and one that
//!   is added during a notification is not called in it. The calls run on a
//!   copy of the list.
//! - `RecordRemoteInvalidation` for a type that is not connected drops the
//!   invalidation, and the manager records
//!   `PendingInvalidationStatus::kDataTypeNotConnected` into the histogram
//!   handle that [`sync_manager_impl::SyncManagerImpl::set_histograms`] sets.
//!   The C++ records into the process-wide UMA system.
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
//!   `ChromeML-device` and the `LOG(ERROR)` line of an unavailable adapter are
//!   written by `query_device_info_with_gpu_info_logged` and
//!   `query_device_info_logged`, through the trait
//!   [`chrome_ml_callbacks::CrashLog`]. The functions without `_logged` write
//!   none, since they use a log that keeps nothing. No crate in this slice
//!   calls the `_logged` functions yet. The
//!   blocklist string is read with `FeatureParam<&str>::get_string` on the
//!   feature `OnDeviceModelPerformanceParams`. The cache is a `Mutex` static.
//!   The first-pass adapter
//!   information has `is_cpu_adapter` set to `false`.
//! - `chrome_ml`: `ChromeML` forwards to a copy of the function table. The
//!   functions that `chrome_ml.h` checks for are optional in the table. `fatal_error_fn` panics,
//!   as `NOTREACHED()` does, and sets its crash key first when the sinks are
//!   installed.
//! - `chrome_ml`: the C callbacks cannot take a context, so `ChromeML::create`
//!   installs the GPU error sink and the llguidance API in process-wide statics.
//!   A callback that runs before `create` has installed them panics, except
//!   `fatal_error_fn`, which only panics without setting its crash key. The Dawn
//!   proc table is `DawnProcTable`, an opaque `usize` in `services-device-s1`.
//!   `ChromeML::create` returns `Option<Box<ChromeML>>`, as the C++ returns a
//!   `unique_ptr`. The Dawn failure path calls the GPU error sink directly.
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
