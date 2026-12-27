// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the sync engine worker files of `components/sync/engine`.
//!
//! ## State
//!
//! This crate has not been accepted, because 74 of the 121 C++ tests of the
//! data type worker, most of them about encryption and passwords, are not
//! ported.
//!
//! ## Files covered
//!
//! - `components/sync/engine/data_type_worker.h` and `.cc`: [`data_type_worker`].
//! - `components/sync/engine/data_type_registry.h` and `.cc`: [`data_type_registry`].
//! - `components/sync/engine/cycle/sync_cycle_context.h` and `.cc`: [`cycle::sync_cycle_context`].
//!
//! ## Not ported
//!
//! - `DataTypeRegistry` observes the sync encryption handler through a handle
//!   that the owner gives, with [`data_type_registry::DataTypeRegistry::observe_encryption_handler`].
//!   Its `Drop` removes it again, as the C++ destructor does.
//! - `DataTypeRegistry::keystore_keys_handler` is ported with a handle that the
//!   owner sets, see [`data_type_registry::DataTypeRegistry::set_keystore_keys_handler`].
//! - `DLOG` and `DVLOG` messages. They have no effect on the behaviour.
//! - Memory accounting through `base::trace_event`. `DataTypeWorker::estimate_memory_usage`
//!   counts the encoded size of the protocol messages instead.
//! - The worker's and the registry's histograms are recorded into the
//!   [`chromium_base::metrics::Histograms`] handle they are given, not into the
//!   global UMA system.
//!
//! ## Tests not ported
//!
//! Ported: the two cases of `data_type_registry_unittest.cc`, with the same
//! inputs and expected values. The registry also has two tests of its observer
//! removal, which the C++ does not have.
//!
//! `data_type_worker_unittest.cc` has 121 cases. 47 are ported, with the same
//! inputs and expected values: the three `GetLocalChangesRequestTest` cases,
//! 30 of the `DataTypeWorkerTest` fixture, and 14 of the
//! `DataTypeWorkerPopulateUpdateResponseDataTest` cases. The fixture is
//! in the test module of `data_type_worker`. That module also has two tests
//! that the C++ does not have, for nudges that the processor posts during
//! `connect_sync` and during a failed commit.
//!
//! Not ported yet, 74 cases. They are not ported because the work is not done,
//! not because of a reason that holds for the whole crate:
//!
//! - `DataTypeWorkerTest`, 26 cases: 16 need the fake cryptographer that
//!   encrypts (`FakeCryptographer`, `components/sync/test`), with the keys of
//!   the `encryption_keys_count_` fixture state. `ShouldLimitContributionByMaxBytesWithEncryptionOverhead`
//!   and `ShouldEncryptOutgoingPasswordSharingInvitation` also encrypt. The
//!   `ReceiveUpdates_DuplicateOriginatorClientIdForDistinctOriginatorCacheGuids`
//!   case has not been ported. The 7 invalidation cases (`LoadPersistedInvalidations`,
//!   `StoreInvalidationsCallCount`, `HintCoalescing`, `DataTypeStateAfterApplyUpdates`
//!   and the three `DropHints` cases) need `MockInvalidation` and the
//!   `StoreInvalidations` call counter of the mock processor.
//! - `DataTypeWorkerPasswordsTest`, 22 cases, and `DataTypeWorkerBookmarksTest`,
//!   4 cases: they need the password and bookmark encryption and the fake
//!   cryptographer.
//! - `DataTypeWorkerAckTrackingTest`, 7 cases, and `DataTypeWorkerHistoryTest`,
//!   2 cases: they need the acknowledgement tracking and the history of
//!   invalidations, which are not in the fixture yet.
//! - `DataTypeWorkerSendTabToSelfTest`, 5 cases, `DataTypeWorkerIncomingPasswordSharingInvitationTest`,
//!   2 cases, and `DataTypeWorkerSharedTabGroupDataTest`, 3 cases: they need
//!   the encryption of the page context and invitations, and the collaboration
//!   garbage collection of the mock server.
//! - `DataTypeWorkerPopulateUpdateResponseDataTest`, 3 cases: they decrypt with
//!   the fake cryptographer.
//!
//! The mock processor of the C++ has a deferred mode (`SetSynchronousExecution`,
//! `RunQueuedTasks`), and call counters (`GetLocalChangesCallCount`,
//! `GetStoreInvalidationsCallCount`). Neither is ported yet. No ported test uses
//! them. The mock server has no collaboration support (`AddCollaboration`), and
//! no GC directive other than the version watermark.
//!
//! The fixtures use `NoKeysCryptographer`, the SHA-1 of `crypto_s1::reference`
//! and `FixedClock`. The C++ uses the fake cryptographer and the mock time of a
//! task environment.
//!
//! ## Differences from the C++
//!
//! - The worker is shared as `Rc<RefCell<DataTypeWorker>>`. A commit
//!   contribution holds a `Weak` to it, as the C++ holds a `WeakPtr`. The borrow
//!   of a worker must end before a contribution is processed, or the callback
//!   panics.
//! - [`data_type_worker::DataTypeWorker::new`] takes three more arguments than
//!   the C++ constructor: the SHA-1 primitives (the C++ calls `base::SHA1`), the
//!   histograms and the clock (the C++ reads `base::TimeTicks::Now()`). The
//!   cryptographer is shared through `Rc` because the sync encryption handler
//!   hands out only a reference.
//! - A nudge that the processor sends while the worker is in a call is kept,
//!   and runs when that call returns, before the worker's method returns. The
//!   C++ posts it to the sync sequence.
//! - `GetContribution` returns a [`components_sync_s10::engine::commit_contribution_impl::CommitContributionImpl`],
//!   the only contribution that a worker makes.
//! - `GetLocalChangesRequest` waits on a `Condvar`, not a `WaitableEvent`.
//! - The hints of `GetUpdateTriggers` are strings in the Rust protocol messages.
//!   A payload that is not UTF-8 cannot be sent, so it is left out of the
//!   trigger message. It is still marked as processed.
//! - The registry does not read the encryption state from the sync encryption
//!   handler. It keeps the encrypted types and the passphrase type from the
//!   notifications of [`data_type_registry::DataTypeRegistryObserver`], and the
//!   owner gives it the initial values.
//! - `DataTypeRegistry::connect_data_type` panics when the activation response
//!   has no processor. The C++ DCHECKs this. The Rust checks it in every build.
//! - The registry's update-handler and commit-contributor maps hold the shared
//!   workers. They are read-only through [`data_type_registry::DataTypeRegistry`].
//! - `SyncCycleContext` borrows its components with lifetimes, and keeps the
//!   listeners in a `Vec` of mutable references.
//! - The test mock processor gives new server IDs from a counter (`uuid-N`),
//!   where the C++ mock uses random UUIDs. The tests only compare IDs with
//!   each other, so the difference does not change their results.

pub mod cycle;
pub mod data_type_registry;
pub mod data_type_worker;

#[cfg(test)]
mod test_support;
