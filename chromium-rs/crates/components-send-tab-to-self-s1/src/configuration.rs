// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feature_engagement/public/configuration.h` and `.cc`.
//!
//! The C++ `Configuration` class is an interface with pure virtual methods, so
//! it becomes the trait [`Configuration`]. Its ChromeOS-only pure virtual
//! methods are in the trait [`ChromeOsConfiguration`], which extends it.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt;

use chromium_base::feature::Feature;

/// `kMaxStoragePeriod`: max number of days for storing client side event data,
/// about 10 years.
pub const MAX_STORAGE_PERIOD: u32 = 365 * 10;

/// `kMaxWindowPeriod`: max number of days for the window of client side event
/// data, about 10 years.
pub const MAX_WINDOW_PERIOD: u32 = MAX_STORAGE_PERIOD;

/// `ComparatorType`: the relationship between two numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ComparatorType {
    /// Will always yield true.
    #[default]
    Any = 0,
    LessThan = 1,
    GreaterThan = 2,
    LessThanOrEqual = 3,
    GreaterThanOrEqual = 4,
    Equal = 5,
    NotEqual = 6,
    /// Will always yield true. Must be used if the comparator is the same as
    /// `Any` and the window is not 0. This should be exceptional, if needed to
    /// know the number of events that occurred in the window.
    AnyRelaxed = 7,
}

/// `StorageType`: which type of storage the feature engagement events should
/// be stored in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StorageType {
    /// Profile storage is used to store feature engagement events per profile.
    #[default]
    Profile = 0,
    /// Device storage is used to store feature engagement events on the device.
    /// Only takes effect when on-device storage is enabled (currently iOS-only
    /// via `IsOnDeviceStorageEnabled()`); otherwise profile storage is used.
    Device = 1,
}

impl fmt::Display for StorageType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            StorageType::Profile => "PROFILE",
            StorageType::Device => "DEVICE",
        })
    }
}

/// `Comparator`: compares a `uint32_t` with another `uint32_t` and verifies
/// their relationship.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Comparator {
    pub type_: ComparatorType,
    pub value: u32,
}

impl Comparator {
    pub const fn new(type_: ComparatorType, value: u32) -> Self {
        Self { type_, value }
    }

    /// Returns true if `v` meets the criteria of the current `type_` and
    /// `value`.
    pub fn meets_criteria(&self, v: u32) -> bool {
        match self.type_ {
            ComparatorType::Any | ComparatorType::AnyRelaxed => true,
            ComparatorType::LessThan => v < self.value,
            ComparatorType::GreaterThan => v > self.value,
            ComparatorType::LessThanOrEqual => v <= self.value,
            ComparatorType::GreaterThanOrEqual => v >= self.value,
            ComparatorType::Equal => v == self.value,
            ComparatorType::NotEqual => v != self.value,
        }
    }
}

impl fmt::Display for Comparator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.type_ {
            ComparatorType::Any | ComparatorType::AnyRelaxed => f.write_str("ANY"),
            ComparatorType::LessThan => write!(f, "<{}", self.value),
            ComparatorType::GreaterThan => write!(f, ">{}", self.value),
            ComparatorType::LessThanOrEqual => write!(f, "<={}", self.value),
            ComparatorType::GreaterThanOrEqual => write!(f, ">={}", self.value),
            ComparatorType::Equal => write!(f, "=={}", self.value),
            ComparatorType::NotEqual => write!(f, "!={}", self.value),
        }
    }
}

/// `kAlwaysTrue`.
pub const ALWAYS_TRUE: Comparator = Comparator::new(ComparatorType::Any, 0);
/// `kAlwaysTrueRelaxed`.
pub const ALWAYS_TRUE_RELAXED: Comparator = Comparator::new(ComparatorType::AnyRelaxed, 0);
/// `kAlwaysAvailable`.
pub const ALWAYS_AVAILABLE: Comparator = Comparator::new(ComparatorType::Any, 0);
/// `kNoRestrictions`.
pub const NO_RESTRICTIONS: Comparator = Comparator::new(ComparatorType::Any, 0);

