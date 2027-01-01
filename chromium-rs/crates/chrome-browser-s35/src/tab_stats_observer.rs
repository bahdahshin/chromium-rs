// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/metrics/tab_stats/tab_stats_observer.h`.
//!
//! [`TabStatsObserver`] is an interface. Each method has an empty default body,
//! as the C++ virtual methods do. The C++ base class `base::CheckedObserver` is
//! not ported: the Rust observer is held by its owner, and the list that calls
//! it keeps only weak handles.
//!
//! The C++ `content::WebContents*` is the associated type
//! [`TabStatsObserver::WebContents`] here, so that the trait does not depend on
//! the content layer.

/// `metrics::TabStatsObserver`: handles window and tab events.
///
/// Methods take `&self`: observers are shared, so they keep their state in
/// cells, as the C++ observers do through their members.
///
/// It is not guaranteed that the tab-state methods are called before
/// [`TabStatsObserver::on_tab_removed`]. An observer that tracks the visible
/// tabs must check the contents it is given when `on_tab_removed` is called.
pub trait TabStatsObserver {
    /// `content::WebContents`: the type of the tabs.
    type WebContents: ?Sized;

    /// `OnWindowAdded()`.
    fn on_window_added(&self) {}

    /// `OnWindowRemoved()`.
    fn on_window_removed(&self) {}

    /// `OnTabAdded(web_contents)`.
    fn on_tab_added(&self, _web_contents: &Self::WebContents) {}

    /// `OnTabRemoved(web_contents)`.
    fn on_tab_removed(&self, _web_contents: &Self::WebContents) {}

    /// `OnTabReplaced(old_contents, new_contents)`.
    fn on_tab_replaced(
        &self,
        _old_contents: &Self::WebContents,
        _new_contents: &Self::WebContents,
    ) {
    }

    /// `OnPrimaryMainFrameNavigationCommitted(web_contents)`: called whenever a
    /// main frame navigation to a different document is committed.
    fn on_primary_main_frame_navigation_committed(&self, _web_contents: &Self::WebContents) {}

    /// `OnTabInteraction(web_contents)`: a direct user interaction with a tab.
    fn on_tab_interaction(&self, _web_contents: &Self::WebContents) {}

    /// `OnTabIsAudibleChanged(web_contents)`.
    fn on_tab_is_audible_changed(&self, _web_contents: &Self::WebContents) {}

    /// `OnTabVisibilityChanged(web_contents)`.
    fn on_tab_visibility_changed(&self, _web_contents: &Self::WebContents) {}

    /// `OnTabDiscarded(web_contents)`.
    fn on_tab_discarded(&self, _web_contents: &Self::WebContents) {}

    /// `OnMediaEffectivelyFullscreenChanged(web_contents, is_fullscreen)`.
    fn on_media_effectively_fullscreen_changed(
        &self,
        _web_contents: &Self::WebContents,
        _is_fullscreen: bool,
    ) {
    }

    /// `OnMediaDestroyed(web_contents)`. Called also for a fullscreen media,
    /// where `on_media_effectively_fullscreen_changed` may not be called.
    fn on_media_destroyed(&self, _web_contents: &Self::WebContents) {}

    /// `OnVideoStartedPlaying(web_contents)`: called when the first video player
    /// of the tab starts.
    fn on_video_started_playing(&self, _web_contents: &Self::WebContents) {}

    /// `OnVideoStoppedPlaying(web_contents)`: called when no video player of
    /// the tab is playing any more.
    fn on_video_stopped_playing(&self, _web_contents: &Self::WebContents) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An observer that overrides nothing.
    struct Silent;

    impl TabStatsObserver for Silent {
        type WebContents = u32;
    }

    #[test]
    fn default_methods_do_nothing() {
        let observer = Silent;
        observer.on_window_added();
        observer.on_window_removed();
        observer.on_tab_added(&1);
        observer.on_tab_removed(&1);
        observer.on_tab_replaced(&1, &2);
        observer.on_primary_main_frame_navigation_committed(&1);
        observer.on_tab_interaction(&1);
        observer.on_tab_is_audible_changed(&1);
        observer.on_tab_visibility_changed(&1);
        observer.on_tab_discarded(&1);
        observer.on_media_effectively_fullscreen_changed(&1, true);
        observer.on_media_destroyed(&1);
        observer.on_video_started_playing(&1);
        observer.on_video_stopped_playing(&1);
    }
}
