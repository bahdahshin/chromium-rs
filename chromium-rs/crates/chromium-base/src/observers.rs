// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::ObserverList` and `base::RepeatingCallbackList`.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// `base::ObserverList<T>`. Observers are held weakly: a dropped one is skipped.
pub struct ObserverList<T: ?Sized>(RefCell<Vec<Weak<T>>>);

impl<T: ?Sized> Default for ObserverList<T> {
    fn default() -> Self {
        Self(RefCell::default())
    }
}

fn same<T: ?Sized>(a: &Weak<T>, b: &Rc<T>) -> bool {
    std::ptr::addr_eq(a.as_ptr(), Rc::as_ptr(b))
}

impl<T: ?Sized> ObserverList<T> {
    /// Adding an observer again has no effect.
    pub fn add(&self, observer: &Rc<T>) {
        if !self.has(observer) {
            self.0.borrow_mut().push(Rc::downgrade(observer));
        }
    }
    pub fn remove(&self, observer: &Rc<T>) {
        self.0.borrow_mut().retain(|o| !same(o, observer));
    }
    pub fn has(&self, observer: &Rc<T>) -> bool {
        self.0.borrow().iter().any(|o| same(o, observer))
    }
    pub fn is_empty(&self) -> bool {
        self.0.borrow().iter().all(|o| o.strong_count() == 0)
    }
    /// Calls `call` for each observer, in the order they were added. Ones added
    /// meanwhile are called too, and ones removed meanwhile are not, as in C++.
    pub fn notify(&self, mut call: impl FnMut(&T)) {
        self.0.borrow_mut().retain(|o| o.strong_count() > 0);
        let mut called: Vec<Rc<T>> = Vec::new();
        loop {
            let next = self.0.borrow().iter().filter_map(Weak::upgrade).find(|o| {
                !called
                    .iter()
                    .any(|c| std::ptr::addr_eq(Rc::as_ptr(c), Rc::as_ptr(o)))
            });
            let Some(observer) = next else { return };
            called.push(observer.clone());
            call(&observer);
        }
    }
}

type Entry<A> = (u64, Rc<dyn Fn(&A)>);
struct Callbacks<A: ?Sized> {
    next: Cell<u64>,
    entries: RefCell<Vec<Entry<A>>>,
}

/// `base::RepeatingCallbackList<void(A)>`.
pub struct CallbackList<A: ?Sized + 'static>(Rc<Callbacks<A>>);

/// `base::CallbackListSubscription`: the callback is removed when this is dropped.
#[must_use]
pub struct Subscription(Option<Box<dyn FnOnce()>>);

impl Drop for Subscription {
    fn drop(&mut self) {
        if let Some(remove) = self.0.take() {
            remove();
        }
    }
}

impl<A: ?Sized + 'static> Default for CallbackList<A> {
    fn default() -> Self {
        Self(Rc::new(Callbacks {
            next: Cell::new(0),
            entries: RefCell::default(),
        }))
    }
}

impl<A: ?Sized + 'static> CallbackList<A> {
    pub fn add(&self, callback: impl Fn(&A) + 'static) -> Subscription {
        let id = self.0.next.get();
        self.0.next.set(id + 1);
        self.0.entries.borrow_mut().push((id, Rc::new(callback)));
        let list = Rc::downgrade(&self.0);
        Subscription(Some(Box::new(move || {
            if let Some(list) = list.upgrade() {
                // Dropped after the borrow ends, since dropping can use the list.
                let removed: Vec<_> = {
                    let mut entries = list.entries.borrow_mut();
                    entries.extract_if(.., |entry| entry.0 == id).collect()
                };
                drop(removed);
            }
        })))
    }
    pub fn is_empty(&self) -> bool {
        self.0.entries.borrow().is_empty()
    }
    /// Callbacks added meanwhile are not called, and ones removed are not either.
    pub fn notify(&self, argument: &A) {
        let ids: Vec<u64> = self.0.entries.borrow().iter().map(|e| e.0).collect();
        for id in ids {
            let callback = {
                let entries = self.0.entries.borrow();
                entries.iter().find(|e| e.0 == id).map(|e| e.1.clone())
            };
            if let Some(callback) = callback {
                callback(argument);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observers_can_change_the_list() {
        let list = ObserverList::<Cell<i32>>::default();
        let (a, b, c) = (
            Rc::new(Cell::new(0)),
            Rc::new(Cell::new(0)),
            Rc::new(Cell::new(0)),
        );
        list.add(&a);
        list.add(&a);
        list.add(&b);
        let mut calls = 0;
        list.notify(|o| {
            o.set(o.get() + 1);
            calls += 1;
            list.remove(&b);
            list.add(&c);
        });
        assert_eq!((2, 1, 0, 1), (calls, a.get(), b.get(), c.get()));
        assert!(list.has(&a) && !list.has(&b));
        drop((a, c));
        assert!(list.is_empty());
    }

    #[test]
    fn subscriptions_end_when_dropped() {
        let list = CallbackList::<i32>::default();
        let sum = Rc::new(Cell::new(0));
        let add = |times: i32| {
            let sum = sum.clone();
            move |n: &i32| sum.set(sum.get() + n * times)
        };
        let first = list.add(add(1));
        let second = list.add(add(10));
        list.notify(&2);
        assert_eq!(22, sum.get());
        drop(first);
        list.notify(&1);
        assert_eq!(32, sum.get());
        drop(second);
        assert!(list.is_empty());
    }
}