/// `EventConfig`: how many times a particular event should or should not have
/// triggered, for which window to search in and for how long to store it.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct EventConfig {
    /// The identifier of the event.
    pub name: String,
    /// The number of events it is required to find within the search window.
    pub comparator: Comparator,
    /// Search for this event within this window.
    pub window: u32,
    /// Store client side data related to events for this minimum this long,
    /// see [`MAX_STORAGE_PERIOD`] for the max supported value.
    pub storage: u32,
    /// Optional override for whether to read this event from on-device or
    /// profile storage. When `None`, falls back to
    /// `FeatureConfig::storage_type`. Note that `StorageType::Device` is only
    /// supported on some platforms, currently only iOS.
    pub storage_type: Option<StorageType>,
}

impl EventConfig {
    /// The four-argument `EventConfig` constructor. `storage_type` stays unset.
    pub fn new(name: &str, comparator: Comparator, window: u32, storage: u32) -> Self {
        Self {
            name: name.to_owned(),
            comparator,
            window,
            storage,
            storage_type: None,
        }
    }

    /// The five-argument `EventConfig` constructor. `storage_type` is set.
    pub fn with_storage_type(
        name: &str,
        comparator: Comparator,
        window: u32,
        storage: u32,
        storage_type: StorageType,
    ) -> Self {
        Self {
            name: name.to_owned(),
            comparator,
            window,
            storage,
            storage_type: Some(storage_type),
        }
    }
}

impl fmt::Display for EventConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{ name: {}, comparator: {}, window: {}, storage: {}",
            self.name, self.comparator, self.window, self.storage
        )?;
        if let Some(storage_type) = self.storage_type {
            write!(f, ", storage_type: {storage_type}")?;
        }
        f.write_str(" }")
    }
}

/// `SessionRateImpact::Type`: which features the `session_rate` affects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SessionRateImpactType {
    /// Affects all other features.
    #[default]
    All = 0,
    /// Affects no other features.
    None = 1,
    /// Affects only features in `affected_features`.
    Explicit = 2,
}

/// `SessionRateImpact`: which features the `session_rate` of a given
/// `FeatureConfig` should affect. It can affect either `ALL` (default), `NONE`,
/// or an `EXPLICIT` list of the features, given as their `base::Feature` names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionRateImpact {
    /// Describes which features are impacted.
    pub type_: SessionRateImpactType,
    /// In the case of the type `Explicit`, this is the list of affected
    /// `base::Feature` names.
    pub affected_features: Option<Vec<String>>,
}

impl fmt::Display for SessionRateImpact {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self.type_ {
            SessionRateImpactType::All => "ALL",
            SessionRateImpactType::None => "NONE",
            SessionRateImpactType::Explicit => "EXPLICIT",
        };
        write_affected(f, name, self.affected_features.as_deref())
    }
}

/// `BlockedBy::Type`: which features the `blocked_by` of a given
/// `FeatureConfig` should affect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlockedByType {
    /// Affects all other features.
    #[default]
    All = 0,
    /// Affects no other features.
    None = 1,
    /// Affects only features in `affected_features`.
    Explicit = 2,
}

/// `BlockedBy`: which features the `blocked_by` of a given `FeatureConfig`
/// should affect.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlockedBy {
    /// Describes which features are impacted.
    pub type_: BlockedByType,
    /// In the case of the type `Explicit`, this is the list of affected
    /// `base::Feature` names.
    pub affected_features: Option<Vec<String>>,
}

impl fmt::Display for BlockedBy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self.type_ {
            BlockedByType::All => "ALL",
            BlockedByType::None => "NONE",
            BlockedByType::Explicit => "EXPLICIT",
        };
        write_affected(f, name, self.affected_features.as_deref())
    }
}

/// `Blocking::Type`: which features the `blocking` of a given `FeatureConfig`
/// should affect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlockingType {
    /// Affects all other features.
    #[default]
    All = 0,
    /// Affects no other features.
    None = 1,
}

/// `Blocking`: which features the `blocking` of a given `FeatureConfig` should
/// affect. It can affect either `ALL` (default) or `NONE`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Blocking {
    /// Describes which features are impacted.
    pub type_: BlockingType,
}

