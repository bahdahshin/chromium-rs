// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/ash/input_method/input_method_menu_manager.h` and
//! `.cc`.
//!
//! The C++ singleton is a `base::Singleton`, one per thread in this port: it is
//! a `thread_local!`, and `get_instance()` returns a handle to it.
//!
//! The observers are not owned, as in C++: the manager holds `Weak` references.
//! An observer that has been dropped is skipped.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chrome_browser_s18::input_method_menu_item::{InputMethodMenuItem, InputMethodMenuItemList};

/// `ui::ime::InputMethodMenuManager::Observer`.
pub trait InputMethodMenuManagerObserver {
    /// Called when the list of menu items is changed.
    fn input_method_menu_item_changed(&self, manager: &InputMethodMenuManager);
}

/// `ui::ime::InputMethodMenuManager`.
#[derive(Default)]
pub struct InputMethodMenuManager {
    /// Menu item list of the input method. This is set by extension IMEs.
    menu_list: RefCell<InputMethodMenuItemList>,
    /// Observers who will be notified when the menu changes.
    observers: RefCell<Vec<Weak<dyn InputMethodMenuManagerObserver>>>,
}

thread_local! {
    static INSTANCE: Rc<InputMethodMenuManager> = Rc::new(InputMethodMenuManager::default());
}

impl InputMethodMenuManager {
    /// `InputMethodMenuManager::GetInstance()`: the singleton of this thread.
    pub fn get_instance() -> Rc<InputMethodMenuManager> {
        INSTANCE.with(Rc::clone)
    }

    /// `AddObserver()`.
    pub fn add_observer(&self, observer: &Rc<dyn InputMethodMenuManagerObserver>) {
        self.observers.borrow_mut().push(Rc::downgrade(observer));
    }

    /// `RemoveObserver()`. Does nothing if the observer was not added.
    pub fn remove_observer(&self, observer: &Rc<dyn InputMethodMenuManagerObserver>) {
        let removed: Vec<Weak<dyn InputMethodMenuManagerObserver>> = {
            let mut observers = self.observers.borrow_mut();
            let mut removed = Vec::new();
            observers.retain(|weak| {
                let same = Weak::ptr_eq(weak, &Rc::downgrade(observer));
                if same {
                    removed.push(weak.clone());
                }
                !same
            });
            removed
        };
        // Dropped after the borrow ends, as dropping may run code.
        drop(removed);
    }

    /// `SetCurrentInputMethodMenuItemList()`: replaces the list and notifies the
    /// observers, in the order they were added.
    pub fn set_current_input_method_menu_item_list(&self, menu_list: InputMethodMenuItemList) {
        let old = std::mem::replace(&mut *self.menu_list.borrow_mut(), menu_list);
        drop(old);
        // The observers are collected first, so that they may call back in.
        let observers: Vec<Rc<dyn InputMethodMenuManagerObserver>> = self
            .observers
            .borrow()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for observer in observers {
            observer.input_method_menu_item_changed(self);
        }
    }

    /// `GetCurrentInputMethodMenuItemList()`.
    pub fn get_current_input_method_menu_item_list(&self) -> InputMethodMenuItemList {
        self.menu_list.borrow().clone()
    }

    /// `HasInputMethodMenuItemForKey()`: true if the key exists in the list.
    pub fn has_input_method_menu_item_for_key(&self, key: &str) -> bool {
        self.menu_list
            .borrow()
            .iter()
            .any(|item: &InputMethodMenuItem| item.key == key)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn test_get_singleton() {
        let first = InputMethodMenuManager::get_instance();
        let second = InputMethodMenuManager::get_instance();
        assert!(Rc::ptr_eq(&first, &second));
    }

    #[derive(Default)]
    struct MockObserver {
        input_method_menu_item_changed_count: Cell<i32>,
    }

    impl InputMethodMenuManagerObserver for MockObserver {
        fn input_method_menu_item_changed(&self, _manager: &InputMethodMenuManager) {
            self.input_method_menu_item_changed_count
                .set(self.input_method_menu_item_changed_count.get() + 1);
        }
    }

    /// `InputMethodMenuManagerStatefulTest`: the fixture adds the observer in
    /// `SetUp()` and removes it in `TearDown()`.
    struct Fixture {
        menu_manager: Rc<InputMethodMenuManager>,
        observer: Rc<MockObserver>,
        observer_dyn: Rc<dyn InputMethodMenuManagerObserver>,
    }

    impl Fixture {
        fn set_up() -> Self {
            let observer = Rc::new(MockObserver::default());
            let observer_dyn: Rc<dyn InputMethodMenuManagerObserver> = observer.clone();
            let menu_manager = InputMethodMenuManager::get_instance();
            menu_manager.add_observer(&observer_dyn);
            Self {
                menu_manager,
                observer,
                observer_dyn,
            }
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            self.menu_manager.remove_observer(&self.observer_dyn);
        }
    }

    #[test]
    fn add_and_observe() {
        let fixture = Fixture::set_up();
        assert_eq!(
            fixture.observer.input_method_menu_item_changed_count.get(),
            0
        );
        fixture
            .menu_manager
            .set_current_input_method_menu_item_list(InputMethodMenuItemList::new());
        assert_eq!(
            fixture.observer.input_method_menu_item_changed_count.get(),
            1
        );
    }

    #[test]
    fn add_and_check_exists() {
        let fixture = Fixture::set_up();
        let list = vec![
            InputMethodMenuItem::new("key1", "label1", false),
            InputMethodMenuItem::new("key2", "label2", false),
        ];
        fixture
            .menu_manager
            .set_current_input_method_menu_item_list(list);
        let current = fixture
            .menu_manager
            .get_current_input_method_menu_item_list();
        assert_eq!(current.len(), 2);
        assert_eq!(
            current
                .first()
                .map(InputMethodMenuItem::to_string_debug)
                .as_deref(),
            Some("key=key1, label=label1, is_selection_item_checked=0")
        );
        assert_eq!(
            current
                .get(1)
                .map(InputMethodMenuItem::to_string_debug)
                .as_deref(),
            Some("key=key2, label=label2, is_selection_item_checked=0")
        );

        assert!(fixture
            .menu_manager
            .has_input_method_menu_item_for_key("key1"));
        assert!(fixture
            .menu_manager
            .has_input_method_menu_item_for_key("key2"));
        assert!(!fixture
            .menu_manager
            .has_input_method_menu_item_for_key("key-not-exist"));
        // Restore the empty list for the other tests of this thread.
        fixture
            .menu_manager
            .set_current_input_method_menu_item_list(InputMethodMenuItemList::new());
    }
}
