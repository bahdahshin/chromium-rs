// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/common/host_indexed_content_settings.{h,cc}`.
//!
//! `HostIndexedContentSettings` keeps the rules of one provider, indexed by
//! the host of their primary and secondary patterns. The C++ `base::Clock` is
//! an `Rc<dyn Clock>` here, and the C++ `iterating_` counter is a `Cell` that
//! the iterator changes.
//!
//! The C++ `std::map<std::string, Rules, CompareDomains>` is a `BTreeMap` with
//! the [`DomainKey`] key, which orders by `CompareDomains`.

use std::cell::Cell;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::value::Value;
use chromium_mojom::components::content_settings::core::common::content_settings_enums::ProviderType;
use components_bookmarks_s1::content_settings_metadata::RuleMetaData;
use components_content_settings_s1::content_settings::ContentSettingPatternSource;
use components_content_settings_s1::content_settings_pattern::{
    CompareDomains, ContentSettingsPattern,
};
use url_parse_s1::Url;
use url_s2::gurl::GURL;

use crate::components::content_settings::core::common::content_settings_rules::{
    RuleRef, Rules, SortedPatternPair, ValueEntry,
};

/// `ContentSettingsForOneType`, from the content settings crate.
pub type ContentSettingsForOneType = Vec<ContentSettingPatternSource>;

/// A host name, as the key of a [`HostToContentSettings`] map. The order is
/// `CompareDomains`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DomainKey(pub String);

impl Ord for DomainKey {
    fn cmp(&self, other: &Self) -> Ordering {
        let compare = CompareDomains;
        if compare.call(&self.0, &other.0) {
            Ordering::Less
        } else if compare.call(&other.0, &self.0) {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    }
}

impl PartialOrd for DomainKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// `HostIndexedContentSettings::HostToContentSettings`.
pub type HostToContentSettings = BTreeMap<DomainKey, Rules>;

/// `HostIndexedContentSettings::HasPerUrlSettings`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HasPerUrlSettings;

/// `HostIndexedContentSettings::HasNoSettings`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HasNoSettings;

/// `HostIndexedContentSettings::UniformSettingResult`.
#[derive(Clone, Debug, PartialEq)]
pub enum UniformSettingResult {
    /// The indices have settings that depend on the URL.
    HasPerUrlSettings(HasPerUrlSettings),
    /// The indices have no settings.
    HasNoSettings(HasNoSettings),
    /// All the settings have this value.
    Value(Value),
}

/// The clock that the C++ `base::DefaultClock::GetInstance()` gives: the
/// system clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultClock;

impl Clock for DefaultClock {
    fn now(&self) -> Time {
        match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(since_epoch) => Time::UNIX_EPOCH + micros_delta(since_epoch.as_micros()),
            Err(before_epoch) => {
                Time::UNIX_EPOCH - micros_delta(before_epoch.duration().as_micros())
            }
        }
    }

    fn now_ticks(&self) -> TimeTicks {
        // The origin is a fixed point in the process, one second before the
        // first call, so that no tick is the null value.
        static ORIGIN: OnceLock<Instant> = OnceLock::new();
        let origin = *ORIGIN.get_or_init(Instant::now);
        let elapsed = Instant::now().saturating_duration_since(origin);
        TimeTicks::default() + TimeDelta::from_secs(1) + micros_delta(elapsed.as_micros())
    }
}

/// A microsecond count as a `TimeDelta`, saturated at the maximum.
fn micros_delta(micros: u128) -> TimeDelta {
    TimeDelta::from_micros(i64::try_from(micros).unwrap_or(i64::MAX))
}

/// `HostIndexedContentSettings`.
pub struct HostIndexedContentSettings {
    primary_host_indexed: HostToContentSettings,
    secondary_host_indexed: HostToContentSettings,
    wildcard_settings: Rules,
    source: ProviderType,
    off_the_record: Option<bool>,
    clock: Rc<dyn Clock>,
    return_expired_settings: bool,
    iterating: Cell<i32>,
}

/// `HostIndexedContentSettings::Iterator`. It counts as an iteration of the
/// index while it lives, so that the index cannot be changed.
pub struct Iter<'a> {
    index: &'a HostIndexedContentSettings,
    inner: Box<dyn Iterator<Item = RuleRef<'a>> + 'a>,
}

impl<'a> Iterator for Iter<'a> {
    type Item = RuleRef<'a>;

    fn next(&mut self) -> Option<RuleRef<'a>> {
        self.inner.next()
    }
}

