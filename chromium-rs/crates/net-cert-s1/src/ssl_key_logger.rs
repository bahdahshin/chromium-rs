// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/ssl/ssl_key_logger.h` and `net/ssl/ssl_key_logger.cc`.
//!
//! The key log is one process-wide logger. BoringSSL calls the key log
//! callback from any thread and gives it no context, so the logger is a
//! process-wide static behind a mutex.
//!
//! The `DCHECK`s of the C++ are not ported. [`set_ssl_key_logger`] replaces an
//! existing logger, and [`key_log_callback`] does nothing when no logger is set,
//! where the C++ would crash.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// `SSLKeyLogger`: writes the lines of an NSS key log.
pub trait SSLKeyLogger: Send {
    /// `SSLKeyLogger::WriteLine`. The line is the bytes that BoringSSL gives,
    /// without the terminating NUL.
    fn write_line(&mut self, line: &[u8]);
}

/// The process-wide logger, which is `SSLKeyLoggerManager`'s state.
static SSL_KEY_LOGGER: Mutex<Option<Box<dyn SSLKeyLogger>>> = Mutex::new(None);

/// `SSLKeyLoggerManager::Get`: the state of the manager.
fn key_logger() -> MutexGuard<'static, Option<Box<dyn SSLKeyLogger>>> {
    SSL_KEY_LOGGER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// `SSLKeyLoggerManager::IsActive`: true when a logger is set.
pub fn is_active() -> bool {
    key_logger().is_some()
}

/// `SSLKeyLoggerManager::SetSSLKeyLogger`. Replaces the logger. Passing `None`
/// removes it, as a null pointer does in C++.
pub fn set_ssl_key_logger(logger: Option<Box<dyn SSLKeyLogger>>) {
    *key_logger() = logger;
}

/// `SSLKeyLoggerManager::KeyLogCallback`. The C++ callback takes the `SSL`
/// object as well, which it ignores, so this takes only the line. Does nothing
/// when no logger is set.
pub fn key_log_callback(line: &[u8]) {
    if let Some(logger) = key_logger().as_mut() {
        logger.write_line(line);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Arc;

    /// The key logger is process-wide. Tests that set it or read it take this
    /// lock, so that they do not see each other's logger.
    pub(crate) static KEY_LOGGER_TEST_LOCK: Mutex<()> = Mutex::new(());

    struct RecordingLogger(Arc<Mutex<Vec<Vec<u8>>>>);

    impl SSLKeyLogger for RecordingLogger {
        fn write_line(&mut self, line: &[u8]) {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(line.to_vec());
        }
    }

    #[test]
    fn logger_receives_lines_while_active() {
        let _guard = KEY_LOGGER_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        assert!(!is_active());
        // With no logger, the callback does nothing.
        key_log_callback(b"CLIENT_RANDOM dropped");

        let lines = Arc::new(Mutex::new(Vec::new()));
        set_ssl_key_logger(Some(Box::new(RecordingLogger(lines.clone()))));
        assert!(is_active());
        key_log_callback(b"CLIENT_RANDOM 00 11");
        key_log_callback(b"\x00\xff");

        set_ssl_key_logger(None);
        assert!(!is_active());
        key_log_callback(b"after removal");

        let recorded = lines.lock().unwrap_or_else(PoisonError::into_inner).clone();
        assert_eq!(
            recorded,
            vec![b"CLIENT_RANDOM 00 11".to_vec(), b"\x00\xff".to_vec()]
        );
    }
}
