// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/performance_controls/tab_list_model.{h,cc}`.
//!
//! The C++ class holds `resource_attribution::PageContext` values. Here the
//! element type is a parameter `P`, so the class does not depend on the
//! resource attribution crate.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `TabListModel::Observer`.
pub trait TabListModelObserver {
    /// Called immediately after the tab count changes.
    fn on_tab_count_changed(&self, _count: i32) {}
}

/// `TabListModel`.
pub struct TabListModel<P> {
    page_contexts: Vec<P>,
    tab_list_model_observers: ObserverList<dyn TabListModelObserver>,
}

/// The C++ `int` count. A list that has more than `i32::MAX` entries is not
/// possible in practice; the count saturates there.
fn count_as_i32(len: usize) -> i32 {
    i32::try_from(len).unwrap_or(i32::MAX)
}

impl<P: Clone + PartialEq> TabListModel<P> {
    /// Copies `page_contexts`.
    pub fn new(page_contexts: &[P]) -> Self {
        Self {
            page_contexts: page_contexts.to_vec(),
            tab_list_model_observers: ObserverList::default(),
        }
    }

    /// `AddObserver`. Adding an observer again has no effect.
    pub fn add_observer(&self, observer: &Rc<dyn TabListModelObserver>) {
        self.tab_list_model_observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn TabListModelObserver>) {
        self.tab_list_model_observers.remove(observer);
    }

    /// `RemovePageContext`. Removes the first entry equal to `tab`. If there
    /// was one, the observers are told the new count, in the order they were
    /// added.
    pub fn remove_page_context(&mut self, tab: &P) {
        if let Some(index) = self.page_contexts.iter().position(|p| p == tab) {
            self.page_contexts.remove(index);
            let count = count_as_i32(self.page_contexts.len());
            self.tab_list_model_observers
                .notify(|observer| observer.on_tab_count_changed(count));
        }
    }

    /// `page_contexts()`: a copy of the list.
    pub fn page_contexts(&self) -> Vec<P> {
        self.page_contexts.clone()
    }

    /// `count()`.
    pub fn count(&self) -> i32 {
        count_as_i32(self.page_contexts.len())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    struct Recorder {
        counts: RefCell<Vec<i32>>,
    }

    impl TabListModelObserver for Recorder {
        fn on_tab_count_changed(&self, count: i32) {
            self.counts.borrow_mut().push(count);
        }
    }

    #[test]
    fn counts_and_copies() {
        let model = TabListModel::new(&[1, 2, 3]);
        assert_eq!(model.count(), 3);
        assert_eq!(model.page_contexts(), vec![1, 2, 3]);
    }

    #[test]
    fn remove_page_context_notifies_observers() {
        let mut model = TabListModel::new(&[1, 2, 3]);
        let recorder = Rc::new(Recorder {
            counts: RefCell::new(Vec::new()),
        });
        let observer: Rc<dyn TabListModelObserver> = recorder.clone();
        model.add_observer(&observer);
        model.remove_page_context(&2);
        assert_eq!(model.page_contexts(), vec![1, 3]);
        assert_eq!(model.count(), 2);
        assert_eq!(*recorder.counts.borrow(), vec![2]);
    }

    #[test]
    fn remove_missing_page_context_does_not_notify() {
        let mut model = TabListModel::new(&[1, 2]);
        let recorder = Rc::new(Recorder {
            counts: RefCell::new(Vec::new()),
        });
        let observer: Rc<dyn TabListModelObserver> = recorder.clone();
        model.add_observer(&observer);
        model.remove_page_context(&9);
        assert_eq!(model.count(), 2);
        assert!(recorder.counts.borrow().is_empty());
    }

    #[test]
    fn removed_observer_is_not_notified() {
        let mut model = TabListModel::new(&[1, 2]);
        let recorder = Rc::new(Recorder {
            counts: RefCell::new(Vec::new()),
        });
        let observer: Rc<dyn TabListModelObserver> = recorder.clone();
        model.add_observer(&observer);
        model.remove_observer(&observer);
        model.remove_page_context(&1);
        assert!(recorder.counts.borrow().is_empty());
    }
}
