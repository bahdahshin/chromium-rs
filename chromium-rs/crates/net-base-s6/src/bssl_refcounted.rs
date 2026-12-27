// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/bssl_refcounted.h` and `net/base/bssl_refcounted.cc`.
//!
//! `BsslRefcounted<T>` owns a BoringSSL object. Copying it takes another
//! reference through `bssl::UpRef`. Here that is the [`BsslUpRef`] trait, which
//! the caller implements for the BoringSSL types (`SSL_ECH_KEYS`,
//! `CRYPTO_BUFFER`), because the BoringSSL bindings are not in the tree.

/// The reference count of a BoringSSL object, as `bssl::UpRef` takes it.
pub trait BsslUpRef: Sized {
    /// Returns a new owning handle to the same object, and counts the new
    /// reference, as `bssl::UpRef(const UniquePtr<T>&)` does.
    fn up_ref(&self) -> Self;
}

/// `net::BsslRefcounted<T>`: an owning, reference-counted handle to a
/// BoringSSL object. An empty handle holds no object.
#[derive(Debug)]
pub struct BsslRefcounted<T: BsslUpRef> {
    ptr: Option<T>,
}

impl<T: BsslUpRef> BsslRefcounted<T> {
    /// `BsslRefcounted()`: an empty handle.
    pub fn new() -> Self {
        Self { ptr: None }
    }

    /// `BsslRefcounted(bssl::UniquePtr<T> ptr)`: takes ownership of `ptr`.
    pub fn from_unique(ptr: Option<T>) -> Self {
        Self { ptr }
    }

    /// `get()`: the object, or `None` for an empty handle.
    pub fn get(&self) -> Option<&T> {
        self.ptr.as_ref()
    }

    /// `explicit operator bool()`: true if the handle holds an object.
    pub fn is_set(&self) -> bool {
        self.ptr.is_some()
    }

    /// `reset(T* ptr)`: releases the current object and takes ownership of
    /// `ptr`. The old object is released when the old value is dropped.
    pub fn reset(&mut self, ptr: Option<T>) {
        self.ptr = ptr;
    }
}

impl<T: BsslUpRef> Default for BsslRefcounted<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: BsslUpRef> From<Option<T>> for BsslRefcounted<T> {
    /// The implicit conversion from `bssl::UniquePtr<T>`.
    fn from(ptr: Option<T>) -> Self {
        Self::from_unique(ptr)
    }
}

impl<T: BsslUpRef> Clone for BsslRefcounted<T> {
    /// The copy constructor: takes a reference to the same object. An empty
    /// handle stays empty, and the trait is not called for it.
    fn clone(&self) -> Self {
        Self {
            ptr: self.ptr.as_ref().map(BsslUpRef::up_ref),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    /// A counted object: `up_ref` increments and dropping decrements.
    struct Counted {
        count: Rc<Cell<u32>>,
    }

    impl Counted {
        fn new(count: &Rc<Cell<u32>>) -> Self {
            count.set(count.get() + 1);
            Self {
                count: Rc::clone(count),
            }
        }
    }

    impl BsslUpRef for Counted {
        fn up_ref(&self) -> Self {
            Counted::new(&self.count)
        }
    }

    impl Drop for Counted {
        fn drop(&mut self) {
            self.count.set(self.count.get() - 1);
        }
    }

    #[test]
    fn default_is_empty() {
        let handle: BsslRefcounted<Counted> = BsslRefcounted::new();
        assert!(!handle.is_set());
        assert!(handle.get().is_none());
    }

    #[test]
    fn copy_takes_a_reference_and_drop_releases_it() {
        let count = Rc::new(Cell::new(0));
        let handle = BsslRefcounted::from_unique(Some(Counted::new(&count)));
        assert_eq!(count.get(), 1);
        let copy = handle.clone();
        assert_eq!(count.get(), 2);
        assert!(copy.is_set());
        drop(copy);
        assert_eq!(count.get(), 1);
        drop(handle);
        assert_eq!(count.get(), 0);
    }

    #[test]
    fn copy_of_empty_handle_does_not_count() {
        let handle: BsslRefcounted<Counted> = BsslRefcounted::default();
        let copy = handle.clone();
        assert!(!copy.is_set());
    }

    #[test]
    fn reset_releases_old_object() {
        let count = Rc::new(Cell::new(0));
        let mut handle = BsslRefcounted::from(Some(Counted::new(&count)));
        handle.reset(Some(Counted::new(&count)));
        assert_eq!(count.get(), 1);
        handle.reset(None);
        assert_eq!(count.get(), 0);
        assert!(!handle.is_set());
    }
}
