// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui::ViewProp`: a value stored per view and key.
//!
//! The C++ keeps the value as a `void*` that is never dereferenced here. It is
//! stored as an address (`usize`), so no pointer is dereferenced by this code.
//! The key is compared by its text, not by its address.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use ui_gfx_s1::native_ui_types::AcceleratedWidget;

/// The shared record of one view and key. It lives while a `ViewProp` holds it.
struct Data {
    view: AcceleratedWidget,
    key: &'static str,
    data: Cell<Option<usize>>,
}

thread_local! {
    /// The live records, by view and key. A record removes itself when it is
    /// dropped, as `~Data` does.
    static DATA_SET: RefCell<BTreeMap<(AcceleratedWidget, &'static str), Weak<Data>>> =
        const { RefCell::new(BTreeMap::new()) };
}

impl Data {
    /// Returns the record for the view and key. With `create` false, a record
    /// that does not exist gives `None`.
    fn get(view: AcceleratedWidget, key: &'static str, create: bool) -> Option<Rc<Data>> {
        DATA_SET.with(|set| {
            let mut set = set.borrow_mut();
            if let Some(existing) = set.get(&(view, key)).and_then(Weak::upgrade) {
                return Some(existing);
            }
            if !create {
                return None;
            }
            let data = Rc::new(Data {
                view,
                key,
                data: Cell::new(None),
            });
            set.insert((view, key), Rc::downgrade(&data));
            Some(data)
        })
    }
}

impl Drop for Data {
    fn drop(&mut self) {
        // Remove the entry only if it still refers to this record, as the C++
        // compares the pointers. A new record for the same pair has replaced
        // nothing yet, because a record is found again only while it is alive.
        let _ = DATA_SET.try_with(|set| {
            let mut set = set.borrow_mut();
            let key = (self.view, self.key);
            if set.get(&key).is_some_and(|w| w.strong_count() == 0) {
                set.remove(&key);
            }
        });
    }
}

/// Associates a value with a view and key until dropped.
pub struct ViewProp {
    data: Rc<Data>,
}

impl ViewProp {
    /// Sets the value of the view and key. If a `ViewProp` exists for the pair,
    /// `data` replaces its value.
    pub fn new(view: AcceleratedWidget, key: &'static str, data: usize) -> Self {
        let record = Data::get(view, key, true).unwrap_or_else(|| {
            // `create` is true, so a record is always returned.
            Rc::new(Data {
                view,
                key,
                data: Cell::new(None),
            })
        });
        record.data.set(Some(data));
        Self { data: record }
    }

    /// Returns the value of the view and key, or `None` if there is none.
    pub fn get_value(view: AcceleratedWidget, key: &'static str) -> Option<usize> {
        Data::get(view, key, false).and_then(|record| record.data.get())
    }

    /// Returns the key.
    pub fn key(&self) -> &'static str {
        self.data.key
    }
}

impl Drop for ViewProp {
    /// Clears the value, as removing the property does in the C++.
    fn drop(&mut self) {
        self.data.data.set(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY_A: &str = "ui::ViewPropTest::A";
    const KEY_B: &str = "ui::ViewPropTest::B";

    #[test]
    fn get_value_without_prop_is_none() {
        assert_eq!(None, ViewProp::get_value(101, KEY_A));
    }

    #[test]
    fn set_and_get() {
        let prop = ViewProp::new(102, KEY_A, 7);
        assert_eq!(Some(7), ViewProp::get_value(102, KEY_A));
        assert_eq!(KEY_A, prop.key());
        assert_eq!(None, ViewProp::get_value(102, KEY_B));
        assert_eq!(None, ViewProp::get_value(103, KEY_A));
    }

    #[test]
    fn second_prop_replaces_the_value() {
        let first = ViewProp::new(104, KEY_A, 1);
        let second = ViewProp::new(104, KEY_A, 2);
        assert_eq!(Some(2), ViewProp::get_value(104, KEY_A));
        drop(second);
        assert_eq!(None, ViewProp::get_value(104, KEY_A));
        drop(first);
    }

    #[test]
    fn dropping_clears_the_value() {
        {
            let _prop = ViewProp::new(105, KEY_B, 9);
            assert_eq!(Some(9), ViewProp::get_value(105, KEY_B));
        }
        assert_eq!(None, ViewProp::get_value(105, KEY_B));
    }

    /// `ViewPropTest.Basic`.
    #[test]
    fn basic() {
        let nv1: AcceleratedWidget = 1;
        let nv2: AcceleratedWidget = 2;
        let data1: usize = 11;
        let data2: usize = 12;
        let key1 = "key_1";
        let key2 = "key_2";

        // Initial value for a new view/key pair should be None.
        assert_eq!(None, ViewProp::get_value(nv1, key1));
        {
            // Register a value for a view/key pair.
            let _prop = ViewProp::new(nv1, key1, data1);
            assert_eq!(Some(data1), ViewProp::get_value(nv1, key1));
        }
        // The property fell out of scope, so the value should now be None.
        assert_eq!(None, ViewProp::get_value(nv1, key1));
        {
            // Register a value for a view/key pair.
            let mut v1 = Some(ViewProp::new(nv1, key1, data1));
            assert_eq!(Some(data1), ViewProp::get_value(nv1, key1));
            // Register a value for the same view/key pair.
            let v2 = ViewProp::new(nv1, key1, data2);
            // The new value should take over.
            assert_eq!(Some(data2), ViewProp::get_value(nv1, key1));
            // Null out the first ViewProp, which should clear the value.
            v1.take();
            assert_eq!(None, ViewProp::get_value(nv1, key1));
            drop(v2);
        }
        // The property fell out of scope, so the value should now be None.
        assert_eq!(None, ViewProp::get_value(nv1, key1));
        {
            // Register a value for a view/key pair.
            let mut v1 = Some(ViewProp::new(nv1, key1, data1));
            let mut v2 = Some(ViewProp::new(nv2, key2, data2));
            assert_eq!(Some(data1), ViewProp::get_value(nv1, key1));
            assert_eq!(Some(data2), ViewProp::get_value(nv2, key2));
            v1.take();
            assert_eq!(None, ViewProp::get_value(nv1, key1));
            assert_eq!(Some(data2), ViewProp::get_value(nv2, key2));
            v2.take();
            assert_eq!(None, ViewProp::get_value(nv1, key1));
            assert_eq!(None, ViewProp::get_value(nv2, key2));
        }
    }
}
