// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `vr::UiElementName` and `UiElementNameToString` of
//! `chrome/browser/vr/elements/ui_element_name.h`: stable identifiers of the
//! UI elements of the VR scene.

/// `vr::UiElementName`. The discriminants are the C++ values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum UiElementName {
    None = 0,
    Root,
    WebVrRoot,
    WebVrViewportAwareRoot,
    AudioCaptureIndicator,
    VideoCaptureIndicator,
    ScreenCaptureIndicator,
    LocationAccessIndicator,
    BluetoothConnectedIndicator,
    WebVrIndicatorTransience,
    WebVrIndicatorLayout,
    WebVrAudioCaptureIndicator,
    WebVrVideoCaptureIndicator,
    WebVrScreenCaptureIndicator,
    WebVrLocationAccessIndicator,
    WebVrBluetoothConnectedIndicator,
    WebVrFloor,
    WebVrTimeoutRoot,
    WebVrTimeoutSpinner,
    WebVrBackground,
    WebVrTimeoutMessage,
    WebVrTimeoutMessageLayout,
    WebVrTimeoutMessageIcon,
    WebVrTimeoutMessageText,
    WebVrTimeoutMessageButton,
    WebVrTimeoutMessageButtonText,
    WebXrExternalPromptNotification,
    UsbConnectedIndicator,
    WebXrUsbConnectedIndicator,
    MidiConnectedIndicator,
    WebXrMidiConnectedIndicator,
}

/// `kNumUiElementNames`: the number of entries of `UiElementName`.
pub const NUM_UI_ELEMENT_NAMES: usize = 31;

/// `vr::UiElementNameToString`: the C++ name of an element, with its `k` prefix.
pub fn ui_element_name_to_string(name: UiElementName) -> &'static str {
    match name {
        UiElementName::None => "kNone",
        UiElementName::Root => "kRoot",
        UiElementName::WebVrRoot => "kWebVrRoot",
        UiElementName::WebVrViewportAwareRoot => "kWebVrViewportAwareRoot",
        UiElementName::AudioCaptureIndicator => "kAudioCaptureIndicator",
        UiElementName::VideoCaptureIndicator => "kVideoCaptureIndicator",
        UiElementName::ScreenCaptureIndicator => "kScreenCaptureIndicator",
        UiElementName::LocationAccessIndicator => "kLocationAccessIndicator",
        UiElementName::BluetoothConnectedIndicator => "kBluetoothConnectedIndicator",
        UiElementName::WebVrIndicatorTransience => "kWebVrIndicatorTransience",
        UiElementName::WebVrIndicatorLayout => "kWebVrIndicatorLayout",
        UiElementName::WebVrAudioCaptureIndicator => "kWebVrAudioCaptureIndicator",
        UiElementName::WebVrVideoCaptureIndicator => "kWebVrVideoCaptureIndicator",
        UiElementName::WebVrScreenCaptureIndicator => "kWebVrScreenCaptureIndicator",
        UiElementName::WebVrLocationAccessIndicator => "kWebVrLocationAccessIndicator",
        UiElementName::WebVrBluetoothConnectedIndicator => "kWebVrBluetoothConnectedIndicator",
        UiElementName::WebVrFloor => "kWebVrFloor",
        UiElementName::WebVrTimeoutRoot => "kWebVrTimeoutRoot",
        UiElementName::WebVrTimeoutSpinner => "kWebVrTimeoutSpinner",
        UiElementName::WebVrBackground => "kWebVrBackground",
        UiElementName::WebVrTimeoutMessage => "kWebVrTimeoutMessage",
        UiElementName::WebVrTimeoutMessageLayout => "kWebVrTimeoutMessageLayout",
        UiElementName::WebVrTimeoutMessageIcon => "kWebVrTimeoutMessageIcon",
        UiElementName::WebVrTimeoutMessageText => "kWebVrTimeoutMessageText",
        UiElementName::WebVrTimeoutMessageButton => "kWebVrTimeoutMessageButton",
        UiElementName::WebVrTimeoutMessageButtonText => "kWebVrTimeoutMessageButtonText",
        UiElementName::WebXrExternalPromptNotification => "kWebXrExternalPromptNotification",
        UiElementName::UsbConnectedIndicator => "kUsbConnectedIndicator",
        UiElementName::WebXrUsbConnectedIndicator => "kWebXrUsbConnectedIndicator",
        UiElementName::MidiConnectedIndicator => "kMidiConnectedIndicator",
        UiElementName::WebXrMidiConnectedIndicator => "kWebXrMidiConnectedIndicator",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_the_cpp_names() {
        assert_eq!(ui_element_name_to_string(UiElementName::None), "kNone");
        assert_eq!(ui_element_name_to_string(UiElementName::Root), "kRoot");
        assert_eq!(
            ui_element_name_to_string(UiElementName::WebXrMidiConnectedIndicator),
            "kWebXrMidiConnectedIndicator"
        );
    }

    #[test]
    fn values_and_count_match_the_cpp_enum() {
        assert_eq!(UiElementName::None as usize, 0);
        assert_eq!(UiElementName::Root as usize, 1);
        assert_eq!(
            UiElementName::WebXrMidiConnectedIndicator as usize,
            NUM_UI_ELEMENT_NAMES - 1
        );
    }

    #[test]
    fn every_name_is_distinct() {
        let all = [
            UiElementName::None,
            UiElementName::Root,
            UiElementName::WebVrRoot,
            UiElementName::WebVrFloor,
            UiElementName::MidiConnectedIndicator,
        ];
        for (i, a) in all.iter().enumerate() {
            for b in all.iter().skip(i + 1) {
                assert_ne!(ui_element_name_to_string(*a), ui_element_name_to_string(*b));
            }
        }
    }
}
