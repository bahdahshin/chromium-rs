// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The wildcard part of `base::Version`, which `components-update-client-s1`
//! does not have. Written here as functions on its `Version`.
//!
//! A wildcard string is a version, or a version followed by `.*`, as in
//! `160.*`. The wildcard matches every version that starts with its components.

use components_update_client_s1::version::Version;
use std::cmp::Ordering;

/// `base::Version::IsValidWildcardString`. A wildcard string is valid when it
/// is a valid version, with an optional `.*` at the end.
pub fn is_valid_wildcard_string(wildcard: &str) -> bool {
    let version = wildcard.strip_suffix(".*").unwrap_or(wildcard);
    Version::parse(version).is_valid()
}

/// `base::Version::CompareToWildcardString`. Returns -1, 0 or 1: how `version`
/// compares to the wildcard string. A string without `.*` is compared as a
/// version. With `.*`, the components before it are compared, and 0 means the
/// wildcard matches.
///
/// The wildcard string must be valid (see [`is_valid_wildcard_string`]).
pub fn compare_to_wildcard_string(version: &Version, wildcard: &str) -> i32 {
    let ordering = match wildcard.strip_suffix(".*") {
        None => version.compare(&Version::parse(wildcard)),
        Some(prefix) => {
            let wild = Version::parse(prefix);
            let mut result = Ordering::Equal;
            for (i, wild_component) in wild.components().iter().enumerate() {
                let component = version.components().get(i).copied().unwrap_or(0);
                match component.cmp(wild_component) {
                    Ordering::Equal => continue,
                    other => {
                        result = other;
                        break;
                    }
                }
            }
            result
        }
    };
    match ordering {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}
