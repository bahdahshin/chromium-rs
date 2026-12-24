// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `autofill_server_prediction.{h,cc}`.
//!
//! The C++ struct copies the prediction data out of an `AutofillField`. Here
//! the field is a trait, and the protobuf types are plain data.

/// The field type enum (`FieldType`) is generated outside this slice. The
/// caller supplies it through this trait.
pub trait FieldTypeCatalog {
    type FieldType: Copy + PartialEq + std::fmt::Debug;

    /// `NO_SERVER_DATA`.
    fn no_server_data() -> Self::FieldType;

    /// `ToSafeFieldType()`. Returns `None` for values that are not a known
    /// field type.
    fn to_safe_field_type(raw: i32) -> Option<Self::FieldType>;
}

/// One entry of `AutofillQueryResponse::FormSuggestion::FieldSuggestion`'s
/// `field_predictions`. Only the parts that this module reads are modelled.
/// The proto `source` field is not modelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldPrediction {
    /// The raw `type()` value of the proto. It is converted with
    /// [`FieldTypeCatalog::to_safe_field_type`].
    pub field_type: i32,
    /// The proto `override()` value.
    pub is_override: bool,
}

/// The field data that [`AutofillServerPrediction`] copies. `AutofillField`
/// implements it in the C++ code.
pub trait PredictionSource {
    /// The type of `PasswordRequirementsSpec`.
    type Requirements: Clone;

    fn password_requirements(&self) -> Option<Self::Requirements>;
    fn server_predictions(&self) -> Vec<FieldPrediction>;
}

/// A collection of server prediction metadata for a form field.
#[derive(Clone, Debug, PartialEq)]
pub struct AutofillServerPrediction<R> {
    /// Password requirements from the Autofill server, if any.
    pub password_requirements: Option<R>,
    /// The server predictions for the field. The first one is the most likely.
    pub server_predictions: Vec<FieldPrediction>,
}

impl<R> Default for AutofillServerPrediction<R> {
    fn default() -> Self {
        Self {
            password_requirements: None,
            server_predictions: Vec::new(),
        }
    }
}

impl<R: Clone> AutofillServerPrediction<R> {
    /// Copies the prediction data from `field`.
    pub fn from_field<F: PredictionSource<Requirements = R>>(field: &F) -> Self {
        Self {
            password_requirements: field.password_requirements(),
            server_predictions: field.server_predictions(),
        }
    }
}

impl<R> AutofillServerPrediction<R> {
    /// The most likely server prediction for the field's type. Returns
    /// `NO_SERVER_DATA` when there is no prediction, or when the first
    /// prediction is not a known type.
    pub fn server_type<C: FieldTypeCatalog>(&self) -> C::FieldType {
        match self.server_predictions.first() {
            None => C::no_server_data(),
            Some(first) => {
                C::to_safe_field_type(first.field_type).unwrap_or_else(C::no_server_data)
            }
        }
    }

    /// Whether the most likely server prediction is an override.
    pub fn is_override(&self) -> bool {
        self.server_predictions
            .first()
            .is_some_and(|first| first.is_override)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum TestType {
        NoServerData,
        EmailAddress,
        Username,
    }

    struct TestCatalog;

    impl FieldTypeCatalog for TestCatalog {
        type FieldType = TestType;

        fn no_server_data() -> TestType {
            TestType::NoServerData
        }

        fn to_safe_field_type(raw: i32) -> Option<TestType> {
            match raw {
                0 => Some(TestType::NoServerData),
                1 => Some(TestType::EmailAddress),
                2 => Some(TestType::Username),
                _ => None,
            }
        }
    }

    struct FakeField {
        requirements: Option<String>,
        predictions: Vec<FieldPrediction>,
    }

    impl PredictionSource for FakeField {
        type Requirements = String;

        fn password_requirements(&self) -> Option<String> {
            self.requirements.clone()
        }

        fn server_predictions(&self) -> Vec<FieldPrediction> {
            self.predictions.clone()
        }
    }

    fn prediction(field_type: i32, is_override: bool) -> FieldPrediction {
        FieldPrediction {
            field_type,
            is_override,
        }
    }

    // Port of PredictionFromAutofillField. The C++ test also checks the proto
    // source, which is not modelled here.
    #[test]
    fn prediction_from_autofill_field() {
        let field = FakeField {
            requirements: None,
            predictions: vec![prediction(1, false), prediction(2, false)],
        };
        let server_prediction = AutofillServerPrediction::from_field(&field);
        assert_eq!(
            server_prediction.server_predictions,
            vec![prediction(1, false), prediction(2, false)]
        );
        assert_eq!(server_prediction.password_requirements, None);
    }

    #[test]
    fn copies_password_requirements() {
        let field = FakeField {
            requirements: Some("min 8".to_string()),
            predictions: Vec::new(),
        };
        let server_prediction = AutofillServerPrediction::from_field(&field);
        assert_eq!(
            server_prediction.password_requirements.as_deref(),
            Some("min 8")
        );
    }

    #[test]
    fn server_type_is_no_server_data_without_predictions() {
        let server_prediction = AutofillServerPrediction::<String>::default();
        assert_eq!(
            server_prediction.server_type::<TestCatalog>(),
            TestType::NoServerData
        );
        assert!(!server_prediction.is_override());
    }

    #[test]
    fn server_type_is_the_first_prediction() {
        let server_prediction: AutofillServerPrediction<String> = AutofillServerPrediction {
            password_requirements: None,
            server_predictions: vec![prediction(2, true), prediction(1, false)],
        };
        assert_eq!(
            server_prediction.server_type::<TestCatalog>(),
            TestType::Username
        );
        assert!(server_prediction.is_override());
    }

    #[test]
    fn unknown_first_prediction_falls_back_to_no_server_data() {
        let server_prediction: AutofillServerPrediction<String> = AutofillServerPrediction {
            password_requirements: None,
            server_predictions: vec![prediction(99, false), prediction(1, true)],
        };
        assert_eq!(
            server_prediction.server_type::<TestCatalog>(),
            TestType::NoServerData
        );
        // `is_override` reads the first prediction only.
        assert!(!server_prediction.is_override());
    }
}
