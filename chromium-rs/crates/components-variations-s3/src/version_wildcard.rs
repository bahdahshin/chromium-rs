// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The wildcard functions of `base::Version`, and `base::FeatureList`'s name
//! check. `components_update_client_s1::version::Version` has the parsing and
//! comparison, but not these. They are written here, in `base/version.cc` and
//! `base/feature_list.cc`.

use components_update_client_s1::version::Version;
use std::cmp::Ordering;

/// `base::Version::IsValidWildcardString`. A trailing `.*` is removed, and the
/// rest must be a valid version.
pub fn is_valid_wildcard_string(wildcard_string: &str) -> bool {
    let version_string = wildcard_string
        .strip_suffix(".*")
        .unwrap_or(wildcard_string);
    Version::parse(version_string).is_valid()
}

/// `base::Version::CompareToWildcardString`, for a version that is valid. The
/// wildcard string must satisfy [`is_valid_wildcard_string`]; for an invalid one
/// the result is that of the parsed prefix, which is never valid here.
///
/// Returns -1, 0 or 1. Without a trailing `.*` this is a plain comparison. With
/// one, the version is compared only over the components of the wildcard.
pub fn compare_to_wildcard_string(version: &Version, wildcard_string: &str) -> i32 {
    let Some(prefix) = wildcard_string.strip_suffix(".*") else {
        return ordering_to_int(version.compare(&Version::parse(wildcard_string)));
    };
    let parsed = Version::parse(prefix);
    let components = version.components();
    let parsed_components = parsed.components();
    let comparison = compare_components(components, parsed_components);
    // If the version is smaller than the wildcard's digits, or equal to them,
    // the wildcard has no effect.
    if comparison == -1 || comparison == 0 {
        return comparison;
    }
    // Equal over the digits of the wildcard, so the version is 0.
    let min_num_comp = components.len().min(parsed_components.len());
    for i in 0..min_num_comp {
        if components[i] != parsed_components[i] {
            return 1;
        }
    }
    0
}

/// `base::FeatureList::IsValidFeatureOrFieldTrialName`: the name is ASCII and
/// has none of the characters `,`, `<` and `*`.
pub fn is_valid_feature_or_field_trial_name(name: &str) -> bool {
    name.is_ascii() && !name.contains([',', '<', '*'])
}

/// `CompareVersionComponents`: missing trailing components count as zero, so
/// only the first differing component decides.
fn compare_components(a: &[u32], b: &[u32]) -> i32 {
    let count = a.len().min(b.len());
    for i in 0..count {
        if a[i] != b[i] {
            return if a[i] > b[i] { 1 } else { -1 };
        }
    }
    if a.len() > count {
        if a[count..].iter().any(|&c| c != 0) {
            return 1;
        }
    } else if b.len() > count && b[count..].iter().any(|&c| c != 0) {
        return -1;
    }
    0
}

fn ordering_to_int(ordering: Ordering) -> i32 {
    match ordering {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard_validity() {
        assert!(is_valid_wildcard_string("1.2.3"));
        assert!(is_valid_wildcard_string("1.2.*"));
        assert!(!is_valid_wildcard_string(""));
        assert!(!is_valid_wildcard_string("a.*"));
    }

    #[test]
    fn feature_names() {
        assert!(is_valid_feature_or_field_trial_name("Feature"));
        assert!(!is_valid_feature_or_field_trial_name("a,b"));
        assert!(!is_valid_feature_or_field_trial_name("a<b"));
        assert!(!is_valid_feature_or_field_trial_name("a*"));
        assert!(!is_valid_feature_or_field_trial_name("\u{e9}"));
    }
}
