// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/services/app_service/public/cpp/intent_filter.{h,cc}`.
//!
//! The C++ types own their parts through `unique_ptr`, and copy with an
//! explicit `Clone()`. Here the parts are `Box`, and the copies are the
//! `clone_*` methods, which return boxes as the C++ does.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use url_4::url_constants::{HTTPS_SCHEME, HTTP_SCHEME};

/// `apps::IntentFilterMatchLevel`. The values are the ones of the C++ enum, as
/// they are summed up in `IntentFilter::get_filter_match_level`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntentFilterMatchLevel {
    None = 0,
    Scheme = 1,
    Authority = 2,
    Path = 4,
    MimeType = 8,
}

/// `apps::ConditionType`: which intent field a condition matches. Values are
/// persisted by preferred_apps_converter, so do not change or remove them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ConditionType {
    /// Matches the URL scheme (e.g. https, tel).
    Scheme = 0,
    /// Matches the URL host and optional port (e.g. www.google.com:443).
    /// A value without a port matches any port.
    Authority = 1,
    /// Matches the URL path (e.g. /abc/*). Not the query or the hash.
    Path = 2,
    /// Matches the action type (e.g. view, send).
    Action = 3,
    /// Matches the top-level mime type (e.g. text/plain).
    MimeType = 4,
    /// Matches files. All files of the intent must match a value of this
    /// condition. Only the MimeType, FileExtension, IsDirectory and Glob match
    /// types may be used.
    File = 5,
}

app_enum_to_string!(
    ConditionType,
    Scheme,
    Authority,
    Path,
    Action,
    MimeType,
    File
);

/// `apps::PatternMatchType`: how a condition value is matched. Values are
/// persisted by preferred_apps_converter, so keep them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PatternMatchType {
    // The C++ `kNone` is deprecated: `Literal` has the same function.
    /// The value must match the intent value exactly.
    Literal = 1,
    /// The value matches if it is a prefix of the intent value.
    Prefix = 2,
    /// A simple glob. `*` matches 0 or more of the previous character, `.*`
    /// matches any text, and `\` escapes. Matching is non-greedy.
    Glob = 3,
    /// A MIME type with optional wildcards (e.g. "image/*", "*/*").
    MimeType = 4,
    /// A file extension (e.g. "png") or "*". Double extensions match too: a
    /// file "file.tar.gz" matches "gz" and "tar.gz". Case-insensitive.
    FileExtension = 5,
    /// Matches directories.
    IsDirectory = 6,
    /// The value matches if it is a suffix of the intent value.
    Suffix = 7,
}

/// `apps::ConditionValue`: one value that a condition accepts.
#[derive(Clone, Debug, PartialEq)]
pub struct ConditionValue {
    pub value: String,
    pub match_type: PatternMatchType,
}

/// `apps::ConditionValuePtr`.
pub type ConditionValuePtr = Box<ConditionValue>;
/// `apps::ConditionValues`.
pub type ConditionValues = Vec<ConditionValuePtr>;

impl ConditionValue {
    /// `ConditionValue::ConditionValue(value, match_type)`.
    pub fn new(value: &str, match_type: PatternMatchType) -> Self {
        ConditionValue {
            value: value.to_owned(),
            match_type,
        }
    }

    /// `ConditionValue::ToString`: a "*" is shown before a suffix and after a
    /// prefix.
    pub fn to_string_debug(&self) -> String {
        let mut out = String::new();
        if self.match_type == PatternMatchType::Suffix {
            out.push('*');
        }
        out.push_str(&self.value);
        if self.match_type == PatternMatchType::Prefix {
            out.push('*');
        }
        out
    }
}

/// `apps::Condition`: a condition that an intent must match. It matches if the
/// intent field of `condition_type` matches any of `condition_values`.
#[derive(Debug, PartialEq)]
pub struct Condition {
    pub condition_type: ConditionType,
    pub condition_values: ConditionValues,
}

/// `apps::ConditionPtr`.
pub type ConditionPtr = Box<Condition>;
/// `apps::Conditions`.
pub type Conditions = Vec<ConditionPtr>;

