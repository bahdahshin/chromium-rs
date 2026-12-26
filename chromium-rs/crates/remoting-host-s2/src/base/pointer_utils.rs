// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/host/base/pointer_utils.h`.
//!
//! The C++ templates take the functions as non-type template parameters. Rust
//! has no stable function-pointer const parameters, so the functions are the
//! methods of a trait, and the type parameter selects them.

use std::marker::PhantomData;

/// A delete function for a type, selected at the type level.
///
/// The C++ `DeleteFunc<kDeleteFunction>` is a functor. Here the type `D`
/// implements [`DeleteFunction`].
pub trait DeleteFunction<T: ?Sized> {
    /// Deletes `ptr`.
    fn delete(ptr: *mut T);
}

/// The functor `DeleteFunc<kDeleteFunction>`. It holds no data.
pub struct DeleteFunc<D>(PhantomData<D>);

impl<D> Default for DeleteFunc<D> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<D> DeleteFunc<D> {
    /// `DeleteFunc::operator()`: calls the delete function on `ptr`.
    pub fn call<T: ?Sized>(&self, ptr: *mut T)
    where
        D: DeleteFunction<T>,
    {
        D::delete(ptr);
    }
}

/// The functions that a `CRefCounted` uses: `kRefFunc`, `kUnrefFunc`,
/// `kTakeFunc` and `kRefSinkFunc`.
pub trait RefCountOps<T> {
    /// `kRefFunc`: takes a pointer, increases the reference count, and returns
    /// the pointer.
    fn add_ref(ptr: *mut T) -> *mut T;

    /// `kUnrefFunc`: takes a pointer, decreases the reference count, and frees
    /// the object if the count is now zero.
    fn unref(ptr: *mut T);

    /// `kTakeFunc`: takes ownership of an existing reference, performing any
    /// action needed, and returns the pointer. The default is the identity.
    fn take(ptr: *mut T) -> *mut T {
        ptr
    }

    /// `kRefSinkFunc`: sinks the floating reference, if any, or otherwise
    /// increases the reference count. The C++ default is `nullptr`, which means
    /// the type has no floating references. That case is `None` here.
    fn ref_sink(_ptr: *mut T) -> Option<*mut T> {
        None
    }
}

/// A smart pointer for reference counted objects that C APIs expose. It holds
/// an owned reference to an object of type `T`, managed by `C`.
///
/// Typically used through a type alias, for example
/// `type FooPtr = CRefCounted<Foo, FooRefOps>`.
pub struct CRefCounted<T, C: RefCountOps<T>> {
    ptr: *mut T,
    _ops: PhantomData<C>,
}

impl<T, C: RefCountOps<T>> CRefCounted<T, C> {
    /// Takes ownership of an existing reference, without changing the count.
    fn from_owned(ptr: *mut T) -> Self {
        Self {
            ptr,
            _ops: PhantomData,
        }
    }

    /// Unrefs the current object, if any, and sets the reference to null.
    pub fn reset(&mut self) {
        if !self.ptr.is_null() {
            C::unref(std::mem::replace(&mut self.ptr, std::ptr::null_mut()));
        }
    }

    /// Gets the pointer to the referenced object. The pointer is not
    /// dereferenced here: the C++ `operator*` and `operator->` are not ported.
    pub fn get(&self) -> *mut T {
        self.ptr
    }

    /// Returns the pointer to the referenced object and releases ownership,
    /// setting this reference to null without decreasing the reference count.
    #[must_use]
    pub fn release(&mut self) -> *mut T {
        std::mem::replace(&mut self.ptr, std::ptr::null_mut())
    }

    /// Takes ownership of an existing raw pointer without increasing the
    /// reference count.
    pub fn take(ptr: *mut T) -> Self {
        Self::from_owned(C::take(ptr))
    }

    /// Creates a new owned reference to `ptr` by increasing the reference
    /// count.
    pub fn r#ref(ptr: *mut T) -> Self {
        Self::from_owned(C::add_ref(ptr))
    }

    /// If `ptr` is floating, takes ownership and sinks the floating reference.
    /// Otherwise creates a new owned reference by increasing the count.
    ///
    /// Returns `None` if the ops have no `kRefSinkFunc`. C++ rejects that at
    /// compile time.
    pub fn ref_sink(ptr: *mut T) -> Option<Self> {
        C::ref_sink(ptr).map(Self::from_owned)
    }
}

impl<T, C: RefCountOps<T>> Default for CRefCounted<T, C> {
    /// Constructs a null reference.
    fn default() -> Self {
        Self::from_owned(std::ptr::null_mut())
    }
}

