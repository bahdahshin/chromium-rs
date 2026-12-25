// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/device_event_log/device_event_log.{h,cc}`: the device
//! event log, its macros and the global instance.
//!
//! The C++ global instance is a `DeviceEventLogImpl`, which is not ported
//! yet. Here the global instance is any [`DeviceEventLogBackend`], which the
//! caller passes to [`initialize`]. The global is per thread, because the
//! port runs each event loop on one thread. The macros are `#[macro_export]`:
//! `NET_LOG(EVENT) << x` becomes `net_log!(Event, "{}", x)`.

use std::cell::RefCell;
use std::fmt::{self, Write as _};
use std::io;
use std::rc::Rc;
use std::time::Instant;

use chromium_base::time::Time;

/// `LogType`: the kind of event. Consider updating chrome://device-log when
/// adding types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogType {
    /// Shill / network configuration related events.
    Network = 0,
    /// Power manager related events.
    Power = 1,
    /// Login related events.
    Login = 2,
    /// Bluetooth device related events (i.e. device/bluetooth).
    Bluetooth = 3,
    /// USB device related events (i.e. device/usb).
    Usb = 4,
    /// Human-interface device related events (i.e. device/hid).
    Hid = 5,
    /// Memory related events.
    Memory = 6,
    /// Printer related events.
    Printer = 7,
    /// Security key events.
    Fido = 8,
    /// Serial port related events (i.e. services/device/serial).
    Serial = 9,
    /// Camera related events.
    Camera = 10,
    /// Geolocation related events (i.e. services/device/geolocation).
    Geolocation = 11,
    /// Logs from extensions.
    Extensions = 12,
    /// Display related events.
    Display = 13,
    /// Firmware related events.
    Firmware = 14,
    /// Used internally, must be the last type (may be changed).
    Unknown = 15,
}

/// `LogLevel`: the detail level. In `get_as_string`, it is the maximum level
/// included (so `Event` includes `User` and `Error`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Error = 0,
    User = 1,
    Event = 2,
    Debug = 3,
}

/// `StringOrder`: the order of the entries in `get_as_string`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StringOrder {
    OldestFirst,
    NewestFirst,
}

/// `kDefaultLogLevel`.
pub const DEFAULT_LOG_LEVEL: LogLevel = LogLevel::Event;

const DEFAULT_MAX_ENTRIES: usize = 4000;
const SLOW_METHOD_THRESHOLD_MS: u128 = 10;
// Loaded builders may perform badly, so this is a high value.
const VERY_SLOW_METHOD_THRESHOLD_MS: u128 = 250;

/// The log that the global functions delegate to. This is the role of
/// `DeviceEventLogImpl`. Implementations may use interior mutability, because
/// the functions take a shared reference.
pub trait DeviceEventLogBackend {
    /// `DeviceEventLogImpl::AddEntry()`.
    fn add_entry(&self, file: &str, line: i32, log_type: LogType, level: LogLevel, event: &str);
    /// `DeviceEventLogImpl::GetAsString()`.
    fn get_as_string(
        &self,
        order: StringOrder,
        format: &str,
        types: &str,
        max_level: LogLevel,
        max_events: usize,
    ) -> String;
    /// `DeviceEventLogImpl::ClearAll()`.
    fn clear_all(&self);
    /// `DeviceEventLogImpl::Clear()`.
    fn clear(&self, begin: Time, end: Time);
    /// `DeviceEventLogImpl::GetCountByLevelForTesting()`.
    fn count_by_level_for_testing(&self, level: LogLevel) -> i32;
}

thread_local! {
    static INSTANCE: RefCell<Option<Rc<dyn DeviceEventLogBackend>>> = const { RefCell::new(None) };
}

fn current_backend() -> Option<Rc<dyn DeviceEventLogBackend>> {
    INSTANCE.with(|instance| instance.borrow().clone())
}

/// `Initialize()`. If `max_entries` is 0, the default is used. `create` gets
/// the number of entries to keep and returns the backend. Returns `false`
/// without changing anything when the log is already initialized, where the
/// C++ code `CHECK`s.
pub fn initialize(
    max_entries: usize,
    create: impl FnOnce(usize) -> Rc<dyn DeviceEventLogBackend>,
) -> bool {
    if is_initialized() {
        return false;
    }
    let max_entries = if max_entries == 0 {
        DEFAULT_MAX_ENTRIES
    } else {
        max_entries
    };
    let backend = create(max_entries);
    INSTANCE.with(|instance| *instance.borrow_mut() = Some(backend));
    true
}

