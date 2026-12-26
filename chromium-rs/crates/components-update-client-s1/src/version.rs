// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! A small stand-in for `base::Version`, which no crate provides yet. It keeps
//! the parts that the update client uses: parsing a dotted version, validity,
//! and comparison.

use std::cmp::Ordering;

/// `base::Version`. A version is valid when it has at least one component.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Version {
    components: Vec<u32>,
}

impl Version {
    /// `Version(std::string_view)`. Each dot-separated part must be a decimal
    /// number that fits in `u32`. Leading zeros are rejected only in the first
    /// part. A leading `+` is rejected. On failure the version is invalid.
    pub fn parse(version: &str) -> Version {
        match parse_components(version) {
            Some(components) => Version { components },
            None => Version::default(),
        }
    }

    /// `IsValid()`.
    pub fn is_valid(&self) -> bool {
        !self.components.is_empty()
    }

    /// `components()`.
    pub fn components(&self) -> &[u32] {
        &self.components
    }

    /// `Version(std::vector<uint32_t>)`.
    pub fn from_components(components: Vec<u32>) -> Version {
        Version { components }
    }

    /// `CompareTo`. Missing trailing components count as zero.
    pub fn compare(&self, other: &Version) -> Ordering {
        compare_components(&self.components, &other.components)
    }

    /// `GetString()`: the components joined with dots. Invalid versions are not
    /// expected here, as in C++.
    pub fn get_string(&self) -> String {
        self.components
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(".")
    }
}

fn parse_components(version: &str) -> Option<Vec<u32>> {
    let parts: Vec<&str> = version.split('.').collect();
    let mut parsed = Vec::with_capacity(parts.len());
    for (index, part) in parts.iter().enumerate() {
        if part.starts_with('+') {
            return None;
        }
        // `StringToUint` accepts only ASCII digits, and rejects an empty part.
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let number: u32 = part.parse().ok()?;
        // Leading zeros are rejected in the first component only.
        if index == 0 && number.to_string() != *part {
            return None;
        }
        parsed.push(number);
    }
    Some(parsed)
}

fn compare_components(a: &[u32], b: &[u32]) -> Ordering {
    let count = a.len().min(b.len());
    for (x, y) in a.iter().zip(b.iter()) {
        match x.cmp(y) {
            Ordering::Equal => {}
            other => return other,
        }
    }
    if a.len() > b.len() {
        if a.iter().skip(count).any(|&x| x > 0) {
            return Ordering::Greater;
        }
    } else if b.len() > a.len() && b.iter().skip(count).any(|&y| y > 0) {
        return Ordering::Less;
    }
    Ordering::Equal
}
