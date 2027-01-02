// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The parts of `base::Version` (`base/version.h` and `base/version.cc`) that
//! the PPD metadata parser uses: the constructor from a dotted decimal string,
//! validity, the component list and the comparison. The wildcard functions
//! `IsValidWildcardString` and `CompareToWildcardString` are not ported.

use std::cmp::Ordering;

/// `base::Version`: a dotted version number such as "1.2.3".
#[derive(Clone, Debug, Default)]
pub struct Version {
    components: Vec<u32>,
}

impl Version {
    /// `Version(std::string_view)`: parses a decimal dotted number such as
    /// "0.1.1". Each component is a `u32`; a leading `+`, a sign, whitespace,
    /// an empty component and leading zeros in the first component make the
    /// version invalid.
    pub fn new(version: &str) -> Self {
        Self {
            components: parse_version_numbers(version).unwrap_or_default(),
        }
    }

    /// `Version(std::vector<uint32_t>)`.
    pub fn from_components(components: Vec<u32>) -> Self {
        Self { components }
    }

    /// `Version::IsValid`: true if the object has at least one component.
    pub fn is_valid(&self) -> bool {
        !self.components.is_empty()
    }

    /// `Version::components`.
    pub fn components(&self) -> &[u32] {
        &self.components
    }

    /// `Version::CompareTo`: `Less`, `Equal` or `Greater`, as `-1`, `0` or `1`.
    /// Trailing zero components do not count, so "1" and "1.0" are equal.
    pub fn compare_to(&self, other: &Version) -> Ordering {
        compare_version_components(&self.components, &other.components)
    }
}

/// `operator==`: the same as `CompareTo` being zero.
impl PartialEq for Version {
    fn eq(&self, other: &Version) -> bool {
        self.compare_to(other) == Ordering::Equal
    }
}

/// `ParseVersionNumbers`: splits at `.` and parses every part as an unsigned
/// integer. A leading `+` is refused, and so is a first part with leading
/// zeros. Returns `None` on any error.
fn parse_version_numbers(version: &str) -> Option<Vec<u32>> {
    if version.is_empty() {
        return None;
    }
    let mut parsed = Vec::new();
    for (index, part) in version.split('.').enumerate() {
        if part.starts_with('+') {
            return None;
        }
        let number: u32 = chromium_base::strings::string_to_int(part)?;
        // Leading zeros are refused in the first component only.
        if index == 0 && number.to_string() != part {
            return None;
        }
        parsed.push(number);
    }
    Some(parsed)
}

/// `CompareVersionComponents`. Components past the end of the shorter list
/// count only if they are not zero.
fn compare_version_components(first: &[u32], second: &[u32]) -> Ordering {
    for (a, b) in first.iter().zip(second) {
        match a.cmp(b) {
            Ordering::Equal => {}
            unequal => return unequal,
        }
    }
    let common = first.len().min(second.len());
    match first.len().cmp(&second.len()) {
        Ordering::Equal => Ordering::Equal,
        Ordering::Greater => {
            if first.iter().skip(common).any(|&c| c > 0) {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        }
        Ordering::Less => {
            if second.iter().skip(common).any(|&c| c > 0) {
                Ordering::Less
            } else {
                Ordering::Equal
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dotted_numbers() {
        assert_eq!(Version::new("1.2.3").components(), &[1, 2, 3]);
        assert_eq!(Version::new("0").components(), &[0]);
        assert!(Version::new("0").is_valid());
    }

    #[test]
    fn refuses_invalid_strings() {
        for text in [
            "",
            "-5",
            "+5",
            "1.",
            ".1",
            "1..2",
            " 1",
            "1.x",
            "007",
            "4294967296",
        ] {
            assert!(!Version::new(text).is_valid(), "{text}");
        }
    }

    #[test]
    fn trailing_zeros_do_not_count() {
        assert_eq!(Version::new("1"), Version::new("1.0.0"));
        assert_ne!(Version::new("1"), Version::new("1.0.1"));
        assert_eq!(
            Version::new("1.2").compare_to(&Version::new("1.10")),
            Ordering::Less
        );
        assert_eq!(
            Version::new("2").compare_to(&Version::new("1.9.9")),
            Ordering::Greater
        );
    }
}
