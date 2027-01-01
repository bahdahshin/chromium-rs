// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of these C++ files of Chromium:
//!
//! - `content/browser/ai/echo_ai_decision_model.{h,cc}`
//! - `content/browser/background_fetch/background_fetch_data_manager_observer.h`
//! - `content/browser/background_fetch/background_fetch_registration_id.{h,cc}`
//! - `content/browser/background_fetch/background_fetch_request_match_params.{h,cc}`
//! - `content/browser/background_fetch/storage/database_helpers.{h,cc}`
//! - `content/browser/bluetooth/web_bluetooth_pairing_manager.h`
//! - `content/browser/cache_storage/blob_storage_context_wrapper.{h,cc}`
//! - `content/browser/code_cache/dedicated_task_runner_for_resource.{h,cc}`
//! - `content/browser/compositor/image_transport_factory.{h,cc}`
//! - `content/browser/cross_origin_storage/cross_origin_storage_registry.{h,cc}`
//! - `content/browser/cross_origin_storage/cross_origin_storage_file_writer_impl.{h,cc}`
//! - `content/browser/file_system_access/file_system_access_error.{h,cc}`
//! - `content/browser/handwriting/handwriting_recognizer_impl.{h,cc}`
//!
//! ## State
//!
//! This crate has not been accepted, because ten C++ tests of the cross-origin
//! storage registry are not ported.
//!
//! ## Not ported
//!
//! - The sequence and thread checks (`SEQUENCE_CHECKER`,
//!   `DCHECK_CALLED_ON_VALID_SEQUENCE`, `CHECK_CURRENTLY_ON(BrowserThread::UI)`)
//!   are left out. Each sequence is a `TaskQueue`, and the callers keep to them.
//! - `BrowserContext` is the trait `CrossOriginStorageBrowserContext`, with the
//!   user-data slot as a method. The other parts of `BrowserContext` are not
//!   used.
//! - The `base::SysInfo` disk size is passed in by the caller.
//! - `base::ImportantFileWriter` is not used: the metadata is written at once.
//! - The `blink::mojom` types of Background Fetch, the AI decision model,
//!   handwriting and Web Bluetooth, the `handwriting::mojom` types and the
//!   `ui::ContextFactory` are not in `chromium-mojom`. Stand-ins with the
//!   mojom names are in the modules that use them. The Web Bluetooth trait is
//!   generic over the result and client types.
//! - The `background_fetch.proto` messages are not in `chromium-proto`. The
//!   stand-in in `background_fetch::storage::proto` holds the fields that the
//!   helpers read.
//! - `BackgroundFetchRequestInfo` is a marker trait, since the class is not in
//!   this slice.
//! - `ImageTransportFactory::GetContextFactory` returns a marker trait
//!   `ContextFactory`; the methods of `ui::ContextFactory` are not used here.
//! - The `CrossOriginStorageRegistry` and its file writer need a
//!   `TrustworthyDeps` value (the URL functions, the IDNA mapping and the public
//!   suffix list of `net::IsOriginPotentiallyTrustworthy` and
//!   `net::SchemefulSite`). That value is a type parameter of the registry
//!   and is supplied by the caller.
//!
//! ## Tests not ported
//!
//! Not ported yet: the 10 tests of `CrossOriginStorageRegistryTest` in
//! `content/browser/cross_origin_storage/cross_origin_storage_registry_unittest.cc`
//! (`OffTheRecordBrowserContextReturnsNull`, `CommitMatchingAndMismatchedDigest`,
//! `AccessControlSameSiteAllowedOriginsAndWildcard`,
//! `StaleMetadataNotInheritedWhenBlobIsMissingOnDisk`,
//! `PersistenceAcrossRestartsAndStartupStagingSweep`,
//! `CorruptOrIncompatibleMetadataRecoversCleanly`,
//! `ConcurrentStagingWritersAndAbortedWritesLeaveNoStaleEntries`,
//! `CancelledCreateStagingWriterCleansUpOffUIThread`,
//! `AllowedOriginsCapacityCapped`, `WriteStreamCopiesSharedMemoryBeforeHashing`).
//! The fixture is not written: it needs a browser context fake, a
//! `StagingEnvironment` with a data pipe watcher, and a `TrustworthyDeps` type.
//! This crate cannot implement `TrustworthyDeps` for `url_parse_s1::Url`
//! directly, since both are foreign here (`net-base-s6` does it in its own test
//! module, where the trait is local). A local wrapper around `Url` that forwards
//! `UrlFunctions` and `OtherCanonicalizers` is the way to port them.
//!
//! The other tests of that file are not in this crate: `CrossOriginStorageTypesTest`
//! (3 tests, `hash_create_validation`, `hash_matches_digest`,
//! `access_spec_from_mojo`) is ported in `content-browser-s1`, and
//! `CrossOriginStorageStagingWriterTest` (7 tests, the `cpp_*` tests) is ported
//! in `content-public-s6`.
//!
//! The 3 tests of `dedicated_task_runner_for_resource_unittest.cc` and the 4
//! tests of `background_fetch/storage/database_helpers_unittest.cc` are ported.
//!
//! ## Differences from the C++
//!
//! - A callback is never run in the call that starts its operation. The
//!   registry runs its backend on its own `TaskQueue`, and posts the callbacks
//!   to the UI queue, as the C++ posts them to the calling sequence.
//! - `DedicatedTaskRunnerForResource` runs its tasks on a thread of its own,
//!   started with the first handle for a path. `TaskTraits` are kept but not
//!   applied, since a dedicated std thread has no priority to set.
//! - The thread-local `ImageTransportFactory` is used through `with_instance`,
//!   not through a pointer.
//! - A moved-from `DedicatedTaskRunnerForResource` is a null handle, produced
//!   by `std::mem::take`.
//! - `BackgroundFetchRegistrationId` keeps the storage key as a `StorageKey`,
//!   whose default is the opaque key that the C++ default constructor gives.
//! - `GetMetadataStorageKey` takes the `StorageKeyEnv` of the storage key code
//!   (URL functions, public suffix list and feature flags) as an argument. The
//!   C++ reads these from globals.
//! - `developer_id` in the registration data and in the proto is a byte
//!   string (`Vec<u8>`), as the C++ keeps its bytes.
//! - `MojoFailureReasonFromRegistrationProto` and `ToBackgroundFetchRegistration`
//!   have no default branch for unknown proto values, since the proto enums are
//!   Rust enums. Both return `true`.
//! - `MakeCacheUrlUnique` and `RemoveUniqueParamFromCacheURL` use
//!   `url_s1::url_canon::Replacements` with the spec of the URL.
//! - The staging file name is a random UUID-shaped name from the standard
//!   library's random state, not `base::Uuid::GenerateRandomV4`.
//! - The total disk space is a parameter of the registry, which decides the
//!   maximum resource size as in `Initialize()`.
//! - The staging file is created with `create_new`, so an existing file is
//!   never reused.
//! - `CrossOriginStorageFileWriterImpl` with no staging writer does nothing on
//!   `Write`, `Truncate`, `Close` and `Abort` (the callbacks never run), as a
//!   null `SequenceBound` does in the C++.
//! - The metadata JSON lists origins in insertion order. The C++ `flat_set`
//!   keeps them sorted. Which origins are kept at the capacity limit is the
//!   same, since the limit applies in insertion order in both.
//! - `ToDatabaseStatus`: the `ServiceWorkerStatusCode` values from
//!   `ErrorStartWorkerFailed` to `ErrorInvalidArguments` map to
//!   `DatabaseStatus::Failed`.

pub mod ai;
pub mod background_fetch;
pub mod bluetooth;
pub mod cache_storage;
pub mod code_cache;
pub mod compositor;
pub mod cross_origin_storage;
pub mod file_system_access;
pub mod handwriting;
