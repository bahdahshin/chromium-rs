// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/notebooks/public/notebooks_network_service.h` and its
//! `.cc`.
//!
//! [`NotebooksNetworkService`] is the interface of the Notebooks network calls.
//! The C++ class is pure virtual, so it is a trait.

/// `notebooks::NotebooksNetworkService::NetworkLoaderStatus`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum NetworkLoaderStatus {
    #[default]
    Unknown = 0,
    Success = 1,
    TransientFailure = 2,
    PersistentFailure = 3,
}

/// `NotebooksNetworkService::LoadResult`: the result of one network call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadResult {
    /// `std::string result_bytes`. Binary data, so it is bytes.
    pub result_bytes: Vec<u8>,
    /// `status`.
    pub status: NetworkLoaderStatus,
    /// `network_error_code`.
    pub network_error_code: i32,
}

impl Default for LoadResult {
    /// `LoadResult() = default`: no bytes, unknown status, and error code 0.
    fn default() -> Self {
        Self {
            result_bytes: Vec::new(),
            status: NetworkLoaderStatus::Unknown,
            network_error_code: 0,
        }
    }
}

impl LoadResult {
    /// `LoadResult(result_bytes, status, network_error_code)`.
    pub fn new(
        result_bytes: Vec<u8>,
        status: NetworkLoaderStatus,
        network_error_code: i32,
    ) -> Self {
        Self {
            result_bytes,
            status,
            network_error_code,
        }
    }
}

/// `NotebooksNetworkService::NetworkLoaderCallback`.
pub type NetworkLoaderCallback = Box<dyn FnOnce(Box<LoadResult>)>;

/// `notebooks::NotebooksNetworkService`.
pub trait NotebooksNetworkService {
    /// `CreateNotebook(notebook_display_name, callback)`.
    fn create_notebook(&mut self, notebook_display_name: &str, callback: NetworkLoaderCallback);

    /// `CreateNotebookSource(notebook_id, source_id, callback)`.
    fn create_notebook_source(
        &mut self,
        notebook_id: &str,
        source_id: &str,
        callback: NetworkLoaderCallback,
    );

    /// `ListNotebooksForUser(callback)`.
    fn list_notebooks_for_user(&mut self, callback: NetworkLoaderCallback);
}
