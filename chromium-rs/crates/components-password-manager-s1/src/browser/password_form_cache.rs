// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_form_cache.h` and
//! `password_form_cache.cc`.
//!
//! `PasswordManagerDriver`, `PasswordForm`, `PasswordFormManager` are not
//! ported in a crate yet. They are associated types of the traits here. The
//! observer list of C++ (`base::CheckedObserver`) is the caller's
//! [`chromium_base::observers::ObserverList`], and the cache takes the
//! observers as `Rc`.

use std::rc::Rc;

use components_autofill_s3::unique_ids::{FieldRendererId, FormRendererId};

/// `PasswordFormManagerObserver`: told when a form manager parses a form.
pub trait PasswordFormManagerObserver {
    /// The `PasswordFormManager` of the C++ code.
    type FormManager: ?Sized;

    /// Invoked whenever `form_manager` parses a form.
    fn on_password_form_parsed(&self, form_manager: &Self::FormManager);
}

/// `PasswordFormCache`: the password forms of the current page.
pub trait PasswordFormCache {
    /// `PasswordManagerDriver`, the frame that the forms belong to.
    type Driver: ?Sized;
    /// `PasswordForm`.
    type Form;
    /// `PasswordFormManager`, the owner of each form.
    type FormManager: ?Sized;
    /// The observer type. Its `FormManager` is this cache's `FormManager`.
    type Observer: PasswordFormManagerObserver<FormManager = Self::FormManager> + ?Sized;

    /// If present, returns a `PasswordForm` for the given `driver` and `form_id`,
    /// and `None` otherwise.
    fn get_password_form(
        &self,
        driver: &Self::Driver,
        form_id: FormRendererId,
    ) -> Option<&Self::Form>;

    /// If present, returns a `PasswordForm` for the given `driver` and `field_id`,
    /// and `None` otherwise.
    fn get_password_form_by_field(
        &self,
        driver: &Self::Driver,
        field_id: FieldRendererId,
    ) -> Option<&Self::Form>;

    /// Allows adding an observer for all newly added password form managers.
    fn add_observer(&self, _observer: &Rc<Self::Observer>) {}

    /// Removes observer from all current form managers and prevents attaching
    /// observer to newly added.
    fn remove_observer(&self, _observer: &Rc<Self::Observer>) {}

    /// Returns all the `PasswordFormManager`s for the current page.
    fn get_form_managers(&self) -> &[Box<Self::FormManager>];
}