impl fmt::Display for Blocking {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self.type_ {
            BlockingType::All => "ALL",
            BlockingType::None => "NONE",
        };
        write!(f, "{{ type: {name} }}")
    }
}

/// `SnoozeParams`: the parameters for snoozable options of in-product help.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SnoozeParams {
    /// The maximum number of times an in-product-help can be snoozed.
    pub max_limit: u32,
    /// The minimum time interval between snoozes.
    pub snooze_interval: u32,
}

impl fmt::Display for SnoozeParams {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{ max_limit: {}, snooze_interval: {}, }}",
            self.max_limit, self.snooze_interval
        )
    }
}

/// `FeatureConfig`: all the configuration for a given feature.
#[derive(Clone, Debug, Default)]
pub struct FeatureConfig {
    /// Whether the configuration has been successfully parsed.
    pub valid: bool,
    /// The configuration for a particular event that will be searched for when
    /// counting how many times a particular feature has been used.
    pub used: EventConfig,
    /// The configuration for a particular event that will be searched for when
    /// counting how many times in-product help has been triggered for a
    /// particular feature.
    pub trigger: EventConfig,
    /// A set of all event configurations.
    pub event_configs: BTreeSet<EventConfig>,
    /// Number of in-product help triggered within this session must fit this
    /// comparison.
    pub session_rate: Comparator,
    /// Which features the showing this in-product help impacts.
    pub session_rate_impact: SessionRateImpact,
    /// Which features the current in-product help is blocked by.
    pub blocked_by: BlockedBy,
    /// Which features the current in-product help is blocking.
    pub blocking: Blocking,
    /// Number of days the in-product help has been available must fit this
    /// comparison.
    pub availability: Comparator,
    /// Whether this configuration will only be used for tracking and
    /// comparisons between experiment groups. Setting this to true will ensure
    /// that `Tracker::ShouldTriggerHelpUI(...)` always returns false, but if
    /// all other conditions are met, it will still be recorded as having been
    /// shown in the internal database and through UMA.
    pub tracking_only: bool,
    /// Snoozing parameter to decide if in-product help should be shown.
    pub snooze_params: SnoozeParams,
    /// Groups this feature is part of.
    pub groups: Vec<String>,
    /// Whether to use on-device storage or profile storage.
    pub storage_type: StorageType,
}

/// `operator==` of `FeatureConfig`. It compares only `valid`, `used`,
/// `trigger`, `event_configs`, `session_rate`, `availability` and
/// `storage_type`, not the other fields.
impl PartialEq for FeatureConfig {
    fn eq(&self, other: &Self) -> bool {
        self.valid == other.valid
            && self.used == other.used
            && self.trigger == other.trigger
            && self.event_configs == other.event_configs
            && self.session_rate == other.session_rate
            && self.availability == other.availability
            && self.storage_type == other.storage_type
    }
}

impl fmt::Display for FeatureConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{ valid: {}, used: {}, trigger: {}, event_configs: [",
            bool_text(self.valid),
            self.used,
            self.trigger
        )?;
        write_event_configs(f, &self.event_configs)?;
        write!(
            f,
            "], session_rate: {}, availability: {}, storage_type: {} }}",
            self.session_rate, self.availability, self.storage_type
        )
    }
}

/// `GroupConfig`: all the configuration for a given group.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GroupConfig {
    /// Whether the group configuration has been successfully parsed.
    pub valid: bool,
    /// For each feature in this group, the number of in-product help triggered
    /// within this session must fit this comparison (in addition to any
    /// `session_rate` from that feature itself).
    pub session_rate: Comparator,
    /// The configuration for a particular event that will be searched for when
    /// counting how many times in-product help has been triggered for features
    /// in this particular group.
    pub trigger: EventConfig,
    /// A set of all event configurations for this group.
    pub event_configs: BTreeSet<EventConfig>,
}

impl fmt::Display for GroupConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{ valid: {}, trigger: {}, event_configs: [",
            bool_text(self.valid),
            self.trigger
        )?;
        write_event_configs(f, &self.event_configs)?;
        write!(f, "], session_rate: {} }}", self.session_rate)
    }
}

