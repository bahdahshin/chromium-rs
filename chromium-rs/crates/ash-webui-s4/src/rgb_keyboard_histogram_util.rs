// Copyright 2022 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/rgb_keyboard/histogram_util.{h,cc}`.
//!
//! `rgbkbd::RgbKeyboardCapabilities` is declared in
//! `third_party/cros_system_api/dbus/rgbkbd/dbus-constants.h`, which is not in
//! the source tree. Its five names are the ones that the C++ code uses, and
//! [`RgbKeyboardCapabilities`] has them without numbers. The C++ converts the
//! value to [`RgbKeyboardCapabilityType`] by its integer value. The port maps
//! each name to the histogram value with the same name. The two agree if the
//! dbus constants have the values of the histogram enum, as the header comment
//! of the C++ requires, but that header cannot be compared here.

use chromium_base::metrics::Histograms;

/// `kRgbKeyboardHistogramPrefix`.
pub const RGB_KEYBOARD_HISTOGRAM_PREFIX: &str = "ChromeOS.RgbKeyboard.";
/// `kRgbKeyboardCapabilityTypeHistogramName`.
pub const RGB_KEYBOARD_CAPABILITY_TYPE_HISTOGRAM_NAME: &str =
    "ChromeOS.RgbKeyboard.RgbKeyboardCapabilityType";

/// `ash::rgb_keyboard::metrics::RgbKeyboardCapabilityType`. The enums are used
/// in histograms, so do not renumber the entries.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RgbKeyboardCapabilityType {
    None = 0,
    IndividualKey = 1,
    FourZoneFortyLed = 2,
    FourZoneTwelveLed = 3,
    FourZoneFourLed = 4,
}

impl RgbKeyboardCapabilityType {
    /// `RgbKeyboardCapabilityType::kMaxValue`.
    pub const MAX_VALUE: Self = Self::FourZoneFourLed;
}

/// `ash::rgb_keyboard::metrics::RgbKeyboardBacklightChangeType`.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RgbKeyboardBacklightChangeType {
    StaticBackgroundColorChanged = 0,
    RainbowModeSelected = 1,
    StaticZoneColorChanged = 2,
}

impl RgbKeyboardBacklightChangeType {
    /// `RgbKeyboardBacklightChangeType::kMaxValue`.
    pub const MAX_VALUE: Self = Self::StaticZoneColorChanged;
}

/// `rgbkbd::RgbKeyboardCapabilities`, without the numbers of the dbus constants,
/// which are not in the tree. See the module documentation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RgbKeyboardCapabilities {
    None,
    IndividualKey,
    FourZoneFortyLed,
    FourZoneTwelveLed,
    FourZoneFourLed,
}

/// `GetCapabilityTypeStr()`: the name of the capabilities, as it appears in
/// the histogram names.
///
/// # Panics
///
/// Panics for [`RgbKeyboardCapabilities::None`], as the C++ `NOTREACHED()` does.
pub fn get_capability_type_str(capabilities: RgbKeyboardCapabilities) -> &'static str {
    match capabilities {
        RgbKeyboardCapabilities::None => panic!("NOTREACHED: no capabilities"),
        RgbKeyboardCapabilities::FourZoneFortyLed => "FourZoneFortyLed",
        RgbKeyboardCapabilities::IndividualKey => "IndividualKey",
        RgbKeyboardCapabilities::FourZoneTwelveLed => "FourZoneTwelveLed",
        RgbKeyboardCapabilities::FourZoneFourLed => "FourZoneFourLed",
    }
}

