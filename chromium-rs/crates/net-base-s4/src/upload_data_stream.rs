// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/upload_data_stream.h` and `net/base/upload_data_stream.cc`,
//! in part.
//!
//! The C++ class is a base class. Its three pure virtual methods, `InitInternal`,
//! `ReadInternal` and `ResetInternal`, are implemented by subclasses. Here the
//! base state is [`UploadDataStreamState`], the subclass is a type that
//! implements [`UploadDataStreamInternal`], and [`UploadDataStream`] pairs
//! them. The subclass gets the base state as an argument, where C++ would call
//! the protected methods of the base.
//!
//! `GetElementReaders` is a virtual method that returns the
//! `UploadElementReader`s of the subclass. It is
//! [`UploadDataStreamInternal::get_element_readers`], with the base method
//! giving `None`, and [`UploadDataStream::get_element_readers`] calls it.
//!
//! A null callback is `None`. The C++ `DCHECK`s are `debug_assert!`s. A
//! `CHECK` that would abort is kept as a `debug_assert!` too, since no caller
//! can recover from it here.

use chromium_base::value::Dict;
use net_base_s2::net_error_list::{Error, ERR_ABORTED, ERR_IO_PENDING, OK};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_log_s1::net_log_event_type::NetLogEventType;

use crate::upload_element_reader::UploadElementReader;
use crate::upload_progress::UploadProgress;

/// The state that every upload stream has. The subclass reads it and changes it
/// through the methods of this type.
pub struct UploadDataStreamState<'a> {
    total_size: u64,
    current_position: u64,
    identifier: i64,
    is_chunked: bool,
    has_null_source: bool,
    initialized_successfully: bool,
    is_eof: bool,
    callback: Option<CompletionOnceCallback>,
    net_log: NetLogWithSource<'a>,
}

impl<'a> UploadDataStreamState<'a> {
    /// Creates the state of a stream that is not chunked, with no null source.
    pub fn new(is_chunked: bool, identifier: i64) -> Self {
        Self::with_null_source(is_chunked, false, identifier)
    }

    /// Creates the state of a stream.
    pub fn with_null_source(is_chunked: bool, has_null_source: bool, identifier: i64) -> Self {
        Self {
            total_size: 0,
            current_position: 0,
            identifier,
            is_chunked,
            has_null_source,
            initialized_successfully: false,
            is_eof: false,
            callback: None,
            net_log: NetLogWithSource::default(),
        }
    }

    /// The total size of the upload. It is known once the stream is initialized.
    pub fn size(&self) -> u64 {
        self.total_size
    }

    /// The number of bytes read so far.
    pub fn position(&self) -> u64 {
        self.current_position
    }

    /// The identifier of the stream.
    pub fn identifier(&self) -> i64 {
        self.identifier
    }

    /// Whether the stream is sent with chunked encoding.
    pub fn is_chunked(&self) -> bool {
        self.is_chunked
    }

    /// Whether the stream has a null source.
    pub fn has_null_source(&self) -> bool {
        self.has_null_source
    }

    /// Sets the total size. Only for a stream that is not chunked and not yet initialized.
    pub fn set_size(&mut self, size: u64) {
        debug_assert!(!self.initialized_successfully);
        debug_assert!(!self.is_chunked);
        self.total_size = size;
    }

    /// Marks the end of a chunked stream. Only after initialization.
    pub fn set_is_final_chunk(&mut self) {
        debug_assert!(self.initialized_successfully);
        debug_assert!(self.is_chunked);
        debug_assert!(!self.is_eof);
        self.is_eof = true;
    }

    /// Records the result of initialization, and runs the pending callback.
    pub fn on_init_completed(&mut self, result: Error) {
        debug_assert_ne!(ERR_IO_PENDING, result);
        debug_assert!(!self.initialized_successfully);
        debug_assert_eq!(0, self.current_position);
        debug_assert!(!self.is_eof);
        if result == OK {
            self.initialized_successfully = true;
            if !self.is_chunked && self.total_size == 0 {
                self.is_eof = true;
            }
        }
        let (total_size, is_chunked) = (self.total_size, self.is_chunked);
        self.net_log
            .end_event_with_params(NetLogEventType::UploadDataStreamInit, || {
                net_log_init_end_info_params(result, total_size, is_chunked)
            });
        if let Some(callback) = self.callback.take() {
            callback(result);
        }
    }

