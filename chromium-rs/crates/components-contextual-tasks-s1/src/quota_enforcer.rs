// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/value_store/quota_enforcer.h` and `.cc`.
//!
//! [`QuotaEnforcer`] keeps the byte usage of a value store and enforces its
//! quota. It is a part that a store holds, not a store itself: the C++ class
//! is a `ValueStore` base class, and the Rust version is the state and the
//! logic that the store calls. Calls that read the backing store take a
//! [`QuotaBackend`], which is the store without its quota state.
//!
//! ## Differences from the C++
//!
//! - `CalculateUsage()` returns the `(key, size)` pairs to record, instead of
//!   calling `RecordStoredItemSize()` while it runs. `None` is `false`. The
//!   pairs are recorded in the same order, and a `false` result drops them, as
//!   `ResetQuotaUsage()` does in C++.
//! - `base::FeatureList::IsEnabled(kOptimizeValueStoreQuotaEnforcement)` is
//!   read through [`QuotaBackend::optimize_quota_enforcement`], at each call, so
//!   the backend decides with its own `FeatureList`.
//! - `base::WriteJson` is `Value::to_json`, which does not fail. The
//!   `Cannot serialize value to JSON` error is therefore not produced.
//! - A failed `Get()` in `LazyCalculateUsage` is not logged.
//! - The size sums use wrapping arithmetic, as `size_t` does in C++.

use std::collections::BTreeMap;

use chromium_base::feature::Feature;
use chromium_base::value::{Dict, Value};
use components_reporting_s1::value_store::{
    write_options, ReadResult, Status, StatusCode, WriteOptions,
};

/// `kOptimizeValueStoreQuotaEnforcement`: its name is the C++ name without `k`.
pub static OPTIMIZE_VALUE_STORE_QUOTA_ENFORCEMENT: Feature = Feature {
    name: "OptimizeValueStoreQuotaEnforcement",
    enabled_by_default: false,
};

/// `QuotaEnforcer::Limits`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub quota_bytes: usize,
    pub quota_bytes_per_item: usize,
    pub max_items: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            quota_bytes: usize::MAX,
            quota_bytes_per_item: usize::MAX,
            max_items: usize::MAX,
        }
    }
}

/// The store that a [`QuotaEnforcer`] counts the usage of.
pub trait QuotaBackend {
    /// `base::FeatureList::IsEnabled(kOptimizeValueStoreQuotaEnforcement)`.
    fn optimize_quota_enforcement(&self) -> bool;

    /// `CalculateUsage()`: the `(key, item_byte_size)` pairs of the stored
    /// items, or `None` if the usage cannot be calculated.
    fn calculate_usage(&mut self) -> Option<Vec<(String, usize)>>;

    /// `Get()`: every setting of the backing store.
    fn get_all_settings(&mut self) -> ReadResult;
}

/// The quota resources that can be exceeded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QuotaResource {
    QuotaBytes,
    QuotaBytesPerItem,
    MaxItems,
}

/// `QuotaEnforcer`: the limits, and the usage of each setting.
#[derive(Debug, Default)]
pub struct QuotaEnforcer {
    limits: Option<Limits>,
    used_total: usize,
    usage_calculated: bool,
    used_per_setting: BTreeMap<String, usize>,
}

impl QuotaEnforcer {
    /// `QuotaEnforcer()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `SetQuotaLimits`.
    pub fn set_quota_limits(&mut self, limits: Limits) {
        self.limits = Some(limits);
        self.reset_quota_usage();
    }

    /// `GetBytesInUse(key)`.
    pub fn get_bytes_in_use_key(&mut self, backend: &mut dyn QuotaBackend, key: &str) -> usize {
        self.lazy_calculate_usage(backend);
        self.used_per_setting.get(key).copied().unwrap_or(0)
    }

    /// `GetBytesInUse(keys)`.
    pub fn get_bytes_in_use_keys(
        &mut self,
        backend: &mut dyn QuotaBackend,
        keys: &[String],
    ) -> usize {
        let mut used: usize = 0;
        for key in keys {
            used = used.wrapping_add(self.get_bytes_in_use_key(backend, key));
        }
        used
    }

    /// `GetBytesInUse()`.
    pub fn get_bytes_in_use_all(&mut self, backend: &mut dyn QuotaBackend) -> usize {
        self.lazy_calculate_usage(backend);
        self.used_total
    }

    /// `RecordStoredItemSize`: records the size of a stored item.
    pub fn record_stored_item_size(&mut self, key: String, item_byte_size: usize) {
        self.used_total = self.used_total.wrapping_add(item_byte_size);
        self.used_per_setting.insert(key, item_byte_size);
    }