/// `IsInitialized()`.
pub fn is_initialized() -> bool {
    INSTANCE.with(|instance| instance.borrow().is_some())
}

/// `Shutdown()`.
pub fn shutdown() {
    let backend = INSTANCE.with(|instance| instance.borrow_mut().take());
    drop(backend);
}

/// `GetLogTypeString()`: the name of a log type, as it appears in the logs.
fn log_type_string(log_type: LogType) -> &'static str {
    match log_type {
        LogType::Network => "Network",
        LogType::Power => "Power",
        LogType::Login => "Login",
        LogType::Bluetooth => "Bluetooth",
        LogType::Usb => "USB",
        LogType::Hid => "HID",
        LogType::Memory => "Memory",
        LogType::Printer => "Printer",
        LogType::Fido => "FIDO",
        LogType::Serial => "Serial",
        LogType::Camera => "Camera",
        LogType::Geolocation => "Geolocation",
        LogType::Extensions => "Extensions",
        LogType::Display => "Display",
        LogType::Firmware => "Firmware",
        LogType::Unknown => "Unknown",
    }
}

/// The text that `SendLogEntryToVLogOrErrorLog()` writes for an entry, without
/// the time, which this port does not format. The level is not shown, because
/// only error entries are written, and they are marked as errors already.
fn vlog_or_error_text(file: &str, line: i32, log_type: LogType, event: &str) -> String {
    format!("{}: {file}:{line} {event}", log_type_string(log_type))
}

/// `SendToVLogOrErrorLog()`: the fallback when the log is not initialized.
/// Error entries go to `LOG(ERROR)`, which is always printed, so they go to
/// stderr here. Other entries go to `VLOG(1)`, which is off by default. Verbose
/// logging is not ported, so those entries are dropped.
fn send_to_vlog_or_error_log(
    file: &str,
    line: i32,
    log_type: LogType,
    level: LogLevel,
    event: &str,
) {
    if level == LogLevel::Error {
        eprintln!("{}", vlog_or_error_text(file, line, log_type, event));
    }
}

/// `AddEntry()`. If the global log is initialized, the entry is added to it.
/// Otherwise the entry goes to the fallback, which does nothing (see
/// [`send_to_vlog_or_error_log`]).
pub fn add_entry(file: &str, line: i32, log_type: LogType, level: LogLevel, event: &str) {
    match current_backend() {
        Some(backend) => backend.add_entry(file, line, log_type, level, event),
        None => send_to_vlog_or_error_log(file, line, log_type, level, event),
    }
}

/// `AddEntryWithDescription()`: combines `event` and `description` as
/// `event: description` and calls [`add_entry`].
pub fn add_entry_with_description(
    file: &str,
    line: i32,
    log_type: LogType,
    level: LogLevel,
    event: &str,
    description: &str,
) {
    let event_with_description = if description.is_empty() {
        event.to_owned()
    } else {
        format!("{event}: {description}")
    };
    add_entry(file, line, log_type, level, &event_with_description);
}

/// `GetAsString()`. Says so when the log is not initialized.
pub fn get_as_string(
    order: StringOrder,
    format: &str,
    types: &str,
    max_level: LogLevel,
    max_events: usize,
) -> String {
    match current_backend() {
        Some(backend) => backend.get_as_string(order, format, types, max_level, max_events),
        None => "DeviceEventLog not initialized.".to_owned(),
    }
}

/// `ClearAll()`.
pub fn clear_all() {
    if let Some(backend) = current_backend() {
        backend.clear_all();
    }
}

/// `Clear()`: clears the entries between `begin` and `end`.
pub fn clear(begin: Time, end: Time) {
    if let Some(backend) = current_backend() {
        backend.clear(begin, end);
    }
}

/// `GetCountByLevelForTesting()`. The C++ code dereferences a null pointer
/// when the log is not initialized. This port returns 0 then.
pub fn get_count_by_level_for_testing(level: LogLevel) -> i32 {
    current_backend().map_or(0, |backend| backend.count_by_level_for_testing(level))
}

