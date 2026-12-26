// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/actor/actor_form_filling_service.h`.

use components_autofill_s3::unique_ids::FieldGlobalId;

use crate::actor_form_filling_types::{
    ActorFormFillingError, ActorFormFillingRequest, ActorFormFillingRequestedData,
    ActorFormFillingSelection, ActorSuggestionId,
};

/// `ActorFormFillingService::FillRequest`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FillRequest {
    pub requested_data: ActorFormFillingRequestedData,
    pub trigger_fields: Vec<FieldGlobalId>,
    pub section_label: String,
}

impl FillRequest {
    /// `FillRequest(requested_data, trigger_fields, section_label = "")`.
    pub fn new(
        requested_data: ActorFormFillingRequestedData,
        trigger_fields: Vec<FieldGlobalId>,
        section_label: &str,
    ) -> Self {
        Self {
            requested_data,
            trigger_fields,
            section_label: section_label.to_owned(),
        }
    }
}

/// `ActorFormFillingService::GetSuggestionsCallback`.
pub type GetSuggestionsCallback =
    Box<dyn FnOnce(Result<Vec<ActorFormFillingRequest>, ActorFormFillingError>)>;

/// `ActorFormFillingService::RetrieveSuggestionCallback`.
pub type RetrieveSuggestionCallback =
    Box<dyn FnOnce(Result<ActorSuggestionId, ActorFormFillingError>)>;

/// `ActorFormFillingService::FillSuggestions` callback.
pub type FillSuggestionsCallback = Box<dyn FnOnce(Result<String, ActorFormFillingError>)>;

/// Interface for the actor tooling to communicate with Autofill functionality
/// for form filling.
///
/// Each instance of this interface is associated with a single high level
/// request from the actor to fill forms, though that request may be for multiple
/// fills across multiple types of data and form sections.
///
/// The C++ `AutofillClient&` parameters are the associated type `Client`. The
/// autofill client is not in any crate, so the caller names the type.
pub trait ActorFormFillingService {
    /// The C++ `AutofillClient`.
    type Client: ?Sized;

    /// Retrieves Autofill suggestions for a set of fill requests from the actor.
    ///
    /// For each FillRequest, Autofill data will be retrieved based on the
    /// RequestedData type and the trigger fields identified by the
    /// FieldGlobalIds. The suggestions are returned via the callback, in the same
    /// order as the FillRequests. If an error occurs, the callback will be invoked
    /// with an ActorFormFillingError.
    ///
    /// The returned suggestions are expected to be shown to the user in a UX,
    /// from which the user will make selections (one per fill request). The
    /// selected suggestions should subsequently be passed to FillSuggestions().
    fn get_suggestions(
        &mut self,
        client: &mut Self::Client,
        fill_requests: &[FillRequest],
        callback: GetSuggestionsCallback,
    );

    /// Retrieves an Autofill suggestion ID for a credit card opaque token.
    ///
    /// The suggestion ID is returned via the callback. If an error occurs, the
    /// callback will be invoked with an ActorFormFillingError.
    fn retrieve_suggestion_for_credit_card_opaque_token(
        &mut self,
        client: &mut Self::Client,
        fill_requests: &[FillRequest],
        credit_card_opaque_token: &str,
        callback: RetrieveSuggestionCallback,
    );

    /// Attempts to fill the `chosen_suggestions` into their corresponding form
    /// sections. The suggestions must have been obtained from a prior call to
    /// GetSuggestions().
    ///
    /// If successful, the callback will be invoked with a string containing a
    /// summary of the data filled into the form (preceded by a preamble). If an
    /// error occurs, the callback will be invoked with an ActorFormFillingError.
    fn fill_suggestions(
        &mut self,
        client: &mut Self::Client,
        chosen_suggestions: &[ActorFormFillingSelection],
        callback: FillSuggestionsCallback,
    );

    /// Scrolls the form into view.
    /// `form_index` corresponds to the vector of ActorFormFillingRequests
    /// retrieved by GetSuggestions().
    fn scroll_to_form(&mut self, client: &mut Self::Client, form_index: i32);

    /// Previews the form with the suggestion whose ID is `suggestion_id`.
    /// `form_index` corresponds to the vector of ActorFormFillingRequests
    /// retrieved by GetSuggestions().
    fn preview_form(
        &mut self,
        client: &mut Self::Client,
        form_index: i32,
        suggestion_id: ActorSuggestionId,
    );

    /// Clears the preview for the form.
    /// `form_index` corresponds to the vector of ActorFormFillingRequests
    /// retrieved by GetSuggestions().
    fn clear_form_preview(&mut self, client: &mut Self::Client, form_index: i32);

    /// Fills the form with the given `selection`.
    /// `form_index` corresponds to the vector of ActorFormFillingRequests
    /// retrieved by GetSuggestions().
    fn fill_form(
        &mut self,
        client: &mut Self::Client,
        form_index: i32,
        selection: ActorFormFillingSelection,
    );
}
