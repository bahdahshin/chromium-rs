// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/mirroring/service/mirroring_logger.{h,cc}`.
//!
//! The C++ class posts log messages to the sequence of a `mojo::Remote` of
//! `mirroring::mojom::SessionObserver`. The Remote is not in any crate, so the
//! calls that the class makes are the trait [`SessionObserver`]. The caller
//! supplies the implementation, which must be `Send + Sync`, because a log call
//! from another thread hands the message to the thread of the observer.
//!
//! The C++ `DVLOG(1)` and `LOG(ERROR)` console output is not ported.

use std::sync::{Arc, Weak};
use std::thread::{self, ThreadId};

use chromium_base::task::{RemotePoster, TaskQueue};

/// `mirroring::mojom::SessionError`, from `components/mirroring/mojom/
/// session_observer.mojom`. The values are the declaration order, and they are
/// persisted to logs, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SessionError {
    /// ANSWER timeout.
    AnswerTimeOut = 0,
    /// Not OK answer response.
    AnswerNotOk = 1,
    /// ANSWER cast mode mismatched.
    AnswerMismatchedCastMode = 2,
    /// ANSWER ssrc length mismatched with indexes.
    AnswerMismatchedSsrcLength = 3,
    /// Multiple audio streams selected by ANSWER.
    AnswerSelectMultipleAudio = 4,
    /// Multiple video streams selected by ANSWER.
    AnswerSelectMultipleVideo = 5,
    /// Invalid index was selected.
    AnswerSelectInvalidIndex = 6,
    /// ANSWER not select audio or video.
    AnswerNoAudioOrVideo = 7,
    /// Error occurred in audio capturing.
    AudioCaptureError = 8,
    /// Error occurred in video capturing.
    VideoCaptureError = 9,
    /// Error reported by RtpStream.
    RtpStreamError = 10,
    /// Error occurred in encoding.
    EncodingError = 11,
    /// Error occurred in cast transport.
    CastTransportError = 12,
    /// Error occurred in the Open Screen session.
    OpenscreenSessionError = 13,
}

/// The calls that [`MirroringLogger`] makes on `mojom::SessionObserver`.
///
/// Both methods run on the thread of the observer, as the C++ Remote does.
pub trait SessionObserver: Send + Sync {
    /// `SessionObserver::LogInfoMessage`.
    fn log_info_message(&self, message: &str);
    /// `SessionObserver::LogErrorMessage`.
    fn log_error_message(&self, message: &str);
}

const LOG_PREFIX: &str = "mirroring.";

/// Logs informative and error messages for mirroring, and passes them back to
/// the [`SessionObserver`] when one is bound.
pub struct MirroringLogger {
    prefix: String,
    /// `None` when the C++ `mojo::Remote` is not bound.
    observer: Option<Arc<dyn SessionObserver>>,
    /// The thread that the observer is bound on, where the C++ task runner
    /// runs the tasks.
    owner: ThreadId,
    poster: RemotePoster,
    /// Held by the logger. Tasks posted from other threads check that it is
    /// alive, as the C++ `WeakPtr` does.
    alive: Arc<()>,
}

impl MirroringLogger {
    /// Must be constructed on the same thread on which `observer` is bound. The
    /// tasks of `queue` run on that thread.
    pub fn new(
        prefix: &str,
        observer: Option<Arc<dyn SessionObserver>>,
        queue: &TaskQueue,
    ) -> Self {
        Self {
            prefix: prefix.to_owned(),
            observer,
            owner: thread::current().id(),
            poster: queue.remote_poster(),
            alive: Arc::new(()),
        }
    }

    /// `MirroringLogger::LogInfo`. May be called on any thread.
    pub fn log_info(&self, message: &str) {
        let log_message = self.format(message);
        self.deliver(log_message, Level::Info);
    }

    /// `MirroringLogger::LogError`. May be called on any thread.
    pub fn log_error(&self, message: &str) {
        let log_message = self.format(message);
        self.deliver(log_message, Level::Error);
    }

