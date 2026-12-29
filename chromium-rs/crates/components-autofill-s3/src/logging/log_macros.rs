// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/logging/log_macros.h`.
//!
//! `LOG_AF(logger)` in C++ streams into the logger only when it is active. The
//! C++ macro uses a `Voidify` trick to make that a single expression. Here
//! [`log_af`] takes a closure instead, and the closure does not run when the
//! logger is inactive, so the streamed values are not computed either.

use super::log_buffer::LogBuffer;

/// `internal::LoggerTraits<T>`: tells whether a logger is active and gives the
/// stream it writes to.
pub trait LoggerTraits {
    /// Returns true iff logging to this logger should be enabled.
    fn active(&self) -> bool;

    /// Returns the stream to write to, or `None` if there is no stream. Only
    /// called after [`LoggerTraits::active`] returned true.
    fn stream_mut(&mut self) -> Option<&mut LogBuffer>;
}

/// `LOG_AF(logger) << ...`: runs `write` on the stream of `logger` if the
/// logger is active. Otherwise `write` does not run.
pub fn log_af<L: LoggerTraits + ?Sized>(logger: &mut L, write: impl FnOnce(&mut LogBuffer)) {
    if !logger.active() {
        return;
    }
    if let Some(stream) = logger.stream_mut() {
        write(stream);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inactive_logger_does_not_run_the_stream_code() {
        let mut logger = LogBuffer::with_active(false);
        let mut ran = false;
        log_af(&mut logger, |_| ran = true);
        assert!(!ran);
        assert!(logger.retrieve_result().is_none());
    }

    #[test]
    fn active_logger_writes_to_its_stream() {
        let mut logger = LogBuffer::new();
        log_af(&mut logger, |buf| {
            buf.text("foo");
        });
        assert_eq!(
            logger
                .retrieve_result()
                .map(|d| Value::Dict(d).to_json())
                .as_deref(),
            Some(r#"{"type":"text","value":"foo"}"#)
        );
    }

    #[test]
    fn missing_pointer_is_not_active() {
        let mut none: Option<&mut LogBuffer> = None;
        let mut ran = false;
        log_af(&mut none, |_| ran = true);
        assert!(!ran);
    }

    use chromium_base::value::Value;
}
