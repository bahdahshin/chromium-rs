// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/enterprise/encryption/encrypted_backend_file_operations_factory.{h,cc}`.

use std::rc::Rc;

use crypto_s1::process_bound_string::ProcessBoundString;
use crypto_s2::aead::AeadLibrary;
use net_http_s4::disk_cache::{
    BackendFileOperations, BackendFileOperationsFactory, UnboundBackendFileOperations,
};
use net_http_s4::external::SequencedTaskRunner;

use super::encrypted_backend_file_operations::{
    EncryptedBackendFileOperations, UnboundEncryptedBackendFileOperations,
};
use super::encrypted_cache_file::CryptoDeps;

/// `EncryptedBackendFileOperationsFactory`.
pub struct EncryptedBackendFileOperationsFactory<L: AeadLibrary> {
    decorated_factory: Rc<dyn BackendFileOperationsFactory>,
    primary_key: ProcessBoundString,
    deps: CryptoDeps<L>,
}

impl<L: AeadLibrary + 'static> EncryptedBackendFileOperationsFactory<L> {
    /// `EncryptedBackendFileOperationsFactory(decorated_factory, primary_key)`.
    pub fn new(
        decorated_factory: Rc<dyn BackendFileOperationsFactory>,
        primary_key: &ProcessBoundString,
        deps: CryptoDeps<L>,
    ) -> Self {
        Self {
            decorated_factory,
            primary_key: primary_key.clone(),
            deps,
        }
    }
}

impl<L: AeadLibrary + 'static> BackendFileOperationsFactory
    for EncryptedBackendFileOperationsFactory<L>
{
    /// `Create`.
    fn create(&self, task_runner: Rc<dyn SequencedTaskRunner>) -> Box<dyn BackendFileOperations> {
        Box::new(EncryptedBackendFileOperations::new(
            self.decorated_factory.create(task_runner),
            &self.primary_key,
            self.deps.clone(),
        ))
    }

    /// `CreateUnbound`.
    fn create_unbound(&self) -> Box<dyn UnboundBackendFileOperations> {
        Box::new(UnboundEncryptedBackendFileOperations::new(
            self.decorated_factory.create_unbound(),
            &self.primary_key,
            self.deps.clone(),
        ))
    }
}
