// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/segmentation_platform/embedder/home_modules/tips_manager/constants.h`
//! and `constants.cc`.

/// `TipIdentifier`: identifiers of the tips managed by the `TipsManager`. The
/// values are logged, so they are never renumbered or reused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TipIdentifier {
    /// An unknown tip.
    #[default]
    Unknown = 0,
    /// Tip promoting the Lens Search feature.
    LensSearch = 1,
    /// Tip promoting the Lens Shop feature.
    LensShop = 2,
    /// Tip promoting the Lens Translate feature.
    LensTranslate = 3,
    /// Tip about changing the address bar position.
    AddressBarPosition = 4,
    /// Tip encouraging users to save passwords.
    SavePasswords = 5,
    /// Tip promoting the autofill passwords feature.
    AutofillPasswords = 6,
    /// Tip promoting enhanced safe browsing.
    EnhancedSafeBrowsing = 7,
    /// Tip promoting NTP theme customization.
    NtpTheme = 8,
    /// Tip promoting tips notifications.
    TipsNotifications = 9,
    /// Tip promoting NTP customization.
    NtpCustomization = 10,
    /// Tip promoting Gemini in Chrome.
    Gemini = 11,
}

impl TipIdentifier {
    /// `TipIdentifier::kMaxValue`.
    pub const MAX_VALUE: TipIdentifier = TipIdentifier::Gemini;
}

/// `NameForTipIdentifier`: the name of `tip`.
pub fn name_for_tip_identifier(tip: TipIdentifier) -> String {
    let name = match tip {
        TipIdentifier::Unknown => "Unknown",
        TipIdentifier::LensSearch => "LensSearch",
        TipIdentifier::LensShop => "LensShop",
        TipIdentifier::LensTranslate => "LensTranslate",
        TipIdentifier::AddressBarPosition => "AddressBarPosition",
        TipIdentifier::SavePasswords => "SavePasswords",
        TipIdentifier::AutofillPasswords => "AutofillPasswords",
        TipIdentifier::EnhancedSafeBrowsing => "EnhancedSafeBrowsing",
        TipIdentifier::NtpTheme => "NTPTheme",
        TipIdentifier::TipsNotifications => "TipsNotifications",
        TipIdentifier::NtpCustomization => "NTPCustomization",
        TipIdentifier::Gemini => "Gemini",
    };
    name.to_string()
}

/// `TipIdentifierForName`: the tip with the name `name`, or `Unknown` if there
/// is none. The name is bytes from outside, so it is compared as bytes.
pub fn tip_identifier_for_name(name: &[u8]) -> TipIdentifier {
    match name {
        b"Unknown" => TipIdentifier::Unknown,
        b"LensSearch" => TipIdentifier::LensSearch,
        b"LensShop" => TipIdentifier::LensShop,
        b"LensTranslate" => TipIdentifier::LensTranslate,
        b"AddressBarPosition" => TipIdentifier::AddressBarPosition,
        b"SavePasswords" => TipIdentifier::SavePasswords,
        b"AutofillPasswords" => TipIdentifier::AutofillPasswords,
        b"EnhancedSafeBrowsing" => TipIdentifier::EnhancedSafeBrowsing,
        b"NTPTheme" => TipIdentifier::NtpTheme,
        b"TipsNotifications" => TipIdentifier::TipsNotifications,
        b"NTPCustomization" => TipIdentifier::NtpCustomization,
        b"Gemini" => TipIdentifier::Gemini,
        // Default to unknown if not found.
        _ => TipIdentifier::Unknown,
    }
}

/// `TipPresentationContext`: where a tip is shown. The values are logged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TipPresentationContext {
    /// An unknown presentation context.
    #[default]
    Unknown = 0,
    /// Tip shown within the Magic Stack on the Chrome iOS homepage.
    IosMagicStack = 1,
}

impl TipPresentationContext {
    /// `TipPresentationContext::kMaxValue`.
    pub const MAX_VALUE: TipPresentationContext = TipPresentationContext::IosMagicStack;
}

/// `NameForTipPresentationContext`: the name of `context`.
pub fn name_for_tip_presentation_context(context: TipPresentationContext) -> String {
    let name = match context {
        TipPresentationContext::Unknown => "Unknown",
        TipPresentationContext::IosMagicStack => "IOSMagicStack",
    };
    name.to_string()
}

/// The maximum number of times an ephemeral tips card can be visible to the
/// user.
pub const TIPS_EPHEMERAL_CARD_MODULE_MAX_IMPRESSION_COUNT: i32 = 3;

/// Key for the timestamp of the first time a signal was observed (a time).
pub const FIRST_OBSERVED_TIME: &str = "first_observed_time";

/// Key for the timestamp of the latest time a signal was observed (a time).
pub const LAST_OBSERVED_TIME: &str = "last_observed_time";

/// Key for the total number of times a signal has been observed (an int).
pub const TOTAL_OCCURRENCES: &str = "total_occurrences";

/// Dictionary pref that keeps the history of the signals notified to the tips
/// manager. Keys are signal names. Each value is a dictionary with
/// `first_observed_time`, `last_observed_time` and `total_occurrences`.
pub const TIPS_SIGNAL_HISTORY: &str = "segmentation_platform.tips.signal_history";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for tip in [
            TipIdentifier::Unknown,
            TipIdentifier::LensSearch,
            TipIdentifier::NtpTheme,
            TipIdentifier::NtpCustomization,
            TipIdentifier::Gemini,
        ] {
            let name = name_for_tip_identifier(tip);
            assert_eq!(tip_identifier_for_name(name.as_bytes()), tip);
        }
        assert_eq!(name_for_tip_identifier(TipIdentifier::NtpTheme), "NTPTheme");
    }

    #[test]
    fn unknown_names_give_unknown() {
        assert_eq!(tip_identifier_for_name(b"gemini"), TipIdentifier::Unknown);
        assert_eq!(tip_identifier_for_name(b""), TipIdentifier::Unknown);
        assert_eq!(
            tip_identifier_for_name(&[0xff, 0xfe]),
            TipIdentifier::Unknown
        );
    }

    #[test]
    fn presentation_context_name() {
        assert_eq!(
            name_for_tip_presentation_context(TipPresentationContext::IosMagicStack),
            "IOSMagicStack"
        );
        assert_eq!(
            TipPresentationContext::MAX_VALUE,
            TipPresentationContext::IosMagicStack
        );
        assert_eq!(TipIdentifier::MAX_VALUE as i32, 11);
    }
}