impl<T, C: RefCountOps<T>> Clone for CRefCounted<T, C> {
    /// Creates a new owned reference, increasing the reference count.
    fn clone(&self) -> Self {
        if self.ptr.is_null() {
            Self::from_owned(std::ptr::null_mut())
        } else {
            Self::from_owned(C::add_ref(self.ptr))
        }
    }
}

impl<T, C: RefCountOps<T>> Drop for CRefCounted<T, C> {
    /// Unrefs the current object.
    fn drop(&mut self) {
        self.reset();
    }
}

impl<T, C: RefCountOps<T>> PartialEq for CRefCounted<T, C> {
    /// Checks whether `self` and `other` reference the same object.
    fn eq(&self, other: &Self) -> bool {
        self.ptr == other.ptr
    }
}

impl<T, C: RefCountOps<T>> Eq for CRefCounted<T, C> {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// The reference count is kept in a thread-local, so that the tests can
    /// see it. The pointers are never dereferenced.
    struct Counted;

    thread_local! {
        static REFS: Cell<i32> = const { Cell::new(0) };
        static FREED: Cell<i32> = const { Cell::new(0) };
    }

    impl RefCountOps<i32> for Counted {
        fn add_ref(ptr: *mut i32) -> *mut i32 {
            REFS.with(|r| r.set(r.get() + 1));
            ptr
        }

        fn unref(_ptr: *mut i32) {
            REFS.with(|r| r.set(r.get() - 1));
            if REFS.with(|r| r.get()) == 0 {
                FREED.with(|f| f.set(f.get() + 1));
            }
        }
    }

    fn reset_counts() {
        REFS.with(|r| r.set(0));
        FREED.with(|f| f.set(0));
    }

    type Ptr = CRefCounted<i32, Counted>;

    #[test]
    fn default_is_null_and_does_not_ref() {
        reset_counts();
        let p = Ptr::default();
        assert!(p.get().is_null());
        assert_eq!(REFS.with(|r| r.get()), 0);
    }

    #[test]
    fn ref_increases_and_drop_unrefs() {
        reset_counts();
        let raw = 0x10 as *mut i32;
        {
            let p = Ptr::r#ref(raw);
            assert_eq!(p.get(), raw);
            assert_eq!(REFS.with(|r| r.get()), 1);
        }
        assert_eq!(REFS.with(|r| r.get()), 0);
        assert_eq!(FREED.with(|f| f.get()), 1);
    }

    #[test]
    fn clone_refs_and_move_does_not() {
        reset_counts();
        let raw = 0x10 as *mut i32;
        let a = Ptr::r#ref(raw);
        let b = a.clone();
        assert_eq!(REFS.with(|r| r.get()), 2);
        assert!(a == b);
        drop(b);
        assert_eq!(REFS.with(|r| r.get()), 1);
        let c = a;
        assert_eq!(REFS.with(|r| r.get()), 1);
        drop(c);
        assert_eq!(REFS.with(|r| r.get()), 0);
    }

    #[test]
    fn take_does_not_ref_and_release_does_not_unref() {
        reset_counts();
        let raw = 0x20 as *mut i32;
        let mut p = Ptr::take(raw);
        assert_eq!(REFS.with(|r| r.get()), 0);
        let released = p.release();
        assert_eq!(released, raw);
        assert!(p.get().is_null());
        assert_eq!(REFS.with(|r| r.get()), 0);
    }

    #[test]
    fn reset_unrefs_and_nulls() {
        reset_counts();
        let mut p = Ptr::r#ref(0x30 as *mut i32);
        p.reset();
        assert!(p.get().is_null());
        assert_eq!(REFS.with(|r| r.get()), 0);
        // A second reset on a null reference does nothing.
        p.reset();
        assert_eq!(REFS.with(|r| r.get()), 0);
    }

    #[test]
    fn ref_sink_is_absent_without_the_function() {
        assert!(Ptr::ref_sink(0x40 as *mut i32).is_none());
    }

    #[test]
    fn delete_func_calls_the_delete_function() {
        struct Deleter;
        thread_local! { static DELETED: Cell<i32> = const { Cell::new(0) }; }
        impl DeleteFunction<i32> for Deleter {
            fn delete(_ptr: *mut i32) {
                DELETED.with(|d| d.set(d.get() + 1));
            }
        }
        let f: DeleteFunc<Deleter> = DeleteFunc::default();
        f.call(0x50 as *mut i32);
        assert_eq!(DELETED.with(|d| d.get()), 1);
    }
}
