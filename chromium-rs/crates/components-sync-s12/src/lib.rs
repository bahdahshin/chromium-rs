// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.
//!
//! Rust port of the sync engine worker files of `components/sync/engine`.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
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
//!   Its `Drop` removes it again, as the C++ destructor does. If the handler is
//!   borrowed at that moment, the registration stays. The observer then does
//!   nothing, because its weak reference to the registry no longer upgrades.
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
//! names. The registry also has two tests of its observer removal, which the
//! C++ does not have.
//!
//! `data_type_worker_unittest.cc` has 121 cases. Each has a test of the same name
//! in the test module of `data_type_worker`. That module also has tests that the
//! C++ does not have, for the nudges that the processor posts during
//! `connect_sync` and during a failed commit, and for the saturation of the
//! latency sample. The three password sharing
//! invitation cases are in the same module, after the commit tests.
//!
//! The C++ fixture helpers `SetModelThreadIsSynchronous` and `PumpModelThread`
//! drive the deferred mode of the mock processor (`SetSynchronousExecution`,
//! `RunQueuedTasks`). They are not ported. No test of the C++ file calls them.
//!
//! The fixtures use `chromium_base::time::TestClock` in place of the mock time
//! of the C++ task environment, and the SHA-1 of `crypto_s1::reference`.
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
//! - `FakeCryptographer` writes its blobs as the base64 of the payload, behind
//!   the `key@@` prefix, instead of the C++ encoding of the serialized proto. The
//!   tests only check that a blob decrypts, so the difference is not visible.
//! - The mock invalidation tracker shares its state through `Rc`, and uses `i32`
//!   IDs. The C++ tracker is a `scoped_refptr` with `int64_t` IDs.
//! - `Sync.NudgedUpdateLatency.*` is recorded with `Histograms::record` as the
//!   number of milliseconds, saturated to the 32-bit range. The C++ uses
//!   `base::UmaHistogramLongTimes`, which has 50 buckets from 1 ms to 1 h. The
//!   `Histograms` handle keeps raw samples and has no bucket layout, so the
//!   bucket of a sample is not recorded.
//! - `FakeCryptographer` has no key agreement. Its cross-user public key is 32
//!   bytes, unique to each instance. Its encryption joins the recipient's public
//!   key and the plaintext. Its decryption returns the rest of a blob only when
//!   the first 32 bytes are its own public key. It does not check the sender key
//!   or the recipient key version.
//! - The test mock processor gives new server IDs from a counter (`uuid-N`),
//!   where the C++ mock uses random UUIDs. The tests only compare IDs with
//!   each other, so the difference does not change their results.

pub mod cycle;
pub mod data_type_registry;
pub mod data_type_worker;

#[cfg(test)]
mod test_support;
