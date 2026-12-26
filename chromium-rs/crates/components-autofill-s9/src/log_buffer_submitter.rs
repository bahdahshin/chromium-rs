// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/logging/log_buffer_submitter.{h,cc}`.
//!
//! The C++ header is not ported by any other crate, so the class is here. The
//! C++ move constructors and assignments are Rust moves, which need no flag.
//! The buffer submits its entry when the submitter is dropped.

use crate::log_manager::LogManager;
use components_autofill_s3::logging::log_buffer::LogBuffer;
use components_autofill_s3::logging::log_macros::LoggerTraits;

/// `IsLoggingActive(LogManager*)`: true if there is a manager and it is active.
pub fn is_logging_active(log_manager: Option<&dyn LogManager>) -> bool {
    log_manager.is_some_and(|manager| manager.is_logging_active())
}

/// `LogBufferSubmitter`: a buffer that is submitted to a [`LogManager`] when it
/// is dropped. Write into it through [`LogBufferSubmitter::buffer`].
pub struct LogBufferSubmitter<'a> {
    /// The manager the entry is submitted to, which may be absent.
    log_manager: Option<&'a dyn LogManager>,
    buffer: LogBuffer,
    /// If false, the drop does not submit anything.
    destruct_with_logging: bool,
}

impl<'a> LogBufferSubmitter<'a> {
    /// `LogBufferSubmitter(LogManager*)`. The buffer is active if the manager
    /// is.
    pub fn new(log_manager: Option<&'a dyn LogManager>) -> Self {
        let buffer = LogBuffer::with_active(is_logging_active(log_manager));
        let destruct_with_logging = buffer.active();
        Self {
            log_manager,
            buffer,
            destruct_with_logging,
        }
    }

    /// `buffer()`: the buffer to write the entry into.
    pub fn buffer(&mut self) -> &mut LogBuffer {
        &mut self.buffer
    }
}

impl Drop for LogBufferSubmitter<'_> {
    fn drop(&mut self) {
        if !self.destruct_with_logging {
            return;
        }
        let Some(log_manager) = self.log_manager else {
            return;
        };
        if let Some(message) = self.buffer.retrieve_result() {
            log_manager.process_log(message);
        }
    }
}

impl LoggerTraits for LogBufferSubmitter<'_> {
    fn active(&self) -> bool {
        self.buffer.active()
    }

    fn stream_mut(&mut self) -> Option<&mut LogBuffer> {
        Some(&mut self.buffer)
    }
}

/// `LOG_AF(*log_manager) << ...`: writes one entry to `log_manager`. `write`
/// runs only if logging is active, as the C++ streams do.
pub fn log_af_to_manager(log_manager: &dyn LogManager, write: impl FnOnce(&mut LogBuffer)) {
    if !log_manager.is_logging_active() {
        return;
    }
    let mut submitter = log_manager.log();
    write(submitter.buffer());
}
