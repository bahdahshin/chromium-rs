// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/browser/integrators/actor/actor_form_filling_types.h`
//! and `.cc`.

use std::fmt;

use ui_gfx_s1::image::Image;
use url_s3::origin::Origin;

/// `base::IdTypeU32<ActorSuggestionIdMarker>`: a `u32` id where 0 is the
/// invalid value. `base/types/id_type.h` is not in any crate, so the type is
/// local to this crate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActorSuggestionId(u32);

impl ActorSuggestionId {
    /// `IdTypeU32::FromUnsafeValue`.
    pub const fn from_unsafe_value(value: u32) -> Self {
        Self(value)
    }

    /// `IdTypeU32::GetUnsafeValue`.
    pub const fn get_unsafe_value(self) -> u32 {
        self.0
    }

    /// `IdTypeU32::is_valid`: true for every value except 0.
    pub const fn is_valid(self) -> bool {
        self.0 != 0
    }
}

impl fmt::Display for ActorSuggestionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Describes errors that can error either during suggestion generation or
/// during form filling by an actor.
///
/// These values are persisted to logs. Entries should not be renumbered and
/// numeric values should never be reused.
///
/// There is intentionally no entry valued 0 here because 0 is emitted to UMA
/// histograms in the success case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActorFormFillingError {
    /// Any other reason that the form could not be filled.
    Other = 1,
    /// Autofill is not available on this page.
    AutofillNotAvailable = 2,
    /// The form to be filled was not found.
    NoForm = 3,
    /// There are no suggestions.
    NoSuggestions = 4,
}

impl ActorFormFillingError {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NoSuggestions;
}

impl fmt::Display for ActorFormFillingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Other => "kOther",
            Self::AutofillNotAvailable => "kAutofillNotAvailable",
            Self::NoForm => "kNoForm",
            Self::NoSuggestions => "kNoSuggestions",
        };
        f.write_str(name)
    }
}

/// Note: While autofill detects the type of data to be filled into a field
/// (address or credit card), autofill is unable to identify the purpose (e.g.
/// shipping v.s. billing address). Therefore the purpose needs to be provided
/// when showing UI, so that multiple sections of the same type can be
/// disambiguated in the UI.
///
/// See also RequestedData in actions_data.proto.
/// Values are persisted in UMA logs, values should not be reused/renumbered.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActorFormFillingRequestedData {
    /// The requested data is not specified.
    #[default]
    Unknown = 0,
    /// An address should be filled. This value can be used as a catch-all when
    /// the more specific address options below do not fit.
    Address = 1,
    /// A shipping address should be filled.
    ShippingAddress = 2,
    /// A billing address should be filled.
    BillingAddress = 3,
    /// A home address should be filled.
    HomeAddress = 4,
    /// A work address should be filled.
    WorkAddress = 5,
    /// A credit card should be filled.
    CreditCard = 6,
    /// Contact information should be filled. Contact information includes name,
    /// email, phone number, but not postal address information (street, city,
    /// etc.)
    ContactInformation = 7,
}

impl ActorFormFillingRequestedData {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::ContactInformation;

    /// `ActorFormFillingRequestedDataToStringView`.
    pub const fn to_string_view(self) -> &'static str {
        match self {
            Self::Unknown => "kUnknown",
            Self::Address => "kAddress",
            Self::ShippingAddress => "kShippingAddress",
            Self::BillingAddress => "kBillingAddress",
            Self::HomeAddress => "kHomeAddress",
            Self::WorkAddress => "kWorkAddress",
            Self::CreditCard => "kCreditCard",
            Self::ContactInformation => "kContactInformation",
        }
    }

    /// `ActorFormFillingRequestedDataToModelStringView`: the ALL_CAPS label
    /// that the model knows. Keep in sync with the labels in the manifest.gcl
    /// file.
    pub const fn to_model_string_view(self) -> &'static str {
        match self {
            Self::Unknown => "UNKNOWN",
            Self::Address => "ADDRESS",
            Self::ShippingAddress => "SHIPPING_ADDRESS",
            Self::BillingAddress => "BILLING_ADDRESS",
            Self::HomeAddress => "HOME_ADDRESS",
            Self::WorkAddress => "WORK_ADDRESS",
            Self::CreditCard => "CREDIT_CARD",
            Self::ContactInformation => "CONTACT_INFORMATION",
        }
    }
}

