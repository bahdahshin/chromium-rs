// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/ax_mode_histogram_logger.{h,cc}`.
//!
//! The C++ writes to the global UMA histograms. Here the histogram sink is a
//! parameter, a [`Histograms`] of `chromium-base`, so that the samples can be
//! checked.

use chromium_base::metrics::Histograms;
use ui_color_s1::ax_mode::{
    AXMode, BundleHistogramValue, ModeFlagHistogramValue, AX_MODE_BASIC, AX_MODE_COMPLETE,
    AX_MODE_FORM_CONTROLS, AX_MODE_WEB_CONTENTS_ONLY,
};

/// `AXHistogramPrefix`: which histogram names to record under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AXHistogramPrefix {
    /// No prefix: `Accessibility.*`.
    None = 0,
    /// The renderer's prefix: `Blink.Accessibility.*`.
    Blink = 1,
}

/// `RecordModeFlag(prefix, flag)`: one sample of `Accessibility.ModeFlag`, or
/// of `Blink.Accessibility.ModeFlag`.
fn record_mode_flag(
    histograms: &Histograms,
    prefix: AXHistogramPrefix,
    flag: ModeFlagHistogramValue,
) {
    match prefix {
        AXHistogramPrefix::None => {
            histograms.record("Accessibility.ModeFlag", flag as i64);
        }
        AXHistogramPrefix::Blink => {
            histograms.record("Blink.Accessibility.ModeFlag", flag as i64);
        }
    }
}

