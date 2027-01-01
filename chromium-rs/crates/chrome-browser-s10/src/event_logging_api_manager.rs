// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/credential_provider/gaiacp/event_logging_api_manager.{h,cc}`.
//!
//! `EventLoggingApiManager` exposes the Win32 Event Log API, and its methods are
//! virtual so that tests can replace them. Here the class is the trait
//! [`EventLoggingApi`]: the OS layer implements the Win32 calls, and a test
//! implements a fake. The strings are `LPCWSTR`, which are `&[u16]` here. The
//! one function with logic of its own, `GetLastErrorAsString`, is a default
//! method of the trait.
//!
//! `EvtFormatMessage` has no `value_count` and `values` parameters here. Its
//! only C++ callers, in `event_logs_upload_manager.cc`, pass 0 and NULL for
//! them, so the trait does not take them.
//!
//! C++ `Get()` always returns the instance. Here the instance is installed on
//! the current thread with [`set_instance`], and [`get`] returns `None` until a
//! backend is installed.

use std::cell::RefCell;
use std::rc::Rc;

/// `EVT_HANDLE`. `0` is NULL.
pub type EvtHandle = usize;

/// `ERROR_SUCCESS`, as `#define ERROR_SUCCESS 0L` in `base/win/windows_types.h`.
pub const ERROR_SUCCESS: u32 = 0;

/// The Win32 Event Log calls, and the last error and message of the OS.
pub trait EventLoggingApi {
    /// `EvtQuery`. Runs a query for the events that match the criteria.
    fn evt_query(
        &self,
        session: EvtHandle,
        path: Option<&[u16]>,
        query: Option<&[u16]>,
        flags: u32,
    ) -> EvtHandle;

    /// `EvtOpenPublisherMetadata`. Gets a handle to read the metadata of a
    /// provider.
    fn evt_open_publisher_metadata(
        &self,
        session: EvtHandle,
        publisher_id: Option<&[u16]>,
        log_file_path: Option<&[u16]>,
        locale: u32,
        flags: u32,
    ) -> EvtHandle;

    /// `EvtCreateRenderContext`. Creates a context that says which values of an
    /// event are rendered.
    fn evt_create_render_context(&self, value_paths: &[&[u16]], flags: u32) -> EvtHandle;

    /// `EvtNext`. Gets the next events of a query result into `events`. Returns
    /// the number of events returned, or `None` if the call failed.
    fn evt_next(
        &self,
        result_set: EvtHandle,
        events: &mut [EvtHandle],
        timeout: u32,
        flags: u32,
    ) -> Option<u32>;

    /// `EvtGetQueryInfo`. Fills `value_buffer` with the property of the query.
    /// Returns the number of bytes used, or `None` if the call failed.
    fn evt_get_query_info(
        &self,
        query: EvtHandle,
        property_id: u32,
        value_buffer: &mut [u8],
    ) -> Option<u32>;

    /// `EvtRender`. Renders the values of an event into `buffer`. Returns the
    /// number of bytes used and the number of properties, or `None` if the call
    /// failed.
    fn evt_render(
        &self,
        context: EvtHandle,
        evt_handle: EvtHandle,
        flags: u32,
        buffer: &mut [u8],
    ) -> Option<(u32, u32)>;

    /// `EvtFormatMessage`. Formats a message into `buffer`. Returns the number of
    /// characters used, or `None` if the call failed.
    fn evt_format_message(
        &self,
        publisher_metadata: EvtHandle,
        event: EvtHandle,
        message_id: u32,
        flags: u32,
        buffer: &mut [u16],
    ) -> Option<usize>;

    /// `EvtClose`. Returns whether the handle was closed.
    fn evt_close(&self, handle: EvtHandle) -> bool;

    /// `GetLastError`: the error code of the last call.
    fn get_last_error(&self) -> u32;

    /// `FormatMessageA` of the system message for `error_code`. Returns `None`
    /// if the message cannot be formatted.
    fn format_system_message(&self, error_code: u32) -> Option<String>;

    /// `GetLastErrorAsString`: the message of the last error, or the error code
    /// as a number if there is no message. Empty if there was no error.
    fn get_last_error_as_string(&self) -> String {
        let error_code = self.get_last_error();
        if error_code == ERROR_SUCCESS {
            return String::new();
        }
        match self.format_system_message(error_code) {
            Some(message) => message,
            // If we fail return at least the error code.
            None => error_code.to_string(),
        }
    }
}

