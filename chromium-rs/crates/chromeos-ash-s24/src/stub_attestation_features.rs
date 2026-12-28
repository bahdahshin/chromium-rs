// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/attestation/stub_attestation_features.{h,cc}`.

use std::rc::Rc;

use crate::attestation_features::{self, AttestationFeatures, DelayedTasks};

/// `StubAttestationFeatures`: attestation features with settable answers.
#[derive(Debug, Default)]
pub struct StubAttestationFeatures {
    is_available: bool,
    is_rsa_supported: bool,
    is_ecc_supported: bool,
}

impl StubAttestationFeatures {
    /// `CreateAttestationNotAvailable`.
    pub fn create_attestation_not_available() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// `CreateSupportRsaOnly`.
    pub fn create_support_rsa_only() -> Rc<Self> {
        let mut result = Self::default();
        result.set_is_available(true);
        result.set_is_rsa_supported(true);
        Rc::new(result)
    }

    /// `CreateSupportAll`.
    pub fn create_support_all() -> Rc<Self> {
        let mut result = Self::default();
        result.set_is_available(true);
        result.set_is_rsa_supported(true);
        result.set_is_ecc_supported(true);
        Rc::new(result)
    }

    /// `Clear`: all answers back to false.
    pub fn clear(&mut self) {
        self.is_available = false;
        self.is_rsa_supported = false;
        self.is_ecc_supported = false;
    }

    /// `set_is_available`.
    pub fn set_is_available(&mut self, is_available: bool) {
        self.is_available = is_available;
    }

    /// `set_is_rsa_supported`.
    pub fn set_is_rsa_supported(&mut self, is_supported: bool) {
        self.is_rsa_supported = is_supported;
    }

    /// `set_is_ecc_supported`.
    pub fn set_is_ecc_supported(&mut self, is_supported: bool) {
        self.is_ecc_supported = is_supported;
    }
}

impl AttestationFeatures for StubAttestationFeatures {
    fn init(&self) {}

    fn is_attestation_available(&self) -> bool {
        self.is_available
    }

    fn is_rsa_supported(&self) -> bool {
        self.is_rsa_supported
    }

    fn is_ecc_supported(&self) -> bool {
        self.is_ecc_supported
    }
}

/// `ScopedStubAttestationFeatures`: installs a stub as the singleton for its
/// lifetime. Its destructor checks that the stub is still the installed one.
#[derive(Debug)]
pub struct ScopedStubAttestationFeatures {
    attestation_features: Rc<StubAttestationFeatures>,
}

impl ScopedStubAttestationFeatures {
    /// The default constructor: installs a stub that supports everything.
    /// `tasks` is the task runner that the singleton uses.
    pub fn new(tasks: Rc<dyn DelayedTasks>) -> Self {
        Self::with_features(StubAttestationFeatures::create_support_all(), tasks)
    }

    /// `ScopedStubAttestationFeatures(std::unique_ptr<...>)`.
    pub fn with_features(
        attestation_features: Rc<StubAttestationFeatures>,
        tasks: Rc<dyn DelayedTasks>,
    ) -> Self {
        let as_dyn: Rc<dyn AttestationFeatures> = attestation_features.clone();
        attestation_features::set_for_testing(as_dyn, tasks);
        Self {
            attestation_features,
        }
    }

    /// `Get`.
    pub fn get(&self) -> Rc<StubAttestationFeatures> {
        self.attestation_features.clone()
    }
}

impl Drop for ScopedStubAttestationFeatures {
    fn drop(&mut self) {
        let installed = attestation_features::get();
        let ours = self.attestation_features.clone();
        let same = installed.is_some_and(|installed| {
            std::ptr::eq(
                Rc::as_ptr(&installed).cast::<()>(),
                Rc::as_ptr(&ours).cast::<()>(),
            )
        });
        assert!(
            same,
            "ScopedStubAttestationFeatures is not the installed instance"
        );
        attestation_features::shutdown_for_testing();
    }
}
