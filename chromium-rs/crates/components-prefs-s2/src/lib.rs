// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of files from Chromium's `components/prefs`, `components/favicon_base`,
//! `components/security_interstitials/core` and `components/pref_registry`.
//!
//! ## Not ported
//!
//! - `PrefService::GetJavaObject` (Android only).
//! - `PrefService::GetLanguageTag` and `PrefService::SetLanguageTag` lookups
//!   through `base::i18n::LanguageTag`: that type is not in the crates, so the
//!   language-tag getter is `missing` in `PORTED.tsv`.
//! - `PrefMember` specialization for `LanguageTag`.
//! - `PrefRegistrySyncable::ForkForIncognito`: the `components-prefs-s1`
//!   registry cannot share another registry's defaults store.
//! - `PrefMemberBase::MoveToSequence`, `PrefMember::MoveToSequence` and the
//!   cross-sequence posting in `PrefMemberBase::Internal::UpdateValue`: the port
//!   runs on one sequence.
//! - `ScopedDictPrefUpdate::operator*` and `operator->`, which return a pointer
//!   into the value. The Rust update lends the value to a closure instead.
//! - The `FallbackIconStyle` and `ThreatMetadata` types, which are not in the
//!   crates. Their users are generic over the type.
//!
//! ## Tests not ported
//!
//! - `pref_member_unittest.cc`: all tests. They need a sequenced task runner
//!   and `WaitableEvent`, and they use the `MoveToSequence` behaviour that is
//!   not ported.
//! - `pref_service_unittest.cc`: all tests. They use the Chromium test
//!   fixtures (`TestingPrefServiceSimple`, `MockPrefStore`) that the port does
//!   not have.
//! - `prefs/pref_change_registrar_unittest.cc` and
//!   `prefs/scoped_user_pref_update_unittest.cc` are ported in part: the
//!   `MockPrefService` tests that check `AddPrefObserver` calls are replaced by
//!   checks on observed changes.
//!
//! ## Differences from the C++
//!
//! - Ownership uses `Rc` and `Weak` instead of `scoped_refptr` and `WeakPtr`.
//!   `PrefService` is built with `Rc::new_cyclic`, so its notifier holds a
//!   `Weak` back-reference.
//! - Observers are `Rc<dyn PrefObserver>`, compared with `Rc::ptr_eq`.
//! - Getters that return a pointer into the value return a copy, or take a
//!   closure (`get_mutable_user_pref`, the scoped updates).
//! - `ObserverList` re-entrancy is emulated by copying the observer list before
//!   each notification and checking that each observer is still registered.
//! - `pref_notifier_impl`, `threat_enums` and `value_conv` are not in any slice
//!   of `PORTED.tsv`. They are not counted in the percentage.
//! - `test_support` is a test-only in-memory store that stands in for the
//!   Chromium test fixtures.

#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)]

pub mod favicon_types;
pub mod favicon_usage_data;
pub mod pref_change_registrar;
pub mod pref_member;
pub mod pref_notifier_impl;
pub mod pref_registry_syncable;
pub mod pref_service;
pub mod pref_service_factory;
pub mod scoped_user_pref_update;
pub mod threat_enums;
pub mod unsafe_resource;
pub mod unsafe_resource_locator;
pub mod value_conv;

#[cfg(test)]
mod test_support;
