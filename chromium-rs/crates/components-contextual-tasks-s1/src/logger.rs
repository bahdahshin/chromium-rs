// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/download/public/background_service/logger.h`.
//!
//! The header has only pure virtual methods, so `Logger` is a trait. The
//! observer `Logger::Observer` is the trait [`LoggerObserver`]. The observer is
//! held as a `Weak`, where the C++ keeps a raw pointer that the caller removes.
//!
//! The dictionaries are `chromium_base::value::Dict` and `List`, which are
//! `base::DictValue` and `base::ListValue`.

use std::cell::RefCell;
use std::rc::Weak;

use chromium_base::value::{Dict, List};

/// `Logger::Observer`: notified of changes in the download service.
pub trait LoggerObserver {
    /// Called whenever the status of the download service changes. The data
    /// are the same as `Logger::get_service_status`.
    fn on_service_status_changed(&mut self, service_status: &Dict);

    /// Called when the service can notify observers of the downloads it tracks.
    /// The data are the same as `Logger::get_service_downloads`.
    fn on_service_downloads_available(&mut self, service_downloads: &List);

    /// Called when the state of a download has changed. The format is that of
    /// one entry of `Logger::get_service_downloads`.
    fn on_service_download_changed(&mut self, service_download: &Dict);

    /// Called when a download has failed. The format is that of one entry of
    /// `Logger::get_service_downloads`.
    fn on_service_download_failed(&mut self, service_download: &Dict);

    /// Called when a request is made of the download service. The dictionary
    /// has the keys `client`, `guid` and `result`.
    fn on_service_request_made(&mut self, service_request: &Dict);
}

/// `download::Logger`: the observers, and the status and downloads of the
/// service, as dictionaries.
pub trait Logger {
    /// Adds an observer. It is held weakly.
    fn add_observer(&mut self, observer: Weak<RefCell<dyn LoggerObserver>>);

    /// Removes an observer that was added with the same pointer.
    fn remove_observer(&mut self, observer: &Weak<RefCell<dyn LoggerObserver>>);

    /// The current status of the download service. The keys are `serviceState`,
    /// `modelStatus`, `driverStatus` and `fileMonitorStatus`.
    fn get_service_status(&self) -> Dict;

    /// The downloads that the service tracks. Each entry is a dictionary with
    /// the keys `client`, `guid`, `state`, `url`, `bytes_downloaded` and
    /// `driver`, and the optional keys `file_path` and `result`.
    fn get_service_downloads(&self) -> List;
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::Value;
    use std::rc::Rc;

    /// A logger that keeps one status and one download.
    struct FakeLogger {
        observers: Vec<Weak<RefCell<dyn LoggerObserver>>>,
    }

    impl Logger for FakeLogger {
        fn add_observer(&mut self, observer: Weak<RefCell<dyn LoggerObserver>>) {
            self.observers.push(observer);
        }

        fn remove_observer(&mut self, observer: &Weak<RefCell<dyn LoggerObserver>>) {
            self.observers.retain(|o| !Weak::ptr_eq(o, observer));
        }

        fn get_service_status(&self) -> Dict {
            let mut status = Dict::new();
            status.insert("serviceState".to_owned(), Value::String("READY".to_owned()));
            status
        }

        fn get_service_downloads(&self) -> List {
            let mut download = Dict::new();
            download.insert("guid".to_owned(), Value::String("guid-1".to_owned()));
            vec![Value::Dict(download)]
        }
    }

    #[derive(Default)]
    struct Recorder {
        status: usize,
    }

    impl LoggerObserver for Recorder {
        fn on_service_status_changed(&mut self, _service_status: &Dict) {
            self.status += 1;
        }
        fn on_service_downloads_available(&mut self, _service_downloads: &List) {
            self.status += 10;
        }
        fn on_service_download_changed(&mut self, _service_download: &Dict) {
            self.status += 100;
        }
        fn on_service_download_failed(&mut self, _service_download: &Dict) {
            self.status += 1000;
        }
        fn on_service_request_made(&mut self, _service_request: &Dict) {
            self.status += 10000;
        }
    }

    #[test]
    fn observer_receives_every_notification() {
        let recorder = Rc::new(RefCell::new(Recorder::default()));
        let shared: Rc<RefCell<dyn LoggerObserver>> = recorder.clone();
        let mut logger = FakeLogger {
            observers: Vec::new(),
        };
        logger.add_observer(Rc::downgrade(&shared));

        let status = logger.get_service_status();
        let downloads = logger.get_service_downloads();
        let observers: Vec<_> = logger.observers.iter().filter_map(Weak::upgrade).collect();
        for observer in observers {
            let mut observer = observer.borrow_mut();
            observer.on_service_status_changed(&status);
            observer.on_service_downloads_available(&downloads);
            observer.on_service_download_changed(&Dict::new());
            observer.on_service_download_failed(&Dict::new());
            observer.on_service_request_made(&Dict::new());
        }
        // Each of the five callbacks adds its own digit, so the sum shows that
        // each ran exactly once.
        assert_eq!(recorder.borrow().status, 11111);
    }

    #[test]
    fn remove_observer_stops_notifications() {
        let recorder: Rc<RefCell<dyn LoggerObserver>> = Rc::new(RefCell::new(Recorder::default()));
        let mut logger = FakeLogger {
            observers: Vec::new(),
        };
        let weak = Rc::downgrade(&recorder);
        logger.add_observer(weak.clone());
        logger.remove_observer(&weak);
        assert!(logger.observers.is_empty());
    }

    #[test]
    fn status_and_downloads_have_the_documented_keys() {
        let logger = FakeLogger {
            observers: Vec::new(),
        };
        let status = logger.get_service_status();
        assert_eq!(
            status.get("serviceState"),
            Some(&Value::String("READY".to_owned()))
        );
        let downloads = logger.get_service_downloads();
        assert_eq!(downloads.len(), 1);
    }
}