    /// Records the result of a read, and runs the pending callback.
    pub fn on_read_completed(&mut self, result: Error) {
        debug_assert!(self.initialized_successfully);
        debug_assert!(result != 0 || self.is_eof);
        debug_assert_ne!(ERR_IO_PENDING, result);
        if let Ok(read) = u64::try_from(result) {
            if read > 0 {
                self.current_position = self.current_position.saturating_add(read);
                if !self.is_chunked {
                    debug_assert!(self.current_position <= self.total_size);
                    if self.current_position == self.total_size {
                        self.is_eof = true;
                    }
                }
            }
        }
        self.net_log
            .end_event_with_net_error_code(NetLogEventType::UploadDataStreamRead, result);
        if let Some(callback) = self.callback.take() {
            callback(result);
        }
    }

    /// The progress of the upload. While initialization or rewinding is in
    /// progress, this is empty.
    pub fn upload_progress(&self) -> UploadProgress {
        if !self.initialized_successfully {
            return UploadProgress::new();
        }
        UploadProgress::from_position_and_size(self.current_position, self.total_size)
    }
}

/// The part of an upload stream that a subclass implements.
pub trait UploadDataStreamInternal {
    /// Starts initialization. Returns `OK`, an error, or `ERR_IO_PENDING`.
    fn init_internal(
        &mut self,
        state: &mut UploadDataStreamState<'_>,
        net_log: NetLogWithSource<'_>,
    ) -> Error;

    /// Reads into `buf`. Returns the number of bytes, an error, or `ERR_IO_PENDING`.
    fn read_internal(&mut self, state: &mut UploadDataStreamState<'_>, buf: &mut [u8]) -> Error;

    /// Clears the subclass state, so that the stream can be initialized again.
    fn reset_internal(&mut self, state: &mut UploadDataStreamState<'_>);

    /// Whether the whole upload is in memory. The C++ default is `false`.
    fn is_in_memory(&self) -> bool {
        false
    }

    /// Whether HTTP/1.1 may be used for the upload. The C++ default is `true`.
    fn allow_http1(&self) -> bool {
        true
    }

    /// The progress of the upload. `GetUploadProgress` is virtual in C++, so a
    /// subclass may replace it. The default is the progress of the base state.
    fn get_upload_progress(&self, state: &UploadDataStreamState<'_>) -> UploadProgress {
        state.upload_progress()
    }

    /// The element readers that the subclass owns, if it has any. The C++
    /// default is `nullptr`, which is `None` here.
    fn get_element_readers(&self) -> Option<&[Box<dyn UploadElementReader>]> {
        None
    }
}

/// An upload stream: the base state with the subclass that reads the data.
pub struct UploadDataStream<'a, I: UploadDataStreamInternal> {
    state: UploadDataStreamState<'a>,
    internal: I,
}

impl<'a, I: UploadDataStreamInternal> UploadDataStream<'a, I> {
    /// Creates a stream with `internal` as the subclass.
    pub fn new(internal: I, is_chunked: bool, has_null_source: bool, identifier: i64) -> Self {
        Self {
            state: UploadDataStreamState::with_null_source(is_chunked, has_null_source, identifier),
            internal,
        }
    }

    /// The base state of the stream.
    pub fn state(&self) -> &UploadDataStreamState<'a> {
        &self.state
    }

    /// The subclass.
    pub fn internal(&self) -> &I {
        &self.internal
    }

    /// The element readers of the subclass, if it has any. See
    /// [`UploadDataStreamInternal::get_element_readers`].
    pub fn get_element_readers(&self) -> Option<&[Box<dyn UploadElementReader>]> {
        self.internal.get_element_readers()
    }

    /// Starts initialization. `callback` is kept when the result is pending.
    pub fn init(
        &mut self,
        callback: Option<CompletionOnceCallback>,
        net_log: NetLogWithSource<'a>,
    ) -> Error {
        self.reset();
        debug_assert!(!self.state.initialized_successfully);
        debug_assert!(self.state.callback.is_none());
        debug_assert!(callback.is_some() || self.internal.is_in_memory());
        self.state.net_log = net_log;
        self.state
            .net_log
            .begin_event(NetLogEventType::UploadDataStreamInit);
        let result = self.internal.init_internal(&mut self.state, net_log);
        if result == ERR_IO_PENDING {
            debug_assert!(!self.internal.is_in_memory());
            self.state.callback = callback;
        } else {
            self.state.on_init_completed(result);
        }
        result
    }

    /// Reads into `buf`. `callback` is kept when the result is pending.
    pub fn read(&mut self, buf: &mut [u8], callback: Option<CompletionOnceCallback>) -> Error {
        debug_assert!(callback.is_some() || self.internal.is_in_memory());
        debug_assert!(self.state.initialized_successfully);
        debug_assert!(!buf.is_empty());
        let current_position = self.state.current_position;
        self.state
            .net_log
            .begin_event_with_params(NetLogEventType::UploadDataStreamRead, || {
                net_log_read_info_params(current_position)
            });
        let mut result = 0;
        if !self.state.is_eof {
            result = self.internal.read_internal(&mut self.state, buf);
        }
        if result == ERR_IO_PENDING {
            debug_assert!(!self.internal.is_in_memory());
            self.state.callback = callback;
        } else {
            self.state.on_read_completed(result);
        }
        result
    }

