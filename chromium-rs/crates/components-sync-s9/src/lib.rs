// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the sync model and service pieces of Chromium's
//! `components/sync`, plus the video stats dispatchers of `remoting`.
//!
//! ## State
//!
//! This crate has not been accepted, because the 32 C++ tests of
//! `ProcessorEntity` are not ported, because its metadata class is in no slice
//! yet.
//!
//! ## C++ files covered
//!
//! - `components/sync/model/sync_change.h`, `sync_change.cc`
//! - `components/sync/model/sync_change_processor.h`
//! - `components/sync/model/syncable_service.h`, `syncable_service.cc`
//! - `components/sync/model/processor_entity.h`, `processor_entity.cc`
//! - `components/sync/model/proxy_data_type_controller_delegate.h`, `.cc`
//! - `components/sync/service/data_type_controller.h`, `data_type_controller.cc`
//! - `remoting/host/linux/login_session_manager.h`, `login_session_manager.cc`
//! - `remoting/protocol/client_video_stats_dispatcher.h`, `.cc`
//! - `remoting/protocol/host_video_stats_dispatcher.h`, `.cc`
//!
//! ## Not ported
//!
//! - `ProcessorEntityMetadata` (its header and `processor_entity_metadata.cc`
//!   are in no slice). `processor_entity.rs` takes only the operations the
//!   class uses, as the `ProcessorEntityMetadata` trait.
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
//! - `components/sync/model/processor_entity_unittest.cc`: 32 `TEST`s. They
//!   exercise `ProcessorEntityMetadata`, whose implementation is not ported
//!   (see above), so the expected values cannot be checked here.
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
//! - `SyncChange` is move-only in C++. Here it is `Clone`, and a move is a
//!   copy.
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
pub mod proxy_data_type_controller_delegate;
pub mod sync_change;
pub mod sync_change_processor;
pub mod syncable_service;
