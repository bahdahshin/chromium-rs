// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/device_bound_sessions/session_inclusion_rules_display.h` and
//! `session_inclusion_rules_display.cc`.

use crate::url_rule_display::UrlRuleDisplay;

/// `SessionInclusionRulesDisplay`: a display-friendly version of the session
/// inclusion rules, used for DevTools.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionInclusionRulesDisplay {
    pub origin: String,
    pub include_site: bool,
    pub url_rules: Vec<UrlRuleDisplay>,
}

impl SessionInclusionRulesDisplay {
    /// `SessionInclusionRulesDisplay(origin, include_site, url_rules)`.
    pub fn new(origin: String, include_site: bool, url_rules: Vec<UrlRuleDisplay>) -> Self {
        Self {
            origin,
            include_site,
            url_rules,
        }
    }
}
