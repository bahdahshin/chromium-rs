// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/feedback/public/feedback_source.h`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackSource {
    ArcApp = 0,
    Ash = 1,
    BrowserCommand = 2,
    MdSettingsAboutPage = 3,
    ProfileErrorDialog = 5,
    SadTabPage = 6,
    Assistant = 8,
    MediaApp = 10,
    HelpApp = 11,
    NetworkHealthPage = 13,
    CameraApp = 15,
    ChromeLabs = 17,
    QuickAnswers = 19,
    ConnectivityDiagnostics = 21,
    ProjectorApp = 22,
    FilesApp = 24,
    ChannelIndicator = 25,
    Launcher = 26,
    SettingsPerformancePage = 27,
    QuickOffice = 28,
    OsSettingsSearch = 29,
    AutofillContextMenu = 30,
    WindowLayoutMenu = 32,
    PriceInsights = 33,
    CookieControls = 34,
    GameDashboard = 35,
    LensOverlay = 36,
    Login = 37,
    Ai = 38,
    Overview = 40,
    Borealis = 43,
    Sunfish = 44,
    BocaApp = 45,
    SplitView = 47,
    VerticalTabs = 48,
    OnDeviceAI = 49,
    Omnibox = 50,
    ReadingMode = 51,
    OmniboxEverywhere = 52,
    ContextualTasks = 53,
}

/// `kFeedbackSourceCount`: the number of sources.
pub const FEEDBACK_SOURCE_COUNT: i32 = 54;
