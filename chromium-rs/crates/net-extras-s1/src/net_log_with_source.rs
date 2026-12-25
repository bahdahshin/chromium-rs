// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `net::NetLogWithSource` from `net/log/net_log_with_source.h` and `.cc`.
//!
//! A `NetLogWithSource` is a NetLog and the source that its entries belong to.
//! The C++ default value keeps a dummy NetLog that never captures. Here the
//! default value has no NetLog, and every method that would log does nothing.

use chromium_base::value::{Dict, Value};
use net_base_s2::net_error_list::ERR_IO_PENDING;
use net_log_s1::net_log::NetLog;
use net_log_s1::net_log_capture_mode::{net_log_capture_includes_socket_bytes, NetLogCaptureMode};
use net_log_s1::net_log_event_type::{NetLogEventPhase, NetLogEventType};
use net_log_s1::net_log_source::NetLogSource;
use net_log_s1::net_log_source_type::NetLogSourceType;
use net_log_s1::net_log_values::{
    net_log_binary_value, net_log_params_with_bool, net_log_params_with_int,
    net_log_params_with_int64, net_log_params_with_string,
};

/// `BytesTransferredParams`. The bytes are kept only when the capture mode
/// includes socket bytes, and only when there is at least one byte.
fn bytes_transferred_params(
    byte_count: i32,
    bytes: &[u8],
    capture_mode: NetLogCaptureMode,
) -> Dict {
    let mut dict = Dict::new();
    dict.insert("byte_count".to_string(), Value::Int(byte_count));
    if net_log_capture_includes_socket_bytes(capture_mode) && byte_count > 0 {
        // The count is never more than the slice holds, because the caller
        // passes the slice that the count describes.
        let count = usize::try_from(byte_count).unwrap_or(0).min(bytes.len());
        dict.insert("bytes".to_string(), net_log_binary_value(&bytes[..count]));
    }
    dict
}

/// `net::NetLogWithSource`: a NetLog with the source of the entries it adds.
#[derive(Clone, Copy)]
pub struct NetLogWithSource<'a> {
    source: NetLogSource,
    // `None` for the default value. C++ keeps a dummy NetLog here instead.
    net_log: Option<&'a NetLog>,
}

impl std::fmt::Debug for NetLogWithSource<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NetLogWithSource")
            .field("source", &self.source)
            .field("bound", &self.net_log.is_some())
            .finish()
    }
}

impl Default for NetLogWithSource<'_> {
    /// `NetLogWithSource()`: an unbound value with an invalid source.
    fn default() -> Self {
        Self {
            source: NetLogSource::default(),
            net_log: None,
        }
    }
}

impl<'a> NetLogWithSource<'a> {
    /// The constructor that binds a source to a NetLog. The C++ class does
    /// this in its private constructor.
    fn bound(source: NetLogSource, net_log: &'a NetLog) -> Self {
        Self {
            source,
            net_log: Some(net_log),
        }
    }

    /// `AddEntry(type, phase)`: an entry with no parameters.
    pub fn add_entry(&self, event_type: NetLogEventType, phase: NetLogEventPhase) {
        if let Some(net_log) = self.net_log {
            net_log.add_entry(event_type, &self.source, phase);
        }
    }

    /// `AddEntry(type, phase, get_params)`, where the parameters do not depend
    /// on the capture mode. `get_params` runs only when the NetLog captures.
    pub fn add_entry_with_params<F: FnOnce() -> Dict>(
        &self,
        event_type: NetLogEventType,
        phase: NetLogEventPhase,
        get_params: F,
    ) {
        if let Some(net_log) = self.net_log {
            net_log.add_entry_with_params(event_type, &self.source, phase, get_params);
        }
    }

    /// `AddEntry(type, phase, get_params)`, where `get_params` takes the
    /// capture mode of each observer.
    pub fn add_entry_with_capture_mode<F: Fn(NetLogCaptureMode) -> Dict>(
        &self,
        event_type: NetLogEventType,
        phase: NetLogEventPhase,
        get_params: F,
    ) {
        if let Some(net_log) = self.net_log {
            net_log.add_entry_with_capture_mode(event_type, &self.source, phase, get_params);
        }
    }

    /// `BeginEvent(type)`.
    pub fn begin_event(&self, event_type: NetLogEventType) {
        self.add_entry(event_type, NetLogEventPhase::Begin);
    }

