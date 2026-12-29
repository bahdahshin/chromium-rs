// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/core/common/ruleset_config.h`.

/// `RulesetConfig`: the names that identify a ruleset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RulesetConfig {
    /// The tag of the filter.
    pub filter_tag: &'static str,
    /// The directory of the ruleset, under the profile. The C++ type is
    /// `FilePath::StringViewType`, which is `&str` on Linux.
    pub top_level_directory: &'static str,
    /// The tag of the UMA metrics.
    pub uma_tag: &'static str,
}
