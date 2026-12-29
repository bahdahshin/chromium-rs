// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `printing/backend/cups_deleters.h` and `.cc`.
//!
//! The C++ deleters only call libcups. libcups is not in the tree, so those
//! calls are the `CupsFree` trait, which the caller supplies. A libcups pointer
//! is an opaque handle here, as `PlatformUsbContext` is for libusb.

use std::marker::PhantomData;

/// `http_t*`, as an opaque handle.
pub type HttpHandle = usize;
/// `cups_dest_t*`, as an opaque handle.
pub type DestHandle = usize;
/// `cups_dinfo_t*`, as an opaque handle.
pub type DestInfoHandle = usize;
/// `cups_option_t*`, as an opaque handle.
pub type OptionHandle = usize;

/// The libcups calls that free the handles.
pub trait CupsFree {
    /// `httpClose()`.
    fn http_close(&self, http: HttpHandle);

    /// `cupsFreeDests()`.
    fn free_dests(&self, num_dests: i32, dest: DestHandle);

    /// `cupsFreeDestInfo()`.
    fn free_dest_info(&self, info: DestInfoHandle);

    /// `cupsFreeOptions()`.
    fn free_options(&self, num_options: i32, option: OptionHandle);
}

/// `printing::CupsDeleter`: frees a handle of type `H`, as the `operator()` of
/// each deleter does.
pub trait CupsDeleter<H: Copy> {
    fn delete(cups: &dyn CupsFree, handle: H);
}

/// `printing::HttpDeleter`.
pub struct HttpDeleter;

impl CupsDeleter<HttpHandle> for HttpDeleter {
    fn delete(cups: &dyn CupsFree, http: HttpHandle) {
        cups.http_close(http);
    }
}

/// `printing::DestinationDeleter`.
pub struct DestinationDeleter;

impl CupsDeleter<DestHandle> for DestinationDeleter {
    fn delete(cups: &dyn CupsFree, dest: DestHandle) {
        cups.free_dests(1, dest);
    }
}

/// `printing::DestInfoDeleter`.
pub struct DestInfoDeleter;

impl CupsDeleter<DestInfoHandle> for DestInfoDeleter {
    fn delete(cups: &dyn CupsFree, info: DestInfoHandle) {
        cups.free_dest_info(info);
    }
}

/// `printing::OptionDeleter`. It frees the name and value buffers, then the
/// option itself.
pub struct OptionDeleter;

impl CupsDeleter<OptionHandle> for OptionDeleter {
    fn delete(cups: &dyn CupsFree, option: OptionHandle) {
        cups.free_options(1, option);
    }
}

/// `std::unique_ptr<T, D>` for a libcups handle. It frees the handle with `D`
/// when it is dropped, unless it holds no handle, as a null `unique_ptr` does.
pub struct ScopedCupsPtr<'a, H: Copy, D: CupsDeleter<H>> {
    handle: Option<H>,
    cups: &'a dyn CupsFree,
    deleter: PhantomData<D>,
}

impl<'a, H: Copy, D: CupsDeleter<H>> ScopedCupsPtr<'a, H, D> {
    /// Takes ownership of `handle`. `None` is a null pointer, which is not
    /// freed.
    pub fn new(cups: &'a dyn CupsFree, handle: Option<H>) -> Self {
        Self {
            handle,
            cups,
            deleter: PhantomData,
        }
    }

    /// `get()`: the handle, which stays owned by this pointer.
    pub fn get(&self) -> Option<H> {
        self.handle
    }

    /// `release()`: gives up the handle, which is then not freed here.
    pub fn release(&mut self) -> Option<H> {
        self.handle.take()
    }
}

impl<H: Copy, D: CupsDeleter<H>> Drop for ScopedCupsPtr<'_, H, D> {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            D::delete(self.cups, handle);
        }
    }
}

/// `printing::ScopedHttpPtr`.
pub type ScopedHttpPtr<'a> = ScopedCupsPtr<'a, HttpHandle, HttpDeleter>;
/// `printing::ScopedDestination`.
pub type ScopedDestination<'a> = ScopedCupsPtr<'a, DestHandle, DestinationDeleter>;
/// `printing::ScopedDestInfo`.
pub type ScopedDestInfo<'a> = ScopedCupsPtr<'a, DestInfoHandle, DestInfoDeleter>;
/// `printing::ScopedCupsOption`.
pub type ScopedCupsOption<'a> = ScopedCupsPtr<'a, OptionHandle, OptionDeleter>;

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A libcups that records each free call.
    #[derive(Default)]
    struct RecordingCups {
        calls: RefCell<Vec<String>>,
    }

    impl CupsFree for RecordingCups {
        fn http_close(&self, http: HttpHandle) {
            self.calls.borrow_mut().push(format!("httpClose {http}"));
        }
        fn free_dests(&self, num_dests: i32, dest: DestHandle) {
            self.calls
                .borrow_mut()
                .push(format!("cupsFreeDests {num_dests} {dest}"));
        }
        fn free_dest_info(&self, info: DestInfoHandle) {
            self.calls
                .borrow_mut()
                .push(format!("cupsFreeDestInfo {info}"));
        }
        fn free_options(&self, num_options: i32, option: OptionHandle) {
            self.calls
                .borrow_mut()
                .push(format!("cupsFreeOptions {num_options} {option}"));
        }
    }

    #[test]
    fn each_deleter_calls_its_libcups_function() {
        let cups = RecordingCups::default();
        drop(ScopedHttpPtr::new(&cups, Some(1)));
        drop(ScopedDestination::new(&cups, Some(2)));
        drop(ScopedDestInfo::new(&cups, Some(3)));
        drop(ScopedCupsOption::new(&cups, Some(4)));
        assert_eq!(
            *cups.calls.borrow(),
            vec![
                "httpClose 1",
                "cupsFreeDests 1 2",
                "cupsFreeDestInfo 3",
                "cupsFreeOptions 1 4",
            ]
        );
    }

    #[test]
    fn null_pointer_is_not_freed() {
        let cups = RecordingCups::default();
        drop(ScopedHttpPtr::new(&cups, None));
        assert!(cups.calls.borrow().is_empty());
    }

    #[test]
    fn released_handle_is_not_freed() {
        let cups = RecordingCups::default();
        let mut ptr = ScopedDestInfo::new(&cups, Some(9));
        assert_eq!(ptr.get(), Some(9));
        assert_eq!(ptr.release(), Some(9));
        assert_eq!(ptr.get(), None);
        drop(ptr);
        assert!(cups.calls.borrow().is_empty());
    }
}
