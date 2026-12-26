// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/foundations/autofill_driver.{h,cc}`.
//!
//! [`AutofillDriver`] is the interface of the C++ class, and
//! [`AutofillDriverLifecycle`] is the lifecycle state that the C++ base class
//! keeps. The C++ `AutofillClient`, `AutofillManager` and `FormStructure` are
//! not ported by any crate, so they are associated types that the implementer
//! supplies.
//!
//! The C++ callbacks take an `AutofillDriver*`. That driver is not a value that
//! the callback can hold in Rust, so [`BrowserFormHandler`] receives the
//! [`LocalFrameToken`] of the host frame instead, which the caller turns back
//! into a driver with [`AutofillDriver::resolve`]-style lookups.

use chromium_mojom::components::autofill::core::common::mojom::autofill_types::{
    ActionPersistence, AutofillSuggestionAvailability, AutofillSuggestionTriggerSource,
    AutofillVisibilityObserver, CustomFormControlOperationResult, EmailVerificationParams,
    FieldActionType, FillId, FormActionType,
};
use components_autofill_s3::unique_ids::{FieldGlobalId, FrameToken, LocalFrameToken};
use components_autofill_s4::field_types::FieldType;
use components_autofill_s8::form_data::FormData;
use components_autofill_s8::form_field_data::FormFieldData;
use net_base_s4::isolation_info::IsolationInfo;
use services_metrics_s1::ukm_source_id::SourceId;
use std::collections::{BTreeSet, HashMap};
use url_s3::origin::Origin;

/// `AutofillDriver::LifecycleState`.
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LifecycleState {
    kInactive,
    kActive,
    kPendingReset,
    kPendingDeletion,
}

/// `AutofillDriverFactory`'s pass key, which only the factory may use to change
/// the lifecycle state. The factory is not ported by any crate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AutofillDriverFactoryPassKey;

/// `AutofillDriver::AutofillDriverRouterAndFormForestPassKey`: the pass key of
/// `AutofillDriverRouter` and `FormForest`, which the router and the form forest
/// are not ported. Those callers build the key themselves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AutofillDriverRouterAndFormForestPassKey;

/// `AutofillDriver::BrowserFormHandler`: receives the host frame's token and
/// the form, if one was found.
pub type BrowserFormHandler = Box<dyn FnOnce(LocalFrameToken, Option<&FormData>)>;

/// The callback of `GetFourDigitCombinationsFromDom()`: the potential matches.
pub type PotentialMatchesCallback = Box<dyn FnOnce(&[Vec<u8>])>;

/// The callback of `ExtractLabeledTextNodeValue()`: the amount that was found.
pub type LabeledTextCallback = Box<dyn FnOnce(&[u8])>;

/// The callback of `GetEmailVerificationParams()`.
pub type EmailVerificationParamsCallback = Box<dyn FnOnce(Option<&EmailVerificationParams>)>;

/// Whether a transition from `old_state` to `new_state` is valid, according to
/// the diagram in the class documentation. `previous_state` is the state before
/// `old_state`.
fn is_valid_transition(
    previous_state: LifecycleState,
    old_state: LifecycleState,
    new_state: LifecycleState,
) -> bool {
    use LifecycleState::*;
    match old_state {
        kInactive => matches!(new_state, kActive | kPendingReset | kPendingDeletion),
        kActive => matches!(new_state, kInactive | kPendingReset | kPendingDeletion),
        kPendingReset => new_state == previous_state && matches!(new_state, kInactive | kActive),
        kPendingDeletion => false,
    }
}

/// The lifecycle state of a driver, as the C++ base class keeps it.
#[derive(Debug)]
pub struct AutofillDriverLifecycle {
    lifecycle_state: LifecycleState,
    previous_lifecycle_state: LifecycleState,
}

impl Default for AutofillDriverLifecycle {
    fn default() -> Self {
        Self {
            lifecycle_state: LifecycleState::kInactive,
            previous_lifecycle_state: LifecycleState::kInactive,
        }
    }
}

impl AutofillDriverLifecycle {
    /// `GetLifecycleState()`.
    pub fn state(&self) -> LifecycleState {
        self.lifecycle_state
    }

