// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/lookalikes/core/flat_safety_tips_allowlist.{h,cc}`.
//!
//! The URL allowlist of a safety tips config, stored in flat arrays instead of
//! protocol buffer messages. Lookups binary-search the sorted allowed patterns.

#[cfg(test)]
mod tests;

use crate::safety_tips_proto::{Cohort as ProtoCohort, SafetyTipsConfig, UrlPattern};

/// A range of `strings` or `indices`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Slice {
    offset: u32,
    length: u32,
}

#[derive(Clone, Copy, Debug)]
struct AllowedPattern {
    pattern: Slice,
    cohort_indices: Slice,
}

#[derive(Clone, Copy, Debug)]
struct Cohort {
    allowed_indices: Slice,
    canonical_indices: Slice,
}

/// `lookalikes::FlatSafetyTipsAllowlist`.
#[derive(Debug)]
pub struct FlatSafetyTipsAllowlist {
    /// All pattern strings, concatenated.
    strings: String,
    /// All index lists, concatenated.
    indices: Vec<u32>,
    /// Records for `allowed_pattern`, `canonical_pattern` and `cohort`, in proto
    /// order.
    allowed_patterns: Vec<AllowedPattern>,
    canonical_patterns: Vec<Slice>,
    cohorts: Vec<Cohort>,
}

/// `ClearAndFree`: empties a repeated field and gives its memory back.
fn clear_and_free<T>(field: &mut Vec<T>) {
    *field = Vec::new();
}

/// Converts a length or an offset to the 32-bit form that the slices use.
///
/// # Panics
///
/// Panics if `n` does not fit in 32 bits. The C++ checks this with
/// `checked_cast`, which also aborts. Protocol buffer messages are limited to
/// 2 GiB, so this cannot happen for a parsed config.
fn checked_u32(n: usize) -> u32 {
    match u32::try_from(n) {
        Ok(value) => value,
        Err(_) => panic!("allowlist offset does not fit in 32 bits"),
    }
}

impl FlatSafetyTipsAllowlist {
    fn new() -> Self {
        Self {
            strings: String::new(),
            indices: Vec::new(),
            allowed_patterns: Vec::new(),
            canonical_patterns: Vec::new(),
            cohorts: Vec::new(),
        }
    }

    /// `FlatSafetyTipsAllowlist::ExtractFrom`: moves the allowlist of `config`
    /// into a new object and clears `allowed_pattern`, `canonical_pattern` and
    /// `cohort` in `config`. Other fields are left as they are.
    ///
    /// # Panics
    ///
    /// Panics if an offset does not fit in 32 bits, as the C++ `CHECK` does.
    pub fn extract_from(config: &mut SafetyTipsConfig) -> Box<Self> {
        let mut allowlist = Self::new();

        let allowed_pattern = std::mem::take(&mut config.allowed_pattern);
        let canonical_pattern = std::mem::take(&mut config.canonical_pattern);
        let cohort = std::mem::take(&mut config.cohort);
        // The fields are now empty. Their memory is freed with the lists above.
        clear_and_free(&mut config.allowed_pattern);
        clear_and_free(&mut config.canonical_pattern);
        clear_and_free(&mut config.cohort);

        for allowed in &allowed_pattern {
            let pattern = allowlist.add_string(allowed.pattern());
            let cohort_indices = allowlist.add_indices(&allowed.cohort_index);
            allowlist.allowed_patterns.push(AllowedPattern {
                pattern,
                cohort_indices,
            });
        }
        for canonical in &canonical_pattern {
            let slice = allowlist.add_string(canonical.pattern());
            allowlist.canonical_patterns.push(slice);
        }
        for entry in &cohort {
            let allowed_indices = allowlist.add_indices(&entry.allowed_index);
            let canonical_indices = allowlist.add_indices(&entry.canonical_index);
            allowlist.cohorts.push(Cohort {
                allowed_indices,
                canonical_indices,
            });
        }
        // The proto requires `allowed_pattern` to be sorted, since lookups
        // binary-search it.
        debug_assert!(allowlist
            .allowed_patterns
            .windows(2)
            .all(|pair| allowlist.get_string(pair[0].pattern)
                <= allowlist.get_string(pair[1].pattern)));

        Box::new(allowlist)
    }