    /// `FreeQuotaUsage`: forgets the usage of `key`.
    pub fn free_quota_usage(&mut self, key: &str) {
        if !self.usage_calculated {
            return;
        }
        let Some(size) = self.used_per_setting.remove(key) else {
            return;
        };
        debug_assert!(self.used_total >= size);
        self.used_total = self.used_total.wrapping_sub(size);
    }

    /// `ResetQuotaUsage`: forgets all usage, so that it is calculated again.
    pub fn reset_quota_usage(&mut self) {
        self.used_per_setting.clear();
        self.used_total = 0;
        self.usage_calculated = false;
    }

    /// `NeedsQuotaCalculation`.
    fn needs_quota_calculation(&self) -> bool {
        self.limits.is_some() || self.usage_calculated
    }

    /// `LazyCalculateUsage`.
    fn lazy_calculate_usage(&mut self, backend: &mut dyn QuotaBackend) {
        if self.usage_calculated {
            return;
        }
        debug_assert_eq!(self.used_total, 0);
        debug_assert!(self.used_per_setting.is_empty());

        if backend.optimize_quota_enforcement() {
            match backend.calculate_usage() {
                Some(items) => {
                    for (key, item_byte_size) in items {
                        self.record_stored_item_size(key, item_byte_size);
                    }
                }
                None => {
                    self.reset_quota_usage();
                    return;
                }
            }
        } else {
            let mut maybe_settings = backend.get_all_settings();
            if !maybe_settings.status().ok() {
                self.reset_quota_usage();
                return;
            }
            for (key, value) in maybe_settings.pass_settings() {
                let value_as_json = value.to_json();
                let item_byte_size = key.len().wrapping_add(value_as_json.len());
                self.record_stored_item_size(key, item_byte_size);
            }
        }
        self.usage_calculated = true;
    }

    /// `Allocate`: sets the size of `key` to its new size, and moves the total
    /// by the difference.
    fn allocate(
        key: &str,
        value_byte_size: usize,
        used_total: &mut usize,
        used_per_setting: &mut BTreeMap<String, usize>,
    ) {
        let new_size = key.len().wrapping_add(value_byte_size);
        let existing_size = used_per_setting.get(key).copied().unwrap_or(0);
        *used_total = used_total.wrapping_add(new_size.wrapping_sub(existing_size));
        used_per_setting.insert(key.to_owned(), new_size);
    }

    /// `QuotaExceededError`.
    fn quota_exceeded_error(resource: QuotaResource) -> Status {
        let name = match resource {
            QuotaResource::QuotaBytes => "Resource::kQuotaBytes",
            QuotaResource::QuotaBytesPerItem => "Resource::kQuotaBytesPerItem",
            QuotaResource::MaxItems => "Resource::kMaxItems",
        };
        Status::new(StatusCode::QuotaExceeded, format!("{name} quota exceeded"))
    }
}

/// `QuotaEnforcer::ScopedQuotaTransaction`: stages the quota changes of a
/// `Set()`. It is committed with [`ScopedQuotaTransaction::commit`], or it is
/// dropped, which discards the staged changes.
#[derive(Debug)]
pub struct ScopedQuotaTransaction<'a> {
    enforcer: &'a mut QuotaEnforcer,
    staged_used_total: usize,
    staged_used_per_setting: BTreeMap<String, usize>,
    staged: bool,
    committed: bool,
}

impl<'a> ScopedQuotaTransaction<'a> {
    /// `ScopedQuotaTransaction(enforcer)`.
    pub fn new(enforcer: &'a mut QuotaEnforcer) -> Self {
        Self {
            enforcer,
            staged_used_total: 0,
            staged_used_per_setting: BTreeMap::new(),
            staged: false,
            committed: false,
        }
    }

    /// `Stage(options, key, value, value_as_json)`: stages and checks quota
    /// for one key. When `value_as_json` is present and the backend optimizes
    /// quota enforcement, the serialized value is written to it.
    ///
    /// # Panics
    ///
    /// Panics if the transaction is committed (`CHECK(!committed_)`).
    pub fn stage(
        &mut self,
        backend: &mut dyn QuotaBackend,
        options: WriteOptions,
        key: &str,
        value: &Value,
        value_as_json: Option<&mut Option<String>>,
    ) -> Status {
        assert!(!self.committed, "Stage() after Commit()");
        if !self.prepare_staging(backend, options) {
            return Status::default();
        }
        let status = self.stage_key(backend, options, key, value, value_as_json);
        if !status.ok() {
            return status;
        }
        self.check(options)
    }