    /// `SetLifecycleState(new_state, pass_key)`. The C++ DCHECKs the transition
    /// only when DCHECKs are on, and this checks it in debug builds.
    pub fn set_state(
        &mut self,
        new_state: LifecycleState,
        _pass_key: &AutofillDriverFactoryPassKey,
    ) {
        debug_assert_ne!(self.lifecycle_state, new_state);
        debug_assert!(
            is_valid_transition(
                self.previous_lifecycle_state,
                self.lifecycle_state,
                new_state
            ),
            "Invalid AutofillDriver::LifecycleState change {:?} -> {:?} -> {:?}",
            self.previous_lifecycle_state,
            self.lifecycle_state,
            new_state
        );
        self.previous_lifecycle_state = self.lifecycle_state;
        self.lifecycle_state = new_state;
    }
}

impl Drop for AutofillDriverLifecycle {
    /// `~AutofillDriver()`: `CHECK_EQ(lifecycle_state_, kPendingDeletion)`.
    fn drop(&mut self) {
        assert_eq!(
            self.lifecycle_state,
            LifecycleState::kPendingDeletion,
            "an AutofillDriver is destroyed before it is pending deletion"
        );
    }
}

/// `AutofillDriver`: the browser side of one frame's Autofill.
pub trait AutofillDriver {
    /// The `AutofillClient` of the driver.
    type Client: ?Sized;
    /// The `AutofillManager` of the driver.
    type Manager: ?Sized;
    /// The `FormStructure` that type predictions are sent for.
    type FormStructure: ?Sized;

    /// The lifecycle state that the base class keeps.
    fn lifecycle(&self) -> &AutofillDriverLifecycle;

    /// The lifecycle state that the base class keeps, for changes.
    fn lifecycle_mut(&mut self) -> &mut AutofillDriverLifecycle;

    /// `GetLifecycleState()`.
    fn get_lifecycle_state(&self) -> LifecycleState {
        self.lifecycle().state()
    }

    /// `SetLifecycleState(new_state, pass_key)`.
    fn set_lifecycle_state(
        &mut self,
        new_state: LifecycleState,
        pass_key: &AutofillDriverFactoryPassKey,
    ) {
        self.lifecycle_mut().set_state(new_state, pass_key);
    }

    /// `GetFrameToken()`.
    fn get_frame_token(&self) -> LocalFrameToken;

    /// `Resolve(query)`: the local token of the frame that `query` names.
    fn resolve(&self, query: FrameToken) -> Option<LocalFrameToken>;

    /// `GetParent()`: the driver of the parent frame, if any.
    fn get_parent(&mut self) -> Option<&mut Self>
    where
        Self: Sized;

    /// `IsMain()`.
    fn is_main(&self) -> bool;

    /// `IsActive()`.
    fn is_active(&self) -> bool;

    /// `IsEmbedded()`.
    fn is_embedded(&self) -> bool;

    /// `GetAutofillClient()`.
    fn get_autofill_client(&mut self) -> &mut Self::Client;

    /// `GetAutofillManager()`.
    fn get_autofill_manager(&mut self) -> &mut Self::Manager;

    /// `GetPageUkmSourceId()`.
    fn get_page_ukm_source_id(&self) -> SourceId;

    /// `IsPolicyControlledFeatureAutofillEnabled()`.
    fn is_policy_controlled_feature_autofill_enabled(&self) -> bool;

    /// `IsPolicyControlledFeatureManualTextEnabled()`.
    fn is_policy_controlled_feature_manual_text_enabled(&self) -> bool;

    /// `GetIsolationInfo()`.
    fn get_isolation_info(&mut self) -> Option<IsolationInfo>;

    /// `CanShowAutofillUi()`.
    fn can_show_autofill_ui(&self) -> bool;

    /// `TriggerFormExtractionInDriverFrame(pass_key, force)`.
    fn trigger_form_extraction_in_driver_frame(
        &mut self,
        pass_key: &AutofillDriverRouterAndFormForestPassKey,
        force: bool,
    );

    /// `TriggerFormExtractionInAllFrames(force, callback)`.
    fn trigger_form_extraction_in_all_frames(
        &mut self,
        force: bool,
        form_extraction_finished_callback: Box<dyn FnOnce(bool)>,
    );

    /// `ExtractFormWithField(field_id, response_handler)`.
    fn extract_form_with_field(
        &mut self,
        field_id: FieldGlobalId,
        response_handler: BrowserFormHandler,
    );

    /// `ApplyFormAction(...)`: returns the fields that the action changed.
    #[allow(clippy::too_many_arguments)]
    fn apply_form_action(
        &mut self,
        action_type: FormActionType,
        action_persistence: ActionPersistence,
        fields: &[FormFieldData],
        fill_id: &FillId,
        supports_refill: bool,
        triggered_origin: &Origin,
        field_type_map: &HashMap<FieldGlobalId, FieldType>,
    ) -> BTreeSet<FieldGlobalId>;

