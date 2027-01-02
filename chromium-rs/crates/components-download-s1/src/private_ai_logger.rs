// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/private_ai/common/private_ai_logger.h` and `.cc`.
//!
//! The logging calls (`VLOG` and `LOG(ERROR)`) are not ported. Only the
//! notification of the observers is.

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// `base::Location`: where a message was logged. The name is the function
/// that called, as `std::any::type_name` gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    pub file_name: &'static str,
    pub line_number: u32,
    pub function_name: &'static str,
}

impl Location {
    /// Builds a location. `from_here!` is the usual way to make one.
    pub const fn new(
        file_name: &'static str,
        line_number: u32,
        function_name: &'static str,
    ) -> Self {
        Self {
            file_name,
            line_number,
            function_name,
        }
    }
}

/// `FROM_HERE`: the location of the macro call.
#[macro_export]
macro_rules! from_here {
    () => {{
        fn here() {}
        $crate::private_ai_logger::Location::new(
            file!(),
            line!(),
            ::std::any::type_name_of_val(&here),
        )
    }};
}

/// `PrivateAiLogger::Observer`. Both methods do nothing by default.
pub trait Observer {
    fn on_log_info(&self, location: &Location, message: &str) {
        let _ = (location, message);
    }

    fn on_log_error(&self, location: &Location, message: &str) {
        let _ = (location, message);
    }
}

/// `PrivateAiLogger`: passes log messages on to its observers.
#[derive(Default)]
pub struct PrivateAiLogger {
    observers: ObserverList<dyn Observer>,
}

impl PrivateAiLogger {
    /// `PrivateAiLogger()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `LogInfo()`: notifies the observers of an info message.
    pub fn log_info(&self, location: Location, message: &str) {
        self.observers
            .notify(|observer| observer.on_log_info(&location, message));
    }

    /// `LogError()`: notifies the observers of an error message.
    pub fn log_error(&self, location: Location, message: &str) {
        self.observers
            .notify(|observer| observer.on_log_error(&location, message));
    }

    /// `AddObserver()`. The list keeps a `Weak` reference, so the caller's `Rc`
    /// keeps the observer alive.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver()`.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.remove(observer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records the messages that it is given, as a mock does.
    #[derive(Default)]
    struct RecordingObserver {
        infos: RefCell<Vec<String>>,
        errors: RefCell<Vec<String>>,
    }

    impl Observer for RecordingObserver {
        fn on_log_info(&self, _location: &Location, message: &str) {
            self.infos.borrow_mut().push(message.to_owned());
        }

        fn on_log_error(&self, _location: &Location, message: &str) {
            self.errors.borrow_mut().push(message.to_owned());
        }
    }

    #[test]
    fn notifies_observers_on_logging() {
        let logger = PrivateAiLogger::new();
        let observer = Rc::new(RecordingObserver::default());
        let observer_dyn: Rc<dyn Observer> = observer.clone();
        logger.add_observer(&observer_dyn);

        logger.log_info(crate::from_here!(), "info message");
        assert_eq!(*observer.infos.borrow(), vec!["info message".to_owned()]);

        logger.log_error(crate::from_here!(), "error message");
        assert_eq!(*observer.errors.borrow(), vec!["error message".to_owned()]);

        logger.remove_observer(&observer_dyn);
        // Should not notify after removal.
        logger.log_info(crate::from_here!(), "another info message");
        assert_eq!(observer.infos.borrow().len(), 1);
    }
}
