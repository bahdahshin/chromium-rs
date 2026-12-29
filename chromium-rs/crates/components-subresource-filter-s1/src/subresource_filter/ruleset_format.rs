// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/subresource_filter/tools/ruleset_converter/ruleset_format.h`
//! and `.cc`.

/// `RulesetFormat`: the supported ruleset serialization formats.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RulesetFormat {
    /// The format is not defined.
    #[default]
    Undefined,
    /// Text representation of FilterList rules.
    FilterList,
    /// A serialized `url_pattern_index::proto::FilteringRules` message.
    Proto,
    /// The UnindexedRuleset format, see `unindexed_ruleset`.
    UnindexedRuleset,
}

/// `ParseFlag`: the format named by a command line flag. Unknown names give
/// [`RulesetFormat::Undefined`].
pub fn parse_flag(text: &str) -> RulesetFormat {
    match text {
        "filter-list" => RulesetFormat::FilterList,
        "proto" => RulesetFormat::Proto,
        "unindexed-ruleset" => RulesetFormat::UnindexedRuleset,
        _ => RulesetFormat::Undefined,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_known_flags() {
        assert_eq!(RulesetFormat::FilterList, parse_flag("filter-list"));
        assert_eq!(RulesetFormat::Proto, parse_flag("proto"));
        assert_eq!(
            RulesetFormat::UnindexedRuleset,
            parse_flag("unindexed-ruleset")
        );
    }

    #[test]
    fn unknown_flags_are_undefined() {
        assert_eq!(RulesetFormat::Undefined, parse_flag(""));
        assert_eq!(RulesetFormat::Undefined, parse_flag("Proto"));
        assert_eq!(RulesetFormat::Undefined, parse_flag("filter list"));
    }
}
