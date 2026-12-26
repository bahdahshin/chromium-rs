// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_manager_driver.h`.
//!
//! The C++ methods that return other classes return pointers to classes that
//! are in other slices. Those classes are associated types here, so that the
//! interface can be ported without them. The C++ default bodies (`{}`) are
//! default methods.
//!
//! `ui::AXTreeID` (`ax_tree_id.h`) is included by the C++ header, but no method
//! of the header uses it, so it is not ported here.

use std::rc::{Rc, Weak};

use autofill_core_browser_1::trigger_source::AutofillSuggestionTriggerSource;
use chromium_mojom::components::autofill::core::common::mojom::autofill_types::{
    AutofillSuggestionAvailability, ParsingResult, PasswordFormFillData, PasswordFormGenerationData,
};
use components_autofill_s3::unique_ids::FieldRendererId;
use components_autofill_s4::aliases::IsSensitiveValue;
use components_autofill_s8::form_data::FormData;
use components_autofill_s8::form_field_data::FieldPropertiesMask;
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s4::common::driver_id::DriverId;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `password_manager::PasswordManagerDriver`: the interface of the password
/// manager that the driver of a frame implements.
///
/// Methods without `= 0` in C++ are default methods, and their default body is
/// the empty body of C++.
pub trait PasswordManagerDriver {
    /// `PasswordGenerationFrameHelper`.
    type GenerationHelper: ?Sized;
    /// `PasswordManagerInterface`.
    type PasswordManager: ?Sized;
    /// `PasswordAutofillManager`.
    type PasswordAutofillManager: ?Sized;
    /// `autofill::PasswordManagerDelegate`.
    type PasswordManagerDelegate: ?Sized;
    /// `autofill::AutofillDriver`.
    type AutofillDriver: ?Sized;

    fn get_id(&self) -> DriverId;

    fn propagate_fill_data_on_parsing_completion(&mut self, form_data: &PasswordFormFillData);

    fn inform_no_saved_credentials(&mut self, _should_show_popup_without_passwords: bool) {}

    fn form_eligible_for_generation_found(&mut self, _form: &PasswordFormGenerationData) {}

    fn generated_password_accepted(&mut self, password: &PasswordString);

    /// The overload of `GeneratedPasswordAccepted` that takes the form.
    fn generated_password_accepted_for_form(
        &mut self,
        _form_data: &FormData,
        _generation_element_id: FieldRendererId,
        _password: &PasswordString,
    ) {
    }

    fn generated_password_rejected(&mut self) {}

    fn focus_next_field_after_passwords(&mut self) {}

    /// `FillField`. `success_callback` gets whether the fill worked.
    fn fill_field(
        &mut self,
        _triggering_field_id: FieldRendererId,
        _value: &[u16],
        _field_flags: FieldPropertiesMask,
        _is_sensitive: IsSensitiveValue,
        _success_callback: Box<dyn FnOnce(bool)>,
    ) {
    }

    fn trigger_password_recovery_suggestions(&mut self, _field_id: FieldRendererId) {}

    /// `FillChangePasswordForm`. `form_data_callback` gets the filled form, if
    /// there is one.
    fn fill_change_password_form(
        &mut self,
        _password_element_id: FieldRendererId,
        _new_password_element_id: FieldRendererId,
        _confirm_password_element_id: FieldRendererId,
        _old_password: &PasswordString,
        _new_password: &PasswordString,
        _form_data_callback: Box<dyn FnOnce(Option<FormData>)>,
    ) {
    }

    fn fill_suggestion(
        &mut self,
        username: &[u16],
        password: &PasswordString,
        success_callback: Box<dyn FnOnce(bool)>,
    );

    fn fill_suggestion_by_id(
        &mut self,
        username_element_id: FieldRendererId,
        password_element_id: FieldRendererId,
        username: &[u16],
        password: &PasswordString,
        suggestion_source: AutofillSuggestionTriggerSource,
    );

    fn fill_into_focused_field(&mut self, _is_password: bool, _user_provided_credential: &[u16]) {}

    fn preview_field(&mut self, _field_id: FieldRendererId, _value: &[u16]) {}

    fn preview_suggestion(&mut self, username: &[u16], password: &[u16]);

    fn preview_suggestion_by_id(
        &mut self,
        username_element_id: FieldRendererId,
        password_element_id: FieldRendererId,
        username: &[u16],
        password: &[u16],
    );

    fn preview_generation_suggestion(&mut self, password: &PasswordString);

    fn clear_previewed_form(&mut self);

    fn set_suggestion_availability(
        &mut self,
        element_id: FieldRendererId,
        suggestion_availability: AutofillSuggestionAvailability,
    );

    /// `GetPasswordGenerationHelper()`. The C++ pointer may be null.
    fn get_password_generation_helper(&mut self) -> Option<&mut Self::GenerationHelper>;

    /// `GetPasswordManager()`. The C++ pointer may be null.
    fn get_password_manager(&mut self) -> Option<&mut Self::PasswordManager>;

    /// `GetPasswordAutofillManager()`. The C++ pointer may be null.
    fn get_password_autofill_manager(&mut self) -> Option<&mut Self::PasswordAutofillManager>;

    /// `GetPasswordManagerDelegate()`. The C++ pointer may be null.
    fn get_password_manager_delegate(&mut self) -> Option<&mut Self::PasswordManagerDelegate>;

    fn send_logging_availability(&mut self) {}

    fn is_direct_child_of_primary_main_frame(&self) -> bool;

    fn is_in_primary_main_frame(&self) -> bool;

    fn is_nested_within_fenced_frame(&self) -> bool;

    fn can_show_autofill_ui(&self) -> bool;

    fn get_frame_id(&self) -> i32;

    fn get_last_committed_url(&self) -> &GURL;

    fn get_last_committed_origin(&self) -> &Origin;

    fn has_cross_origin_ancestor(&self) -> bool;

    fn annotate_fields_with_parsing_result(&mut self, _parsing_result: &ParsingResult) {}

    /// `CheckViewAreaVisible`. `callback` gets whether the field is visible.
    fn check_view_area_visible(
        &mut self,
        field_id: FieldRendererId,
        callback: Box<dyn FnOnce(bool)>,
    );

    fn has_valid_url(&mut self, may_kill_renderer: bool) -> bool;

    fn is_render_frame_host_supported(&mut self) -> bool;

    /// `GetAutofillDriver()`. The C++ pointer may be null.
    fn get_autofill_driver(&self) -> Option<&Self::AutofillDriver>;

    /// `AsWeakPtr()`. In C++ the weak pointer comes from the driver's
    /// `WeakPtrFactory`. Here it comes from the `Rc` that owns the driver, which
    /// is how `std::rc::Weak` is used in this port.
    fn as_weak_ptr(this: &Rc<Self>) -> Weak<Self>
    where
        Self: Sized,
    {
        Rc::downgrade(this)
    }
}
