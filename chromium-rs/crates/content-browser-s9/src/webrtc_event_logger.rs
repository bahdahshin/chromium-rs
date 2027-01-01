// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/webrtc_event_logger.h` and `.cc`.
//!
//! The C++ class has one instance per process, which is found through
//! `WebRtcEventLogger::Get()`. The instance is made on the UI thread. Here the
//! instance is held in a `thread_local!`, since an `Rc` is not `Send`. The
//! constructor of the C++ class registers the instance, and its destructor
//! clears the registration: [`register`] and [`unregister`] do that.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use net_base_s6::file_path::FilePath;

/// `content::WebRtcEventLogger`.
pub trait WebRtcEventLogger {
    /// `EnableLocalLogging(base_path)`: enables local logging of WebRTC events.
    /// Local logs are kept in response to explicit user input, are saved to
    /// `base_path`, and are never removed by the application. Logging is done
    /// on a best-effort basis.
    fn enable_local_logging(&self, base_path: &FilePath);

    /// `DisableLocalLogging()`: stops any active local logs. Peer connections
    /// added after this call do not get a local log, unless local logging is
    /// enabled again.
    fn disable_local_logging(&self);

    /// `EnableDataChannelLogging(base_path)`: enables logging of DataChannel
    /// messages to a user specific location. Logging is done on a best-effort
    /// basis.
    fn enable_data_channel_logging(&self, base_path: &FilePath);

    /// `DisableDataChannelLogging()`: stops any active DataChannel logs.
    fn disable_data_channel_logging(&self);
}

thread_local! {
    /// `g_webrtc_event_logger`.
    static INSTANCE: RefCell<Option<Weak<dyn WebRtcEventLogger>>> = const { RefCell::new(None) };
}

/// `WebRtcEventLogger::Get()`: the only instance, if one was made, else `None`.
pub fn get() -> Option<Rc<dyn WebRtcEventLogger>> {
    INSTANCE.with(|instance| instance.borrow().as_ref().and_then(Weak::upgrade))
}

/// The registration that the C++ constructor makes. The C++ `DCHECK`s that no
/// other instance is registered. This is a `debug_assert!`.
pub fn register(logger: &Rc<dyn WebRtcEventLogger>) {
    INSTANCE.with(|instance| {
        let mut instance = instance.borrow_mut();
        debug_assert!(
            instance.as_ref().and_then(Weak::upgrade).is_none(),
            "a WebRtcEventLogger is already registered"
        );
        *instance = Some(Rc::downgrade(logger));
    });
}

/// The clearing that the C++ destructor makes. The C++ `DCHECK`s that
/// `logger` is the registered instance. This is a `debug_assert!`.
pub fn unregister(logger: &Rc<dyn WebRtcEventLogger>) {
    INSTANCE.with(|instance| {
        let mut instance = instance.borrow_mut();
        debug_assert!(
            instance.as_ref().is_some_and(|registered| registered
                .upgrade()
                .is_some_and(|r| Rc::ptr_eq(&r, logger))),
            "the WebRtcEventLogger being destroyed is not the registered one"
        );
        *instance = None;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    struct CountingLogger {
        calls: Cell<u32>,
    }

    impl WebRtcEventLogger for CountingLogger {
        fn enable_local_logging(&self, _base_path: &FilePath) {
            self.calls.set(self.calls.get() + 1);
        }

        fn disable_local_logging(&self) {
            self.calls.set(self.calls.get() + 1);
        }

        fn enable_data_channel_logging(&self, _base_path: &FilePath) {
            self.calls.set(self.calls.get() + 1);
        }

        fn disable_data_channel_logging(&self) {
            self.calls.set(self.calls.get() + 1);
        }
    }

    #[test]
    fn get_is_none_until_a_logger_is_registered() {
        assert!(get().is_none());
        let logger: Rc<dyn WebRtcEventLogger> = Rc::new(CountingLogger::default());
        register(&logger);
        assert!(get().is_some_and(|found| Rc::ptr_eq(&found, &logger)));
        unregister(&logger);
        assert!(get().is_none());
    }

    #[test]
    fn a_dropped_logger_is_not_returned() {
        let logger: Rc<dyn WebRtcEventLogger> = Rc::new(CountingLogger::default());
        register(&logger);
        drop(logger);
        assert!(get().is_none());
    }

    #[test]
    fn the_four_calls_reach_the_logger() {
        let logger = Rc::new(CountingLogger::default());
        let dyn_logger: Rc<dyn WebRtcEventLogger> = logger.clone();
        register(&dyn_logger);
        let found = get().expect("a logger was registered");
        let path = FilePath::new(b"/tmp/logs".to_vec());
        found.enable_local_logging(&path);
        found.disable_local_logging();
        found.enable_data_channel_logging(&path);
        found.disable_data_channel_logging();
        assert_eq!(logger.calls.get(), 4);
        unregister(&dyn_logger);
    }
}