/// `Configuration::ConfigMap`.
pub type ConfigMap = BTreeMap<String, FeatureConfig>;
/// `Configuration::GroupConfigMap`.
pub type GroupConfigMap = BTreeMap<String, GroupConfig>;
/// `Configuration::EventPrefixSet`.
pub type EventPrefixSet = HashSet<String>;

/// `ConfigurationProvider`, from `configuration_provider.h`, which is not
/// ported. `Configuration` only passes a pointer to it, so the trait has no
/// methods here.
pub trait ConfigurationProvider {}

/// `Configuration`: the current set of runtime configurations. It is up to
/// each implementation to provide a way to register features and their
/// configurations.
pub trait Configuration {
    /// Returns whether there is a feature config for `feature` present.
    fn has_feature_config(&self, feature: &Feature) -> bool;

    /// Returns the `FeatureConfig` for the given `feature`. The `feature` must
    /// be registered with the `Configuration` instance.
    fn get_feature_config(&self, feature: &Feature) -> &FeatureConfig;

    /// Returns the `FeatureConfig` for the given `feature_name`. The
    /// `feature_name` must be registered with the `Configuration` instance.
    fn get_feature_config_by_name(&self, feature_name: &str) -> &FeatureConfig;

    /// Returns the immutable `ConfigMap` that contains all registered features.
    fn get_registered_feature_configs(&self) -> &ConfigMap;

    /// Returns the list of the names of all registered features.
    fn get_registered_features(&self) -> Vec<String>;

    /// Returns the `GroupConfig` for the given `group`. The `group` must be
    /// registered with the `Configuration` instance.
    fn get_group_config(&self, group: &Feature) -> &GroupConfig;

    /// Returns the `GroupConfig` for the given `group_name`. The `group_name`
    /// must be registered with the `Configuration` instance.
    fn get_group_config_by_name(&self, group_name: &str) -> &GroupConfig;

    /// Returns the immutable `GroupConfigMap` that contains all registered
    /// groups.
    fn get_registered_group_configs(&self) -> &GroupConfigMap;

    /// Returns the list of the names of all registered groups.
    fn get_registered_groups(&self) -> Vec<String>;
}

/// The methods of `Configuration` that exist only on ChromeOS
/// (`BUILDFLAG(IS_CHROMEOS)`). They are a separate trait so that a Linux build
/// implements [`Configuration`] alone.
pub trait ChromeOsConfiguration: Configuration {
    /// Updates the config of a specific feature. The new config will replace
    /// the existing config.
    fn update_config(&mut self, feature: &Feature, provider: &dyn ConfigurationProvider);

    /// Returns the allowed set of prefixes for the events which can be stored
    /// and kept, regardless of whether or not they are used in a config.
    fn get_registered_allowed_event_prefixes(&self) -> &EventPrefixSet;
}

fn bool_text(value: bool) -> &'static str {
    // C++ streams a `bool` as 1 or 0 unless `std::boolalpha` is set.
    if value {
        "1"
    } else {
        "0"
    }
}

/// Writes `{ type: NAME, affected_features: [a, b] }`, or `NO VALUE` in place
/// of the list when it is unset.
fn write_affected(
    f: &mut fmt::Formatter<'_>,
    type_name: &str,
    affected_features: Option<&[String]>,
) -> fmt::Result {
    write!(f, "{{ type: {type_name}, affected_features: ")?;
    match affected_features {
        None => f.write_str("NO VALUE }"),
        Some(features) => {
            f.write_str("[")?;
            for (index, feature) in features.iter().enumerate() {
                if index > 0 {
                    f.write_str(", ")?;
                }
                f.write_str(feature)?;
            }
            f.write_str("] }")
        }
    }
}

