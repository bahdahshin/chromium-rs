// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/strike_database/strike_database_base.h` and `.cc`.

use crate::strike_data::StrikeData;
use chromium_base::time::Time;
use components_feature_engagement_s1::keyed_service::KeyedService;
use std::collections::BTreeMap;

/// `StrikeDatabaseBase::kKeyDeliminator`: separates the project identifier and
/// the id in a strike key.
pub const KEY_DELIMINATOR: &str = "__";

/// `strike_database::StrikeDatabaseBase`.
pub trait StrikeDatabaseBase: KeyedService {
    /// Increases the in-memory cache by `strikes_increase` and updates the
    /// underlying database. Returns the new strike count.
    fn add_strikes(&mut self, strikes_increase: i32, key: &str) -> i32;

    /// Removes `strikes_decrease` strikes from the in-memory cache, updates the
    /// last update timestamp, and updates the underlying database. Returns the
    /// new strike count.
    fn remove_strikes(&mut self, strikes_decrease: i32, key: &str) -> i32;

    /// Returns the strike count from the in-memory cache.
    fn get_strikes(&mut self, key: &str) -> i32;

    /// Removes the entry for `key` from the in-memory cache and the underlying
    /// database.
    fn clear_strikes(&mut self, key: &str);

    /// Returns all strike keys for `project_prefix`, in key order. The returned
    /// keys still contain the `project_prefix`.
    fn get_all_strike_keys_for_project(&mut self, project_prefix: &str) -> Vec<String>;

    /// Removes the entries for `keys_to_remove` from the in-memory cache and the
    /// underlying database.
    fn clear_strikes_for_keys(&mut self, keys_to_remove: &[String]);

    /// Removes all entries of the project from the in-memory cache and the
    /// underlying database.
    fn clear_all_strikes_for_project(&mut self, project_prefix: &str);

    /// Removes all entries from the in-memory cache and the underlying database.
    fn clear_all_strikes(&mut self);

    /// Extracts the per-project prefix from `key`: everything before the first
    /// [`KEY_DELIMINATOR`], or the whole key if there is none.
    fn get_prefix_from_key(&self, key: &str) -> String;

    /// Sets the entry for `key` in the cache and the database to `num_strikes`,
    /// with the current time as timestamp.
    fn set_strike_data(&mut self, key: &str, num_strikes: i32);

    /// Returns the time when the records for `key` were last updated. A null
    /// time if there is no entry.
    fn get_last_updated_timestamp(&mut self, key: &str) -> Time;

    /// `GetStrikeCache()`: a pointer to the internal cache. Protected in C++;
    /// only the integrator uses it.
    fn get_strike_cache(&mut self) -> &mut BTreeMap<String, StrikeData>;
}