impl Condition {
    /// `Condition::Condition(condition_type, condition_values)`.
    pub fn new(condition_type: ConditionType, condition_values: ConditionValues) -> Self {
        Condition {
            condition_type,
            condition_values,
        }
    }

    /// `Condition::Clone`: a deep copy.
    pub fn clone_condition(&self) -> ConditionPtr {
        let values: ConditionValues = self
            .condition_values
            .iter()
            .map(|condition_value| Box::new(condition_value.as_ref().clone()))
            .collect();
        Box::new(Condition::new(self.condition_type, values))
    }

    /// `Condition::ToString`.
    pub fn to_string_debug(&self) -> String {
        let mut out = format!(" - {}:", self.condition_type.enum_to_string());
        for condition_value in &self.condition_values {
            out.push(' ');
            out.push_str(&condition_value.to_string_debug());
        }
        out
    }
}

/// `apps::IntentFilter`: matches the set of intents that an app handles. An
/// intent matches the filter if it matches all of `conditions`.
#[derive(Debug, Default, PartialEq)]
pub struct IntentFilter {
    /// The conditions that intents must match.
    pub conditions: Conditions,
    /// Publisher-specific identifier of the activity that registered the
    /// filter.
    pub activity_name: Option<String>,
    /// The label shown to the user for the activity.
    pub activity_label: Option<String>,
}

/// `apps::IntentFilterPtr`.
pub type IntentFilterPtr = Box<IntentFilter>;
/// `apps::IntentFilters`.
pub type IntentFilters = Vec<IntentFilterPtr>;

impl IntentFilter {
    /// `IntentFilter::Clone`: a deep copy.
    pub fn clone_intent_filter(&self) -> IntentFilterPtr {
        Box::new(IntentFilter {
            conditions: self
                .conditions
                .iter()
                .map(|condition| condition.clone_condition())
                .collect(),
            activity_name: self.activity_name.clone(),
            activity_label: self.activity_label.clone(),
        })
    }

    /// `IntentFilter::AddSingleValueCondition`: adds a condition with one
    /// value.
    pub fn add_single_value_condition(
        &mut self,
        condition_type: ConditionType,
        value: &str,
        pattern_match_type: PatternMatchType,
    ) {
        let condition_values: ConditionValues =
            vec![Box::new(ConditionValue::new(value, pattern_match_type))];
        self.conditions
            .push(Box::new(Condition::new(condition_type, condition_values)));
    }

    /// `IntentFilter::GetFilterMatchLevel`: the sum of the levels of the
    /// conditions. A higher value is a better match. Actions have no level.
    pub fn get_filter_match_level(&self) -> i32 {
        let mut match_level = IntentFilterMatchLevel::None as i32;
        for condition in &self.conditions {
            match condition.condition_type {
                ConditionType::Action => {}
                ConditionType::Scheme => match_level += IntentFilterMatchLevel::Scheme as i32,
                ConditionType::Authority => {
                    match_level += IntentFilterMatchLevel::Authority as i32;
                }
                ConditionType::Path => match_level += IntentFilterMatchLevel::Path as i32,
                ConditionType::MimeType | ConditionType::File => {
                    match_level += IntentFilterMatchLevel::MimeType as i32;
                }
            }
        }
        match_level
    }

    /// `IntentFilter::GetMimeTypesAndExtensions`: adds the MIME types and file
    /// extensions of the file conditions to the sets.
    pub fn get_mime_types_and_extensions(
        &self,
        mime_types: &mut BTreeSet<String>,
        file_extensions: &mut BTreeSet<String>,
    ) {
        for condition in &self.conditions {
            if condition.condition_type != ConditionType::File {
                continue;
            }
            for condition_value in &condition.condition_values {
                if condition_value.match_type == PatternMatchType::FileExtension {
                    file_extensions.insert(condition_value.value.clone());
                }
                if condition_value.match_type == PatternMatchType::MimeType {
                    mime_types.insert(condition_value.value.clone());
                }
            }
        }
    }