impl Drop for Iter<'_> {
    fn drop(&mut self) {
        let count = self.index.iterating.get();
        debug_assert!(count > 0);
        self.index.iterating.set(count - 1);
    }
}

/// `FindContentSetting` of the C++ file: the first rule of `settings` that
/// matches both URLs and is not expired, unless expired rules are returned.
fn find_content_setting<'a>(
    primary_url: &GURL,
    secondary_url: &GURL,
    settings: &'a Rules,
    clock: &dyn Clock,
    return_expired_settings: bool,
) -> Option<RuleRef<'a>> {
    settings.iter().find(|(key, value)| {
        key.primary_pattern.matches(primary_url)
            && key.secondary_pattern.matches(secondary_url)
            && (return_expired_settings || !value.metadata.is_expired(clock))
    })
}

/// `FindInHostToContentSettings` of the C++ file.
fn find_in_host_to_content_settings<'a>(
    primary_url: &GURL,
    secondary_url: &GURL,
    indexed_content_setting: &'a HostToContentSettings,
    index_key: &GURL,
    clock: &dyn Clock,
    return_expired_settings: bool,
) -> Option<RuleRef<'a>> {
    let deps = Url::default();
    let host_bytes = index_key.host();
    if host_bytes.is_empty() || indexed_content_setting.is_empty() {
        return None;
    }
    // A host name that is not UTF-8 cannot be in the index.
    let mut host = std::str::from_utf8(host_bytes).ok()?;
    if host.ends_with('.') {
        host = &host[..host.len() - 1];
    }
    if index_key.host_is_ip_address(&deps) {
        if let Some(rules) = indexed_content_setting.get(&DomainKey(host.to_string())) {
            let found = find_content_setting(
                primary_url,
                secondary_url,
                rules,
                clock,
                return_expired_settings,
            );
            if found.is_some() {
                return found;
            }
        }
    } else {
        let mut subdomain = host;
        while !subdomain.is_empty() {
            if let Some(rules) = indexed_content_setting.get(&DomainKey(subdomain.to_string())) {
                let found = find_content_setting(
                    primary_url,
                    secondary_url,
                    rules,
                    clock,
                    return_expired_settings,
                );
                if found.is_some() {
                    return found;
                }
            }
            subdomain = match subdomain.find('.') {
                Some(found) => &subdomain[found + 1..],
                None => "",
            };
        }
    }
    None
}

/// `InsertValue` of the C++ file. Returns whether the rule changed.
fn insert_value(
    rules: &mut Rules,
    primary_pattern: &ContentSettingsPattern,
    secondary_pattern: &ContentSettingsPattern,
    value: Value,
    metadata: RuleMetaData,
) -> bool {
    let entry = rules
        .entry(SortedPatternPair::new(primary_pattern, secondary_pattern))
        .or_default();
    if entry.value == value && entry.metadata == metadata {
        return false;
    }
    entry.value = value;
    entry.metadata = metadata;
    true
}

/// `EraseValue` of the C++ file, for a single map of rules.
fn erase_value_from_rules(
    rules: &mut Rules,
    primary_pattern: &ContentSettingsPattern,
    secondary_pattern: &ContentSettingsPattern,
) -> bool {
    rules
        .remove(&SortedPatternPair::new(primary_pattern, secondary_pattern))
        .is_some()
}

/// `EraseValue` of the C++ file, for the index of a host. The host is removed
/// when it has no rules left.
fn erase_value_from_index(
    index: &mut HostToContentSettings,
    key: &str,
    primary_pattern: &ContentSettingsPattern,
    secondary_pattern: &ContentSettingsPattern,
) -> bool {
    let domain = DomainKey(key.to_string());
    let Some(rules) = index.get_mut(&domain) else {
        return false;
    };
    let result = erase_value_from_rules(rules, primary_pattern, secondary_pattern);
    if rules.is_empty() {
        index.remove(&domain);
    }
    result
}

impl HostIndexedContentSettings {
    /// `HostIndexedContentSettings(bool return_expired_settings)`, with the
    /// default clock.
    pub fn new(return_expired_settings: bool) -> HostIndexedContentSettings {
        Self::with_clock(Rc::new(DefaultClock), return_expired_settings)
    }

    /// `HostIndexedContentSettings(const base::Clock*, bool)`.
    pub fn with_clock(
        clock: Rc<dyn Clock>,
        return_expired_settings: bool,
    ) -> HostIndexedContentSettings {
        HostIndexedContentSettings {
            primary_host_indexed: BTreeMap::new(),
            secondary_host_indexed: BTreeMap::new(),
            wildcard_settings: Rules::new(),
            source: ProviderType::kNone,
            off_the_record: None,
            clock,
            return_expired_settings,
            iterating: Cell::new(0),
        }
    }