thread_local! {
    /// `EventLoggingApiManager::GetInstanceStorage()`: the instance of this
    /// thread.
    static INSTANCE: RefCell<Option<Rc<dyn EventLoggingApi>>> = const { RefCell::new(None) };
}

/// `EventLoggingApiManager::Get()`: the instance of this thread, if one was
/// installed with [`set_instance`].
pub fn get() -> Option<Rc<dyn EventLoggingApi>> {
    INSTANCE.with(|instance| instance.borrow().clone())
}

/// Installs the instance of this thread, and returns the one that was there.
pub fn set_instance(api: Option<Rc<dyn EventLoggingApi>>) -> Option<Rc<dyn EventLoggingApi>> {
    INSTANCE.with(|instance| std::mem::replace(&mut *instance.borrow_mut(), api))
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// A fake that returns a fixed error code and message.
    struct FakeApi {
        last_error: u32,
        message: Option<String>,
        format_calls: Cell<u32>,
    }

    impl FakeApi {
        fn new(last_error: u32, message: Option<&str>) -> Self {
            Self {
                last_error,
                message: message.map(str::to_owned),
                format_calls: Cell::new(0),
            }
        }
    }

    impl EventLoggingApi for FakeApi {
        fn evt_query(
            &self,
            _: EvtHandle,
            _: Option<&[u16]>,
            _: Option<&[u16]>,
            _: u32,
        ) -> EvtHandle {
            0
        }
        fn evt_open_publisher_metadata(
            &self,
            _: EvtHandle,
            _: Option<&[u16]>,
            _: Option<&[u16]>,
            _: u32,
            _: u32,
        ) -> EvtHandle {
            0
        }
        fn evt_create_render_context(&self, _: &[&[u16]], _: u32) -> EvtHandle {
            0
        }
        fn evt_next(&self, _: EvtHandle, _: &mut [EvtHandle], _: u32, _: u32) -> Option<u32> {
            None
        }
        fn evt_get_query_info(&self, _: EvtHandle, _: u32, _: &mut [u8]) -> Option<u32> {
            None
        }
        fn evt_render(
            &self,
            _: EvtHandle,
            _: EvtHandle,
            _: u32,
            _: &mut [u8],
        ) -> Option<(u32, u32)> {
            None
        }
        fn evt_format_message(
            &self,
            _: EvtHandle,
            _: EvtHandle,
            _: u32,
            _: u32,
            _: &mut [u16],
        ) -> Option<usize> {
            None
        }
        fn evt_close(&self, _: EvtHandle) -> bool {
            true
        }
        fn get_last_error(&self) -> u32 {
            self.last_error
        }
        fn format_system_message(&self, error_code: u32) -> Option<String> {
            self.format_calls.set(self.format_calls.get() + 1);
            assert_eq!(error_code, self.last_error);
            self.message.clone()
        }
    }

    #[test]
    fn no_error_gives_an_empty_string() {
        let api = FakeApi::new(ERROR_SUCCESS, Some("not used"));
        assert_eq!(api.get_last_error_as_string(), "");
        assert_eq!(api.format_calls.get(), 0);
    }

    #[test]
    fn error_gives_the_system_message() {
        let api = FakeApi::new(5, Some("Access is denied.\r\n"));
        assert_eq!(api.get_last_error_as_string(), "Access is denied.\r\n");
        assert_eq!(api.format_calls.get(), 1);
    }

    #[test]
    fn error_without_a_message_gives_the_number() {
        let api = FakeApi::new(1722, None);
        assert_eq!(api.get_last_error_as_string(), "1722");
    }

    #[test]
    fn instance_is_per_thread_and_can_be_replaced() {
        assert!(get().is_none());
        let first: Rc<dyn EventLoggingApi> = Rc::new(FakeApi::new(0, None));
        assert!(set_instance(Some(first.clone())).is_none());
        assert!(get().is_some_and(|api| Rc::ptr_eq(&api, &first)));
        let previous = set_instance(None);
        assert!(previous.is_some());
        assert!(get().is_none());
    }
}
