// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_form_digest.{h,cc}`.
//!
//! The type and its code were ported with the other password store types, in
//! `components-password-manager-s4`. This module gives the C++ constructors
//! their names in this slice, and calls the code of that crate.

use components_autofill_s8::form_data::FormData;
use components_password_manager_s4::browser::password_form::PasswordForm;
use url_s2::url_util::UrlFunctions;

pub use components_password_manager_s4::browser::password_form_digest::PasswordFormDigest;

/// `PasswordFormDigest(const PasswordForm& form)`.
pub fn from_password_form(form: &PasswordForm) -> PasswordFormDigest {
    PasswordFormDigest::from_password_form(form)
}

/// `PasswordFormDigest(const autofill::FormData& form)`.
pub fn from_form_data<D: UrlFunctions>(deps: &D, form: &FormData) -> PasswordFormDigest {
    PasswordFormDigest::from_form_data(deps, form)
}