    /// `IntentFilter::IsBrowserFilter`: whether the filter handles all http or
    /// https links.
    pub fn is_browser_filter(&self) -> bool {
        if self.get_filter_match_level() != IntentFilterMatchLevel::Scheme as i32 {
            return false;
        }
        for condition in &self.conditions {
            if condition.condition_type != ConditionType::Scheme {
                continue;
            }
            for condition_value in &condition.condition_values {
                if condition_value.value == HTTP_SCHEME || condition_value.value == HTTPS_SCHEME {
                    return true;
                }
            }
        }
        false
    }

    /// `IntentFilter::IsFileExtensionsFilter`: whether the filter has only
    /// file extension matches. Action conditions are allowed.
    pub fn is_file_extensions_filter(&self) -> bool {
        for condition in &self.conditions {
            // Action conditions are paired with file conditions.
            if condition.condition_type == ConditionType::Action {
                continue;
            }
            if condition.condition_type != ConditionType::File {
                return false;
            }
            for condition_value in &condition.condition_values {
                if condition_value.match_type != PatternMatchType::FileExtension {
                    return false;
                }
            }
        }
        true
    }

    /// `IntentFilter::FilterNeedsUpgrade`: true for the older filters that
    /// have no action condition.
    pub fn filter_needs_upgrade(&self) -> bool {
        !self
            .conditions
            .iter()
            .any(|condition| condition.condition_type == ConditionType::Action)
    }

    /// `IntentFilter::ToString`.
    pub fn to_string_debug(&self) -> String {
        let mut out = String::new();
        if let Some(activity_name) = &self.activity_name {
            // Writing to a String cannot fail.
            let _ = writeln!(out, " activity_name: {activity_name}");
        }
        if let Some(activity_label) = &self.activity_label {
            let _ = writeln!(out, " activity_label: {activity_label}");
        }
        if !self.conditions.is_empty() {
            out.push_str(" conditions:\n");
            for condition in &self.conditions {
                out.push_str(&condition.to_string_debug());
                out.push('\n');
            }
        }
        out
    }
}

/// `apps::CloneIntentFilters`: a deep copy of `intent_filters`.
pub fn clone_intent_filters(intent_filters: &[IntentFilterPtr]) -> IntentFilters {
    intent_filters
        .iter()
        .map(|intent_filter| intent_filter.clone_intent_filter())
        .collect()
}

/// `apps::CloneIntentFiltersMap`: a deep copy of the map.
pub fn clone_intent_filters_map(
    intent_filters_map: &BTreeMap<String, IntentFilters>,
) -> BTreeMap<String, IntentFilters> {
    intent_filters_map
        .iter()
        .map(|(key, value)| (key.clone(), clone_intent_filters(value)))
        .collect()
}

/// `apps::IsEqual(IntentFilters, IntentFilters)`: the same length and equal
/// filters in the same order.
pub fn is_equal(source: &[IntentFilterPtr], target: &[IntentFilterPtr]) -> bool {
    source.len() == target.len()
        && source
            .iter()
            .zip(target.iter())
            .all(|(source_filter, target_filter)| source_filter == target_filter)
}

/// `apps::IsEqual(optional<IntentFilters>, optional<IntentFilters>)`.
///
/// When both are set, the normal comparison applies. When both are unset, they
/// are equal. When one is unset, they are equal if the other is empty.
pub fn is_equal_optional(
    source: Option<&[IntentFilterPtr]>,
    target: Option<&[IntentFilterPtr]>,
) -> bool {
    let source_empty = source.is_none_or(|filters| filters.is_empty());
    let target_empty = target.is_none_or(|filters| filters.is_empty());
    match (source, target) {
        (Some(source), Some(target)) if !source_empty && !target_empty => is_equal(source, target),
        _ => source_empty == target_empty,
    }
}

/// `apps::Contains`: whether `intent_filters` has a filter equal to
/// `intent_filter`.
pub fn contains(intent_filters: &[IntentFilterPtr], intent_filter: &IntentFilterPtr) -> bool {
    intent_filters.iter().any(|filter| filter == intent_filter)
}
