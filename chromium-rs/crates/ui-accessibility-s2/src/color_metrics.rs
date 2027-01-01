// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/color/color_metrics.h` and `.cc`.
//!
//! The histograms go to a `chromium_base::metrics::Histograms`, and the
//! process type comes from the command line that the caller passes. The UMA
//! bucket layout is not modelled: each value is recorded as a sample, and the
//! exact linear bucket limit of the cache size is not applied.

use chromium_base::command_line::CommandLine;
use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

/// `IsBrowserProcess()`: the browser process has no `--type` switch.
fn is_browser_process(command_line: &CommandLine) -> bool {
    command_line.switch_value("type").is_empty()
}

/// `ui::RecordColorProviderCacheSize`.
pub fn record_color_provider_cache_size(histograms: &Histograms, cache_size: i32) {
    histograms.record("Views.ColorProviderCacheSize", i64::from(cache_size));
}

/// `ui::RecordNumColorProvidersInitializedDuringOnNativeThemeUpdated`.
pub fn record_num_color_providers_initialized_during_on_native_theme_updated(
    histograms: &Histograms,
    command_line: &CommandLine,
    num_providers: i32,
) {
    let name = if is_browser_process(command_line) {
        "Views.Browser.NumColorProvidersInitializedDuringOnNativeThemeUpdated"
    } else {
        "Views.NonBrowser.NumColorProvidersInitializedDuringOnNativeThemeUpdated"
    };
    histograms.record(name, i64::from(num_providers));
}

/// `ui::RecordTimeSpentInitializingColorProvider`. The time is recorded in
/// milliseconds.
pub fn record_time_spent_initializing_color_provider(
    histograms: &Histograms,
    command_line: &CommandLine,
    duration: TimeDelta,
) {
    let name = if is_browser_process(command_line) {
        "Views.Browser.TimeSpentInitializingColorProvider"
    } else {
        "Views.NonBrowser.TimeSpentInitializingColorProvider"
    };
    histograms.record(name, duration.in_millis());
}

/// `ui::RecordTimeSpentProcessingOnNativeThemeUpdatedEvent`. The time is
/// recorded in milliseconds.
pub fn record_time_spent_processing_on_native_theme_updated_event(
    histograms: &Histograms,
    command_line: &CommandLine,
    duration: TimeDelta,
) {
    let name = if is_browser_process(command_line) {
        "Views.Browser.TimeSpentProcessingOnNativeThemeUpdatedEvent"
    } else {
        "Views.NonBrowser.TimeSpentProcessingOnNativeThemeUpdatedEvent"
    };
    histograms.record(name, duration.in_millis());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_depend_on_the_process_type() {
        let histograms = Histograms::default();
        let browser = CommandLine::from_argv(["chrome"]);
        let renderer = CommandLine::from_argv(["chrome", "--type=renderer"]);
        record_num_color_providers_initialized_during_on_native_theme_updated(
            &histograms,
            &browser,
            3,
        );
        record_num_color_providers_initialized_during_on_native_theme_updated(
            &histograms,
            &renderer,
            4,
        );
        assert_eq!(
            histograms
                .samples("Views.Browser.NumColorProvidersInitializedDuringOnNativeThemeUpdated"),
            vec![3]
        );
        assert_eq!(
            histograms
                .samples("Views.NonBrowser.NumColorProvidersInitializedDuringOnNativeThemeUpdated"),
            vec![4]
        );
        record_color_provider_cache_size(&histograms, 7);
        assert_eq!(histograms.samples("Views.ColorProviderCacheSize"), vec![7]);
    }
}
