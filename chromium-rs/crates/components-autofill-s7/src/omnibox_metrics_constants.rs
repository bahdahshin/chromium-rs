// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/omnibox_metrics_constants.h`.

/// `omnibox::kEnteredKeywordModeHistogram`.
pub const ENTERED_KEYWORD_MODE_HISTOGRAM: &str = "Omnibox.EnteredKeywordMode2";
/// `omnibox::kEnteredKeywordModeWithInputHistogram`.
pub const ENTERED_KEYWORD_MODE_WITH_INPUT_HISTOGRAM: &str =
    "Omnibox.EnteredKeywordModeWithInput";
/// `omnibox::kAcceptedKeywordSuggestionHistogram`.
pub const ACCEPTED_KEYWORD_SUGGESTION_HISTOGRAM: &str = "Omnibox.AcceptedKeywordSuggestion";
/// `omnibox::kKeywordModeUsageByEngineTypeEnteredHistogramName`.
pub const KEYWORD_MODE_USAGE_BY_ENGINE_TYPE_ENTERED_HISTOGRAM_NAME: &str =
    "Omnibox.KeywordModeUsageByEngineType.Entered";
/// `omnibox::kKeywordModeUsageByEngineTypeAcceptedHistogramName`.
pub const KEYWORD_MODE_USAGE_BY_ENGINE_TYPE_ACCEPTED_HISTOGRAM_NAME: &str =
    "Omnibox.KeywordModeUsageByEngineType.Accepted";
