// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Downloads the user's contact list from the server
//! (`NearbyShareContactDownloader`).
//!
//! The C++ class is a base class with the virtual `OnRun()`, which starts the
//! request. Here `run` marks the downloader as run and gives the device id;
//! the owner starts the request and reports the outcome with `succeed` or
//! `fail`. The contact record type is a parameter, since the protocol buffer
//! is not in the tree.

/// Invoked with the contacts and the number of unreachable contacts that were
/// filtered out.
pub type SuccessCallback<C> = Box<dyn FnOnce(Vec<C>, u32)>;

/// Invoked when the contact list download fails.
pub type FailureCallback = Box<dyn FnOnce()>;

/// An instance is used once: the download begins when `run` is called.
pub struct NearbyShareContactDownloader<C> {
    was_run: bool,
    device_id: String,
    success_callback: Option<SuccessCallback<C>>,
    failure_callback: Option<FailureCallback>,
}

impl<C> NearbyShareContactDownloader<C> {
    /// `device_id` is the ID that the Nearby server uses to tell the devices of
    /// one account apart.
    pub fn new(
        device_id: &str,
        success_callback: SuccessCallback<C>,
        failure_callback: FailureCallback,
    ) -> Self {
        Self {
            was_run: false,
            device_id: device_id.to_owned(),
            success_callback: Some(success_callback),
            failure_callback: Some(failure_callback),
        }
    }

    /// The device ID. Read by the request that the owner starts.
    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    /// Starts the contact list download: marks the downloader as run and
    /// returns the device ID for the request.
    ///
    /// # Panics
    ///
    /// Panics when the downloader was already run (`CHECK`).
    pub fn run(&mut self) -> &str {
        assert!(!self.was_run, "the contact downloader was run twice");
        self.was_run = true;
        &self.device_id
    }

    /// Invokes the success callback with the contacts. It runs only once.
    ///
    /// # Panics
    ///
    /// Panics when the downloader was not run, or when it already completed.
    pub fn succeed(&mut self, contacts: Vec<C>, num_unreachable_contacts_filtered_out: u32) {
        assert!(self.was_run, "the contact downloader was not run");
        let callback = self
            .success_callback
            .take()
            .expect("the contact downloader already completed");
        callback(contacts, num_unreachable_contacts_filtered_out);
    }

    /// Invokes the failure callback. It runs only once.
    ///
    /// # Panics
    ///
    /// Panics when the downloader was not run, or when it already completed.
    pub fn fail(&mut self) {
        assert!(self.was_run, "the contact downloader was not run");
        let callback = self
            .failure_callback
            .take()
            .expect("the contact downloader already completed");
        callback();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    type Log = Rc<RefCell<Vec<String>>>;

    fn downloader(log: &Log) -> NearbyShareContactDownloader<u32> {
        let success_log = Rc::clone(log);
        let failure_log = Rc::clone(log);
        NearbyShareContactDownloader::new(
            "device-1",
            Box::new(move |contacts, filtered| {
                success_log
                    .borrow_mut()
                    .push(format!("success {contacts:?} {filtered}"));
            }),
            Box::new(move || failure_log.borrow_mut().push("failure".to_owned())),
        )
    }

    #[test]
    fn run_gives_the_device_id() {
        let log = Log::default();
        let mut contact_downloader = downloader(&log);
        assert_eq!(contact_downloader.device_id(), "device-1");
        assert_eq!(contact_downloader.run(), "device-1");
    }

    #[test]
    fn succeed_passes_the_contacts_on() {
        let log = Log::default();
        let mut contact_downloader = downloader(&log);
        contact_downloader.run();
        contact_downloader.succeed(vec![1, 2], 3);
        assert_eq!(*log.borrow(), vec!["success [1, 2] 3".to_owned()]);
    }

    #[test]
    fn fail_runs_the_failure_callback() {
        let log = Log::default();
        let mut contact_downloader = downloader(&log);
        contact_downloader.run();
        contact_downloader.fail();
        assert_eq!(*log.borrow(), vec!["failure".to_owned()]);
    }

    #[test]
    #[should_panic(expected = "was run twice")]
    fn running_twice_panics() {
        let log = Log::default();
        let mut contact_downloader = downloader(&log);
        contact_downloader.run();
        contact_downloader.run();
    }

    #[test]
    #[should_panic(expected = "was not run")]
    fn succeed_before_run_panics() {
        let log = Log::default();
        let mut contact_downloader = downloader(&log);
        contact_downloader.succeed(Vec::new(), 0);
    }

    #[test]
    #[should_panic(expected = "already completed")]
    fn completing_twice_panics() {
        let log = Log::default();
        let mut contact_downloader = downloader(&log);
        contact_downloader.run();
        contact_downloader.fail();
        contact_downloader.fail();
    }
}
