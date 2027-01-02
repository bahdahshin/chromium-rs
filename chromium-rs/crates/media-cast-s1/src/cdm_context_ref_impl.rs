// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/cdm/cdm_context_ref_impl.{h,cc}`.
//!
//! The C++ class is a `CdmContextRef`, which returns a `CdmContext*`. The CDM
//! here hands out its context as `Rc<RefCell<dyn CdmContext>>`, so the reference
//! returns that handle. A `&mut dyn CdmContext` cannot be borrowed out of a
//! `RefCell` without keeping the borrow, so the trait method is not implemented.

use std::cell::RefCell;
use std::rc::Rc;

use media_base_s10::cdm_context::CdmContext;
use media_base_s11::content_decryption_module::ContentDecryptionModule;

/// `media::CdmContextRefImpl`: keeps a CDM alive while the reference lives.
pub struct CdmContextRefImpl {
    /// Released when the reference is dropped.
    cdm: Rc<dyn ContentDecryptionModule>,
}

impl CdmContextRefImpl {
    /// `CdmContextRefImpl::CdmContextRefImpl`. The C++ code checks that the CDM
    /// is not null, which the `Rc` type guarantees here.
    pub fn new(cdm: Rc<dyn ContentDecryptionModule>) -> Self {
        Self { cdm }
    }

    /// `CdmContextRefImpl::GetCdmContext`: the context of the CDM. It stays
    /// alive as long as this reference does.
    pub fn get_cdm_context(&self) -> Rc<RefCell<dyn CdmContext>> {
        self.cdm.get_cdm_context()
    }
}