    /// Whether the end of the stream has been reached.
    pub fn is_eof(&self) -> bool {
        debug_assert!(self.state.initialized_successfully);
        debug_assert!(
            self.state.is_chunked
                || self.state.is_eof == (self.state.current_position == self.state.total_size)
        );
        self.state.is_eof
    }

    /// Resets the stream. A pending callback is dropped, and its net log event is ended with `ERR_ABORTED`.
    pub fn reset(&mut self) {
        // A pending callback means that an init or a read is being cancelled.
        if self.state.callback.is_some() {
            if !self.state.initialized_successfully {
                // Initialization is being aborted.
                self.state.net_log.end_event_with_net_error_code(
                    NetLogEventType::UploadDataStreamInit,
                    ERR_ABORTED,
                );
            } else {
                // A read is being aborted.
                self.state.net_log.end_event_with_net_error_code(
                    NetLogEventType::UploadDataStreamRead,
                    ERR_ABORTED,
                );
            }
        }
        self.state.current_position = 0;
        self.state.initialized_successfully = false;
        self.state.is_eof = false;
        self.state.total_size = 0;
        self.state.callback = None;
        self.internal.reset_internal(&mut self.state);
    }

    /// The progress of the upload. The subclass may replace it.
    pub fn get_upload_progress(&self) -> UploadProgress {
        self.internal.get_upload_progress(&self.state)
    }
}

fn net_log_init_end_info_params(result: Error, total_size: u64, is_chunked: bool) -> Dict {
    let mut dict = Dict::new();
    dict.insert(
        "net_error".to_string(),
        chromium_base::value::Value::Int(result),
    );
    dict.insert(
        "total_size".to_string(),
        chromium_base::value::Value::Int(i32::try_from(total_size).unwrap_or(i32::MAX)),
    );
    dict.insert(
        "is_chunked".to_string(),
        chromium_base::value::Value::Bool(is_chunked),
    );
    dict
}

fn net_log_read_info_params(current_position: u64) -> Dict {
    let mut dict = Dict::new();
    dict.insert(
        "current_position".to_string(),
        chromium_base::value::Value::Int(i32::try_from(current_position).unwrap_or(i32::MAX)),
    );
    dict
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A subclass that keeps the default progress.
    struct Plain;

    impl UploadDataStreamInternal for Plain {
        fn init_internal(
            &mut self,
            state: &mut UploadDataStreamState<'_>,
            _net_log: NetLogWithSource<'_>,
        ) -> Error {
            state.set_size(4);
            OK
        }

        fn read_internal(
            &mut self,
            _state: &mut UploadDataStreamState<'_>,
            _buf: &mut [u8],
        ) -> Error {
            0
        }

        fn reset_internal(&mut self, _state: &mut UploadDataStreamState<'_>) {}

        // An in-memory stream may be initialized without a callback.
        fn is_in_memory(&self) -> bool {
            true
        }
    }

    /// A subclass that replaces `GetUploadProgress`, as a C++ subclass may.
    struct Overriding {
        progress: UploadProgress,
    }

    impl UploadDataStreamInternal for Overriding {
        fn init_internal(
            &mut self,
            state: &mut UploadDataStreamState<'_>,
            _net_log: NetLogWithSource<'_>,
        ) -> Error {
            state.set_size(4);
            OK
        }

        fn read_internal(
            &mut self,
            _state: &mut UploadDataStreamState<'_>,
            _buf: &mut [u8],
        ) -> Error {
            0
        }

        fn reset_internal(&mut self, _state: &mut UploadDataStreamState<'_>) {}

        fn is_in_memory(&self) -> bool {
            true
        }

        fn get_upload_progress(&self, _state: &UploadDataStreamState<'_>) -> UploadProgress {
            self.progress
        }
    }

    #[test]
    fn default_progress_is_empty_before_init_and_full_after() {
        let mut stream = UploadDataStream::new(Plain, false, false, 1);
        assert_eq!(stream.get_upload_progress(), UploadProgress::new());
        assert_eq!(stream.init(None, NetLogWithSource::default()), OK);
        assert_eq!(
            stream.get_upload_progress(),
            UploadProgress::from_position_and_size(0, 4)
        );
    }

    #[test]
    fn subclass_can_replace_upload_progress() {
        let progress = UploadProgress::from_position_and_size(7, 9);
        let mut stream = UploadDataStream::new(Overriding { progress }, false, false, 1);
        assert_eq!(stream.init(None, NetLogWithSource::default()), OK);
        assert_eq!(stream.get_upload_progress(), progress);
    }
}
