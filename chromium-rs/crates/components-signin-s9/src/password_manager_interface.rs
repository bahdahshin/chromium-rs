// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_manager_interface.h`.
//!
//! `PasswordManagerInterface` is a class with only pure virtual methods, so it
//! becomes the trait [`PasswordManagerInterface`]. The types that the methods
//! take and return belong to other headers, which are in other crates or in no
//! crate. The trait takes them as associated types, and the implementation
//! chooses them. The methods that exist only on iOS are not ported.
//!
//! The header has no `.cc` file. Its only logic is the default body of
//! [`PasswordManagerObserver::on_password_forms_parsed`], which is empty.

use std::collections::BTreeMap;
use std::rc::Rc;

use components_autofill_s6::components::password_manager::core::browser::form_submission_observer::FormSubmissionObserver;

/// `PasswordManagerInterface::Observer`.
///
/// `base::CheckedObserver` is the notification list that the observers are
/// added to. Observers are shared handles here.
pub trait PasswordManagerObserver {
    /// Notifies that a login was successful. `pending_form` is the form
    /// corresponding to the pending credentials to be saved or updated in the
    /// database.
    fn on_login_successful(&self, pending_form: &Self::PasswordForm);

    /// Notifies that password forms were parsed on the page. The default does
    /// nothing, as in the C++ header. `driver` is the driver of the frame, and
    /// is not ported to a type here.
    fn on_password_forms_parsed(&self, driver: &dyn std::any::Any, forms_data: &[Self::FormData]) {
        let _ = (driver, forms_data);
    }

    /// The password form type of the database.
    type PasswordForm;
    /// The form type of the autofill layer, `autofill::FormData`.
    type FormData;
}

/// `password_manager::PasswordManagerInterface`.
pub trait PasswordManagerInterface: FormSubmissionObserver {
    /// `PasswordManagerDriver`. The driver type is not ported here.
    type Driver: ?Sized;
    /// `autofill::FormData`.
    type FormData;
    /// `autofill::FieldRendererId`.
    type FieldRendererId: Copy + Eq + Ord;
    /// `autofill::FormRendererId`.
    type FormRendererId: Copy + Eq + Ord;
    /// `autofill::FieldGlobalId`, the key of the predictions.
    type FieldGlobalId: Clone + Ord;
    /// `autofill::AutofillServerPrediction`.
    type AutofillServerPrediction;
    /// `autofill::FieldType`.
    type FieldType;
    /// `autofill::FieldDataManager`.
    type FieldDataManager: ?Sized;
    /// `autofill::password_generation::PasswordGenerationType`.
    type PasswordGenerationType;
    /// `autofill::mojom::SubmissionIndicatorEvent`.
    type SubmissionIndicatorEvent;
    /// `PasswordString`.
    type PasswordString;
    /// `PasswordForm`, the form that the password store keeps.
    type PasswordForm;
    /// `PasswordFormCache`.
    type PasswordFormCache: ?Sized;
    /// `PasswordManagerClient`.
    type Client: ?Sized;
    /// The observer type, `PasswordManagerInterface::Observer`.
    type Observer: PasswordManagerObserver<PasswordForm = Self::PasswordForm, FormData = Self::FormData>
        + ?Sized;

    /// `DropFormManagers`: cleans the state by removing all the
    /// `PasswordFormManager` instances and visible forms.
    fn drop_form_managers(&mut self);

    /// `GetPasswordFormCache`: the form cache with the parsed password forms.
    fn get_password_form_cache(&mut self) -> &mut Self::PasswordFormCache;

    /// `IsPasswordFieldDetectedOnPage`: true if a password element is detected
    /// on the current page.
    fn is_password_field_detected_on_page(&self) -> bool;

    /// `LogFirstFillingResult` (only with `USE_BLINK`, which Linux has).
    ///
    /// Reports the success from the renderer's `PasswordAutofillAgent` to fill
    /// credentials into a site. This may be called several times, but only the
    /// first result is recorded for each `PasswordFormManager`.
    fn log_first_filling_result(
        &mut self,
        driver: &mut Self::Driver,
        form_renderer_id: Self::FormRendererId,
        result: i32,
    );

    /// `NotifyStorePasswordCalled`: the Credential Management API `store()` was
    /// called.
    fn notify_store_password_called(&mut self);

    /// `OnDynamicFormSubmission`: handles a dynamic form submission. Unlike
    /// `OnPasswordFormSubmitted`, this does not wait for
    /// `OnPasswordFormsRendered` before it invokes `OnLoginSuccessful`, if a
    /// password form was provisionally saved in the past.
    fn on_dynamic_form_submission(
        &mut self,
        driver: &mut Self::Driver,
        event: Self::SubmissionIndicatorEvent,
    );

    /// `OnGeneratedPasswordAccepted`: starts the generation flow, or pops up
    /// more UI when an existing password would be overwritten.
    fn on_generated_password_accepted(
        &mut self,
        driver: &mut Self::Driver,
        form_data: &Self::FormData,
        generation_element_id: Self::FieldRendererId,
        password: &Self::PasswordString,
    );

