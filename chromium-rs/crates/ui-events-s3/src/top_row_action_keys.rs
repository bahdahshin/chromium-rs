// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/events/ash/top_row_action_keys.h` and `.cc`.

/// `ui::TopRowActionKey`. The values are the positions of the entries of the
/// C++ `TOP_ROW_ACTION_KEYS` list, counted from zero. The histogram enum
/// `KeyboardTopRowActionKeys` of `tools/metrics/histograms/enums.xml` is not in
/// the source tree, so the values were not compared with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum TopRowActionKey {
    None = 0,
    Unknown,
    Back,
    Forward,
    Refresh,
    Fullscreen,
    Overview,
    Screenshot,
    ScreenBrightnessDown,
    ScreenBrightnessUp,
    MicrophoneMute,
    VolumeMute,
    VolumeDown,
    VolumeUp,
    KeyboardBacklightToggle,
    KeyboardBacklightDown,
    KeyboardBacklightUp,
    NextTrack,
    PreviousTrack,
    PlayPause,
    AllApplications,
    EmojiPicker,
    Dictation,
    PrivacyScreenToggle,
    Accessibility,
    DoNotDisturb,
}

impl TopRowActionKey {
    /// `TopRowActionKey::kMaxValue`.
    pub const MAX_VALUE: TopRowActionKey = TopRowActionKey::DoNotDisturb;
}

/// `ui::GetTopRowActionKeyName`: the name of the enum entry, as the C++
/// `#action` stringizing gives it.
pub fn get_top_row_action_key_name(action: TopRowActionKey) -> &'static str {
    match action {
        TopRowActionKey::None => "None",
        TopRowActionKey::Unknown => "Unknown",
        TopRowActionKey::Back => "Back",
        TopRowActionKey::Forward => "Forward",
        TopRowActionKey::Refresh => "Refresh",
        TopRowActionKey::Fullscreen => "Fullscreen",
        TopRowActionKey::Overview => "Overview",
        TopRowActionKey::Screenshot => "Screenshot",
        TopRowActionKey::ScreenBrightnessDown => "ScreenBrightnessDown",
        TopRowActionKey::ScreenBrightnessUp => "ScreenBrightnessUp",
        TopRowActionKey::MicrophoneMute => "MicrophoneMute",
        TopRowActionKey::VolumeMute => "VolumeMute",
        TopRowActionKey::VolumeDown => "VolumeDown",
        TopRowActionKey::VolumeUp => "VolumeUp",
        TopRowActionKey::KeyboardBacklightToggle => "KeyboardBacklightToggle",
        TopRowActionKey::KeyboardBacklightDown => "KeyboardBacklightDown",
        TopRowActionKey::KeyboardBacklightUp => "KeyboardBacklightUp",
        TopRowActionKey::NextTrack => "NextTrack",
        TopRowActionKey::PreviousTrack => "PreviousTrack",
        TopRowActionKey::PlayPause => "PlayPause",
        TopRowActionKey::AllApplications => "AllApplications",
        TopRowActionKey::EmojiPicker => "EmojiPicker",
        TopRowActionKey::Dictation => "Dictation",
        TopRowActionKey::PrivacyScreenToggle => "PrivacyScreenToggle",
        TopRowActionKey::Accessibility => "Accessibility",
        TopRowActionKey::DoNotDisturb => "DoNotDisturb",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_entry_names() {
        assert_eq!(get_top_row_action_key_name(TopRowActionKey::None), "None");
        assert_eq!(
            get_top_row_action_key_name(TopRowActionKey::Dictation),
            "Dictation"
        );
        assert_eq!(
            get_top_row_action_key_name(TopRowActionKey::MAX_VALUE),
            "DoNotDisturb"
        );
    }

    /// Every entry of `TOP_ROW_ACTION_KEYS`, with its value and its name, in the
    /// order of the C++ list. The C++ test `CheckHistogramEnum` compares the same
    /// names with the histogram enum, which is not in the tree.
    #[test]
    fn every_entry_has_its_value_and_name() {
        let entries = [
            (TopRowActionKey::None, 0, "None"),
            (TopRowActionKey::Unknown, 1, "Unknown"),
            (TopRowActionKey::Back, 2, "Back"),
            (TopRowActionKey::Forward, 3, "Forward"),
            (TopRowActionKey::Refresh, 4, "Refresh"),
            (TopRowActionKey::Fullscreen, 5, "Fullscreen"),
            (TopRowActionKey::Overview, 6, "Overview"),
            (TopRowActionKey::Screenshot, 7, "Screenshot"),
            (
                TopRowActionKey::ScreenBrightnessDown,
                8,
                "ScreenBrightnessDown",
            ),
            (TopRowActionKey::ScreenBrightnessUp, 9, "ScreenBrightnessUp"),
            (TopRowActionKey::MicrophoneMute, 10, "MicrophoneMute"),
            (TopRowActionKey::VolumeMute, 11, "VolumeMute"),
            (TopRowActionKey::VolumeDown, 12, "VolumeDown"),
            (TopRowActionKey::VolumeUp, 13, "VolumeUp"),
            (
                TopRowActionKey::KeyboardBacklightToggle,
                14,
                "KeyboardBacklightToggle",
            ),
            (
                TopRowActionKey::KeyboardBacklightDown,
                15,
                "KeyboardBacklightDown",
            ),
            (
                TopRowActionKey::KeyboardBacklightUp,
                16,
                "KeyboardBacklightUp",
            ),
            (TopRowActionKey::NextTrack, 17, "NextTrack"),
            (TopRowActionKey::PreviousTrack, 18, "PreviousTrack"),
            (TopRowActionKey::PlayPause, 19, "PlayPause"),
            (TopRowActionKey::AllApplications, 20, "AllApplications"),
            (TopRowActionKey::EmojiPicker, 21, "EmojiPicker"),
            (TopRowActionKey::Dictation, 22, "Dictation"),
            (
                TopRowActionKey::PrivacyScreenToggle,
                23,
                "PrivacyScreenToggle",
            ),
            (TopRowActionKey::Accessibility, 24, "Accessibility"),
            (TopRowActionKey::DoNotDisturb, 25, "DoNotDisturb"),
        ];
        assert_eq!(entries.len(), 26);
        for (key, value, name) in entries {
            assert_eq!(key as i32, value);
            assert_eq!(get_top_row_action_key_name(key), name);
        }
    }

    #[test]
    fn values_follow_the_entry_order() {
        assert_eq!(TopRowActionKey::None as i32, 0);
        assert_eq!(TopRowActionKey::Unknown as i32, 1);
        assert_eq!(TopRowActionKey::Back as i32, 2);
        assert_eq!(TopRowActionKey::MAX_VALUE as i32, 25);
    }
}
