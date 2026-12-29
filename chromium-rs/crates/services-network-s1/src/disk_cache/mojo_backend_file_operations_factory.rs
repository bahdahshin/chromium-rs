// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/disk_cache/mojo_backend_file_operations_factory.h`
//! and `services/network/disk_cache/mojo_backend_file_operations_factory.cc`.
//!
//! The factory asks the mojom `HttpCacheBackendFileOperationsFactory` for a
//! new `HttpCacheBackendFileOperations`. That call is the trait
//! [`HttpCacheBackendFileOperationsFactoryRemote`], which the caller implements
//! over mojo, as for [`super::mojo_backend_file_operations`].

use std::rc::Rc;

use net_http_s4::disk_cache::{
    BackendFileOperations, BackendFileOperationsFactory, UnboundBackendFileOperations,
};
use net_http_s4::external::SequencedTaskRunner;

use super::mojo_backend_file_operations::{
    HttpCacheBackendFileOperationsRemote, MojoBackendFileOperations,
    UnboundMojoBackendFileOperations,
};

/// The synchronous `Create` of the mojom `HttpCacheBackendFileOperationsFactory`.
pub trait HttpCacheBackendFileOperationsFactoryRemote {
    /// `Create(receiver)`: a new remote for one `HttpCacheBackendFileOperations`.
    fn create(&self) -> Rc<dyn HttpCacheBackendFileOperationsRemote>;
}

/// `network::MojoBackendFileOperationsFactory`.
pub struct MojoBackendFileOperationsFactory {
    remote: Box<dyn HttpCacheBackendFileOperationsFactoryRemote>,
}

impl MojoBackendFileOperationsFactory {
    /// The constructor, from the factory's remote.
    pub fn new(remote: Box<dyn HttpCacheBackendFileOperationsFactoryRemote>) -> Self {
        Self { remote }
    }
}

impl BackendFileOperationsFactory for MojoBackendFileOperationsFactory {
    fn create(&self, task_runner: Rc<dyn SequencedTaskRunner>) -> Box<dyn BackendFileOperations> {
        Box::new(MojoBackendFileOperations::new(
            self.remote.create(),
            Some(task_runner),
        ))
    }

    fn create_unbound(&self) -> Box<dyn UnboundBackendFileOperations> {
        Box::new(UnboundMojoBackendFileOperations::new(self.remote.create()))
    }
}