/// `SystemErrorCodeToString()` on POSIX, which is `safe_strerror(code)` and
/// ` (code)`. The text comes from the standard library, and the
/// ` (os error N)` suffix that it adds is removed.
pub fn system_error_code_to_string(error_code: i32) -> String {
    let error = io::Error::from_raw_os_error(error_code).to_string();
    let suffix = format!(" (os error {error_code})");
    let message = error.strip_suffix(&suffix).unwrap_or(&error);
    format!("{message} ({error_code})")
}

/// `GetLastSystemErrorCode()`: the current `errno`.
pub fn get_last_system_error_code() -> i32 {
    io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

/// Implementation of the `DEVICE_LOG` macros: collects the text of one event
/// and adds it when dropped.
pub mod internal {
    use super::*;

    pub struct DeviceEventLogInstance {
        file: &'static str,
        line: i32,
        log_type: LogType,
        level: LogLevel,
        stream: String,
    }

    impl DeviceEventLogInstance {
        pub fn new(file: &'static str, line: i32, log_type: LogType, level: LogLevel) -> Self {
            Self {
                file,
                line,
                log_type,
                level,
                stream: String::new(),
            }
        }

        /// `stream()`: the text of the event so far.
        pub fn stream(&mut self) -> &mut String {
            &mut self.stream
        }
    }

    impl fmt::Write for DeviceEventLogInstance {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            self.stream.push_str(text);
            Ok(())
        }
    }

    impl Drop for DeviceEventLogInstance {
        fn drop(&mut self) {
            add_entry(
                self.file,
                self.line,
                self.log_type,
                self.level,
                &self.stream,
            );
        }
    }

    /// Like [`DeviceEventLogInstance`], and adds the system error text at the
    /// end of the event.
    pub struct DeviceEventSystemErrorLogInstance {
        err: i32,
        log_instance: DeviceEventLogInstance,
    }

    impl DeviceEventSystemErrorLogInstance {
        pub fn new(
            file: &'static str,
            line: i32,
            log_type: LogType,
            level: LogLevel,
            err: i32,
        ) -> Self {
            Self {
                err,
                log_instance: DeviceEventLogInstance::new(file, line, log_type, level),
            }
        }

        /// `stream()`.
        pub fn stream(&mut self) -> &mut String {
            self.log_instance.stream()
        }
    }

    impl fmt::Write for DeviceEventSystemErrorLogInstance {
        fn write_str(&mut self, text: &str) -> fmt::Result {
            self.log_instance.stream().push_str(text);
            Ok(())
        }
    }

    impl Drop for DeviceEventSystemErrorLogInstance {
        fn drop(&mut self) {
            // The text is added before `log_instance` is dropped, as in C++.
            let text = format!(": {}", system_error_code_to_string(self.err));
            self.log_instance.stream().push_str(&text);
        }
    }

    /// Logs an event when a method takes longer than the thresholds.
    pub struct ScopedDeviceLogIfSlow {
        file: &'static str,
        log_type: LogType,
        name: String,
        timer: Instant,
    }

    impl ScopedDeviceLogIfSlow {
        pub fn new(log_type: LogType, file: &'static str, name: &str) -> Self {
            Self {
                file,
                log_type,
                name: name.to_owned(),
                timer: Instant::now(),
            }
        }
    }

    impl Drop for ScopedDeviceLogIfSlow {
        fn drop(&mut self) {
            let elapsed_ms = self.timer.elapsed().as_millis();
            if elapsed_ms < SLOW_METHOD_THRESHOLD_MS {
                return;
            }
            let level = if elapsed_ms >= VERY_SLOW_METHOD_THRESHOLD_MS {
                LogLevel::Error
            } else {
                LogLevel::Debug
            };
            let mut instance =
                DeviceEventLogInstance::new(file!(), line!() as i32, self.log_type, level);
            let _ = write!(
                instance,
                "@@@ Slow method: {}:{}: {}ms",
                self.file, self.name, elapsed_ms
            );
        }
    }
}

/// `DEVICE_LOG(type, level)`. Takes a format string and its arguments.
#[macro_export]
macro_rules! device_log {
    ($log_type:expr, $level:expr, $($arg:tt)*) => {{
        use ::std::fmt::Write as _;
        let mut instance = $crate::device_event_log::internal::DeviceEventLogInstance::new(
            file!(),
            line!() as i32,
            $log_type,
            $level,
        );
        let _ = write!(instance, $($arg)*);
    }};
}

