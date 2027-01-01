// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/credential_provider/gaiacp/scoped_handle.h`.
//!
//! The C++ file has three traits classes for `base::win::GenericScopedHandle`:
//! window stations, desktops and WinHTTP handles. Each one calls its own close
//! function. Here the close functions are the [`HandleCloser`] trait, which the
//! OS layer implements, and each traits class is a type with associated
//! functions, as in C++.
//!
//! [`GenericScopedHandle`] is the scoped handle of `base/win/scoped_handle.h`,
//! for the handle kinds that this crate uses: it closes a valid handle when it
//! is dropped.

use std::rc::Rc;

/// An OS handle (`HANDLE`, `HWINSTA`, `HDESK`, `HINTERNET`). `0` is NULL.
pub type RawHandle = usize;

/// The close functions of the OS. The OS layer implements them.
pub trait HandleCloser {
    /// `::CloseWindowStation`. Returns whether it succeeded.
    fn close_window_station(&self, handle: RawHandle) -> bool;
    /// `::CloseDesktop`. Returns whether it succeeded.
    fn close_desktop(&self, handle: RawHandle) -> bool;
    /// `::WinHttpCloseHandle`. Returns whether it succeeded.
    fn win_http_close_handle(&self, handle: RawHandle) -> bool;
    /// `::CloseHandle`. Returns whether it succeeded.
    fn close_handle(&self, handle: RawHandle) -> bool;
    /// `base::win::HandleTraits::IsHandleValid` for `HANDLE`: false for NULL,
    /// `INVALID_HANDLE_VALUE` and the pseudo-handles.
    fn is_valid_handle(&self, handle: RawHandle) -> bool;
}

/// The traits of one kind of handle, as in C++: `CloseHandle`, `IsHandleValid`
/// and `NullHandle`.
pub trait HandleTraits {
    /// `Traits::CloseHandle`.
    fn close_handle(closer: &dyn HandleCloser, handle: RawHandle) -> bool;
    /// `Traits::IsHandleValid`.
    fn is_handle_valid(closer: &dyn HandleCloser, handle: RawHandle) -> bool;
    /// `Traits::NullHandle`.
    fn null_handle() -> RawHandle {
        0
    }
}

/// `credential_provider::WindowStationTraits`.
pub struct WindowStationTraits;

impl HandleTraits for WindowStationTraits {
    fn close_handle(closer: &dyn HandleCloser, handle: RawHandle) -> bool {
        closer.close_window_station(handle)
    }
    fn is_handle_valid(_closer: &dyn HandleCloser, handle: RawHandle) -> bool {
        handle != Self::null_handle()
    }
}

/// `credential_provider::DesktopTraits`.
pub struct DesktopTraits;

impl HandleTraits for DesktopTraits {
    fn close_handle(closer: &dyn HandleCloser, handle: RawHandle) -> bool {
        closer.close_desktop(handle)
    }
    fn is_handle_valid(_closer: &dyn HandleCloser, handle: RawHandle) -> bool {
        handle != Self::null_handle()
    }
}

/// `credential_provider::WinHttpTraits`.
pub struct WinHttpTraits;

impl HandleTraits for WinHttpTraits {
    fn close_handle(closer: &dyn HandleCloser, handle: RawHandle) -> bool {
        closer.win_http_close_handle(handle)
    }
    fn is_handle_valid(_closer: &dyn HandleCloser, handle: RawHandle) -> bool {
        handle != Self::null_handle()
    }
}

/// The `base::win::ScopedHandle` traits, for `HANDLE` values.
pub struct FileHandleTraits;

impl HandleTraits for FileHandleTraits {
    fn close_handle(closer: &dyn HandleCloser, handle: RawHandle) -> bool {
        closer.close_handle(handle)
    }
    fn is_handle_valid(closer: &dyn HandleCloser, handle: RawHandle) -> bool {
        closer.is_valid_handle(handle)
    }
}

/// `base::win::GenericScopedHandle<Traits, DummyVerifierTraits>`: owns a
/// handle, and closes it when dropped if it is valid. A handle that is not valid
/// is never stored.
pub struct GenericScopedHandle<T: HandleTraits> {
    handle: RawHandle,
    closer: Rc<dyn HandleCloser>,
    traits: std::marker::PhantomData<T>,
}

impl<T: HandleTraits> GenericScopedHandle<T> {
    /// A scoped handle that holds nothing (`Traits::NullHandle()`).
    pub fn new(closer: Rc<dyn HandleCloser>) -> Self {
        Self {
            handle: T::null_handle(),
            closer,
            traits: std::marker::PhantomData,
        }
    }

    /// `Set(handle)`: takes ownership of `handle` if it is valid, and closes the
    /// handle that was held before. An invalid handle leaves the object empty.
    pub fn set(&mut self, handle: RawHandle) {
        if self.handle != handle {
            self.close();
            if T::is_handle_valid(&*self.closer, handle) {
                self.handle = handle;
            }
        }
    }

