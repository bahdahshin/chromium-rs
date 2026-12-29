// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/db/util.{h,cc}`.
//!
//! `ThreatMetadata::ToTracedValue` returns the trace text that the C++
//! `base::trace_event::TracedValue` would print with `AppendAsTraceFormat`.
//! No crate holds `TracedValue`, so [`TracedValueText`] keeps only that text.

use std::collections::BTreeMap;

/// `ClientCallbackType`: the kind of check that a client callback answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientCallbackType {
    /// Whether a URL is unsafe from the Malware, Phishing or UwS side.
    CheckBrowseUrl,
    /// Whether any URL of a download is unsafe.
    CheckDownloadUrls,
    /// Whether a Chrome extension is unsafe.
    CheckExtensionIds,
    /// Whether a URL belongs to the list where subresource filtering is on.
    CheckUrlForSubresourceFilter,
    /// Whether a URL is part of the CSD allowlist.
    CheckCsdAllowlist,
    /// Whether a URL has abusive notification permissions.
    CheckNotificationAbuse,
    /// A check that runs synchronously, so no client callback is needed.
    CheckOther,
}

/// `SubresourceFilterType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SubresourceFilterType {
    Abusive = 0,
    BetterAds = 1,
}

/// `SubresourceFilterLevel`. The order is the order of severity: `Enforce`
/// is more severe than `Warn`, and comparisons rely on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum SubresourceFilterLevel {
    Warn = 0,
    Enforce = 1,
}

/// `SubresourceFilterMatch`: `base::flat_map` keeps its entries sorted by
/// key, as a `BTreeMap` does.
pub type SubresourceFilterMatch = BTreeMap<SubresourceFilterType, SubresourceFilterLevel>;

/// Metadata that was returned by a GetFullHash call.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThreatMetadata {
    /// Map of list sub-types related to the SUBRESOURCE_FILTER threat type.
    pub subresource_filter_match: SubresourceFilterMatch,
}

/// The text of a `base::trace_event::TracedValue` after `AppendAsTraceFormat`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TracedValueText {
    text: String,
}

impl TracedValueText {
    /// The text that `AppendAsTraceFormat` appends.
    pub fn as_str(&self) -> &str {
        &self.text
    }
}

impl ThreatMetadata {
    /// `ToTracedValue()`: the metadata in a format that tracing can show.
    ///
    /// The text is the one the C++ dictionary prints. Each entry is an array
    /// named `match_metadata` in the `subresource_filter_match` dictionary,
    /// so entries repeat that key, as they do in C++.
    pub fn to_traced_value(&self) -> TracedValueText {
        let mut text = String::from("{\"subresource_filter_match\":{");
        for (i, (filter_type, level)) in self.subresource_filter_match.iter().enumerate() {
            if i > 0 {
                text.push(',');
            }
            text.push_str(&format!(
                "\"match_metadata\":[{},{}]",
                *filter_type as i32, *level as i32
            ));
        }
        text.push_str("}}");
        TracedValueText { text }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equality() {
        let t1 = ThreatMetadata {
            subresource_filter_match: BTreeMap::from([(
                SubresourceFilterType::Abusive,
                SubresourceFilterLevel::Enforce,
            )]),
        };
        let t2 = ThreatMetadata {
            subresource_filter_match: BTreeMap::from([(
                SubresourceFilterType::Abusive,
                SubresourceFilterLevel::Enforce,
            )]),
        };
        assert!(t1 == t2);
    }

    #[test]
    fn inequality() {
        let t1 = ThreatMetadata {
            subresource_filter_match: BTreeMap::from([(
                SubresourceFilterType::Abusive,
                SubresourceFilterLevel::Enforce,
            )]),
        };
        let t2 = ThreatMetadata {
            subresource_filter_match: BTreeMap::from([(
                SubresourceFilterType::Abusive,
                SubresourceFilterLevel::Warn,
            )]),
        };
        assert!(t1 != t2);
    }

    #[test]
    fn to_traced_value() {
        let t1 = ThreatMetadata {
            subresource_filter_match: BTreeMap::from([(
                SubresourceFilterType::Abusive,
                SubresourceFilterLevel::Enforce,
            )]),
        };
        let v1 = t1.to_traced_value();
        assert_eq!(
            v1.as_str(),
            "{\"subresource_filter_match\":{\"match_metadata\":[0,1]}}"
        );
    }
}