    /// `BeginEvent(type, get_params)`.
    pub fn begin_event_with_params<F: FnOnce() -> Dict>(
        &self,
        event_type: NetLogEventType,
        get_params: F,
    ) {
        self.add_entry_with_params(event_type, NetLogEventPhase::Begin, get_params);
    }

    /// `EndEvent(type)`.
    pub fn end_event(&self, event_type: NetLogEventType) {
        self.add_entry(event_type, NetLogEventPhase::End);
    }

    /// `EndEvent(type, get_params)`.
    pub fn end_event_with_params<F: FnOnce() -> Dict>(
        &self,
        event_type: NetLogEventType,
        get_params: F,
    ) {
        self.add_entry_with_params(event_type, NetLogEventPhase::End, get_params);
    }

    /// `AddEvent(type)`.
    pub fn add_event(&self, event_type: NetLogEventType) {
        self.add_entry(event_type, NetLogEventPhase::None);
    }

    /// `AddEvent(type, get_params)`.
    pub fn add_event_with_params<F: FnOnce() -> Dict>(
        &self,
        event_type: NetLogEventType,
        get_params: F,
    ) {
        self.add_entry_with_params(event_type, NetLogEventPhase::None, get_params);
    }

    /// `AddEventWithStringParams`.
    pub fn add_event_with_string_params(
        &self,
        event_type: NetLogEventType,
        name: &str,
        value: &str,
    ) {
        self.add_event_with_params(event_type, || net_log_params_with_string(name, value));
    }

    /// `AddEventWithIntParams`.
    pub fn add_event_with_int_params(&self, event_type: NetLogEventType, name: &str, value: i32) {
        self.add_event_with_params(event_type, || net_log_params_with_int(name, value));
    }

    /// `BeginEventWithIntParams`.
    pub fn begin_event_with_int_params(&self, event_type: NetLogEventType, name: &str, value: i32) {
        self.begin_event_with_params(event_type, || net_log_params_with_int(name, value));
    }

    /// `EndEventWithIntParams`.
    pub fn end_event_with_int_params(&self, event_type: NetLogEventType, name: &str, value: i32) {
        self.end_event_with_params(event_type, || net_log_params_with_int(name, value));
    }

    /// `AddEventWithInt64Params`.
    pub fn add_event_with_int64_params(&self, event_type: NetLogEventType, name: &str, value: i64) {
        self.add_event_with_params(event_type, || net_log_params_with_int64(name, value));
    }

    /// `BeginEventWithStringParams`.
    pub fn begin_event_with_string_params(
        &self,
        event_type: NetLogEventType,
        name: &str,
        value: &str,
    ) {
        self.begin_event_with_params(event_type, || net_log_params_with_string(name, value));
    }

    /// `AddEventReferencingSource`: the parameters are the source's.
    pub fn add_event_referencing_source(&self, event_type: NetLogEventType, source: &NetLogSource) {
        self.add_event_with_params(event_type, || source.to_event_parameters());
    }

    /// `BeginEventReferencingSource`.
    pub fn begin_event_referencing_source(
        &self,
        event_type: NetLogEventType,
        source: &NetLogSource,
    ) {
        self.begin_event_with_params(event_type, || source.to_event_parameters());
    }

    /// `AddEventWithNetErrorCode`: a non-negative code is an event with no
    /// parameters. A negative code is recorded as the `net_error` parameter.
    pub fn add_event_with_net_error_code(&self, event_type: NetLogEventType, net_error: i32) {
        debug_assert_ne!(ERR_IO_PENDING, net_error);
        if net_error >= 0 {
            self.add_event(event_type);
        } else {
            self.add_event_with_int_params(event_type, "net_error", net_error);
        }
    }

    /// `EndEventWithNetErrorCode`: the same, for the end event.
    pub fn end_event_with_net_error_code(&self, event_type: NetLogEventType, net_error: i32) {
        debug_assert_ne!(ERR_IO_PENDING, net_error);
        if net_error >= 0 {
            self.end_event(event_type);
        } else {
            self.end_event_with_int_params(event_type, "net_error", net_error);
        }
    }

