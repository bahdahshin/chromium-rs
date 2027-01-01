// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/lens/lens_overlay_invocation_source.h`: where a Lens overlay
//! was opened from. The values are recorded in histograms.

/// `lens::LensOverlayInvocationSource`. Value 25 is not used.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LensOverlayInvocationSource {
    AppMenu = 0,
    ContentAreaContextMenuPage = 1,
    ContentAreaContextMenuImage = 2,
    Toolbar = 3,
    FindInPage = 4,
    Omnibox = 5,
    LvfShutterButton = 6,
    LvfGallery = 7,
    ContextMenu = 8,
    OmniboxPageAction = 9,
    OmniboxContextualSuggestion = 10,
    HomeworkActionChip = 11,
    AiHub = 12,
    FrePromo = 13,
    ContentAreaContextMenuText = 14,
    ContentAreaContextMenuVideo = 15,
    NtpContextualQuery = 16,
    OmniboxContextualQuery = 17,
    ContextualTasksComposebox = 18,
    CobrowseToolbarButton = 19,
    CobrowsePinnedToolbarButton = 20,
    NtpActionChips = 21,
    AppBarAimButton = 22,
    OmniboxEverywhereComposebox = 23,
    OmniboxPopupButton = 24,
    SelectionSuggestion = 26,
    AppMenuAskGoogle = 27,
    ContentAreaContextMenuPageAskGoogle = 28,
}

impl LensOverlayInvocationSource {
    /// `kMaxValue`: the largest value of the enum.
    pub const MAX_VALUE: LensOverlayInvocationSource =
        LensOverlayInvocationSource::ContentAreaContextMenuPageAskGoogle;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values() {
        assert_eq!(LensOverlayInvocationSource::AppMenu as i32, 0);
        assert_eq!(LensOverlayInvocationSource::OmniboxPopupButton as i32, 24);
        assert_eq!(LensOverlayInvocationSource::SelectionSuggestion as i32, 26);
        assert_eq!(LensOverlayInvocationSource::MAX_VALUE as i32, 28);
    }
}