/// `DEVICE_PLOG(type, level)`: like `device_log!`, and adds the last system
/// error code at the end.
#[macro_export]
macro_rules! device_plog {
    ($log_type:expr, $level:expr, $($arg:tt)*) => {{
        use ::std::fmt::Write as _;
        let mut instance = $crate::device_event_log::internal::DeviceEventSystemErrorLogInstance::new(
            file!(),
            line!() as i32,
            $log_type,
            $level,
            $crate::device_event_log::get_last_system_error_code(),
        );
        let _ = write!(instance, $($arg)*);
    }};
}

/// `SCOPED_DEVICE_LOG_IF_SLOW(type)`. Put it at the top of a method, with the
/// method's name. The C++ code uses `__func__`.
#[macro_export]
macro_rules! scoped_device_log_if_slow {
    ($log_type:expr, $name:expr) => {
        let _scoped_device_log_if_slow =
            $crate::device_event_log::internal::ScopedDeviceLogIfSlow::new(
                $log_type,
                file!(),
                $name,
            );
    };
}

/// `NETWORK_LOG(level, ...)`: the `Network` log type.
#[macro_export]
macro_rules! network_log {
    ($level:ident, $($arg:tt)*) => {
        $crate::device_log!(
            $crate::device_event_log::LogType::Network,
            $crate::device_event_log::LogLevel::$level,
            $($arg)*
        )
    };
}

/// `POWER_LOG(level, ...)`: the `Power` log type.
#[macro_export]
macro_rules! power_log {
    ($level:ident, $($arg:tt)*) => {
        $crate::device_log!(
            $crate::device_event_log::LogType::Power,
            $crate::device_event_log::LogLevel::$level,
            $($arg)*
        )
    };
}

/// `LOGIN_LOG(level, ...)`: the `Login` log type.
#[macro_export]
macro_rules! login_log {
    ($level:ident, $($arg:tt)*) => {
        $crate::device_log!(
            $crate::device_event_log::LogType::Login,
            $crate::device_event_log::LogLevel::$level,
            $($arg)*
        )
    };
}

/// `BLUETOOTH_LOG(level, ...)`: the `Bluetooth` log type.
#[macro_export]
macro_rules! bluetooth_log {
    ($level:ident, $($arg:tt)*) => {
        $crate::device_log!(
            $crate::device_event_log::LogType::Bluetooth,
            $crate::device_event_log::LogLevel::$level,
            $($arg)*
        )
    };
}

/// `USB_LOG(level, ...)`: the `Usb` log type.
#[macro_export]
macro_rules! usb_log {
    ($level:ident, $($arg:tt)*) => {
        $crate::device_log!(
            $crate::device_event_log::LogType::Usb,
            $crate::device_event_log::LogLevel::$level,
            $($arg)*
        )
    };
}

/// `HID_LOG(level, ...)`: the `Hid` log type.
#[macro_export]
macro_rules! hid_log {
    ($level:ident, $($arg:tt)*) => {
        $crate::device_log!(
            $crate::device_event_log::LogType::Hid,
            $crate::device_event_log::LogLevel::$level,
            $($arg)*
        )
    };
}

/// `MEMORY_LOG(level, ...)`: the `Memory` log type.
#[macro_export]
macro_rules! memory_log {
    ($level:ident, $($arg:tt)*) => {
        $crate::device_log!(
            $crate::device_event_log::LogType::Memory,
            $crate::device_event_log::LogLevel::$level,
            $($arg)*
        )
    };
}

/// `PRINTER_LOG(level, ...)`: the `Printer` log type.
#[macro_export]
macro_rules! printer_log {
    ($level:ident, $($arg:tt)*) => {
        $crate::device_log!(
            $crate::device_event_log::LogType::Printer,
            $crate::device_event_log::LogLevel::$level,
            $($arg)*
        )
    };
}

/// `SERIAL_LOG(level, ...)`: the `Serial` log type.
#[macro_export]
macro_rules! serial_log {
    ($level:ident, $($arg:tt)*) => {
        $crate::device_log!(
            $crate::device_event_log::LogType::Serial,
            $crate::device_event_log::LogLevel::$level,
            $($arg)*
        )
    };
}

