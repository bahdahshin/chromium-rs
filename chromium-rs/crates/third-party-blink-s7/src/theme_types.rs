// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/renderer/platform/theme_types.h`.
//!
//! `AppearanceValue` is the effective appearance that an element is rendered
//! with, as matched from its computed style. The header has no functions.

/// `AppearanceValue`.
///
/// `ComputedStyle::EffectiveAppearance()` returns a value other than `Auto`.
/// CSS `appearance` values do not match these one to one, since some values, such
/// as `SliderThumbHorizontal`, have no CSS equivalent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppearanceValue {
    None,
    Auto,
    Checkbox,
    Switch,
    Radio,
    Button,
    Listbox,
    MediaControl,
    Menulist,
    MenulistButton,
    Meter,
    ProgressBar,
    SearchField,
    TextField,
    TextArea,
    InnerSpinButton,
    MediaSlider,
    MediaSliderThumb,
    MediaVolumeSlider,
    MediaVolumeSliderThumb,
    PushButton,
    SquareButton,
    SliderHorizontal,
    SliderThumbHorizontal,
    SliderThumbVertical,
    SearchFieldCancelButton,
    SliderVertical,
    BaseSelect,
    Base,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_distinct() {
        assert_ne!(AppearanceValue::None, AppearanceValue::Auto);
        assert_ne!(AppearanceValue::Base, AppearanceValue::BaseSelect);
    }
}
