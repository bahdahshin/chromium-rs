// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/text_selection/features.{h,cc}` (namespace
//! `text_selection::features`). The file is named after its folder, because
//! another slice has a `features.rs` of its own.

use chromium_base::feature::{Feature, FeatureParam};

/// Enables on-device classification of highlighted webpage text, to surface
/// contextual actions (such as timezone or unit conversion and maps lookup) on
/// desktop Chrome. Disabled by default.
pub static TEXT_SELECTION_ACTIONS: Feature = Feature {
    name: "TextSelectionActions",
    enabled_by_default: false,
};

/// Maximum number of non-whitespace, non-punctuation UTF-16 code units allowed
/// inside a user's highlight outside the matched entity, after stripping an
/// immediately preceding whole-word label prefix.
pub static MAX_EXTRA_SELECTION_CHARS: FeatureParam<i32> = FeatureParam {
    feature: &TEXT_SELECTION_ACTIONS,
    name: "MaxExtraSelectionChars",
    default: 15,
};

/// Enables foreign timezone detection and conversion actions in
/// `ConvertForMeActionProvider`.
pub static ENABLE_FOREIGN_TIMEZONE: FeatureParam<bool> = FeatureParam {
    feature: &TEXT_SELECTION_ACTIONS,
    name: "EnableForeignTimezone",
    default: true,
};

/// Minimum trimmed UTF-16 selection length before classification runs.
pub static MIN_SELECTION_CHARS: FeatureParam<i32> = FeatureParam {
    feature: &TEXT_SELECTION_ACTIONS,
    name: "MinSelectionChars",
    default: 5,
};

/// Maximum trimmed UTF-16 selection length eligible for classification.
pub static MAX_SELECTION_CHARS: FeatureParam<i32> = FeatureParam {
    feature: &TEXT_SELECTION_ACTIONS,
    name: "MaxSelectionChars",
    default: 250,
};

/// Maximum number of lines allowed in a trimmed selection before classification
/// is skipped.
pub static MAX_SELECTION_LINES: FeatureParam<i32> = FeatureParam {
    feature: &TEXT_SELECTION_ACTIONS,
    name: "MaxSelectionLines",
    default: 3,
};

/// Number of surrounding UTF-16 characters requested on each side of the
/// selection from Blink (`2 * kSurroundingContextChars` is passed to
/// `RequestTextSurroundingSelection`).
pub static SURROUNDING_CONTEXT_CHARS: FeatureParam<i32> = FeatureParam {
    feature: &TEXT_SELECTION_ACTIONS,
    name: "SurroundingContextChars",
    default: 100,
};

/// Comma-separated list of hostnames, matched with `GURL::DomainIs`, where the
/// automatic selection classification is suppressed (for example canvas editors).
pub static BLOCKED_CANVAS_HOSTS: FeatureParam<&'static str> = FeatureParam {
    feature: &TEXT_SELECTION_ACTIONS,
    name: "BlockedCanvasHosts",
    default: "docs.google.com,sheets.google.com,slides.google.com,figma.com,canva.com",
};

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn defaults_when_the_feature_is_off() {
        let features = FeatureList::default();
        assert_eq!(15, MAX_EXTRA_SELECTION_CHARS.get(&features));
        assert!(ENABLE_FOREIGN_TIMEZONE.get(&features));
        assert_eq!(5, MIN_SELECTION_CHARS.get(&features));
        assert_eq!(250, MAX_SELECTION_CHARS.get(&features));
        assert_eq!(3, MAX_SELECTION_LINES.get(&features));
        assert_eq!(100, SURROUNDING_CONTEXT_CHARS.get(&features));
        assert_eq!(
            "docs.google.com,sheets.google.com,slides.google.com,figma.com,canva.com",
            BLOCKED_CANVAS_HOSTS.get_string(&features)
        );
    }

    #[test]
    fn parameters_are_read_when_set() {
        let mut features = FeatureList::default();
        features.set_enabled(&TEXT_SELECTION_ACTIONS, true);
        features.set_param(&TEXT_SELECTION_ACTIONS, "MaxSelectionLines", "7");
        features.set_param(&TEXT_SELECTION_ACTIONS, "EnableForeignTimezone", "false");
        assert_eq!(7, MAX_SELECTION_LINES.get(&features));
        assert!(!ENABLE_FOREIGN_TIMEZONE.get(&features));
        assert_eq!(15, MAX_EXTRA_SELECTION_CHARS.get(&features));
    }
}