/// Writes the event configs separated by `, `.
fn write_event_configs(
    f: &mut fmt::Formatter<'_>,
    event_configs: &BTreeSet<EventConfig>,
) -> fmt::Result {
    for (index, event_config) in event_configs.iter().enumerate() {
        if index > 0 {
            f.write_str(", ")?;
        }
        write!(f, "{event_config}")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meets(type_: ComparatorType, value: u32, v: u32) -> bool {
        Comparator::new(type_, value).meets_criteria(v)
    }

    #[test]
    fn comparator_any() {
        assert!(meets(ComparatorType::Any, 0, 0));
        assert!(meets(ComparatorType::Any, 1, 0));
        assert!(meets(ComparatorType::Any, 1, 1));
        assert!(meets(ComparatorType::Any, 1, 2));
        assert!(meets(ComparatorType::Any, 10, 9));
        assert!(meets(ComparatorType::Any, 10, 10));
        assert!(meets(ComparatorType::Any, 10, 11));
    }

    #[test]
    fn comparator_any_relaxed() {
        assert!(meets(ComparatorType::AnyRelaxed, 0, 0));
        assert!(meets(ComparatorType::AnyRelaxed, 1, 0));
        assert!(meets(ComparatorType::AnyRelaxed, 1, 1));
        assert!(meets(ComparatorType::AnyRelaxed, 1, 2));
        assert!(meets(ComparatorType::AnyRelaxed, 10, 9));
        assert!(meets(ComparatorType::AnyRelaxed, 10, 10));
        assert!(meets(ComparatorType::AnyRelaxed, 10, 11));
    }

    #[test]
    fn comparator_less_than() {
        assert!(!meets(ComparatorType::LessThan, 0, 0));
        assert!(meets(ComparatorType::LessThan, 1, 0));
        assert!(!meets(ComparatorType::LessThan, 1, 1));
        assert!(!meets(ComparatorType::LessThan, 1, 2));
        assert!(meets(ComparatorType::LessThan, 10, 9));
        assert!(!meets(ComparatorType::LessThan, 10, 10));
        assert!(!meets(ComparatorType::LessThan, 10, 11));
    }

    #[test]
    fn comparator_greater_than() {
        assert!(!meets(ComparatorType::GreaterThan, 0, 0));
        assert!(!meets(ComparatorType::GreaterThan, 1, 0));
        assert!(!meets(ComparatorType::GreaterThan, 1, 1));
        assert!(meets(ComparatorType::GreaterThan, 1, 2));
        assert!(!meets(ComparatorType::GreaterThan, 10, 9));
        assert!(!meets(ComparatorType::GreaterThan, 10, 10));
        assert!(meets(ComparatorType::GreaterThan, 10, 11));
    }

    #[test]
    fn comparator_less_than_or_equal() {
        assert!(meets(ComparatorType::LessThanOrEqual, 0, 0));
        assert!(meets(ComparatorType::LessThanOrEqual, 1, 0));
        assert!(meets(ComparatorType::LessThanOrEqual, 1, 1));
        assert!(!meets(ComparatorType::LessThanOrEqual, 1, 2));
        assert!(meets(ComparatorType::LessThanOrEqual, 10, 9));
        assert!(meets(ComparatorType::LessThanOrEqual, 10, 10));
        assert!(!meets(ComparatorType::LessThanOrEqual, 10, 11));
    }

    #[test]
    fn comparator_greater_than_or_equal() {
        assert!(meets(ComparatorType::GreaterThanOrEqual, 0, 0));
        assert!(!meets(ComparatorType::GreaterThanOrEqual, 1, 0));
        assert!(meets(ComparatorType::GreaterThanOrEqual, 1, 1));
        assert!(meets(ComparatorType::GreaterThanOrEqual, 1, 2));
        assert!(!meets(ComparatorType::GreaterThanOrEqual, 10, 9));
        assert!(meets(ComparatorType::GreaterThanOrEqual, 10, 10));
        assert!(meets(ComparatorType::GreaterThanOrEqual, 10, 11));
    }

    #[test]
    fn comparator_equal() {
        assert!(meets(ComparatorType::Equal, 0, 0));
        assert!(!meets(ComparatorType::Equal, 1, 0));
        assert!(meets(ComparatorType::Equal, 1, 1));
        assert!(!meets(ComparatorType::Equal, 1, 2));
        assert!(!meets(ComparatorType::Equal, 10, 9));
        assert!(meets(ComparatorType::Equal, 10, 10));
        assert!(!meets(ComparatorType::Equal, 10, 11));
    }

    #[test]
    fn comparator_not_equal() {
        assert!(!meets(ComparatorType::NotEqual, 0, 0));
        assert!(meets(ComparatorType::NotEqual, 1, 0));
        assert!(!meets(ComparatorType::NotEqual, 1, 1));
        assert!(meets(ComparatorType::NotEqual, 1, 2));
        assert!(meets(ComparatorType::NotEqual, 10, 9));
        assert!(!meets(ComparatorType::NotEqual, 10, 10));
        assert!(meets(ComparatorType::NotEqual, 10, 11));
    }

    #[test]
    fn event_config_storage_type_unset_by_default() {
        let default_config = EventConfig::default();
        assert_eq!(default_config.storage_type, None);

        let four_arg_config =
            EventConfig::new("event", Comparator::new(ComparatorType::Equal, 0), 7, 30);
        assert_eq!(four_arg_config.storage_type, None);
    }

    #[test]
    fn event_config_five_arg_constructor_sets_storage_type() {
        let profile_config = EventConfig::with_storage_type(
            "event",
            Comparator::new(ComparatorType::LessThan, 3),
            7,
            30,
            StorageType::Profile,
        );
        assert_eq!(profile_config.name, "event");
        assert_eq!(
            profile_config.comparator,
            Comparator::new(ComparatorType::LessThan, 3)
        );
        assert_eq!(profile_config.window, 7);
        assert_eq!(profile_config.storage, 30);
        assert_eq!(profile_config.storage_type, Some(StorageType::Profile));

        let device_config = EventConfig::with_storage_type(
            "event",
            Comparator::new(ComparatorType::LessThan, 3),
            7,
            30,
            StorageType::Device,
        );
        assert_eq!(device_config.storage_type, Some(StorageType::Device));
    }

    #[test]
    fn event_config_equality_and_set_ordering_distinguish_storage_type() {
        let equal_zero = Comparator::new(ComparatorType::Equal, 0);
        let unset_config = EventConfig::new("shared_event", equal_zero, 7, 30);
        let profile_config =
            EventConfig::with_storage_type("shared_event", equal_zero, 7, 30, StorageType::Profile);
        let device_config =
            EventConfig::with_storage_type("shared_event", equal_zero, 7, 30, StorageType::Device);

        assert_ne!(unset_config, profile_config);
        assert_ne!(unset_config, device_config);
        assert_ne!(profile_config, device_config);

        let mut configs = BTreeSet::new();
        configs.insert(unset_config.clone());
        configs.insert(profile_config.clone());
        configs.insert(device_config.clone());
        assert_eq!(configs.len(), 3);

        // Inserting an identical rule does not add a duplicate.
        configs.insert(EventConfig::with_storage_type(
            "shared_event",
            equal_zero,
            7,
            30,
            StorageType::Device,
        ));
        assert_eq!(configs.len(), 3);
    }

    #[test]
    fn event_config_stream_operator_prints_storage_type() {
        let equal_zero = Comparator::new(ComparatorType::Equal, 0);

        let unset_stream = EventConfig::new("event", equal_zero, 7, 30).to_string();
        assert!(!unset_stream.contains("storage_type"));

        let profile_stream =
            EventConfig::with_storage_type("event", equal_zero, 7, 30, StorageType::Profile)
                .to_string();
        assert!(profile_stream.contains("storage_type: PROFILE"));

        let device_stream =
            EventConfig::with_storage_type("event", equal_zero, 7, 30, StorageType::Device)
                .to_string();
        assert!(device_stream.contains("storage_type: DEVICE"));

        let mut feature_config = FeatureConfig::default();
        assert_eq!(feature_config.storage_type, StorageType::Profile);
        let feature_profile_stream = feature_config.to_string();
        assert!(feature_profile_stream.contains("storage_type: PROFILE"));

        feature_config.storage_type = StorageType::Device;
        let feature_device_stream = feature_config.to_string();
        assert!(feature_device_stream.contains("storage_type: DEVICE"));
    }

    #[test]
    fn feature_config_equality_distinguishes_storage_type() {
        let profile_config = FeatureConfig {
            storage_type: StorageType::Profile,
            ..Default::default()
        };

        let mut device_config = FeatureConfig {
            storage_type: StorageType::Device,
            ..Default::default()
        };

        assert_ne!(profile_config, device_config);

        device_config.storage_type = StorageType::Profile;
        assert_eq!(profile_config, device_config);
    }
}