    /// `OnInformAboutUserInput`: handles user input and decides whether to show
    /// the manual fallback for password saving.
    fn on_inform_about_user_input(&mut self, driver: &mut Self::Driver, form_data: &Self::FormData);

    /// `OnPasswordFormsParsed`: handles password forms being parsed.
    fn on_password_forms_parsed(
        &mut self,
        driver: &mut Self::Driver,
        forms_data: &[Self::FormData],
    );

    /// `OnPasswordFormsRendered`: handles password forms being rendered.
    fn on_password_forms_rendered(
        &mut self,
        driver: &mut Self::Driver,
        visible_forms_data: &[Self::FormData],
    );

    /// `OnPasswordFormSubmitted`: handles a password form being submitted.
    fn on_password_form_submitted(&mut self, driver: &mut Self::Driver, form_data: &Self::FormData);

    /// `OnPasswordFormCleared`: handles a password form being cleared by page
    /// scripts.
    fn on_password_form_cleared(&mut self, driver: &mut Self::Driver, form_data: &Self::FormData);

    /// `OnUserModifiedNonPasswordField`: a user changed a value in a non-password
    /// field, in a frame of `driver`. `value` is a `std::u16string`, so it is
    /// UTF-16 code units, which may not be valid UTF-8.
    fn on_user_modified_non_password_field(
        &mut self,
        driver: &mut Self::Driver,
        renderer_id: Self::FieldRendererId,
        value: &[u16],
        autocomplete_attribute_has_username: bool,
        is_likely_otp: bool,
    );

    /// `SetGenerationElementAndTypeForForm`: updates the generation element and
    /// the type of `form_id`.
    fn set_generation_element_and_type_for_form(
        &mut self,
        driver: &mut Self::Driver,
        form_id: Self::FormRendererId,
        generation_element: Self::FieldRendererId,
        generation_type: Self::PasswordGenerationType,
    );

    /// `OnPresaveGeneratedPassword`: presaves the form with the generated
    /// password, a `std::u16string` of UTF-16 code units. `driver` finds the
    /// matching form manager.
    fn on_presave_generated_password(
        &mut self,
        driver: &mut Self::Driver,
        form: &Self::FormData,
        generated_password: &[u16],
    );

    /// `ProcessAutofillPredictions`: processes the server predictions received
    /// from Autofill.
    fn process_autofill_predictions(
        &mut self,
        driver: &mut Self::Driver,
        form: &Self::FormData,
        field_predictions: &BTreeMap<Self::FieldGlobalId, Self::AutofillServerPrediction>,
    );

    /// `ProcessClassificationModelPredictions`: processes the classification
    /// model predictions received through Autofill.
    fn process_classification_model_predictions(
        &mut self,
        driver: &mut Self::Driver,
        form: &Self::FormData,
        field_predictions: &BTreeMap<Self::FieldGlobalId, Self::FieldType>,
    );

    /// `GetClient`: the `PasswordManagerClient`.
    fn get_client(&self) -> &Self::Client;

    /// `GetParsedObservedForm`: the observed parsed password form to which the
    /// field `field_id` belongs.
    fn get_parsed_observed_form(
        &self,
        driver: &Self::Driver,
        field_id: Self::FieldRendererId,
    ) -> Option<&Self::PasswordForm>;

    /// `GetSubmittedCredentials`: the submitted form.
    fn get_submitted_credentials(&self) -> Option<Self::PasswordForm>;

    /// `HaveFormManagersReceivedData`: true when all `FormFetcher`s of the
    /// frame of `driver` have finished fetching logins. Manual password
    /// generation is offered only then.
    fn have_form_managers_received_data(&self, driver: &Self::Driver) -> bool;

    /// `IsFormManagerPendingPasswordUpdate`: true if a form manager is
    /// processing a password update.
    fn is_form_manager_pending_password_update(&self) -> bool;

    /// `AddObserver`.
    fn add_observer(&mut self, observer: Rc<Self::Observer>);

    /// `RemoveObserver`. Removes the observer that is the same handle.
    fn remove_observer(&mut self, observer: &Rc<Self::Observer>);
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeObserver {
        logins: std::cell::Cell<u32>,
    }

    struct FakeForm;

    impl PasswordManagerObserver for FakeObserver {
        type PasswordForm = FakeForm;
        type FormData = ();

        fn on_login_successful(&self, _pending_form: &FakeForm) {
            self.logins.set(self.logins.get() + 1);
        }
    }

    #[test]
    fn default_on_password_forms_parsed_does_nothing() {
        let observer = FakeObserver {
            logins: std::cell::Cell::new(0),
        };
        observer.on_password_forms_parsed(&(), &[]);
        assert_eq!(observer.logins.get(), 0);
        observer.on_login_successful(&FakeForm);
        assert_eq!(observer.logins.get(), 1);
    }
}
