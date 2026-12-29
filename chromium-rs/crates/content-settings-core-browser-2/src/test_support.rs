// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test doubles for the unit tests of the pref and the pref provider.
//!
//! [`OriginValueMap`] is the in-memory rule map of the C++ tests. The C++
//! class is host-indexed, and its iteration order is that of the host index.
//! The tests of the C++ files compare the rules without regard to order, so
//! this map keeps its rules in a `BTreeMap` keyed by the canonical pattern pair.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::value::{Dict, Value};
use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;
use components_bookmarks_s1::content_settings_metadata::RuleMetaData;
use components_content_settings_s1::content_settings_pattern::ContentSettingsPattern;
use url_s2::gurl::GURL;

use crate::pref::{PrefStore, RuleIter, ValueMap};
use crate::pref_provider::PrefService;
use crate::provider::Rule;

/// A pref dictionary that the tests share with the object under test.
#[derive(Clone, Default)]
pub struct DictStore(pub Rc<RefCell<Dict>>);

impl PrefStore for DictStore {
    fn get_dict(&self) -> Dict {
        self.0.borrow().clone()
    }

    fn update(&mut self, edit: &mut dyn FnMut(&mut Dict)) {
        edit(&mut self.0.borrow_mut());
    }
}

/// A pref service with the values of its paths. It stands in for the
/// `TestingPrefServiceSyncable`.
#[derive(Default)]
pub struct FakePrefService {
    values: BTreeMap<String, Value>,
}

impl PrefService for FakePrefService {
    fn has_pref_path(&self, path: &str) -> bool {
        self.values.contains_key(path)
    }

    fn get_integer(&self, path: &str) -> i32 {
        match self.values.get(path) {
            Some(Value::Int(value)) => *value,
            _ => 0,
        }
    }

    fn set_integer(&mut self, path: &str, value: i32) {
        self.values.insert(path.to_string(), Value::Int(value));
    }

    fn get_boolean(&self, path: &str) -> bool {
        matches!(self.values.get(path), Some(Value::Bool(true)))
    }

    fn set_boolean(&mut self, path: &str, value: bool) {
        self.values.insert(path.to_string(), Value::Bool(value));
    }

    fn clear_pref(&mut self, path: &str) {
        self.values.remove(path);
    }

    fn get_dict(&self, path: &str) -> Dict {
        match self.values.get(path) {
            Some(Value::Dict(dict)) => dict.clone(),
            _ => Dict::new(),
        }
    }

    fn update_dict(&mut self, path: &str, edit: &mut dyn FnMut(&mut Dict)) {
        let entry = self
            .values
            .entry(path.to_string())
            .or_insert_with(|| Value::Dict(Dict::new()));
        if !matches!(entry, Value::Dict(_)) {
            *entry = Value::Dict(Dict::new());
        }
        if let Value::Dict(dict) = entry {
            edit(dict);
        }
    }
}

/// One rule of an [`OriginValueMap`].
#[derive(Clone)]
struct Entry {
    primary: ContentSettingsPattern,
    secondary: ContentSettingsPattern,
    value: Value,
    metadata: RuleMetaData,
}

/// `OriginValueMap`, with the same results as the C++ class for the rules
/// that the tests use.
#[derive(Default)]
pub struct OriginValueMap {
    rules: BTreeMap<ContentSettingsType, BTreeMap<String, Entry>>,
}

impl ValueMap for OriginValueMap {
    type Url = GURL;
    type ContentType = ContentSettingsType;
    type Pattern = ContentSettingsPattern;
    type Metadata = RuleMetaData;

    fn set_value(
        &mut self,
        primary_pattern: ContentSettingsPattern,
        secondary_pattern: ContentSettingsPattern,
        content_type: ContentSettingsType,
        value: Value,
        metadata: RuleMetaData,
    ) -> bool {
        let key = format!("{primary_pattern},{secondary_pattern}");
        let index = self.rules.entry(content_type).or_default();
        // The C++ `insert_value` returns false when nothing changes.
        if let Some(existing) = index.get(&key) {
            if existing.value == value && existing.metadata == metadata {
                return false;
            }
        }
        index.insert(
            key,
            Entry {
                primary: primary_pattern,
                secondary: secondary_pattern,
                value,
                metadata,
            },
        );
        true
    }

    fn delete_value(
        &mut self,
        primary_pattern: &ContentSettingsPattern,
        secondary_pattern: &ContentSettingsPattern,
        content_type: ContentSettingsType,
    ) -> bool {
        let key = format!("{primary_pattern},{secondary_pattern}");
        let Some(index) = self.rules.get_mut(&content_type) else {
            return false;
        };
        let removed = index.remove(&key).is_some();
        if index.is_empty() {
            self.rules.remove(&content_type);
        }
        removed
    }

    fn delete_values(&mut self, content_type: ContentSettingsType) {
        self.rules.remove(&content_type);
    }

    fn clear(&mut self) {
        self.rules.clear();
    }

    fn size(&self) -> usize {
        self.rules.values().map(BTreeMap::len).sum()
    }

    fn get_rule_iterator(
        &self,
        content_type: ContentSettingsType,
    ) -> Option<RuleIter<'_, ContentSettingsPattern, RuleMetaData>> {
        let index = self.rules.get(&content_type)?;
        let rules: Vec<Rule<ContentSettingsPattern, RuleMetaData>> = index
            .values()
            .map(|entry| Rule {
                primary_pattern: entry.primary.clone(),
                secondary_pattern: entry.secondary.clone(),
                value: entry.value.clone(),
                metadata: entry.metadata.clone(),
            })
            .collect();
        Some(Box::new(rules.into_iter()))
    }

    fn get_rule(
        &self,
        primary_url: &GURL,
        secondary_url: &GURL,
        content_type: ContentSettingsType,
    ) -> Option<Rule<ContentSettingsPattern, RuleMetaData>> {
        let index = self.rules.get(&content_type)?;
        index
            .values()
            .find(|entry| {
                entry.primary.matches(primary_url) && entry.secondary.matches(secondary_url)
            })
            .map(|entry| Rule {
                primary_pattern: entry.primary.clone(),
                secondary_pattern: entry.secondary.clone(),
                value: entry.value.clone(),
                metadata: entry.metadata.clone(),
            })
    }

    fn set_clock_for_testing(&mut self, _clock: Rc<dyn chromium_base::time::Clock>) {}
}