    /// `ApplyFieldAction(...)`.
    fn apply_field_action(
        &mut self,
        action_type: FieldActionType,
        action_persistence: ActionPersistence,
        field_id: &FieldGlobalId,
        value: &[u16],
    );

    /// `SendTypePredictionsToRenderer(forms)`.
    fn send_type_predictions_to_renderer(&mut self, forms: &Self::FormStructure);

    /// `ExposeDomNodeIdsInAllFrames()`.
    fn expose_dom_node_ids_in_all_frames(&mut self);

    /// `RendererShouldAcceptDataListSuggestion(field_id, value)`.
    fn renderer_should_accept_data_list_suggestion(
        &mut self,
        field_id: &FieldGlobalId,
        value: &[u16],
    );

    /// `RendererShouldClearPreviewedForm()`.
    fn renderer_should_clear_previewed_form(&mut self);

    /// `RendererShouldTriggerSuggestions(field_id, trigger_source)`.
    fn renderer_should_trigger_suggestions(
        &mut self,
        field_id: &FieldGlobalId,
        trigger_source: AutofillSuggestionTriggerSource,
    );

    /// `RendererShouldSetSuggestionAvailability(field_id, availability)`.
    fn renderer_should_set_suggestion_availability(
        &mut self,
        field_id: &FieldGlobalId,
        suggestion_availability: AutofillSuggestionAvailability,
    );

    /// `ObserveFieldVisibility(field_id, observer)`.
    fn observe_field_visibility(
        &mut self,
        field_id: &FieldGlobalId,
        observer: Box<dyn AutofillVisibilityObserver>,
    );

    /// `GetFourDigitCombinationsFromDom(potential_matches)`. The matches are
    /// bytes, as the C++ `std::string`s may hold any bytes.
    fn get_four_digit_combinations_from_dom(&mut self, potential_matches: PotentialMatchesCallback);

    /// `ExtractLabeledTextNodeValue(value_regex, label_regex, levels, callback)`.
    fn extract_labeled_text_node_value(
        &mut self,
        value_regex: &[u16],
        label_regex: &[u16],
        number_of_ancestor_levels_to_search: u32,
        response_callback: LabeledTextCallback,
    );

    /// `GetEmailVerificationParams(email_field_id, callback)`.
    fn get_email_verification_params(
        &mut self,
        email_field_id: FieldGlobalId,
        callback: EmailVerificationParamsCallback,
    );

    /// `SendEmailVerificationToken(email_field_id, email, token)`.
    fn send_email_verification_token(
        &mut self,
        email_field_id: FieldGlobalId,
        email: &[u8],
        token: &[u8],
    );

    /// `ScrollFieldIntoView(field_id)`.
    fn scroll_field_into_view(&mut self, field_id: FieldGlobalId);

    /// `LoadCustomFormControlScript(script, callback)`.
    fn load_custom_form_control_script(
        &mut self,
        script: &[u8],
        callback: Box<dyn FnOnce(CustomFormControlOperationResult)>,
    );

    /// `IsSafeToFill(field, filled_type, main_origin, trigger_origin)`.
    fn is_safe_to_fill(
        &self,
        field: &FormFieldData,
        filled_type: FieldType,
        main_origin: &Origin,
        trigger_origin: &Origin,
    ) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;
    use LifecycleState::*;

    #[test]
    fn valid_transitions_follow_the_diagram() {
        assert!(is_valid_transition(kInactive, kInactive, kActive));
        assert!(is_valid_transition(kInactive, kInactive, kPendingReset));
        assert!(is_valid_transition(kActive, kActive, kInactive));
        assert!(is_valid_transition(kActive, kActive, kPendingDeletion));
        assert!(!is_valid_transition(kActive, kActive, kActive));
        assert!(!is_valid_transition(kInactive, kPendingDeletion, kActive));
        // A pending reset goes back to the state it came from.
        assert!(is_valid_transition(kActive, kPendingReset, kActive));
        assert!(!is_valid_transition(kInactive, kPendingReset, kActive));
    }

    #[test]
    fn lifecycle_starts_inactive_and_tracks_the_state() {
        let mut lifecycle = AutofillDriverLifecycle::default();
        assert_eq!(lifecycle.state(), kInactive);
        lifecycle.set_state(kActive, &AutofillDriverFactoryPassKey);
        assert_eq!(lifecycle.state(), kActive);
        lifecycle.set_state(kPendingDeletion, &AutofillDriverFactoryPassKey);
        assert_eq!(lifecycle.state(), kPendingDeletion);
    }
}
