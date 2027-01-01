// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/base/cdm_initialized_promise.h` and `.cc`: the promise that
//! reports the result of a CDM initialization to a `CdmCreatedCb`.

use std::rc::Rc;

use media_base_s11::cdm_promise::{
    CdmPromise, CdmPromiseState, CdmPromiseTemplate, Exception, ResolveParameter,
    ResolveParameterType, ResolveValue,
};
use media_base_s11::content_decryption_module::ContentDecryptionModule;
use media_base_s12::cdm_factory::{CdmCreatedCb, CreateCdmStatus};

/// A promise that runs `cdm_created_cb` once, with the CDM on success and
/// with `None` on failure.
pub struct CdmInitializedPromise {
    state: CdmPromiseState,
    // Taken when the promise is settled, since the callback runs once.
    cdm_created_cb: Option<CdmCreatedCb>,
    // Holds a reference to the CDM.
    cdm: Rc<dyn ContentDecryptionModule>,
}

impl CdmInitializedPromise {
    /// Creates a promise that reports `cdm` through `cdm_created_cb`.
    pub fn new(cdm_created_cb: CdmCreatedCb, cdm: Rc<dyn ContentDecryptionModule>) -> Self {
        Self {
            state: CdmPromiseState::new(),
            cdm_created_cb: Some(cdm_created_cb),
            cdm,
        }
    }

    /// Runs the callback with `cdm` and `status`, if it has not run yet.
    fn run_cdm_created_cb(
        &mut self,
        cdm: Option<Rc<dyn ContentDecryptionModule>>,
        status: CreateCdmStatus,
    ) {
        if let Some(cb) = self.cdm_created_cb.take() {
            cb(cdm, status);
        }
    }
}

impl CdmPromise for CdmInitializedPromise {
    fn reject(&mut self, _exception_code: Exception, _system_code: u32, _error_message: &str) {
        self.state.mark_promise_settled();
        self.run_cdm_created_cb(None, CreateCdmStatus::InitCdmFailed);
        // After this, the promise and the CDM it holds are dropped, as the
        // C++ comment says.
    }

    fn get_resolve_parameter_type(&self) -> ResolveParameterType {
        <() as ResolveParameter>::TYPE
    }

    fn resolve_value(&mut self, value: ResolveValue) -> bool {
        media_base_s11::cdm_promise::resolve_erased::<(), Self>(self, value)
    }
}

impl CdmPromiseTemplate<()> for CdmInitializedPromise {
    fn resolve(&mut self, _result: ()) {
        self.state.mark_promise_settled();
        let cdm = Rc::clone(&self.cdm);
        self.run_cdm_created_cb(Some(cdm), CreateCdmStatus::Success);
    }
}
