// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/one_time_tokens/core/browser/one_time_token_log_sink.h`
//! and `.cc`.
//!
//! The C++ macro `LOG_OTT` and its helper `Voidify` exist only so that the
//! C++ macro parses. The Rust port is the macro [`log_ott`], which builds the
//! message only when a handler is attached.

use chromium_base::observers::{CallbackList, Subscription};
use std::fmt::Display;

/// `one_time_tokens::OneTimeTokenLogSink`: sends log messages to the handlers
/// that are attached to it.
#[derive(Default)]
pub struct OneTimeTokenLogSink {
    callback_list: CallbackList<str>,
}

impl OneTimeTokenLogSink {
    /// `OneTimeTokenLogSink::AddLogHandler()`. The handler is removed when the
    /// returned subscription is dropped.
    pub fn add_log_handler(&self, handler: impl Fn(&str) + 'static) -> Subscription {
        self.callback_list.add(handler)
    }

    /// `OneTimeTokenLogSink::IsActive()`: whether a handler is attached.
    pub fn is_active(&self) -> bool {
        !self.callback_list.is_empty()
    }

    /// `OneTimeTokenLogSink::Emit()`: sends `message` to the handlers.
    pub fn emit(&self, message: &str) {
        self.callback_list.notify(message);
    }
}

/// `one_time_tokens::LogMessageBuffer`: collects a message, and emits it to the
/// sink when it is dropped. A missing sink collects nothing.
pub struct LogMessageBuffer<'a> {
    sink: Option<&'a OneTimeTokenLogSink>,
    stream: String,
}

impl<'a> LogMessageBuffer<'a> {
    /// `LogMessageBuffer(OneTimeTokenLogSink*)`.
    pub fn new(sink: Option<&'a OneTimeTokenLogSink>) -> Self {
        Self {
            sink,
            stream: String::new(),
        }
    }

    /// `LogMessageBuffer::operator<<`: appends the text of `value`.
    pub fn push<T: Display + ?Sized>(&mut self, value: &T) -> &mut Self {
        use std::fmt::Write;
        // Writing to a String cannot fail.
        let _ = write!(self.stream, "{value}");
        self
    }
}

impl Drop for LogMessageBuffer<'_> {
    fn drop(&mut self) {
        if let Some(sink) = self.sink {
            sink.emit(&self.stream);
        }
    }
}

/// `LOG_OTT(sink)` with the values that follow it. Builds and emits the
/// message only when `sink` is set and active. The arguments are written with
/// `Display`, as the C++ streams them.
#[macro_export]
macro_rules! log_ott {
    ($sink:expr $(, $value:expr)* $(,)?) => {{
        let sink: ::core::option::Option<&$crate::one_time_token_log_sink::OneTimeTokenLogSink> = $sink;
        if let ::core::option::Option::Some(sink) = sink {
            if sink.is_active() {
                let mut buffer = $crate::one_time_token_log_sink::LogMessageBuffer::new(
                    ::core::option::Option::Some(sink),
                );
                $( buffer.push(&$value); )*
            }
        }
    }};
}
