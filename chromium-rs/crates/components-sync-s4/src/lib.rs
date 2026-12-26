// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/sync`: the `base`, `engine`,
//! `model`, `nigori` and `service` files that no other `components-sync` crate
//! has.
//!
//! ## State
//!
//! This crate has been accepted. Files with missing rows in `PORTED.tsv` do
//! not count as ported.
//!
//! ## C++ files covered
//!
//! - `components/sync/base/attachment_id.h`, ported to [`base::attachment_id`]
//! - `components/sync/base/collaboration_id.h`, ported to [`base::collaboration_id`]
//! - `components/sync/base/legacy_directory_deletion.h` and `.cc`, ported to
//!   [`base::legacy_directory_deletion`]
//! - `components/sync/base/page_transition_conversion.h` and `.cc`, ported to
//!   [`base::page_transition_conversion`]
//! - `components/sync/base/storage_type.h`, ported to [`base::storage_type`]
//! - `components/sync/engine/backoff_delay_provider.h` and `.cc`, ported to
//!   [`engine::backoff_delay_provider`]
//! - `components/sync/engine/cycle/commit_quota.h` and `.cc`, ported to
//!   [`engine::cycle::commit_quota`]
//! - `components/sync/engine/cycle/data_type_tracker.h` and `.cc`, ported to
//!   [`engine::cycle::data_type_tracker`]
//! - `components/sync/engine/cycle/model_neutral_state.h` and `.cc`, ported to
//!   [`engine::cycle::model_neutral_state`]
//! - `components/sync/engine/cycle/nudge_tracker.h` and `.cc`, ported to
//!   [`engine::cycle::nudge_tracker`]
//! - `components/sync/engine/cycle/status_controller.h` and `.cc`, ported to
//!   [`engine::cycle::status_controller`]
//! - `components/sync/engine/net/http_post_provider.h`, ported to
//!   [`engine::net::http_post_provider`]
//! - `components/sync/engine/sync_engine_event_listener.h`, ported to
//!   [`engine::sync_engine_event_listener`]
//! - `components/sync/model/forwarding_data_type_controller_delegate.h` and `.cc`,
//!   ported to [`model::forwarding_data_type_controller_delegate`]
//! - `components/sync/nigori/cross_user_sharing_keys.h` and `.cc`, ported to
//!   [`nigori::cross_user_sharing_keys`]
//! - `components/sync/nigori/cross_user_sharing_public_key.h` and `.cc`, ported to
//!   [`nigori::cross_user_sharing_public_key`]
//! - `components/sync/nigori/cross_user_sharing_public_private_key_pair.h` and
//!   `.cc`, ported to [`nigori::cross_user_sharing_public_private_key_pair`]
//! - `components/sync/nigori/nigori_key_bag.h` and `.cc`, ported to
//!   [`nigori::nigori_key_bag`]
//! - `components/sync/nigori/nigori_storage.h`, ported to [`nigori::nigori_storage`]
//! - `components/sync/service/active_devices_provider.h`, ported to
//!   [`service::active_devices_provider`]
//!
//! ## Not ported
//!
//! - The `DLOG`, `LOG(ERROR)` and `DVLOG` messages. Nothing is logged. A
//!   `CreateFromProto` that skips an invalid entry does not log it, in the key
//!   bag or in the cross user sharing keys.
//! - `friend class` declarations for the scheduler tests, and the base classes
//!   `RefCountedThreadSafe` and `CheckedObserver`. The traits are plain.
//! - `SyncCycleEvent` (`components/sync/engine/sync_cycle_event.h`) is not ported
//!   by any crate. [`engine::sync_engine_event_listener::SyncEngineEventListener`]
//!   takes it as an associated type.
//! - `DataTypeActivationResponse`, which `DataTypeControllerDelegate` takes
//!   as an associated type in `components-sync-s2`.
//! - The Nigori key derivation is not built in the key bag. The key bag takes a
//!   [`nigori::nigori_key_bag::Nigori`] and a [`nigori::nigori_key_bag::NigoriFactory`].
//!   The C++ `Nigori` in `components-sync-s3` has a `NigoriPassKey` that only
//!   `for_testing()` makes, so the production code cannot build one.
//! - The X25519 and HPKE operations come from the `KeyLibrary` and
//!   `HpkeLibrary` traits of `crypto-s2`. This crate has no implementation of
//!   them outside tests.
//!
//! ## Tests not ported
//!
//! - `components/sync/nigori/cross_user_sharing_public_private_key_pair_unittest.cc`:
//!   3 of 10 tests. `GenerateNewKeyPairShouldAlwaysSucceed`,
//!   `GenerateNewKeyPairShouldGenerateDifferentKeys` and
//!   `CreateByImportShouldSucceed` are ported. Not ported:
//!   `GenerateNewKeyPairShouldGenerateDifferentPublicPrivateParts` checks only
//!   the key generation of the library; `GeneratedPublicKeyShouldMatchX25519Derivation`
//!   checks BoringSSL's X25519 arithmetic; the five HPKE tests need the HPKE
//!   operations of `HpkeLibrary`. The workspace has no X25519 or HPKE
//!   implementation outside tests.
//!
//! The other C++ tests are ported, with the same inputs and expected values. The
//! tests that make key pairs use `nigori::test_support::FakeKeyLibrary`, which is
//! not BoringSSL: its keys are not X25519 keys, and the tests check only what
//! this crate does with the keys, such as storing, replacing and copying them.
//!
//! ## Differences from the C++
//!
//! - `ToSyncPageTransition` returns `None` for a value without a core type.
//!   The C++ reaches `NOTREACHED()` there.
//! - The clock is a parameter of [`engine::cycle::commit_quota::CommitQuota`]
//!   and [`engine::cycle::data_type_tracker::DataTypeTracker`]. It defaults to
//!   [`clock::SystemClock`], which is what `base::TimeTicks::Now()` gives.
//! - The UMA histograms and the feature list are parameters where the C++ reads
//!   globals: [`chromium_base::metrics::Histograms`] and
//!   [`chromium_base::feature::FeatureList`].
//! - `CommitQuota` saturates the number of refilled tokens instead of
//!   narrowing it to `int`. The counters of `StatusController` saturate too.
//! - `TimeDelta * double` truncates the product of the microseconds towards zero.
//! - `NudgeTracker` and `DataTypeTracker` are generic over the clock. A
//!   `CHECK` on a type that has no tracker is an `assert!` with a `# Panics`
//!   note. A DCHECK is a missing value: no record is made and the delay is zero.
//! - The C++ `const` functions that refill a quota (`GetRemoteInvalidationDelay`,
//!   `GetLocalChangeNudgeDelay`) take `&mut self`.
//! - `GetLastBackoffInterval` returns the length in any mode, and zero without an
//!   interval. The C++ reaches `NOTREACHED()` for the other modes.
//! - `BackoffDelayProvider::get_delay` and `get_initial_delay` are plain methods,
//!   not virtual ones. The C++ class has virtual methods that tests override.
//! - `ForwardingDataTypeControllerDelegate` panics when a call arrives while the
//!   other delegate is borrowed, because each forwarded call holds the borrow.
//! - `UNSPECIFIED` has the medium nudge delay, and no extension commit quota. The
//!   C++ reaches `NOTREACHED()`.
//! - The key pair keeps its raw private key beside the library key, exported once
//!   when the pair is made.
//! - The key bag, the key list and the key pair take the key library, or the
//!   factory, as a parameter. The C++ uses globals.
//! - `ForwardingDataTypeControllerDelegate` holds the other delegate in a
//!   `Weak<RefCell<D>>`. A call to a delegate that is gone does nothing and
//!   drops the callback.

pub mod clock;
pub(crate) mod time_util;

pub mod base {
    pub mod attachment_id;
    pub mod collaboration_id;
    pub mod legacy_directory_deletion;
    pub mod page_transition_conversion;
    pub mod storage_type;
}

pub mod engine {
    pub mod backoff_delay_provider;
    pub mod cycle {
        pub mod commit_quota;
        pub mod data_type_tracker;
        pub mod model_neutral_state;
        pub mod nudge_tracker;
        pub mod status_controller;
    }
    pub mod net {
        pub mod http_post_provider;
    }
    pub mod sync_engine_event_listener;
}

pub mod model {
    pub mod forwarding_data_type_controller_delegate;
}

pub mod nigori {
    #[cfg(test)]
    pub(crate) mod test_support;

    pub mod cross_user_sharing_keys;
    pub mod cross_user_sharing_public_key;
    pub mod cross_user_sharing_public_private_key_pair;
    pub mod nigori_key_bag;
    pub mod nigori_storage;
}

pub mod service {
    pub mod active_devices_provider;
}