    /// `AddEntryWithBoolParams`.
    pub fn add_entry_with_bool_params(
        &self,
        event_type: NetLogEventType,
        phase: NetLogEventPhase,
        name: &str,
        value: bool,
    ) {
        self.add_entry_with_params(event_type, phase, || net_log_params_with_bool(name, value));
    }

    /// `AddByteTransferEvent(type, span)`. The count is the length of the
    /// bytes, which the C++ checks to fit in an `int`.
    pub fn add_byte_transfer_event(&self, event_type: NetLogEventType, bytes: &[u8]) {
        let byte_count = i32::try_from(bytes.len()).unwrap_or(i32::MAX);
        self.add_event_with_capture_mode(event_type, |capture_mode| {
            bytes_transferred_params(byte_count, bytes, capture_mode)
        });
    }

    /// `AddByteTransferEvent(type, byte_count, bytes)`, the deprecated overload.
    /// C++ reads `byte_count` bytes from a pointer. Here only the bytes that
    /// the slice holds are used, so a count that is too large or negative is
    /// cut to the slice.
    pub fn add_byte_transfer_event_with_count(
        &self,
        event_type: NetLogEventType,
        byte_count: i32,
        bytes: &[u8],
    ) {
        let count = usize::try_from(byte_count).unwrap_or(0).min(bytes.len());
        let logged = i32::try_from(count).unwrap_or(i32::MAX);
        self.add_event_with_capture_mode(event_type, |capture_mode| {
            bytes_transferred_params(logged, &bytes[..count], capture_mode)
        });
    }

    /// Helper for the byte events: the capture-mode form of `AddEvent`.
    fn add_event_with_capture_mode<F: Fn(NetLogCaptureMode) -> Dict>(
        &self,
        event_type: NetLogEventType,
        get_params: F,
    ) {
        self.add_entry_with_capture_mode(event_type, NetLogEventPhase::None, get_params);
    }

    /// `IsCapturing`.
    pub fn is_capturing(&self) -> bool {
        self.net_log.is_some_and(|net_log| net_log.is_capturing())
    }

    /// `source()`.
    pub fn source(&self) -> &NetLogSource {
        &self.source
    }

    /// `net_log()`: the NetLog, or `None` when the source is not valid.
    pub fn net_log(&self) -> Option<&'a NetLog> {
        if self.source.is_valid() {
            self.net_log
        } else {
            None
        }
    }

    /// `Make(net_log, source_type)`. A new source gets its own ID from the
    /// NetLog. With no NetLog, the value is unbound.
    pub fn make(net_log: Option<&'a NetLog>, source_type: NetLogSourceType) -> Self {
        match net_log {
            None => Self::default(),
            Some(net_log) => {
                let source = NetLogSource::new(source_type, net_log.next_id());
                Self::bound(source, net_log)
            }
        }
    }

    /// `Make(source_type)`, with the global NetLog, `NetLog::Get()`.
    pub fn make_for_global(source_type: NetLogSourceType) -> NetLogWithSource<'static> {
        NetLogWithSource::make(Some(NetLog::get()), source_type)
    }

    /// `Make(net_log, source)`. If the NetLog is missing or the source is not
    /// valid, the value is unbound.
    pub fn make_from_source(net_log: Option<&'a NetLog>, source: &NetLogSource) -> Self {
        match net_log {
            Some(net_log) if source.is_valid() => Self::bound(*source, net_log),
            _ => Self::default(),
        }
    }

    /// `Make(source)`, with the global NetLog.
    pub fn make_from_global_source(source: &NetLogSource) -> NetLogWithSource<'static> {
        NetLogWithSource::make_from_source(Some(NetLog::get()), source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_unbound_and_not_capturing() {
        let log = NetLogWithSource::default();
        assert!(!log.source().is_valid());
        assert!(log.net_log().is_none());
        assert!(!log.is_capturing());
        // Logging on an unbound value does nothing and does not panic.
        log.add_event(NetLogEventType::Failed);
    }

    #[test]
    fn make_with_no_net_log_is_unbound() {
        let log = NetLogWithSource::make(None, NetLogSourceType::None);
        assert!(!log.source().is_valid());
        assert!(log.net_log().is_none());
    }

    #[test]
    fn make_from_invalid_source_is_unbound() {
        let log = NetLogWithSource::make_from_source(None, &NetLogSource::default());
        assert!(!log.source().is_valid());
    }
}