/// `CAMERA_LOG(level, ...)`: the `Camera` log type.
#[macro_export]
macro_rules! camera_log {
    ($level:ident, $($arg:tt)*) => {
        $crate::device_log!(
            $crate::device_event_log::LogType::Camera,
            $crate::device_event_log::LogLevel::$level,
            $($arg)*
        )
    };
}

/// `GEOLOCATION_LOG(level, ...)`: the `Geolocation` log type.
#[macro_export]
macro_rules! geolocation_log {
    ($level:ident, $($arg:tt)*) => {
        $crate::device_log!(
            $crate::device_event_log::LogType::Geolocation,
            $crate::device_event_log::LogLevel::$level,
            $($arg)*
        )
    };
}

/// `EXTENSIONS_LOG(level, ...)`: the `Extensions` log type.
#[macro_export]
macro_rules! extensions_log {
    ($level:ident, $($arg:tt)*) => {
        $crate::device_log!(
            $crate::device_event_log::LogType::Extensions,
            $crate::device_event_log::LogLevel::$level,
            $($arg)*
        )
    };
}

/// `DISPLAY_LOG(level, ...)`: the `Display` log type.
#[macro_export]
macro_rules! display_log {
    ($level:ident, $($arg:tt)*) => {
        $crate::device_log!(
            $crate::device_event_log::LogType::Display,
            $crate::device_event_log::LogLevel::$level,
            $($arg)*
        )
    };
}

/// `FIRMWARE_LOG(level, ...)`: the `Firmware` log type.
#[macro_export]
macro_rules! firmware_log {
    ($level:ident, $($arg:tt)*) => {
        $crate::device_log!(
            $crate::device_event_log::LogType::Firmware,
            $crate::device_event_log::LogLevel::$level,
            $($arg)*
        )
    };
}

/// `FIDO_LOG(level, ...)`: the `Fido` log type.
#[macro_export]
macro_rules! fido_log {
    ($level:ident, $($arg:tt)*) => {
        $crate::device_log!(
            $crate::device_event_log::LogType::Fido,
            $crate::device_event_log::LogLevel::$level,
            $($arg)*
        )
    };
}

/// `USB_PLOG(level, ...)`: the `Usb` log type.
#[macro_export]
macro_rules! usb_plog {
    ($level:ident, $($arg:tt)*) => {
        $crate::device_plog!(
            $crate::device_event_log::LogType::Usb,
            $crate::device_event_log::LogLevel::$level,
            $($arg)*
        )
    };
}

/// `HID_PLOG(level, ...)`: the `Hid` log type.
#[macro_export]
macro_rules! hid_plog {
    ($level:ident, $($arg:tt)*) => {
        $crate::device_plog!(
            $crate::device_event_log::LogType::Hid,
            $crate::device_event_log::LogLevel::$level,
            $($arg)*
        )
    };
}

/// `SERIAL_PLOG(level, ...)`: the `Serial` log type.
#[macro_export]
macro_rules! serial_plog {
    ($level:ident, $($arg:tt)*) => {
        $crate::device_plog!(
            $crate::device_event_log::LogType::Serial,
            $crate::device_event_log::LogLevel::$level,
            $($arg)*
        )
    };
}

/// `SCOPED_NET_LOG_IF_SLOW()`.
#[macro_export]
macro_rules! scoped_net_log_if_slow {
    ($name:expr) => {
        $crate::scoped_device_log_if_slow!($crate::device_event_log::LogType::Network, $name);
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_type_strings_match_the_cpp_names() {
        assert_eq!(log_type_string(LogType::Network), "Network");
        assert_eq!(log_type_string(LogType::Usb), "USB");
        assert_eq!(log_type_string(LogType::Hid), "HID");
        assert_eq!(log_type_string(LogType::Fido), "FIDO");
        assert_eq!(log_type_string(LogType::Unknown), "Unknown");
    }

    #[test]
    fn fallback_text_has_the_type_location_and_event() {
        assert_eq!(
            vlog_or_error_text("usb_device.cc", 42, LogType::Usb, "Device opened"),
            "USB: usb_device.cc:42 Device opened"
        );
    }

    #[test]
    fn adding_an_entry_without_a_log_does_not_panic() {
        // Error and event entries both go to the fallback. Only errors print.
        add_entry("a.cc", 1, LogType::Network, LogLevel::Error, "error");
        add_entry("a.cc", 2, LogType::Network, LogLevel::Event, "event");
        assert!(!is_initialized());
    }
}
