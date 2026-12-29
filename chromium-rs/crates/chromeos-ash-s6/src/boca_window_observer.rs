// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/boca_window_observer.h`.
//!
//! Every method has an empty default, as in C++.

use components_feature_engagement_s1::session_id::SessionID;
use url_s2::gurl::GURL;

/// `ash::boca::BocaWindowObserver`.
pub trait BocaWindowObserver {
    /// `OnTabAdded`: notifies when new tabs are added.
    fn on_tab_added(&mut self, _active_tab_id: SessionID, _tab_id: SessionID, _url: &GURL) {}

    /// `OnTabRemoved`: notifies when tabs are removed.
    fn on_tab_removed(&mut self, _tab_id: SessionID) {}

    /// `OnActiveTabChanged`: the active tab changed. Only the basic tab title
    /// is sent, since the tab model cannot be used in this directory. The
    /// title is UTF-16, as `std::u16string` in C++.
    fn on_active_tab_changed(&mut self, _tab_title: &[u16]) {}

    /// `OnWindowTrackerCleanedup`: the window tracker was cleaned up.
    fn on_window_tracker_cleaned_up(&mut self) {}
}
