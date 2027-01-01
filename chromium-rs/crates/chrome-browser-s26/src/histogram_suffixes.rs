// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/page_load_metrics/observers/histogram_suffixes.{h,cc}`.
//! The C++ `internal::kHistogram...Suffix` strings are constants here.

/// `kHistogramDOMContentLoadedEventFiredBackgroundSuffix`.
pub const HISTOGRAM_DOM_CONTENT_LOADED_EVENT_FIRED_BACKGROUND_SUFFIX: &str =
    "DocumentTiming.NavigationToDOMContentLoadedEventFired.Background";
/// `kHistogramDOMContentLoadedEventFiredSuffix`.
pub const HISTOGRAM_DOM_CONTENT_LOADED_EVENT_FIRED_SUFFIX: &str =
    "DocumentTiming.NavigationToDOMContentLoadedEventFired";
/// `kHistogramFirstContentfulPaintSuffix`.
pub const HISTOGRAM_FIRST_CONTENTFUL_PAINT_SUFFIX: &str =
    "PaintTiming.NavigationToFirstContentfulPaint";
/// `kHistogramFirstImagePaintSuffix`.
pub const HISTOGRAM_FIRST_IMAGE_PAINT_SUFFIX: &str = "PaintTiming.NavigationToFirstImagePaint";
/// `kHistogramFirstInputDelaySuffix`.
pub const HISTOGRAM_FIRST_INPUT_DELAY_SUFFIX: &str = "InteractiveTiming.FirstInputDelay4";
/// `kHistogramFirstMeaningfulPaintSuffix`.
pub const HISTOGRAM_FIRST_MEANINGFUL_PAINT_SUFFIX: &str =
    "Experimental.PaintTiming.NavigationToFirstMeaningfulPaint";
/// `kHistogramFirstPaintSuffix`.
pub const HISTOGRAM_FIRST_PAINT_SUFFIX: &str = "PaintTiming.NavigationToFirstPaint";
/// `kHistogramForegroundToFirstContentfulPaintSuffix`.
pub const HISTOGRAM_FOREGROUND_TO_FIRST_CONTENTFUL_PAINT_SUFFIX: &str =
    "PaintTiming.ForegroundToFirstContentfulPaint";
/// `kHistogramLargestContentfulPaintSuffix`.
pub const HISTOGRAM_LARGEST_CONTENTFUL_PAINT_SUFFIX: &str =
    "PaintTiming.NavigationToLargestContentfulPaint";
/// `kHistogramLoadEventFiredBackgroundSuffix`.
pub const HISTOGRAM_LOAD_EVENT_FIRED_BACKGROUND_SUFFIX: &str =
    "DocumentTiming.NavigationToLoadEventFired.Background";
/// `kHistogramLoadEventFiredSuffix`.
pub const HISTOGRAM_LOAD_EVENT_FIRED_SUFFIX: &str = "DocumentTiming.NavigationToLoadEventFired";
/// `kHistogramParseBlockedOnScriptLoadSuffix`.
pub const HISTOGRAM_PARSE_BLOCKED_ON_SCRIPT_LOAD_SUFFIX: &str =
    "ParseTiming.ParseBlockedOnScriptLoad";
/// `kHistogramParseDurationSuffix`.
pub const HISTOGRAM_PARSE_DURATION_SUFFIX: &str = "ParseTiming.ParseDuration";
/// `kHistogramParseStartSuffix`.
pub const HISTOGRAM_PARSE_START_SUFFIX: &str = "ParseTiming.NavigationToParseStart";
