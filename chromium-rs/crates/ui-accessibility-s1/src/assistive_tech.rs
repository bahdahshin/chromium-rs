// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/accessibility/platform/assistive_tech.h` and `.cc`.

/// The assistive technology that runs. The values are persisted to logs, so
/// they must not be renumbered and numeric values must never be reused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum AssistiveTech {
    /// No assistive technology.
    #[default]
    None = 0,
    /// Still waiting for the assistive technology to be computed, because some
    /// platforms scan modules and processes off-thread.
    Uninitialized = 1,
    ChromeVox = 2,
    Jaws = 3,
    Narrator = 4,
    Nvda = 5,
    Orca = 6,
    Supernova = 7,
    Talkback = 8,
    VoiceOver = 9,
    ZoomText = 10,
    Zdsr = 11,
    GenericScreenReader = 12,
    WinMagnifier = 13,
}

impl AssistiveTech {
    /// `kMaxValue` of the C++ enum.
    pub const MAX_VALUE: Self = Self::WinMagnifier;
}

/// Returns true if the given assistive tech is a screen reader.
///
/// `Uninitialized` and `None` count as not a screen reader, since some
/// platforms only learn which technology runs after expensive work.
pub fn is_screen_reader(assistive_tech: AssistiveTech) -> bool {
    match assistive_tech {
        AssistiveTech::Uninitialized | AssistiveTech::None => false,
        AssistiveTech::ChromeVox
        | AssistiveTech::Jaws
        | AssistiveTech::Narrator
        | AssistiveTech::Nvda
        | AssistiveTech::Orca
        | AssistiveTech::Supernova
        | AssistiveTech::Talkback
        | AssistiveTech::VoiceOver
        | AssistiveTech::Zdsr
        // ZoomText and Windows Magnifier are screen magnifiers with some
        // screen reader features, such as navigation by heading.
        | AssistiveTech::WinMagnifier
        | AssistiveTech::ZoomText
        | AssistiveTech::GenericScreenReader => true,
    }
}

/// Returns the name of the assistive technology, as it is written in logs.
pub fn get_assistive_tech_string(assistive_tech: AssistiveTech) -> &'static str {
    match assistive_tech {
        AssistiveTech::None => "None",
        AssistiveTech::Uninitialized => "Uninitialized",
        AssistiveTech::ChromeVox => "ChromeVox",
        AssistiveTech::Jaws => "Jaws",
        AssistiveTech::Narrator => "Narrator",
        AssistiveTech::Nvda => "Nvda",
        AssistiveTech::Orca => "Orca",
        AssistiveTech::Supernova => "Supernova",
        AssistiveTech::Talkback => "Talkback",
        AssistiveTech::VoiceOver => "VoiceOver",
        AssistiveTech::Zdsr => "Zdsr",
        AssistiveTech::WinMagnifier => "Magnifier",
        AssistiveTech::ZoomText => "ZoomText",
        AssistiveTech::GenericScreenReader => "GenericScreenReader",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_persisted_numbers() {
        assert_eq!(AssistiveTech::None as i32, 0);
        assert_eq!(AssistiveTech::Uninitialized as i32, 1);
        assert_eq!(AssistiveTech::WinMagnifier as i32, 13);
        assert_eq!(AssistiveTech::MAX_VALUE, AssistiveTech::WinMagnifier);
    }

    #[test]
    fn screen_readers() {
        assert!(!is_screen_reader(AssistiveTech::None));
        assert!(!is_screen_reader(AssistiveTech::Uninitialized));
        assert!(is_screen_reader(AssistiveTech::ChromeVox));
        assert!(is_screen_reader(AssistiveTech::Nvda));
        assert!(is_screen_reader(AssistiveTech::WinMagnifier));
        assert!(is_screen_reader(AssistiveTech::ZoomText));
        assert!(is_screen_reader(AssistiveTech::GenericScreenReader));
    }

    #[test]
    fn names() {
        assert_eq!(get_assistive_tech_string(AssistiveTech::None), "None");
        assert_eq!(
            get_assistive_tech_string(AssistiveTech::WinMagnifier),
            "Magnifier"
        );
        assert_eq!(
            get_assistive_tech_string(AssistiveTech::VoiceOver),
            "VoiceOver"
        );
        assert_eq!(
            get_assistive_tech_string(AssistiveTech::GenericScreenReader),
            "GenericScreenReader"
        );
    }
}