    fn add_string(&mut self, value: &str) -> Slice {
        let slice = Slice {
            offset: checked_u32(self.strings.len()),
            length: checked_u32(value.len()),
        };
        self.strings.push_str(value);
        slice
    }

    fn add_indices(&mut self, values: &[u32]) -> Slice {
        let slice = Slice {
            offset: checked_u32(self.indices.len()),
            length: checked_u32(values.len()),
        };
        self.indices.extend_from_slice(values);
        slice
    }

    /// `IsUrlAllowlisted`: whether one of `visited_patterns` may spoof the
    /// canonical URL, whose patterns `get_canonical_url_patterns` returns. That
    /// function is called at most once, and only if a matching entry is limited
    /// to cohorts.
    pub fn is_url_allowlisted(
        &self,
        visited_patterns: &[String],
        get_canonical_url_patterns: &dyn Fn() -> Vec<String>,
    ) -> bool {
        let mut canonical_url_patterns: Option<Vec<String>> = None;
        for pattern in visited_patterns {
            // Like the proto lookup, only the first entry equal to `pattern`
            // counts.
            let position = self
                .allowed_patterns
                .partition_point(|entry| self.get_string(entry.pattern) < pattern.as_str());
            let Some(entry) = self.allowed_patterns.get(position) else {
                continue;
            };
            if self.get_string(entry.pattern) != pattern.as_str() {
                continue;
            }

            let cohort_indices = self.get_indices(entry.cohort_indices);
            // An entry without cohorts may spoof any site.
            if cohort_indices.is_empty() {
                return true;
            }
            for &cohort_index in cohort_indices {
                // Invalid indices are ignored.
                let Some(cohort) = self.cohorts.get(cohort_index as usize) else {
                    continue;
                };
                let canonical =
                    canonical_url_patterns.get_or_insert_with(get_canonical_url_patterns);
                if self.is_in_cohort(cohort, canonical) {
                    return true;
                }
            }
        }
        false
    }

    /// `CopyToForTesting`: adds the allowlist back to `config`, whose allowlist
    /// fields must be empty.
    ///
    /// # Panics
    ///
    /// Panics if one of the allowlist fields of `config` is not empty, as the
    /// C++ `CHECK` does.
    pub fn copy_to_for_testing(&self, config: &mut SafetyTipsConfig) {
        assert!(config.allowed_pattern.is_empty());
        assert!(config.canonical_pattern.is_empty());
        assert!(config.cohort.is_empty());
        for entry in &self.allowed_patterns {
            config.allowed_pattern.push(UrlPattern {
                pattern: Some(self.get_string(entry.pattern).to_owned()),
                cohort_index: self.get_indices(entry.cohort_indices).to_vec(),
            });
        }
        for &canonical in &self.canonical_patterns {
            config.canonical_pattern.push(UrlPattern {
                pattern: Some(self.get_string(canonical).to_owned()),
                cohort_index: Vec::new(),
            });
        }
        for entry in &self.cohorts {
            config.cohort.push(ProtoCohort {
                allowed_index: self.get_indices(entry.allowed_indices).to_vec(),
                canonical_index: self.get_indices(entry.canonical_indices).to_vec(),
            });
        }
    }

    fn get_string(&self, slice: Slice) -> &str {
        let start = slice.offset as usize;
        let end = start.saturating_add(slice.length as usize);
        self.strings.get(start..end).unwrap_or_default()
    }

    fn get_indices(&self, slice: Slice) -> &[u32] {
        let start = slice.offset as usize;
        let end = start.saturating_add(slice.length as usize);
        self.indices.get(start..end).unwrap_or_default()
    }

    fn is_in_cohort(&self, cohort: &Cohort, canonical_url_patterns: &[String]) -> bool {
        let allowed_indices = self.get_indices(cohort.allowed_indices);
        let canonical_indices = self.get_indices(cohort.canonical_indices);
        // Allowed and canonical members are both valid spoof targets. Invalid
        // indices are ignored.
        for pattern in canonical_url_patterns {
            for &index in allowed_indices {
                if let Some(entry) = self.allowed_patterns.get(index as usize) {
                    if self.get_string(entry.pattern) == pattern.as_str() {
                        return true;
                    }
                }
            }
            for &index in canonical_indices {
                if let Some(&canonical) = self.canonical_patterns.get(index as usize) {
                    if self.get_string(canonical) == pattern.as_str() {
                        return true;
                    }
                }
            }
        }
        false
    }
}
