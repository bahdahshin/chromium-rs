// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/service/sync_error.h` and `.cc`.

use components_sync_s1::base::deletion_origin::Location;
use components_sync_s2::model::model_error::{ModelError, ModelErrorType};

/// `SyncError::ErrorType`: general datatype errors, which disable the type, and
/// the actionable errors, which have other results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorType {
    /// A datatype model reported an error.
    ModelError,
    /// The configuration procedure, usually the initial download, failed.
    ConfigurationError,
    /// A cryptographer error: the encryption keys are missing.
    CryptoError,
    /// The controller's precondition failed, and it returned
    /// `kMustStopAndKeepData`.
    PreconditionErrorWithKeepData,
    /// The controller's precondition failed, and it returned
    /// `kMustStopAndClearData`.
    PreconditionErrorWithClearData,
}

/// `SyncError`.
#[derive(Clone, Debug, PartialEq)]
pub struct SyncError {
    location: Location,
    message: String,
    error_type: ErrorType,
    model_error_type: Option<ModelErrorType>,
}

impl SyncError {
    /// `CreateFromModelError`: the error of a [`ModelError`]. Its message is the
    /// text that [`ModelError::to_string_for_log`] gives.
    pub fn create_from_model_error(model_error: &ModelError) -> SyncError {
        SyncError::new(
            *model_error.location(),
            ErrorType::ModelError,
            model_error.to_string_for_log(),
            Some(model_error.type_()),
        )
    }

    /// `CreateFromErrorType`.
    ///
    /// # Panics
    ///
    /// Panics if `error_type` is [`ErrorType::ModelError`]. Model errors use
    /// [`SyncError::create_from_model_error`].
    pub fn create_from_error_type(
        location: Location,
        error_type: ErrorType,
        message: &str,
    ) -> SyncError {
        assert_ne!(
            error_type,
            ErrorType::ModelError,
            "CHECK_NE(error_type, MODEL_ERROR)"
        );
        SyncError::new(location, error_type, message.to_owned(), None)
    }

    /// The constructor. The model error type is set if and only if the error
    /// type is [`ErrorType::ModelError`].
    fn new(
        location: Location,
        error_type: ErrorType,
        message: String,
        model_error_type: Option<ModelErrorType>,
    ) -> SyncError {
        assert!(
            error_type != ErrorType::ModelError || model_error_type.is_some(),
            "model_error_type must be set for a model error"
        );
        SyncError {
            location,
            message,
            error_type,
            model_error_type,
        }
    }

    /// `location`.
    pub fn location(&self) -> &Location {
        &self.location
    }

    /// `message`.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// `error_type`.
    pub fn error_type(&self) -> ErrorType {
        self.error_type
    }

    /// `model_error_type`.
    ///
    /// # Panics
    ///
    /// Panics if the error type is not [`ErrorType::ModelError`].
    pub fn model_error_type(&self) -> Option<ModelErrorType> {
        assert_eq!(
            self.error_type,
            ErrorType::ModelError,
            "CHECK_EQ(error_type_, MODEL_ERROR)"
        );
        self.model_error_type
    }

    /// `GetMessagePrefix`: the prefix of the message for logs and the UI.
    pub fn get_message_prefix(&self) -> &'static str {
        match self.error_type {
            ErrorType::ModelError => "model error was encountered: ",
            ErrorType::ConfigurationError => "configuration error was encountered: ",
            ErrorType::CryptoError => "cryptographer error was encountered: ",
            ErrorType::PreconditionErrorWithKeepData => {
                "failed precondition was encountered with keep data: "
            }
            ErrorType::PreconditionErrorWithClearData => {
                "failed precondition was encountered with clear data: "
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use components_sync_s2::model::model_error::ModelErrorType;

    use super::*;

    fn from_here() -> Location {
        Location {
            file_name: file!(),
            line_number: line!() as i32,
        }
    }

    #[test]
    fn model_error() {
        let location = from_here();
        let model_error = ModelError::new(location, ModelErrorType::GenericTestError);
        let error = SyncError::create_from_model_error(&model_error);
        assert_eq!(location.line_number, error.location().line_number);
        assert_eq!(
            Some(ModelErrorType::GenericTestError),
            error.model_error_type()
        );
        assert_eq!("model error was encountered: ", error.get_message_prefix());
    }

    #[test]
    fn precondition_error() {
        let location = from_here();
        let msg = "test";
        let error = SyncError::create_from_error_type(
            location,
            ErrorType::PreconditionErrorWithClearData,
            msg,
        );
        assert_eq!(location.line_number, error.location().line_number);
        assert_eq!(
            "failed precondition was encountered with clear data: ",
            error.get_message_prefix()
        );
        assert_eq!(msg, error.message());
    }
}
