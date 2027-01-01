// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/public/cpp/tab_cluster/tab_cluster_ui_controller.h` and `.cc`: the list
//! of the tab items of a tab cluster.

use std::cell::{Ref, RefCell};
use std::rc::Rc;

use chromium_base::observers::ObserverList;

use super::tab_cluster_ui_item::TabClusterUIItem;

/// `ash::TabClusterUIController::Observer`.
pub trait TabClusterUIObserver {
    fn on_tab_item_added(&self, tab_item: &TabClusterUIItem);
    fn on_tab_item_updated(&self, tab_item: &TabClusterUIItem);
    fn on_tab_item_removed(&self, tab_item: &TabClusterUIItem);
}

/// `ash::TabClusterUIController`. The items are shared with their callers.
#[derive(Default)]
pub struct TabClusterUIController {
    tab_items: RefCell<Vec<Rc<TabClusterUIItem>>>,
    observers: ObserverList<dyn TabClusterUIObserver>,
}

fn position_of(items: &[Rc<TabClusterUIItem>], tab_item: &TabClusterUIItem) -> Option<usize> {
    items
        .iter()
        .position(|item| std::ptr::eq(Rc::as_ptr(item), tab_item))
}

impl TabClusterUIController {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `tab_item` and notifies the observers. Returns the handle of the item.
    pub fn add_tab_item(&self, tab_item: TabClusterUIItem) -> Rc<TabClusterUIItem> {
        let tab_item = Rc::new(tab_item);
        self.tab_items.borrow_mut().push(Rc::clone(&tab_item));
        self.observers
            .notify(|observer| observer.on_tab_item_added(&tab_item));
        tab_item
    }

    /// Notifies the observers that `tab_item` was updated.
    ///
    /// # Panics
    ///
    /// Debug builds check that the item is in the list, as the C++ DCHECK does.
    pub fn update_tab_item(&self, tab_item: &TabClusterUIItem) {
        debug_assert!(position_of(&self.tab_items.borrow(), tab_item).is_some());
        self.observers
            .notify(|observer| observer.on_tab_item_updated(tab_item));
    }

    /// Notifies the observers that `tab_item` is removed, then removes it. The
    /// observers run before the removal, as they may read the item. An item that
    /// is not in the list is not removed.
    pub fn remove_tab_item(&self, tab_item: &TabClusterUIItem) {
        if position_of(&self.tab_items.borrow(), tab_item).is_none() {
            debug_assert!(false, "the tab item is not in the list");
            return;
        }
        self.observers
            .notify(|observer| observer.on_tab_item_removed(tab_item));
        let mut items = self.tab_items.borrow_mut();
        if let Some(index) = position_of(&items, tab_item) {
            items.remove(index);
        }
    }

    /// Adds an observer.
    pub fn add_observer(&self, observer: &Rc<dyn TabClusterUIObserver>) {
        self.observers.add(observer);
    }

    /// Removes an observer.
    pub fn remove_observer(&self, observer: &Rc<dyn TabClusterUIObserver>) {
        self.observers.remove(observer);
    }

    /// The tab items, in the order they were added.
    pub fn tab_items(&self) -> Ref<'_, Vec<Rc<TabClusterUIItem>>> {
        self.tab_items.borrow()
    }
}
