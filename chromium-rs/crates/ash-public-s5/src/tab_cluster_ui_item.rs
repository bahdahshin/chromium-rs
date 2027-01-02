// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/tab_cluster/tab_cluster_ui_item.h` and `.cc`: one tab of a
//! tab cluster, with its current and previous information.

use std::cell::{Ref, RefCell};
use std::rc::Weak;

/// `aura::Window`, which is outside this slice. The C++ `raw_ptr` is a `Weak`
/// here, since the window is not owned by the tab item.
pub trait AuraWindow {}

/// `ash::TabClusterUIItem::Info`.
#[derive(Clone, Default)]
pub struct TabClusterUIItemInfo {
    /// The tab title.
    pub title: String,
    /// The url or source link of a tab.
    pub source: String,
    /// The browser window that holds the tab's contents.
    pub browser_window: Option<Weak<dyn AuraWindow>>,
    pub is_loading: bool,
}

/// `ash::TabClusterUIItem`.
#[derive(Default)]
pub struct TabClusterUIItem {
    /// Current tab item info.
    current_info: RefCell<TabClusterUIItemInfo>,
    /// The last replaced tab item info.
    old_info: RefCell<TabClusterUIItemInfo>,
}

impl TabClusterUIItem {
    /// `TabClusterUIItem()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `TabClusterUIItem(const Info&)`: calls [`Self::init`].
    pub fn with_info(info: TabClusterUIItemInfo) -> Self {
        let item = Self::new();
        item.init(info);
        item
    }

    /// Loads `info`. The current info becomes the old info.
    pub fn init(&self, info: TabClusterUIItemInfo) {
        let previous = self.current_info.replace(info);
        *self.old_info.borrow_mut() = previous;
    }

    /// The current info.
    pub fn current_info(&self) -> Ref<'_, TabClusterUIItemInfo> {
        self.current_info.borrow()
    }

    /// The info that was replaced by the last `init`.
    pub fn old_info(&self) -> Ref<'_, TabClusterUIItemInfo> {
        self.old_info.borrow()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_moves_the_current_info_to_old_info() {
        let item = TabClusterUIItem::new();
        item.init(TabClusterUIItemInfo {
            title: "a".into(),
            ..Default::default()
        });
        assert_eq!(item.current_info().title, "a");
        assert_eq!(item.old_info().title, "");
        item.init(TabClusterUIItemInfo {
            title: "b".into(),
            ..Default::default()
        });
        assert_eq!(item.current_info().title, "b");
        assert_eq!(item.old_info().title, "a");
    }

    #[test]
    fn constructor_with_info_loads_it() {
        let item = TabClusterUIItem::with_info(TabClusterUIItemInfo {
            source: "https://a.example/".into(),
            is_loading: true,
            ..Default::default()
        });
        assert_eq!(item.current_info().source, "https://a.example/");
        assert!(item.current_info().is_loading);
        assert_eq!(item.old_info().source, "");
    }
}