    /// `get()`: the handle that is held, or the null handle.
    pub fn get(&self) -> RawHandle {
        self.handle
    }

    /// `is_valid()`.
    pub fn is_valid(&self) -> bool {
        T::is_handle_valid(&*self.closer, self.handle)
    }

    /// `Close()`: closes the handle that is held, if it is valid.
    pub fn close(&mut self) {
        if T::is_handle_valid(&*self.closer, self.handle) {
            T::close_handle(&*self.closer, self.handle);
        }
        self.handle = T::null_handle();
    }
}

impl<T: HandleTraits> Drop for GenericScopedHandle<T> {
    fn drop(&mut self) {
        self.close();
    }
}

/// `ScopedWindowStationHandle`.
pub type ScopedWindowStationHandle = GenericScopedHandle<WindowStationTraits>;
/// `ScopedDesktopHandle`.
pub type ScopedDesktopHandle = GenericScopedHandle<DesktopTraits>;
/// `ScopedWinHttpHandle`.
pub type ScopedWinHttpHandle = GenericScopedHandle<WinHttpTraits>;

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// Records the close calls. Handles in `valid` are valid for
    /// `is_valid_handle` (the file kind). The other kinds use "not NULL".
    #[derive(Default)]
    struct FakeCloser {
        closed: RefCell<Vec<(&'static str, RawHandle)>>,
        close_result: bool,
    }

    impl HandleCloser for FakeCloser {
        fn close_window_station(&self, handle: RawHandle) -> bool {
            self.closed.borrow_mut().push(("window_station", handle));
            self.close_result
        }
        fn close_desktop(&self, handle: RawHandle) -> bool {
            self.closed.borrow_mut().push(("desktop", handle));
            self.close_result
        }
        fn win_http_close_handle(&self, handle: RawHandle) -> bool {
            self.closed.borrow_mut().push(("winhttp", handle));
            self.close_result
        }
        fn close_handle(&self, handle: RawHandle) -> bool {
            self.closed.borrow_mut().push(("file", handle));
            self.close_result
        }
        fn is_valid_handle(&self, handle: RawHandle) -> bool {
            // A fake: NULL and the sentinel value 1 are not valid.
            handle != 0 && handle != 1
        }
    }

    #[test]
    fn traits_null_handle_is_zero() {
        assert_eq!(WindowStationTraits::null_handle(), 0);
        assert_eq!(DesktopTraits::null_handle(), 0);
        assert_eq!(WinHttpTraits::null_handle(), 0);
        assert_eq!(FileHandleTraits::null_handle(), 0);
    }

    #[test]
    fn each_traits_class_calls_its_own_close_function() {
        let closer = FakeCloser {
            close_result: true,
            ..FakeCloser::default()
        };
        assert!(WindowStationTraits::close_handle(&closer, 7));
        assert!(DesktopTraits::close_handle(&closer, 8));
        assert!(WinHttpTraits::close_handle(&closer, 9));
        assert!(FileHandleTraits::close_handle(&closer, 10));
        assert_eq!(
            *closer.closed.borrow(),
            vec![
                ("window_station", 7),
                ("desktop", 8),
                ("winhttp", 9),
                ("file", 10)
            ]
        );
    }

    #[test]
    fn invalid_handle_is_not_stored() {
        let closer: Rc<dyn HandleCloser> = Rc::new(FakeCloser::default());
        let mut handle = GenericScopedHandle::<FileHandleTraits>::new(closer.clone());
        handle.set(1);
        assert_eq!(handle.get(), 0);
        assert!(!handle.is_valid());
        handle.set(42);
        assert_eq!(handle.get(), 42);
        assert!(handle.is_valid());
    }

    #[test]
    fn drop_closes_a_valid_handle_only() {
        let fake = Rc::new(FakeCloser::default());
        let closer: Rc<dyn HandleCloser> = fake.clone();
        {
            let mut held = ScopedDesktopHandle::new(closer.clone());
            held.set(5);
        }
        {
            let _empty = ScopedWinHttpHandle::new(closer.clone());
        }
        assert_eq!(*fake.closed.borrow(), vec![("desktop", 5)]);
    }

    #[test]
    fn set_closes_the_previous_handle() {
        let fake = Rc::new(FakeCloser::default());
        let closer: Rc<dyn HandleCloser> = fake.clone();
        let mut held = ScopedWindowStationHandle::new(closer);
        held.set(3);
        held.set(4);
        assert_eq!(held.get(), 4);
        assert_eq!(*fake.closed.borrow(), vec![("window_station", 3)]);
        held.close();
        assert_eq!(held.get(), 0);
        assert_eq!(fake.closed.borrow().len(), 2);
    }

    #[test]
    fn setting_the_same_handle_closes_nothing() {
        let fake = Rc::new(FakeCloser::default());
        let closer: Rc<dyn HandleCloser> = fake.clone();
        let mut held = GenericScopedHandle::<FileHandleTraits>::new(closer);
        held.set(6);
        held.set(6);
        assert!(fake.closed.borrow().is_empty());
    }
}
