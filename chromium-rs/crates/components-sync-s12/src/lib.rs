// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of the sync engine worker files of `components/sync/engine`.
//!
//! ## State
//!
//! This crate has not been accepted, because 118 of the 121 C++ tests of the
//! data type worker are not ported, and the worker was not compared with the
//! C++.
//!
//! ## Files covered
//!
//! - `components/sync/engine/data_type_worker.h` and `.cc`: [`data_type_worker`].
//! - `components/sync/engine/data_type_registry.h` and `.cc`: [`data_type_registry`].
//! - `components/sync/engine/cycle/sync_cycle_context.h` and `.cc`: [`cycle::sync_cycle_context`].
//!
//! ## Not ported
//!
//! - `DataTypeRegistry::~DataTypeRegistry` and the registration of the registry
//!   as an observer of the sync encryption handler. The owner registers the
//!   [`data_type_registry::DataTypeRegistryObserver`] and removes it.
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
//! Ported: the two cases of `data_type_registry_unittest.cc`, and the three
//! `GetLocalChangesRequestTest` cases of `data_type_worker_unittest.cc`.
//!
//! Not ported yet, in `data_type_worker_unittest.cc`: the other 118 test cases.
//! They use the fixtures `DataTypeWorkerTest` (56 cases),
//! `DataTypeWorkerPasswordsTest` (22), `DataTypeWorkerAckTrackingTest` (7),
//! `DataTypeWorkerBookmarksTest` (4), `DataTypeWorkerHistoryTest` (2),
//! `DataTypeWorkerIncomingPasswordSharingInvitationTest` (2),
//! `DataTypeWorkerSendTabToSelfTest` (5), `DataTypeWorkerSharedTabGroupDataTest` (3)
//! and the `DataTypeWorkerPopulateUpdateResponseDataTest` cases (17). Those
//! fixtures need the processor mock, the single-type mock server and the fake
//! cryptographer of `components/sync/test`, which are not ported yet.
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

pub mod cycle;
pub mod data_type_registry;
pub mod data_type_worker;

#[cfg(test)]
mod test_support;
