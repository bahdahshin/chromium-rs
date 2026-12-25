// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/webdata/common/web_data_service_base.h` and `.cc`: the handle
//! that clients of the web data service use.
//!
//! The C++ class is ref-counted and deleted on the UI sequence. Here the owner
//! holds it in an `Rc`. The service it talks to is the trait
//! [`WebDatabaseServiceApi`], which the caller supplies: `WebDatabaseService`
//! itself is not in this crate.

use crate::web_database::{InitStatus, WebDatabase};
use std::rc::Rc;

/// `WebDataServiceBase::Handle`.
pub type Handle = i32;

/// `WebDataServiceBase::ProfileErrorCallback`: called with the status and the
/// error message.
pub type ProfileErrorCallback = Box<dyn FnOnce(InitStatus, &str)>;

/// The parts of `WebDatabaseService` that [`WebDataServiceBase`] calls.
pub trait WebDatabaseServiceApi {
    /// `RegisterDBErrorCallback(callback)`.
    fn register_db_error_callback(&self, callback: ProfileErrorCallback);
    /// Posts `WebDatabaseBackend::InitDatabase` to the database sequence, with
    /// the backend of the service.
    fn post_init_database(&self);
    /// `ShutdownDatabase()`.
    fn shutdown_database(&self);
    /// `CancelRequest(h)`.
    fn cancel_request(&self, handle: Handle);
    /// `GetDatabaseOnDB()`: the database, or `None`.
    fn get_database_on_db(&self) -> Option<&WebDatabase>;
    /// `UsesInMemoryDatabaseForTesting()`.
    fn uses_in_memory_database_for_testing(&self) -> bool;
}

/// `WebDataServiceBase`.
pub struct WebDataServiceBase<S: WebDatabaseServiceApi> {
    /// `wdbs_`. May be null, as in C++.
    wdbs: Option<Rc<S>>,
}

impl<S: WebDatabaseServiceApi> WebDataServiceBase<S> {
    /// `WebDataServiceBase(wdbs, ui_task_runner)`. The task runner is not
    /// needed, because the owner drops the value on its own sequence.
    pub fn new(wdbs: Option<Rc<S>>) -> Self {
        Self { wdbs }
    }

    /// `CancelRequest(h)`. Does nothing without a service.
    pub fn cancel_request(&self, h: Handle) {
        if let Some(wdbs) = &self.wdbs {
            wdbs.cancel_request(h);
        }
    }

    /// `ShutdownOnUISequence()`. Does nothing, as in C++.
    pub fn shutdown_on_ui_sequence(&self) {}

    /// `Init(callback)`: registers the error callback, then posts the database
    /// initialization.
    pub fn init(&self, callback: ProfileErrorCallback) {
        debug_assert!(self.wdbs.is_some());
        if let Some(wdbs) = &self.wdbs {
            wdbs.register_db_error_callback(callback);
            wdbs.post_init_database();
        }
    }

    /// `ShutdownDatabase()`.
    pub fn shutdown_database(&self) {
        if let Some(wdbs) = &self.wdbs {
            wdbs.shutdown_database();
        }
    }

    /// `GetDatabase()`: the database, or `None` without a service.
    pub fn get_database(&self) -> Option<&WebDatabase> {
        self.wdbs
            .as_ref()
            .and_then(|wdbs| wdbs.get_database_on_db())
    }

    /// `UsesInMemoryDatabaseForTesting()`.
    ///
    /// # Panics
    ///
    /// Panics without a service, as the C++ `CHECK` does.
    pub fn uses_in_memory_database_for_testing(&self) -> bool {
        match &self.wdbs {
            Some(wdbs) => wdbs.uses_in_memory_database_for_testing(),
            None => panic!("UsesInMemoryDatabaseForTesting: no service"),
        }
    }
}
