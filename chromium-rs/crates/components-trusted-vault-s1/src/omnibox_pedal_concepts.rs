// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/actions/omnibox_pedal_concepts.h`.

/// `OmniboxPedalId`. The values are recorded in metrics: 34 is not used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum OmniboxPedalId {
    /// `NONE` in C++.
    NoPedal = 0,
    ClearBrowsingData = 1,
    ManagePasswords = 2,
    UpdateCreditCard = 3,
    LaunchIncognito = 4,
    Translate = 5,
    UpdateChrome = 6,
    RunChromeSafetyCheck = 7,
    ManageSecuritySettings = 8,
    ManageCookies = 9,
    ManageAddresses = 10,
    ManageSync = 11,
    ManageSiteSettings = 12,
    CreateGoogleDoc = 13,
    CreateGoogleSheet = 14,
    CreateGoogleSlide = 15,
    CreateGoogleCalendarEvent = 16,
    CreateGoogleSite = 17,
    CreateGoogleKeepNote = 18,
    CreateGoogleForm = 19,
    ComposeEmailInGmail = 20,
    SeeChromeTips = 21,
    ManageGoogleAccount = 22,
    ClearYoutubeHistory = 23,
    ChangeGooglePassword = 24,
    IncognitoClearBrowsingData = 25,
    CloseIncognitoWindows = 26,
    PlayChromeDinoGame = 27,
    FindMyPhone = 28,
    ManageGooglePrivacy = 29,
    ManageGoogleAdSettings = 30,
    ManageChromeSettings = 31,
    ManageChromeDownloads = 32,
    ViewChromeHistory = 33,
    ManageChromeAccessibility = 35,
    CustomizeChromeFonts = 36,
    ManageChromeThemes = 37,
    CustomizeSearchEngines = 38,
    ManageChromeOsAccessibility = 39,
    SetChromeAsDefaultBrowser = 40,
}

/// `OmniboxPedalId::TOTAL_COUNT`: one past the last value.
pub const OMNIBOX_PEDAL_ID_TOTAL_COUNT: i32 = 41;