/// `RecordAccessibilityModeHistograms(prefix, mode, previous_mode)`.
///
/// Records one `ModeFlag` sample for each flag that `mode` sets and
/// `previous_mode` does not, and one `Bundle` sample if `mode` changed.
/// Nothing is recorded if the mode did not change.
///
/// # Panics
///
/// Panics if `mode` has the `kFromPlatform` flag, as the C++ `CHECK` does.
pub fn record_accessibility_mode_histograms(
    histograms: &Histograms,
    prefix: AXHistogramPrefix,
    mode: AXMode,
    previous_mode: AXMode,
) {
    if mode == previous_mode {
        return;
    }

    let new_mode_flags = mode.flags() & !previous_mode.flags();
    if new_mode_flags != 0 {
        if new_mode_flags & AXMode::NATIVE_APIS != 0 {
            record_mode_flag(histograms, prefix, ModeFlagHistogramValue::NativeApis);
        }
        if new_mode_flags & AXMode::WEB_CONTENTS != 0 {
            record_mode_flag(histograms, prefix, ModeFlagHistogramValue::WebContents);
        }
        if new_mode_flags & AXMode::INLINE_TEXT_BOXES != 0 {
            record_mode_flag(histograms, prefix, ModeFlagHistogramValue::InlineTextBoxes);
        }
        if new_mode_flags & AXMode::EXTENDED_PROPERTIES != 0 {
            record_mode_flag(
                histograms,
                prefix,
                ModeFlagHistogramValue::ExtendedProperties,
            );
        }
        if new_mode_flags & AXMode::HTML != 0 {
            record_mode_flag(histograms, prefix, ModeFlagHistogramValue::Html);
        }
        if new_mode_flags & AXMode::HTML_METADATA != 0 {
            record_mode_flag(histograms, prefix, ModeFlagHistogramValue::HtmlMetadata);
        }
        if new_mode_flags & AXMode::LABEL_IMAGES != 0 {
            record_mode_flag(histograms, prefix, ModeFlagHistogramValue::LabelImages);
        }
        if new_mode_flags & AXMode::PDF_PRINTING != 0 {
            record_mode_flag(histograms, prefix, ModeFlagHistogramValue::Pdf);
        }
        assert!(!mode.has_mode(AXMode::FROM_PLATFORM));
        if new_mode_flags & AXMode::SCREEN_READER != 0 {
            record_mode_flag(histograms, prefix, ModeFlagHistogramValue::ScreenReader);
        }
        if new_mode_flags & AXMode::NATIVE_ADAPTED_WEB_CONTENTS != 0 {
            record_mode_flag(
                histograms,
                prefix,
                ModeFlagHistogramValue::NativeAdaptedWebContents,
            );
        }
    }

    let bundle = if mode == AX_MODE_BASIC {
        BundleHistogramValue::Basic
    } else if mode == AX_MODE_WEB_CONTENTS_ONLY {
        BundleHistogramValue::WebContentsOnly
    } else if mode == AX_MODE_COMPLETE {
        BundleHistogramValue::Complete
    } else if mode == AX_MODE_FORM_CONTROLS {
        BundleHistogramValue::FormControls
    } else {
        BundleHistogramValue::Unnamed
    };
    match prefix {
        AXHistogramPrefix::None => {
            histograms.record("Accessibility.Bundle", bundle as i64);
        }
        AXHistogramPrefix::Blink => {
            histograms.record("Blink.Accessibility.Bundle", bundle as i64);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The state of the C++ test fixture: the mode, and the one before it.
    struct Fixture {
        histograms: Histograms,
        prefix: AXHistogramPrefix,
        mode: AXMode,
        previous_mode: AXMode,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                histograms: Histograms::default(),
                prefix: AXHistogramPrefix::None,
                mode: AXMode::default(),
                previous_mode: AXMode::default(),
            }
        }

        fn set_ax_mode(&mut self, mode: AXMode) {
            self.previous_mode = self.mode;
            self.mode = mode;
            record_accessibility_mode_histograms(
                &self.histograms,
                self.prefix,
                self.mode,
                self.previous_mode,
            );
        }
    }

    #[test]
    fn mode_test() {
        let mut fixture = Fixture::new();
        let name = "Accessibility.ModeFlag";

        fixture.set_ax_mode(AX_MODE_BASIC);
        assert_eq!(
            fixture
                .histograms
                .count(name, ModeFlagHistogramValue::NativeApis as i64),
            1
        );
        assert_eq!(
            fixture
                .histograms
                .count(name, ModeFlagHistogramValue::WebContents as i64),
            1
        );
        assert_eq!(
            fixture
                .histograms
                .count(name, ModeFlagHistogramValue::LabelImages as i64),
            0
        );

        fixture.set_ax_mode(AXMode::from_flags(
            AXMode::LABEL_IMAGES | AXMode::NATIVE_APIS,
        ));
        // Previously active, so the state change is not an unset to set
        // transition.
        assert_eq!(
            fixture
                .histograms
                .count(name, ModeFlagHistogramValue::NativeApis as i64),
            1
        );
        // Set to unset transition is not logged, and the previous histogram
        // value remains unchanged.
        assert_eq!(
            fixture
                .histograms
                .count(name, ModeFlagHistogramValue::WebContents as i64),
            1
        );
        // Freshly added flag.
        assert_eq!(
            fixture
                .histograms
                .count(name, ModeFlagHistogramValue::LabelImages as i64),
            1
        );

        fixture.set_ax_mode(AXMode::from_flags(AXMode::WEB_CONTENTS));
        // New unset to set transition.
        assert_eq!(
            fixture
                .histograms
                .count(name, ModeFlagHistogramValue::WebContents as i64),
            2
        );
    }

    #[test]
    fn bundle_test() {
        let mut fixture = Fixture::new();
        let name = "Accessibility.Bundle";

        fixture.set_ax_mode(AX_MODE_BASIC);
        assert_eq!(
            fixture
                .histograms
                .count(name, BundleHistogramValue::Basic as i64),
            1
        );
        assert_eq!(
            fixture
                .histograms
                .count(name, BundleHistogramValue::Complete as i64),
            0
        );

        fixture.set_ax_mode(AX_MODE_COMPLETE);
        assert_eq!(
            fixture
                .histograms
                .count(name, BundleHistogramValue::Basic as i64),
            1
        );
        assert_eq!(
            fixture
                .histograms
                .count(name, BundleHistogramValue::Complete as i64),
            1
        );
    }

    #[test]
    fn renderer_test() {
        let mut fixture = Fixture::new();
        fixture.prefix = AXHistogramPrefix::Blink;
        fixture.set_ax_mode(AX_MODE_FORM_CONTROLS);
        assert_eq!(
            fixture.histograms.count(
                "Blink.Accessibility.ModeFlag",
                ModeFlagHistogramValue::WebContents as i64
            ),
            1
        );
        assert_eq!(
            fixture.histograms.count(
                "Blink.Accessibility.Bundle",
                BundleHistogramValue::FormControls as i64
            ),
            1
        );
    }
}
