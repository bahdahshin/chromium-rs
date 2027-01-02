// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/enterprise/connectors/reporting/extension_actor_attribution_metrics.h`.
//! The constants and enums of the header; the enums keep the values that are
//! logged, so they are not renumbered.

/// `kExtensionActorTrackerClearedHistogram`.
pub const EXTENSION_ACTOR_TRACKER_CLEARED_HISTOGRAM: &str =
    "Enterprise.ExtensionActorAttribution.Tracker.Cleared";

/// `kExtensionActorLookupDownloadResultHistogram`.
pub const EXTENSION_ACTOR_LOOKUP_DOWNLOAD_RESULT_HISTOGRAM: &str =
    "Enterprise.ExtensionActorAttribution.Lookup.Download.Result3";

/// `kExtensionActorLookupWebContentsResultHistogram`.
pub const EXTENSION_ACTOR_LOOKUP_WEB_CONTENTS_RESULT_HISTOGRAM: &str =
    "Enterprise.ExtensionActorAttribution.Lookup.WebContents.Result";

/// `ExtensionActorClearReason`: why an active extension actor was cleared from
/// a tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtensionActorClearReason {
    /// The user interacted with the tab.
    UserInteraction = 0,
    /// A cross-document navigation not initiated by an extension committed.
    NonExtensionNavigation = 1,
    /// `ExtensionActorTracker::ClearActiveActor()` was called.
    Explicit = 2,
    /// A browser-initiated navigation not started by an extension (e.g. from the
    /// omnibox or bookmarks) began.
    BrowserInitiatedNavigation = 3,
}

impl ExtensionActorClearReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::BrowserInitiatedNavigation;
}

/// `ExtensionActorAttributionResult`: the outcome of looking up the extension
/// that is acting on a tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtensionActorAttributionResult {
    /// An extension was attributed, whether or not it is still installed.
    Attributed = 0,
    /// The tab has no active extension actor. This includes every tab in a
    /// profile for which `ExtensionActorTracker::IsEnabled()` is false.
    NoActor = 1,
}

impl ExtensionActorAttributionResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NoActor;
}

/// `ExtensionDownloadAttributionSignal`: the strongest signal identifying the
/// extension behind a download. Signals are checked in the order
/// `DownloadedByExtension`, `ExtensionRequestInitiator`, `DownloadActor`, and
/// the first match is recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtensionDownloadAttributionSignal {
    /// None of the signals below was present.
    None = 0,
    /// Started via the `chrome.downloads` API (`DownloadedByExtension`).
    DownloadedByExtension = 1,
    // 2 is deprecated. It was recorded for any download whose request initiator
    // was a `chrome-extension://` origin, including downloads started from
    // browser UI. `ExtensionRequestInitiator` replaces it.
    // 3 is deprecated. It was recorded when the originating tab had an active
    // extension actor at lookup time, which did not attribute the download.
    // `DownloadActor` replaces it.
    /// A navigation or renderer-initiated download whose request initiator is a
    /// `chrome-extension://` origin, e.g. an extension page navigated to the
    /// file. Reloads, back/forward navigations and the built-in PDF Viewer are not
    /// counted.
    ExtensionRequestInitiator = 4,
    /// A navigation or renderer-initiated download that was checked while an
    /// extension (other than the built-in PDF Viewer) was acting on the
    /// originating tab, e.g. the extension clicked a link on a web page.
    DownloadActor = 5,
}

impl ExtensionDownloadAttributionSignal {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::DownloadActor;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn histogram_names() {
        assert_eq!(
            EXTENSION_ACTOR_TRACKER_CLEARED_HISTOGRAM,
            "Enterprise.ExtensionActorAttribution.Tracker.Cleared"
        );
        assert_eq!(
            EXTENSION_ACTOR_LOOKUP_DOWNLOAD_RESULT_HISTOGRAM,
            "Enterprise.ExtensionActorAttribution.Lookup.Download.Result3"
        );
        assert_eq!(
            EXTENSION_ACTOR_LOOKUP_WEB_CONTENTS_RESULT_HISTOGRAM,
            "Enterprise.ExtensionActorAttribution.Lookup.WebContents.Result"
        );
    }

    #[test]
    fn logged_values_and_max_values() {
        assert_eq!(ExtensionActorClearReason::UserInteraction as i32, 0);
        assert_eq!(ExtensionActorClearReason::NonExtensionNavigation as i32, 1);
        assert_eq!(ExtensionActorClearReason::Explicit as i32, 2);
        assert_eq!(ExtensionActorClearReason::MAX_VALUE as i32, 3);
        assert_eq!(ExtensionActorAttributionResult::Attributed as i32, 0);
        assert_eq!(ExtensionActorAttributionResult::MAX_VALUE as i32, 1);
        assert_eq!(ExtensionDownloadAttributionSignal::None as i32, 0);
        assert_eq!(
            ExtensionDownloadAttributionSignal::DownloadedByExtension as i32,
            1
        );
        assert_eq!(
            ExtensionDownloadAttributionSignal::ExtensionRequestInitiator as i32,
            4
        );
        assert_eq!(ExtensionDownloadAttributionSignal::MAX_VALUE as i32, 5);
    }
}
