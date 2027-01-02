// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ttc/core/warning_codes.{h,cc}`.

use std::fmt;

/// Problems that the user is warned about while a TTC session continues.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WarningCode {
    /// The system muted the default audio output, so the user cannot hear the
    /// model's replies.
    SpeakerMuted,
    /// The volume of the default audio output is so low that the user might not
    /// hear the model's replies.
    SpeakerVolumeLow,
    /// The tab that the session acts on now shows a page that TTC cannot read or
    /// act on. Not reported for crashed renderers or about:blank.
    PageRestricted,
    /// The system muted the microphone.
    SystemMicrophoneMuted,
}

/// `operator<<(std::ostream&, WarningCode)`: the name of the code.
impl fmt::Display for WarningCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            WarningCode::SpeakerMuted => "SpeakerMuted",
            WarningCode::SpeakerVolumeLow => "SpeakerVolumeLow",
            WarningCode::PageRestricted => "PageRestricted",
            WarningCode::SystemMicrophoneMuted => "SystemMicrophoneMuted",
        };
        f.write_str(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!("SpeakerMuted", WarningCode::SpeakerMuted.to_string());
        assert_eq!(
            "SpeakerVolumeLow",
            WarningCode::SpeakerVolumeLow.to_string()
        );
        assert_eq!("PageRestricted", WarningCode::PageRestricted.to_string());
        assert_eq!(
            "SystemMicrophoneMuted",
            WarningCode::SystemMicrophoneMuted.to_string()
        );
    }
}