    /// `MirroringLogger::LogError(SessionError, message)`. May be called on any
    /// thread.
    pub fn log_error_with_session_error(&self, error: SessionError, message: &str) {
        let log_message = format!(
            "{LOG_PREFIX}{}: SessionError ({}), {message}",
            self.prefix, error as i32
        );
        self.deliver(log_message, Level::Error);
    }

    fn format(&self, message: &str) -> String {
        format!("{LOG_PREFIX}{}: {message}", self.prefix)
    }

    /// Runs the call now on the owner thread, or posts it there.
    fn deliver(&self, message: String, level: Level) {
        if thread::current().id() == self.owner {
            self.deliver_internal(&message, level);
            return;
        }
        let observer = self.observer.clone();
        let alive: Weak<()> = Arc::downgrade(&self.alive);
        // The C++ PostTask result is not checked either.
        let _ = self.poster.post(move || {
            if alive.upgrade().is_none() {
                return;
            }
            if let Some(observer) = observer {
                match level {
                    Level::Info => observer.log_info_message(&message),
                    Level::Error => observer.log_error_message(&message),
                }
            }
        });
    }

    /// `LogInfoInternal` and `LogErrorInternal`, which run on the owner thread.
    fn deliver_internal(&self, message: &str, level: Level) {
        debug_assert_eq!(
            thread::current().id(),
            self.owner,
            "DCHECK_CALLED_ON_VALID_SEQUENCE"
        );
        if let Some(observer) = &self.observer {
            match level {
                Level::Info => observer.log_info_message(message),
                Level::Error => observer.log_error_message(message),
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Level {
    Info,
    Error,
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;
    use std::time::Duration;

    use super::*;

    #[derive(Default)]
    struct FakeObserver {
        calls: Mutex<Vec<(&'static str, String)>>,
    }

    impl SessionObserver for FakeObserver {
        fn log_info_message(&self, message: &str) {
            self.calls
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(("info", message.to_owned()));
        }

        fn log_error_message(&self, message: &str) {
            self.calls
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(("error", message.to_owned()));
        }
    }

    #[test]
    fn same_thread_messages_are_delivered_in_order_with_prefix() {
        let queue = TaskQueue::default();
        let observer = Arc::new(FakeObserver::default());
        let logger = MirroringLogger::new("cast", Some(observer.clone()), &queue);

        logger.log_info("started");
        logger.log_error("failed");
        logger.log_error_with_session_error(SessionError::EncodingError, "bad frame");

        let calls = observer.calls.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(
            *calls,
            vec![
                ("info", "mirroring.cast: started".to_owned()),
                ("error", "mirroring.cast: failed".to_owned()),
                (
                    "error",
                    "mirroring.cast: SessionError (11), bad frame".to_owned()
                ),
            ]
        );
    }

    #[test]
    fn unbound_observer_drops_messages_without_error() {
        let queue = TaskQueue::default();
        let logger = MirroringLogger::new("cast", None, &queue);
        logger.log_info("dropped");
        logger.log_error("dropped");
    }

    #[test]
    fn messages_from_another_thread_run_on_the_owner_queue() {
        let queue = TaskQueue::default();
        let observer = Arc::new(FakeObserver::default());
        let logger = Arc::new(MirroringLogger::new("cast", Some(observer.clone()), &queue));

        let other = Arc::clone(&logger);
        std::thread::spawn(move || other.log_info("from thread"))
            .join()
            .ok();
        assert!(queue.run_until_remote_task(Duration::from_secs(5)));

        let calls = observer.calls.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(
            *calls,
            vec![("info", "mirroring.cast: from thread".to_owned())]
        );
    }

    #[test]
    fn a_posted_message_is_dropped_when_the_logger_is_gone() {
        let queue = TaskQueue::default();
        let observer = Arc::new(FakeObserver::default());
        let logger = Arc::new(MirroringLogger::new("cast", Some(observer.clone()), &queue));
        let other = Arc::clone(&logger);
        std::thread::spawn(move || other.log_info("late"))
            .join()
            .ok();
        drop(logger);
        // The task was posted while the logger was alive, and runs after it is
        // gone. It must not deliver.
        assert!(queue.run_until_remote_task(Duration::from_secs(5)));
        assert!(observer
            .calls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty());
    }
}
