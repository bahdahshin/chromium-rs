// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/tracked/pref_hash_store_transaction.h`.
//!
//! The interface is already in `services-preferences-tracked-1`, which is
//! where `PrefHashStore::begin_transaction` uses it. This module gives the same
//! trait under the name of this header, so that it is not written twice.

pub use services_preferences_tracked_1::pref_hash_store_transaction::PrefHashStoreTransaction;
