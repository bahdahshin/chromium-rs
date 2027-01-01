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
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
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
//! Not ported: `WriteStreamCopiesSharedMemoryBeforeHashing` of
//! `content/browser/cross_origin_storage/cross_origin_storage_registry_unittest.cc`.
//! It keeps a writable view of the shared ring buffer of a data pipe after
//! `EndWriteData` (`BeginWriteData`), and changes the last byte through it while
//! the registry streams the pipe. `chromium-mojom` has no such two-phase write:
//! `DataPipeProducer` has `write` and `write_all_or_none`, and its reads copy the
//! bytes out. The race that this test checks cannot be made, so the test is not
//! ported.
//!
//! Ported in `registry_tests.rs`: the other nine tests of
//! `CrossOriginStorageRegistryTest`. Their fixture is a browser context fake, a
//! staging environment with real files, the reference primitives and a queue for
//! the deletions that the C++ posts to the thread pool, and a local type `UrlDeps`
//! that forwards the URL functions to `url_parse_s1::Url`. `UrlDeps` is needed
//! because `Url` and `TrustworthyDeps` are both foreign to this crate. The tests
//! pump the backend queue, the UI queue and the staging queue in place of the
//! waits on `TestFuture`.
//!
//! The ported `CancelledCreateStagingWriterCleansUpOffUIThread` does not model
//! the `ScopedDisallowBlocking` of the C++: the Rust port has no blocking check.
//! The test checks the end state instead, which is an empty staging directory.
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
//! - The registry's callbacks are never run in the call that starts their
//!   operation. The registry runs its backend on its own `TaskQueue`, and posts
//!   the callbacks to the UI queue, as the C++ posts them to the calling
//!   sequence. The file writer runs its callback at once only for the
//!   immediate `kInvalidState` errors, as the C++ does.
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
//! - `RemoveUniqueParamFromCacheURL` with a query that does not split into one
//!   or two pieces has a `NOTREACHED()` in the C++. The query comes from the
//!   page, so here the URL is returned unchanged and nothing panics.
//! - `MakeCacheUrlUnique` and `RemoveUniqueParamFromCacheURL` use
//!   `url_s1::url_canon::Replacements` with the spec of the URL.
//! - The staging file name is a random UUID-shaped name from the standard
//!   library's random state, not `base::Uuid::GenerateRandomV4`.
//! - The total disk space is a parameter of the registry, which decides the
//!   maximum resource size as in `Initialize()`.
//! - The tests of the registry pass no total disk space, so the default maximum
//!   resource size applies. The C++ tests read the disk of the machine.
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
