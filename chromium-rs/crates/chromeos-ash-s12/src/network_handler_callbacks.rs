// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/network_handler_callbacks.{h,cc}`.
//!
//! The C++ `base::OnceCallback` values are `Box<dyn FnOnce>` here. A null
//! callback is `None`. The `DEVICE_LOG` line of `ShillErrorCallbackFunction` and
//! the `SuppressError` helper that chooses its level are left out, because they
//! only write the log.

use chromium_base::value::Dict;

/// `ash::network_handler::kDBusFailedError`.
pub const K_DBUS_FAILED_ERROR: &str = "Error.DBusFailed";

/// `ResultCallback`: the service path and an optional result dictionary.
pub type ResultCallback = Box<dyn FnOnce(&str, Option<Dict>)>;

/// `PropertiesCallback`: the service path, the properties and an error text.
pub type PropertiesCallback = Box<dyn FnOnce(&str, Option<Dict>, Option<String>)>;

/// `ErrorCallback`: the error name.
pub type ErrorCallback = Box<dyn FnOnce(&str)>;

/// `ServiceResultCallback`: the service path and the GUID.
pub type ServiceResultCallback = Box<dyn FnOnce(&str, &str)>;

/// `RunErrorCallback()`. Does nothing when there is no callback.
pub fn run_error_callback(error_callback: Option<ErrorCallback>, error_name: &str) {
    if let Some(callback) = error_callback {
        callback(error_name);
    }
}

/// `SuppressError()`: true when the D-Bus error message is one that is logged at
/// debug level, not error level. The `DEVICE_LOG` line that uses this value is not
/// ported.
pub fn suppress_error(dbus_error_message: &str) -> bool {
    dbus_error_message == "Wake on WiFi not supported"
}

/// `ShillErrorCallbackFunction()`. The error callback receives `error_name`. The
/// other arguments are only used for the log line, which is not ported.
pub fn shill_error_callback_function(
    error_name: &str,
    _path: &str,
    error_callback: Option<ErrorCallback>,
    _dbus_error_name: &str,
    _dbus_error_message: &str,
) {
    run_error_callback(error_callback, error_name);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn run_error_callback_passes_the_name() {
        let seen = Rc::new(RefCell::new(Vec::<String>::new()));
        let sink = Rc::clone(&seen);
        let callback: ErrorCallback = Box::new(move |name| sink.borrow_mut().push(name.to_owned()));
        run_error_callback(Some(callback), "Error.Name");
        assert_eq!(*seen.borrow(), vec!["Error.Name".to_owned()]);
    }

    #[test]
    fn run_error_callback_without_callback_does_nothing() {
        run_error_callback(None, "Error.Name");
    }

    #[test]
    fn shill_error_callback_passes_only_the_error_name() {
        let seen = Rc::new(RefCell::new(String::new()));
        let sink = Rc::clone(&seen);
        let callback: ErrorCallback = Box::new(move |name| *sink.borrow_mut() = name.to_owned());
        shill_error_callback_function(
            "Error.Name",
            "/service/path",
            Some(callback),
            "org.freedesktop.DBus.Error.Failed",
            "message",
        );
        assert_eq!(*seen.borrow(), "Error.Name");
    }

    #[test]
    fn shill_error_callback_without_callback_does_nothing() {
        shill_error_callback_function("Error.Name", "", None, "", "");
    }

    #[test]
    fn dbus_failed_error_value() {
        assert_eq!(K_DBUS_FAILED_ERROR, "Error.DBusFailed");
    }

    #[test]
    fn only_wake_on_wifi_is_suppressed() {
        assert!(suppress_error("Wake on WiFi not supported"));
        assert!(!suppress_error("Wake on WiFi"));
        assert!(!suppress_error(""));
    }
}