    /// `HostIndexedContentSettings(ProviderType, bool off_the_record, bool)`,
    /// with the default clock.
    pub fn with_source(
        source: ProviderType,
        off_the_record: bool,
        return_expired_settings: bool,
    ) -> HostIndexedContentSettings {
        Self::with_source_and_clock(
            Rc::new(DefaultClock),
            source,
            off_the_record,
            return_expired_settings,
        )
    }

    /// `HostIndexedContentSettings(ProviderType, bool off_the_record, bool)`
    /// with the clock that decides whether a rule has expired.
    pub fn with_source_and_clock(
        clock: Rc<dyn Clock>,
        source: ProviderType,
        off_the_record: bool,
        return_expired_settings: bool,
    ) -> HostIndexedContentSettings {
        HostIndexedContentSettings {
            source,
            off_the_record: Some(off_the_record),
            ..Self::with_clock(clock, return_expired_settings)
        }
    }

    /// `HostIndexedContentSettings::Create`. Makes one index for each run of
    /// settings with the same provider and incognito flag.
    pub fn create(
        settings: &ContentSettingsForOneType,
        return_expired_settings: bool,
    ) -> Vec<HostIndexedContentSettings> {
        Self::create_with_clock(settings, return_expired_settings, Rc::new(DefaultClock))
    }

    /// `HostIndexedContentSettings::Create` with the clock of the indices.
    pub fn create_with_clock(
        settings: &ContentSettingsForOneType,
        return_expired_settings: bool,
        clock: Rc<dyn Clock>,
    ) -> Vec<HostIndexedContentSettings> {
        let mut indices: Vec<HostIndexedContentSettings> = Vec::new();
        if settings.is_empty() {
            return indices;
        }
        for entry in settings {
            let needs_new = match indices.last() {
                None => true,
                Some(back) => {
                    entry.source != back.source || Some(entry.incognito) != back.off_the_record
                }
            };
            if needs_new {
                indices.push(HostIndexedContentSettings::with_source_and_clock(
                    clock.clone(),
                    entry.source,
                    entry.incognito,
                    return_expired_settings,
                ));
            }
            if let Some(back) = indices.last_mut() {
                back.set_value(
                    &entry.primary_pattern,
                    &entry.secondary_pattern,
                    entry.setting_value.clone(),
                    entry.metadata.clone(),
                );
            }
        }
        indices
    }

    /// `HostIndexedContentSettings::GetUniformSetting`. Returns the value of
    /// the settings if they are all the same wildcard value.
    pub fn get_uniform_setting(indices: &[HostIndexedContentSettings]) -> UniformSettingResult {
        for index in indices {
            if !index.primary_host_indexed.is_empty() || !index.secondary_host_indexed.is_empty() {
                return UniformSettingResult::HasPerUrlSettings(HasPerUrlSettings);
            }
            if index.wildcard_settings.is_empty() {
                continue;
            }
            if index.wildcard_settings.len() != 1 {
                return UniformSettingResult::HasPerUrlSettings(HasPerUrlSettings);
            }
            let Some((patterns, value_entry)) = index.wildcard_settings.iter().next() else {
                continue;
            };
            if !patterns.primary_pattern.is_wildcard() || !patterns.secondary_pattern.is_wildcard()
            {
                return UniformSettingResult::HasPerUrlSettings(HasPerUrlSettings);
            }
            if index.return_expired_settings
                || !value_entry.metadata.is_expired(index.clock.as_ref())
            {
                return UniformSettingResult::Value(value_entry.value.clone());
            }
        }
        UniformSettingResult::HasNoSettings(HasNoSettings)
    }

