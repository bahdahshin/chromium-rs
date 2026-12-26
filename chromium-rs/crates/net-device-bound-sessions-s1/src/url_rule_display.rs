// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/url_rule_display.h` and
//! `url_rule_display.cc`.

use crate::inclusion_result::InclusionResult;

/// `UrlRuleDisplay`: a display-friendly URL rule, for showing in UI.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UrlRuleDisplay {
    pub rule_type: InclusionResult,
    pub host_pattern: String,
    pub path_prefix: String,
}

impl UrlRuleDisplay {
    /// `UrlRuleDisplay(rule_type, host_pattern, path_prefix)`.
    pub fn new(rule_type: InclusionResult, host_pattern: String, path_prefix: String) -> Self {
        Self {
            rule_type,
            host_pattern,
            path_prefix,
        }
    }
}