    /// `Stage(options, settings, serialized_values)`: stages and checks quota
    /// for every setting. When `serialized_values` is present and the backend
    /// optimizes quota enforcement, each serialized value is appended to it.
    ///
    /// # Panics
    ///
    /// Panics if the transaction is committed (`CHECK(!committed_)`).
    pub fn stage_settings(
        &mut self,
        backend: &mut dyn QuotaBackend,
        options: WriteOptions,
        settings: &Dict,
        serialized_values: Option<&mut Vec<String>>,
    ) -> Status {
        assert!(!self.committed, "Stage() after Commit()");
        if !self.prepare_staging(backend, options) {
            return Status::default();
        }
        let retain_json = serialized_values.is_some() && backend.optimize_quota_enforcement();
        let mut serialized_values = serialized_values;
        if let Some(values) = serialized_values.as_deref_mut() {
            values.reserve(settings.len());
        }
        for (key, value) in settings {
            let mut value_as_json: Option<String> = None;
            let json_out = if retain_json {
                Some(&mut value_as_json)
            } else {
                None
            };
            let status = self.stage_key(backend, options, key, value, json_out);
            if !status.ok() {
                return status;
            }
            if let Some(values) = serialized_values.as_deref_mut() {
                if let Some(json) = value_as_json {
                    values.push(json);
                }
            }
        }
        self.check(options)
    }

    /// `Commit()`: keeps the staged usage.
    ///
    /// # Panics
    ///
    /// Panics if the transaction is already committed (`CHECK(!committed_)`).
    pub fn commit(&mut self) {
        assert!(!self.committed, "Commit() called twice");
        self.committed = true;
        if self.staged && self.enforcer.usage_calculated {
            self.enforcer.used_total = self.staged_used_total;
            self.enforcer.used_per_setting = std::mem::take(&mut self.staged_used_per_setting);
        }
    }

    /// `PrepareStaging(options)`: returns false if a write with `options` does
    /// not need to stage quota. Otherwise it calculates the usage if it is
    /// needed, and copies it to stage the write on top of.
    fn prepare_staging(&mut self, backend: &mut dyn QuotaBackend, options: WriteOptions) -> bool {
        if !self.enforcer.needs_quota_calculation() {
            return false;
        }
        // Writes that ignore quota do not need the usage. They only keep it up
        // to date once it has been calculated.
        if (options & write_options::IGNORE_QUOTA) != 0 && !self.enforcer.usage_calculated {
            return false;
        }
        if !self.staged {
            self.enforcer.lazy_calculate_usage(backend);
            self.staged_used_total = self.enforcer.used_total;
            self.staged_used_per_setting = self.enforcer.used_per_setting.clone();
            self.staged = true;
        }
        true
    }

    /// `StageKey`: adds the size of one key to the staged usage.
    fn stage_key(
        &mut self,
        backend: &mut dyn QuotaBackend,
        options: WriteOptions,
        key: &str,
        value: &Value,
        value_as_json: Option<&mut Option<String>>,
    ) -> Status {
        let retain_json = value_as_json.is_some() && backend.optimize_quota_enforcement();
        let serialized = value.to_json();

        QuotaEnforcer::allocate(
            key,
            serialized.len(),
            &mut self.staged_used_total,
            &mut self.staged_used_per_setting,
        );
        if let Some(limits) = self.enforcer.limits {
            let staged_for_key = self.staged_used_per_setting.get(key).copied().unwrap_or(0);
            if (options & write_options::IGNORE_QUOTA) == 0
                && staged_for_key > limits.quota_bytes_per_item
            {
                return QuotaEnforcer::quota_exceeded_error(QuotaResource::QuotaBytesPerItem);
            }
        }
        if retain_json {
            if let Some(out) = value_as_json {
                *out = Some(serialized);
            }
        }
        Status::default()
    }

    /// `Check(options)`: the staged usage against the limits.
    fn check(&self, options: WriteOptions) -> Status {
        if let Some(limits) = self.enforcer.limits {
            if (options & write_options::IGNORE_QUOTA) == 0 {
                if self.staged_used_total > limits.quota_bytes {
                    return QuotaEnforcer::quota_exceeded_error(QuotaResource::QuotaBytes);
                }
                if self.staged_used_per_setting.len() > limits.max_items {
                    return QuotaEnforcer::quota_exceeded_error(QuotaResource::MaxItems);
                }
            }
        }
        Status::default()
    }
}
