// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Builds `TransferMetadata` step by step (`TransferMetadataBuilder`).

use chrome_browser_s7::transfer_metadata::{TransferMetadata, TransferStatus};

/// Collects the fields of a `TransferMetadata`. Each field starts with the
/// C++ default: not original, progress zero, in progress and no token.
#[derive(Clone, Debug, PartialEq)]
pub struct TransferMetadataBuilder {
    is_original: bool,
    progress: f64,
    status: TransferStatus,
    token: Option<String>,
}

impl Default for TransferMetadataBuilder {
    fn default() -> Self {
        Self {
            is_original: false,
            progress: 0.0,
            status: TransferStatus::InProgress,
            token: None,
        }
    }
}

impl TransferMetadataBuilder {
    /// `TransferMetadataBuilder::Clone`: starts from the fields of `metadata`.
    pub fn from_metadata(metadata: &TransferMetadata) -> Self {
        Self {
            is_original: metadata.is_original(),
            progress: f64::from(metadata.progress()),
            status: metadata.status(),
            token: metadata.token().map(str::to_owned),
        }
    }

    pub fn set_is_original(&mut self, is_original: bool) -> &mut Self {
        self.is_original = is_original;
        self
    }

    /// The progress is kept as `f64` like the C++ field. `build` stores it
    /// as the `f32` of `TransferMetadata`.
    pub fn set_progress(&mut self, progress: f64) -> &mut Self {
        self.progress = progress;
        self
    }

    pub fn set_status(&mut self, status: TransferStatus) -> &mut Self {
        self.status = status;
        self
    }

    pub fn set_token(&mut self, token: Option<String>) -> &mut Self {
        self.token = token;
        self
    }

    /// `build()`: the final-status flag comes from the status.
    pub fn build(&self) -> TransferMetadata {
        TransferMetadata::new(
            self.status,
            self.progress as f32,
            self.token.clone(),
            self.is_original,
            self.status.is_final_status(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_build_is_in_progress_without_token() {
        let metadata = TransferMetadataBuilder::default().build();
        assert_eq!(metadata.status(), TransferStatus::InProgress);
        assert_eq!(metadata.progress(), 0.0);
        assert_eq!(metadata.token(), None);
        assert!(!metadata.is_original());
        assert!(!metadata.is_final_status());
    }

    #[test]
    fn setters_are_chained_and_reach_the_metadata() {
        let metadata = TransferMetadataBuilder::default()
            .set_is_original(true)
            .set_progress(0.5)
            .set_status(TransferStatus::Complete)
            .set_token(Some("1234".to_owned()))
            .build();
        assert!(metadata.is_original());
        assert_eq!(metadata.progress(), 0.5);
        assert_eq!(metadata.status(), TransferStatus::Complete);
        assert_eq!(metadata.token(), Some("1234"));
        assert!(metadata.is_final_status());
    }

    #[test]
    fn clone_copies_every_field() {
        let original = TransferMetadata::new(
            TransferStatus::Failed,
            0.25,
            Some("token".to_owned()),
            true,
            true,
        );
        let copy = TransferMetadataBuilder::from_metadata(&original).build();
        assert_eq!(copy, original);
    }

    #[test]
    fn non_final_status_is_not_final() {
        let metadata = TransferMetadataBuilder::default()
            .set_status(TransferStatus::AwaitingLocalConfirmation)
            .build();
        assert!(!metadata.is_final_status());
    }
}
