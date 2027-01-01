// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/multistep_filter/core/data_models/filter_annotation.{h,cc}`.

use std::fmt;

use chromium_base::time::Time;

/// `base::Uuid`, with the two parts that this file uses: the parsing of the
/// lowercase form and the lowercase text. It is not in any crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Uuid([u8; 16]);

impl Uuid {
    /// `base::Uuid::ParseLowercase()`: the 8-4-4-4-12 form with lowercase hex
    /// digits.
    pub fn parse_lowercase(text: &str) -> Option<Uuid> {
        let groups: Vec<&str> = text.split('-').collect();
        let lengths = [8, 4, 4, 4, 12];
        if groups.len() != lengths.len() {
            return None;
        }
        let mut digits = String::new();
        for (group, length) in groups.iter().zip(lengths) {
            if group.len() != length
                || !group
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            {
                return None;
            }
            digits.push_str(group);
        }
        let mut bytes = [0u8; 16];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(digits.get(2 * i..2 * i + 2)?, 16).ok()?;
        }
        Some(Uuid(bytes))
    }

    /// `AsLowercaseString()`.
    pub fn as_lowercase_string(&self) -> String {
        let hex: String = self.0.iter().map(|byte| format!("{byte:02x}")).collect();
        format!(
            "{}-{}-{}-{}-{}",
            hex.get(0..8).unwrap_or(""),
            hex.get(8..12).unwrap_or(""),
            hex.get(12..16).unwrap_or(""),
            hex.get(16..20).unwrap_or(""),
            hex.get(20..32).unwrap_or("")
        )
    }
}

/// A single normalized key-value attribute that `FilterExtractor` takes from a
/// URL.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FilterAttribute {
    /// The standardized name of the attribute, such as "color".
    pub key: String,
    /// The cleaned value, such as "red".
    pub value: String,
}

impl FilterAttribute {
    /// `FilterAttribute(key, value)`. Both must be non-empty.
    pub fn new(key: String, value: String) -> Self {
        debug_assert!(!key.is_empty());
        debug_assert!(!value.is_empty());
        Self { key, value }
    }
}

impl fmt::Display for FilterAttribute {
    /// `FilterAttribute::ToString()`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FilterAttribute(key={}, value={})", self.key, self.value)
    }
}

/// An annotation that `FilterExtractor` makes from a URL: a set of attributes
/// and metadata.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FilterAnnotation {
    /// The UUID of the annotation.
    pub id: Uuid,
    /// The purpose of the annotation.
    pub task_type: String,
    /// The host of the source URL.
    pub source_host: String,
    /// When the annotation was made.
    pub creation_timestamp: Time,
    /// The attributes that the source URL gave.
    pub attributes: Vec<FilterAttribute>,
}

impl FilterAnnotation {
    /// `FilterAnnotation(...)`. `task_type` and `source_host` must be non-empty.
    pub fn new(
        id: Uuid,
        task_type: String,
        source_host: String,
        creation_timestamp: Time,
        attributes: Vec<FilterAttribute>,
    ) -> Self {
        debug_assert!(!task_type.is_empty());
        debug_assert!(!source_host.is_empty());
        Self {
            id,
            task_type,
            source_host,
            creation_timestamp,
            attributes,
        }
    }
}

impl fmt::Display for FilterAnnotation {
    /// `FilterAnnotation::ToString()`. The timestamp is the microseconds since
    /// the origin of `base::Time`, which is 1601.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let attributes: Vec<String> = self.attributes.iter().map(ToString::to_string).collect();
        write!(
            f,
            "FilterAnnotation(id={}, task_type={}, source_host={}, creation_timestamp={}, attributes=[{}])",
            self.id.as_lowercase_string(),
            self.task_type,
            self.source_host,
            self.creation_timestamp.since_origin().in_micros(),
            attributes.join(", ")
        )
    }
}

#[cfg(test)]
#[path = "filter_annotation_tests.rs"]
mod tests;