/// The histogram value of `capabilities`, which the C++ converts by integer
/// value. Each name maps to the value with the same name.
fn capability_type(capabilities: RgbKeyboardCapabilities) -> RgbKeyboardCapabilityType {
    match capabilities {
        RgbKeyboardCapabilities::None => RgbKeyboardCapabilityType::None,
        RgbKeyboardCapabilities::IndividualKey => RgbKeyboardCapabilityType::IndividualKey,
        RgbKeyboardCapabilities::FourZoneFortyLed => RgbKeyboardCapabilityType::FourZoneFortyLed,
        RgbKeyboardCapabilities::FourZoneTwelveLed => RgbKeyboardCapabilityType::FourZoneTwelveLed,
        RgbKeyboardCapabilities::FourZoneFourLed => RgbKeyboardCapabilityType::FourZoneFourLed,
    }
}

/// `EmitRgbKeyboardCapabilityType()`: records the capabilities.
pub fn emit_rgb_keyboard_capability_type(
    histograms: &Histograms,
    capabilities: RgbKeyboardCapabilities,
) {
    histograms.record(
        RGB_KEYBOARD_CAPABILITY_TYPE_HISTOGRAM_NAME,
        capability_type(capabilities) as i64,
    );
}

/// `EmitRgbBacklightChangeType()`: records the change, in the histogram of the
/// capabilities.
///
/// # Panics
///
/// Panics for [`RgbKeyboardCapabilities::None`], as [`get_capability_type_str`]
/// does.
pub fn emit_rgb_backlight_change_type(
    histograms: &Histograms,
    change_type: RgbKeyboardBacklightChangeType,
    capabilities: RgbKeyboardCapabilities,
) {
    let name = format!(
        "{RGB_KEYBOARD_HISTOGRAM_PREFIX}{}",
        get_capability_type_str(capabilities)
    );
    histograms.record(&name, change_type as i64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_names() {
        assert_eq!(
            "FourZoneFortyLed",
            get_capability_type_str(RgbKeyboardCapabilities::FourZoneFortyLed)
        );
        assert_eq!(
            "IndividualKey",
            get_capability_type_str(RgbKeyboardCapabilities::IndividualKey)
        );
        assert_eq!(
            "FourZoneTwelveLed",
            get_capability_type_str(RgbKeyboardCapabilities::FourZoneTwelveLed)
        );
        assert_eq!(
            "FourZoneFourLed",
            get_capability_type_str(RgbKeyboardCapabilities::FourZoneFourLed)
        );
    }

    #[test]
    #[should_panic(expected = "NOTREACHED")]
    fn capability_none_is_not_reached() {
        let _ = get_capability_type_str(RgbKeyboardCapabilities::None);
    }

    #[test]
    fn emits_capability_type() {
        let histograms = Histograms::default();
        emit_rgb_keyboard_capability_type(&histograms, RgbKeyboardCapabilities::FourZoneTwelveLed);
        emit_rgb_keyboard_capability_type(&histograms, RgbKeyboardCapabilities::None);
        assert_eq!(
            vec![3, 0],
            histograms.samples(RGB_KEYBOARD_CAPABILITY_TYPE_HISTOGRAM_NAME)
        );
    }

    #[test]
    fn emits_backlight_change_type_per_capabilities() {
        let histograms = Histograms::default();
        emit_rgb_backlight_change_type(
            &histograms,
            RgbKeyboardBacklightChangeType::RainbowModeSelected,
            RgbKeyboardCapabilities::IndividualKey,
        );
        emit_rgb_backlight_change_type(
            &histograms,
            RgbKeyboardBacklightChangeType::StaticZoneColorChanged,
            RgbKeyboardCapabilities::IndividualKey,
        );
        assert_eq!(
            vec![1, 2],
            histograms.samples("ChromeOS.RgbKeyboard.IndividualKey")
        );
        assert_eq!(0, histograms.total("ChromeOS.RgbKeyboard.FourZoneFourLed"));
    }

    #[test]
    fn max_values() {
        assert_eq!(4, RgbKeyboardCapabilityType::MAX_VALUE as i32);
        assert_eq!(2, RgbKeyboardBacklightChangeType::MAX_VALUE as i32);
    }
}
