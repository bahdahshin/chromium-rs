// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the sync model and service pieces of Chromium's
//! `components/sync`, plus the video stats dispatchers of `remoting`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/sync/model/sync_change.h`, `sync_change.cc`
//! - `components/sync/model/sync_change_processor.h`
//! - `components/sync/model/syncable_service.h`, `syncable_service.cc`
//! - `components/sync/model/processor_entity.h`, `processor_entity.cc`
//! - `components/sync/model/processor_entity_metadata.h`,
//!   `processor_entity_metadata.cc`
//! - `components/sync/model/proxy_data_type_controller_delegate.h`, `.cc`
//! - `components/sync/service/data_type_controller.h`, `data_type_controller.cc`
//! - `remoting/host/linux/login_session_manager.h`, `login_session_manager.cc`
//! - `remoting/protocol/client_video_stats_dispatcher.h`, `.cc`
//! - `remoting/protocol/host_video_stats_dispatcher.h`, `.cc`
//!
//! ## Not ported
//!
//! - `DataTypeLocalDataBatchUploader` is a marker trait with no methods. Its
//!   header is in no crate.
//! - `LOG` calls and the `DCHECK`s that are not on the public methods of the
//!   controller. Logging is left to the caller. `CalledOnValidSequence` is
//!   ported as a thread check; see `data_type_controller.rs`.
//! - Thread-pool file deletion of attachments. `AttachmentFileDeleter` is the
//!   injected stand-in.
//! - The attachment uploader proxy of `ProxyDataTypeControllerDelegate`.
//! - Windows, Apple, Android and Fuchsia code paths.
//!
//! ## Tests not ported
//!
//! None. All 32 `TEST`s of `components/sync/model/processor_entity_unittest.cc`
//! are in `processor_entity/tests.rs`, with the same inputs and expected
//! values. The 5 `TEST`s of `sync_change_unittest.cc` and the 21 of
//! `data_type_controller_unittest.cc` (one of them a `TEST` of
//! `DataTypeControllerWithMultiDelegateTest`) are ported too.
//!
//! Two things differ in those tests. The staging files are deleted at once,
//! not on a thread pool, so `FlushThreadPoolTasks()` has nothing to wait for.
//! And `version_info::GetVersionNumber()` is not ported, so the tests pass a
//! version string in. The file-path tests compare the proto with the same
//! `PersistentHash` as the code under test, so they check its consistency, not
//! its values.
//!
//! ## Differences from the C++
//!
//! - Sharing is `Rc`/`Weak` with `RefCell`, not `WeakPtr` and
//!   `scoped_refptr`. Callbacks are `Box<dyn FnOnce>` (OnceCallback) or
//!   `Rc<dyn Fn>` (RepeatingCallback). The crate is single-threaded.
//! - Task posting uses `chromium_base::task::TaskQueue`. The UI queue is
//!   passed explicitly to `ProxyDataTypeControllerDelegate::new`, since Rust
//!   has no implicit current task runner.
//! - UMA histograms are per thread (`histograms()`), because the C++ global
//!   histogram state is shared between threads here.
//! - While a delegate runs its `OnSyncStarting()`, the start events that it
//!   reports (the completion and the errors) run when that call returns, not
//!   inside it. This lets a load callback stop the controller.
//! - `GetUnsyncedDataCount`, `GetAllNodesForDebugging` and
//!   `GetTypeEntitiesCount` hold the delegate while the callback runs. If the
//!   delegate calls the callback synchronously, the callback must not stop or
//!   load the same controller: that panics.
//! - `SyncChange` is copyable in C++, since its copy constructor is defaulted.
//!   A move there is a copy too. Here it is `Clone`, and the move test clones
//!   it and checks both instances.
//! - `ProcessorEntityMetadata` is a concrete struct, with the proto as its only
//!   state. `ProcessorEntity` is no longer generic over it. The SHA-1 of the
//!   specifics needs an `ObsoletePrimitives`, so `ProcessorEntity::matches_data`,
//!   `matches_base_data`, `record_accepted_remote_update`,
//!   `record_forced_remote_update` and `record_local_update` take it as their
//!   first argument. The hash is `crypto_obsolete_s1::sha1::Sha1`.
//! - `ProcessorEntityMetadata::record_local_deletion` and
//!   `ProcessorEntity::record_local_deletion` take the Chromium version string,
//!   which `version_info` would supply. `DeletionOrigin::to_proto` takes it too.
//! - The proto stores text, so a client tag hash, a specifics hash, a file path
//!   or a URL that is not UTF-8 panics, as the proto cannot hold it. Each such
//!   function has a `# Panics` note. Every hash the client makes is base64
//!   text, so the panic cannot come from the server.
//! - `ProcessorEntityMetadata::create_new` takes `server_id` as `&str`. The C++
//!   takes a `std::string` by value.
//! - `ProcessorEntity::estimate_memory_usage` counts `sizeof(EntityData)` for
//!   the commit data, as the C++ `unique_ptr` estimate does.
//! - The current time comes from `components_sync_s4::clock::SystemClock`, as
//!   `base::Time::Now()` does in C++.
//! - `RecordStartFailure` and `RecordRunFailure` are folded into
//!   `report_model_error`.
//! - `Location` has no function name, so `SyncChange::to_string_debug` prints
//!   only the file and line.
//! - Attachment file deletion is injected through the constructors as an
//!   `AttachmentFileDeleter`; the C++ constructors take no deleter.

pub mod client_video_stats_dispatcher;
pub mod data_type_controller;
pub mod host_video_stats_dispatcher;
pub mod login_session_manager;
pub mod processor_entity;
pub mod processor_entity_metadata;
pub mod proxy_data_type_controller_delegate;
pub mod sync_change;
pub mod sync_change_processor;
pub mod syncable_service;