impl fmt::Display for ActorFormFillingRequestedData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.to_string_view())
    }
}

/// An autofill suggestion for actor form filling.
#[derive(Clone, Default)]
pub struct ActorSuggestion {
    /// A unique identifier for this suggestion.
    pub id: ActorSuggestionId,
    /// The title of the suggestion.
    pub title: String,
    /// The details of the suggestion.
    pub details: String,
    /// The optional icon for the suggestion.
    pub icon: Option<Image>,
}

// `Image` has no `Debug` in this crate, so the icon is left out.
impl fmt::Debug for ActorSuggestion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ActorSuggestion")
            .field("id", &self.id)
            .field("title", &self.title)
            .field("details", &self.details)
            .field("has_icon", &self.icon.is_some())
            .finish()
    }
}

impl fmt::Display for ActorSuggestion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ActorSuggestion(id={}, title={}, details={})",
            self.id, self.title, self.details
        )
    }
}

/// A request to fill a form, containing the requested data type and available
/// suggestions.
#[derive(Clone, Debug, Default)]
pub struct ActorFormFillingRequest {
    /// `ActorFormFillingRequest::RequestedData`.
    pub requested_data: ActorFormFillingRequestedData,
    pub request_origin: Origin,
    pub section_label: String,
    pub suggestions: Vec<ActorSuggestion>,
}

impl fmt::Display for ActorFormFillingRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ActorFormFillingRequest(requested_data={}, section_label={}, suggestions=[",
            self.requested_data, self.section_label
        )?;
        for suggestion in &self.suggestions {
            write!(f, "{suggestion}, ")?;
        }
        f.write_str("])")
    }
}

/// Represents the suggestion that the user selected to be filled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActorFormFillingSelection {
    pub selected_suggestion_id: ActorSuggestionId,
    // Open point (crbug.com/455587407): some credit cards do not have their CVC
    // stored. In these cases the CVC should be provided when selecting the credit
    // card. An optional string field here for the CVC is a candidate.
}

impl ActorFormFillingSelection {
    /// `explicit ActorFormFillingSelection(ActorSuggestionId id)`.
    pub const fn new(id: ActorSuggestionId) -> Self {
        Self {
            selected_suggestion_id: id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requested_data_names() {
        assert_eq!(
            ActorFormFillingRequestedData::ContactInformation.to_string_view(),
            "kContactInformation"
        );
        assert_eq!(
            ActorFormFillingRequestedData::ShippingAddress.to_model_string_view(),
            "SHIPPING_ADDRESS"
        );
        assert_eq!(
            ActorFormFillingRequestedData::Unknown.to_model_string_view(),
            "UNKNOWN"
        );
    }

    #[test]
    fn error_display() {
        assert_eq!(ActorFormFillingError::NoForm.to_string(), "kNoForm");
        assert_eq!(
            ActorFormFillingError::AutofillNotAvailable.to_string(),
            "kAutofillNotAvailable"
        );
    }

    #[test]
    fn suggestion_display() {
        let suggestion = ActorSuggestion {
            id: ActorSuggestionId::from_unsafe_value(7),
            title: "Title".to_owned(),
            details: "Details".to_owned(),
            icon: None,
        };
        assert_eq!(
            suggestion.to_string(),
            "ActorSuggestion(id=7, title=Title, details=Details)"
        );
    }

    #[test]
    fn request_display_lists_suggestions() {
        let request = ActorFormFillingRequest {
            requested_data: ActorFormFillingRequestedData::CreditCard,
            request_origin: Origin::default(),
            section_label: "Payment".to_owned(),
            suggestions: vec![ActorSuggestion {
                id: ActorSuggestionId::from_unsafe_value(1),
                title: "T".to_owned(),
                details: "D".to_owned(),
                icon: None,
            }],
        };
        assert_eq!(
            request.to_string(),
            "ActorFormFillingRequest(requested_data=kCreditCard, section_label=Payment, \
suggestions=[ActorSuggestion(id=1, title=T, details=D), ])"
        );
    }

    #[test]
    fn selection_equality_and_default() {
        assert_eq!(
            ActorFormFillingSelection::default(),
            ActorFormFillingSelection::new(ActorSuggestionId::default())
        );
        assert!(!ActorSuggestionId::default().is_valid());
        assert!(
            ActorFormFillingSelection::new(ActorSuggestionId::from_unsafe_value(3))
                .selected_suggestion_id
                .is_valid()
        );
    }
}