    /// `HostIndexedContentSettings::begin()` to `end()`: every rule, first the
    /// primary-host index, then the secondary-host index, then the wildcard
    /// rules.
    pub fn iter(&self) -> Iter<'_> {
        self.iterating.set(self.iterating.get() + 1);
        let primary = self
            .primary_host_indexed
            .values()
            .flat_map(|rules| rules.iter());
        let secondary = self
            .secondary_host_indexed
            .values()
            .flat_map(|rules| rules.iter());
        let wildcard = self.wildcard_settings.iter();
        Iter {
            index: self,
            inner: Box::new(primary.chain(secondary).chain(wildcard)),
        }
    }

    /// `HostIndexedContentSettings::size`.
    pub fn size(&self) -> usize {
        let primary: usize = self.primary_host_indexed.values().map(|r| r.len()).sum();
        let secondary: usize = self.secondary_host_indexed.values().map(|r| r.len()).sum();
        primary + secondary + self.wildcard_settings.len()
    }

    /// `HostIndexedContentSettings::empty`.
    pub fn is_empty(&self) -> bool {
        self.primary_host_indexed.is_empty()
            && self.secondary_host_indexed.is_empty()
            && self.wildcard_settings.is_empty()
    }

    /// `HostIndexedContentSettings::source`.
    pub fn source(&self) -> ProviderType {
        self.source
    }

    /// `HostIndexedContentSettings::off_the_record`.
    pub fn off_the_record(&self) -> Option<bool> {
        self.off_the_record
    }

    /// `HostIndexedContentSettings::Find`. Returns the first rule of the
    /// index that matches both URLs, looking first at the primary host, then
    /// at the secondary host, then at the wildcard rules.
    pub fn find(&self, primary_url: &GURL, secondary_url: &GURL) -> Option<RuleRef<'_>> {
        let clock = self.clock.as_ref();
        let found = find_in_host_to_content_settings(
            primary_url,
            secondary_url,
            &self.primary_host_indexed,
            primary_url,
            clock,
            self.return_expired_settings,
        );
        if found.is_some() {
            return found;
        }
        let found = find_in_host_to_content_settings(
            primary_url,
            secondary_url,
            &self.secondary_host_indexed,
            secondary_url,
            clock,
            self.return_expired_settings,
        );
        if found.is_some() {
            return found;
        }
        find_content_setting(
            primary_url,
            secondary_url,
            &self.wildcard_settings,
            clock,
            self.return_expired_settings,
        )
    }

    /// `HostIndexedContentSettings::SetValue`. Returns whether the rule
    /// changed.
    pub fn set_value(
        &mut self,
        primary_pattern: &ContentSettingsPattern,
        secondary_pattern: &ContentSettingsPattern,
        value: Value,
        metadata: RuleMetaData,
    ) -> bool {
        debug_assert_eq!(self.iterating.get(), 0);
        let primary_host = primary_pattern.get_host().to_string();
        if !primary_host.is_empty() {
            let rules = self
                .primary_host_indexed
                .entry(DomainKey(primary_host))
                .or_default();
            return insert_value(rules, primary_pattern, secondary_pattern, value, metadata);
        }
        let secondary_host = secondary_pattern.get_host().to_string();
        if !secondary_host.is_empty() {
            let rules = self
                .secondary_host_indexed
                .entry(DomainKey(secondary_host))
                .or_default();
            return insert_value(rules, primary_pattern, secondary_pattern, value, metadata);
        }
        insert_value(
            &mut self.wildcard_settings,
            primary_pattern,
            secondary_pattern,
            value,
            metadata,
        )
    }

    /// `HostIndexedContentSettings::DeleteValue`. Returns whether a rule was
    /// removed.
    pub fn delete_value(
        &mut self,
        primary_pattern: &ContentSettingsPattern,
        secondary_pattern: &ContentSettingsPattern,
    ) -> bool {
        debug_assert_eq!(self.iterating.get(), 0);
        let primary_host = primary_pattern.get_host().to_string();
        if !primary_host.is_empty() {
            return erase_value_from_index(
                &mut self.primary_host_indexed,
                &primary_host,
                primary_pattern,
                secondary_pattern,
            );
        }
        let secondary_host = secondary_pattern.get_host().to_string();
        if !secondary_host.is_empty() {
            return erase_value_from_index(
                &mut self.secondary_host_indexed,
                &secondary_host,
                primary_pattern,
                secondary_pattern,
            );
        }
        erase_value_from_rules(
            &mut self.wildcard_settings,
            primary_pattern,
            secondary_pattern,
        )
    }

    /// `HostIndexedContentSettings::Clear`.
    pub fn clear(&mut self) {
        debug_assert_eq!(self.iterating.get(), 0);
        self.primary_host_indexed.clear();
        self.secondary_host_indexed.clear();
        self.wildcard_settings.clear();
    }

    /// `HostIndexedContentSettings::SetClockForTesting`.
    pub fn set_clock_for_testing(&mut self, clock: Rc<dyn Clock>) {
        self.clock = clock;
    }
}

/// `ValueEntry` is used by the rules of this index. Re-exported so that the
/// callers of the index can name it.
pub type IndexedValueEntry = ValueEntry;
