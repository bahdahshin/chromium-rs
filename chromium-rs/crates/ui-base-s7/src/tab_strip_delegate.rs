// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash::TabStripDelegate`: the tabs of the browser windows, for the Boca UI.

use chromium_base::time::TimeTicks;
use url_s2::gurl::GURL;

/// `ash::TabInfo`: the basic information of one tab.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TabInfo {
    /// The title, as UTF-16 code units.
    pub title: Vec<u16>,
    /// The URL of the tab.
    pub url: GURL,
    /// The URL of the favicon of the tab.
    pub favicon: GURL,
    /// The id of the tab.
    pub id: i32,
    /// When the tab was last accessed.
    pub last_access_timetick: TimeTicks,
}

/// `ash::TabStripDelegate`. The C++ window type is `aura::Window`, which is not
/// ported, so the window type is an associated type.
pub trait TabStripDelegate {
    /// The window type, which is `aura::Window*` in C++.
    type Window;

    /// `GetTabsListForWindow(window)`: the tabs of `window`.
    fn get_tabs_list_for_window(&self, window: &Self::Window) -> Vec<TabInfo>;
}

#[cfg(test)]
mod tests {
    use super::*;

    struct OneTab;

    impl TabStripDelegate for OneTab {
        type Window = u32;

        fn get_tabs_list_for_window(&self, window: &u32) -> Vec<TabInfo> {
            vec![TabInfo {
                id: *window as i32,
                ..TabInfo::default()
            }]
        }
    }

    #[test]
    fn the_delegate_lists_the_tabs_of_the_window() {
        let tabs = OneTab.get_tabs_list_for_window(&7);
        assert_eq!(tabs.len(), 1);
        assert_eq!(tabs[0].id, 7);
        assert!(tabs[0].title.is_empty());
    }
}
