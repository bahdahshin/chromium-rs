// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/nearby_sharing/transfer_metadata.{h,cc}`.
//!
//! The static functions of C++ are methods of [`TransferStatus`], since Rust
//! has no static method with the same name as a method of the instance.
//!
//! The Mojo enum `nearby_share::mojom::TransferStatus` is declared in
//! `chrome/browser/ui/webui/nearby_share/nearby_share.mojom`, which no crate
//! of chromium-mojom has. It is written here as [`MojoTransferStatus`], with the
//! same names and order (its values are assigned by the generator).

/// `TransferMetadata::Status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransferStatus {
    Unknown,
    Connecting,
    AwaitingLocalConfirmation,
    AwaitingRemoteAcceptance,
    AwaitingRemoteAcceptanceFailed,
    InProgress,
    Complete,
    Failed,
    Rejected,
    Cancelled,
    TimedOut,
    MediaUnavailable,
    MediaDownloading,
    NotEnoughSpace,
    UnsupportedAttachmentType,
    ExternalProviderLaunched,
    DecodeAdvertisementFailed,
    MissingTransferUpdateCallback,
    MissingShareTarget,
    MissingEndpointId,
    MissingPayloads,
    PairedKeyVerificationFailed,
    InvalidIntroductionFrame,
    IncompletePayloads,
    FailedToCreateShareTarget,
    FailedToInitiateOutgoingConnection,
    FailedToReadOutgoingConnectionResponse,
    UnexpectedDisconnection,
}

/// `TransferMetadata::Result`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransferResult {
    Indeterminate,
    Success,
    Failure,
}

/// `nearby_share::mojom::TransferStatus`, without the two statuses that the
/// mojom file does not have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MojoTransferStatus {
    Unknown,
    Connecting,
    AwaitingLocalConfirmation,
    AwaitingRemoteAcceptance,
    AwaitingRemoteAcceptanceFailed,
    InProgress,
    Complete,
    Failed,
    Rejected,
    Cancelled,
    TimedOut,
    MediaUnavailable,
    NotEnoughSpace,
    UnsupportedAttachmentType,
    DecodeAdvertisementFailed,
    MissingTransferUpdateCallback,
    MissingShareTarget,
    MissingEndpointId,
    MissingPayloads,
    PairedKeyVerificationFailed,
    InvalidIntroductionFrame,
    IncompletePayloads,
    FailedToCreateShareTarget,
    FailedToInitiateOutgoingConnection,
    FailedToReadOutgoingConnectionResponse,
    UnexpectedDisconnection,
}

/// `nearby_share::mojom::TransferMetadata`.
#[derive(Clone, Debug, PartialEq)]
pub struct MojoTransferMetadata {
    pub status: MojoTransferStatus,
    pub progress: f32,
    pub token: Option<String>,
    pub is_original: bool,
    pub is_final_status: bool,
}

impl TransferStatus {
    /// `TransferMetadata::IsFinalStatus()`.
    pub fn is_final_status(self) -> bool {
        matches!(
            self,
            TransferStatus::AwaitingRemoteAcceptanceFailed
                | TransferStatus::Complete
                | TransferStatus::Failed
                | TransferStatus::Rejected
                | TransferStatus::Cancelled
                | TransferStatus::TimedOut
                | TransferStatus::MediaUnavailable
                | TransferStatus::NotEnoughSpace
                | TransferStatus::UnsupportedAttachmentType
                | TransferStatus::ExternalProviderLaunched
                | TransferStatus::DecodeAdvertisementFailed
                | TransferStatus::MissingTransferUpdateCallback
                | TransferStatus::MissingShareTarget
                | TransferStatus::MissingEndpointId
                | TransferStatus::MissingPayloads
                | TransferStatus::PairedKeyVerificationFailed
                | TransferStatus::InvalidIntroductionFrame
                | TransferStatus::IncompletePayloads
                | TransferStatus::FailedToCreateShareTarget
                | TransferStatus::FailedToInitiateOutgoingConnection
                | TransferStatus::FailedToReadOutgoingConnectionResponse
                | TransferStatus::UnexpectedDisconnection
        )
    }

    /// `TransferMetadata::ToResult()`.
    pub fn to_result(self) -> TransferResult {
        match self {
            TransferStatus::Complete => TransferResult::Success,
            TransferStatus::Unknown
            | TransferStatus::AwaitingRemoteAcceptanceFailed
            | TransferStatus::Failed
            | TransferStatus::DecodeAdvertisementFailed
            | TransferStatus::MissingTransferUpdateCallback
            | TransferStatus::MissingShareTarget
            | TransferStatus::MissingEndpointId
            | TransferStatus::MissingPayloads
            | TransferStatus::PairedKeyVerificationFailed
            | TransferStatus::InvalidIntroductionFrame
            | TransferStatus::IncompletePayloads
            | TransferStatus::FailedToCreateShareTarget
            | TransferStatus::FailedToInitiateOutgoingConnection
            | TransferStatus::FailedToReadOutgoingConnectionResponse
            | TransferStatus::UnexpectedDisconnection => TransferResult::Failure,
            TransferStatus::Connecting
            | TransferStatus::AwaitingLocalConfirmation
            | TransferStatus::AwaitingRemoteAcceptance
            | TransferStatus::InProgress
            | TransferStatus::Rejected
            | TransferStatus::Cancelled
            | TransferStatus::TimedOut
            | TransferStatus::MediaUnavailable
            | TransferStatus::MediaDownloading
            | TransferStatus::NotEnoughSpace
            | TransferStatus::UnsupportedAttachmentType
            | TransferStatus::ExternalProviderLaunched => TransferResult::Indeterminate,
        }
    }

    /// `TransferMetadata::StatusToString()`. `Rejected` gives the text
    /// "kReject".
    pub fn status_to_string(self) -> &'static str {
        match self {
            TransferStatus::Unknown => "kUnknown",
            TransferStatus::Connecting => "kConnecting",
            TransferStatus::AwaitingLocalConfirmation => "kAwaitingLocalConfirmation",
            TransferStatus::AwaitingRemoteAcceptance => "kAwaitingRemoteAcceptance",
            TransferStatus::AwaitingRemoteAcceptanceFailed => "kAwaitingRemoteAcceptanceFailed",
            TransferStatus::InProgress => "kInProgress",
            TransferStatus::Complete => "kComplete",
            TransferStatus::Failed => "kFailed",
            TransferStatus::Rejected => "kReject",
            TransferStatus::Cancelled => "kCancelled",
            TransferStatus::TimedOut => "kTimedOut",
            TransferStatus::MediaUnavailable => "kMediaUnavailable",
            TransferStatus::MediaDownloading => "kMediaDownloading",
            TransferStatus::NotEnoughSpace => "kNotEnoughSpace",
            TransferStatus::UnsupportedAttachmentType => "kUnsupportedAttachmentType",
            TransferStatus::ExternalProviderLaunched => "kExternalProviderLaunched",
            TransferStatus::DecodeAdvertisementFailed => "kDecodeAdvertisementFailed",
            TransferStatus::MissingTransferUpdateCallback => "kMissingTransferUpdateCallback",
            TransferStatus::MissingShareTarget => "kMissingShareTarget",
            TransferStatus::MissingEndpointId => "kMissingEndpointId",
            TransferStatus::MissingPayloads => "kMissingPayloads",
            TransferStatus::PairedKeyVerificationFailed => "kPairedKeyVerificationFailed",
            TransferStatus::InvalidIntroductionFrame => "kInvalidIntroductionFrame",
            TransferStatus::IncompletePayloads => "kIncompletePayloads",
            TransferStatus::FailedToCreateShareTarget => "kFailedToCreateShareTarget",
            TransferStatus::FailedToInitiateOutgoingConnection => {
                "kFailedToInitiateOutgoingConnection"
            }
            TransferStatus::FailedToReadOutgoingConnectionResponse => {
                "kFailedToReadOutgoingConnectionResponse"
            }
            TransferStatus::UnexpectedDisconnection => "kUnexpectedDisconnection",
        }
    }

    /// `TransferMetadata::StatusToMojo()`. `MediaDownloading` and
    /// `ExternalProviderLaunched` are not used anywhere: reaching them is a bug.
    pub fn to_mojo(self) -> MojoTransferStatus {
        match self {
            TransferStatus::Unknown => MojoTransferStatus::Unknown,
            TransferStatus::Connecting => MojoTransferStatus::Connecting,
            TransferStatus::AwaitingLocalConfirmation => {
                MojoTransferStatus::AwaitingLocalConfirmation
            }
            TransferStatus::AwaitingRemoteAcceptance => {
                MojoTransferStatus::AwaitingRemoteAcceptance
            }
            TransferStatus::AwaitingRemoteAcceptanceFailed => {
                MojoTransferStatus::AwaitingRemoteAcceptanceFailed
            }
            TransferStatus::InProgress => MojoTransferStatus::InProgress,
            TransferStatus::Complete => MojoTransferStatus::Complete,
            TransferStatus::Failed => MojoTransferStatus::Failed,
            TransferStatus::Rejected => MojoTransferStatus::Rejected,
            TransferStatus::Cancelled => MojoTransferStatus::Cancelled,
            TransferStatus::TimedOut => MojoTransferStatus::TimedOut,
            TransferStatus::MediaUnavailable => MojoTransferStatus::MediaUnavailable,
            TransferStatus::NotEnoughSpace => MojoTransferStatus::NotEnoughSpace,
            TransferStatus::UnsupportedAttachmentType => {
                MojoTransferStatus::UnsupportedAttachmentType
            }
            TransferStatus::DecodeAdvertisementFailed => {
                MojoTransferStatus::DecodeAdvertisementFailed
            }
            TransferStatus::MissingTransferUpdateCallback => {
                MojoTransferStatus::MissingTransferUpdateCallback
            }
            TransferStatus::MissingShareTarget => MojoTransferStatus::MissingShareTarget,
            TransferStatus::MissingEndpointId => MojoTransferStatus::MissingEndpointId,
            TransferStatus::MissingPayloads => MojoTransferStatus::MissingPayloads,
            TransferStatus::PairedKeyVerificationFailed => {
                MojoTransferStatus::PairedKeyVerificationFailed
            }
            TransferStatus::InvalidIntroductionFrame => {
                MojoTransferStatus::InvalidIntroductionFrame
            }
            TransferStatus::IncompletePayloads => MojoTransferStatus::IncompletePayloads,
            TransferStatus::FailedToCreateShareTarget => {
                MojoTransferStatus::FailedToCreateShareTarget
            }
            TransferStatus::FailedToInitiateOutgoingConnection => {
                MojoTransferStatus::FailedToInitiateOutgoingConnection
            }
            TransferStatus::FailedToReadOutgoingConnectionResponse => {
                MojoTransferStatus::FailedToReadOutgoingConnectionResponse
            }
            TransferStatus::UnexpectedDisconnection => MojoTransferStatus::UnexpectedDisconnection,
            TransferStatus::MediaDownloading | TransferStatus::ExternalProviderLaunched => {
                unreachable!("these statuses are not used anywhere")
            }
        }
    }
}

/// Metadata about an ongoing transfer. Wraps transient data like status and
/// progress, for the UI.
#[derive(Clone, Debug, PartialEq)]
pub struct TransferMetadata {
    status: TransferStatus,
    progress: f32,
    token: Option<String>,
    is_original: bool,
    is_final_status: bool,
}

impl TransferMetadata {
    /// `TransferMetadata(status, progress, token, is_original, is_final_status)`.
    /// `token` is the UKey2 token, or `None` when no comparison is needed.
    pub fn new(
        status: TransferStatus,
        progress: f32,
        token: Option<String>,
        is_original: bool,
        is_final_status: bool,
    ) -> Self {
        TransferMetadata {
            status,
            progress,
            token,
            is_original,
            is_final_status,
        }
    }

    pub fn status(&self) -> TransferStatus {
        self.status
    }

    /// Transfer progress as a percentage.
    pub fn progress(&self) -> f32 {
        self.progress
    }

    /// The UKey2 token from Nearby Connections. `None` if no UKey2 comparison
    /// is needed for this transfer.
    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    /// True if this has not been seen before.
    pub fn is_original(&self) -> bool {
        self.is_original
    }

    /// True if this is the last status for this transfer.
    pub fn is_final_status(&self) -> bool {
        self.is_final_status
    }

    /// `ToMojo()`.
    pub fn to_mojo(&self) -> MojoTransferMetadata {
        MojoTransferMetadata {
            status: self.status.to_mojo(),
            progress: self.progress,
            token: self.token.clone(),
            is_original: self.is_original,
            is_final_status: self.is_final_status,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn final_status_matches_the_cpp_list() {
        assert!(TransferStatus::Complete.is_final_status());
        assert!(TransferStatus::UnexpectedDisconnection.is_final_status());
        assert!(TransferStatus::Rejected.is_final_status());
        assert!(!TransferStatus::Unknown.is_final_status());
        assert!(!TransferStatus::InProgress.is_final_status());
        assert!(!TransferStatus::MediaDownloading.is_final_status());
    }

    #[test]
    fn results() {
        assert_eq!(
            TransferStatus::Complete.to_result(),
            TransferResult::Success
        );
        assert_eq!(TransferStatus::Unknown.to_result(), TransferResult::Failure);
        assert_eq!(
            TransferStatus::Rejected.to_result(),
            TransferResult::Indeterminate
        );
        assert_eq!(
            TransferStatus::AwaitingRemoteAcceptanceFailed.to_result(),
            TransferResult::Failure
        );
    }

    #[test]
    fn strings_keep_the_cpp_text() {
        assert_eq!(TransferStatus::Rejected.status_to_string(), "kReject");
        assert_eq!(TransferStatus::Complete.status_to_string(), "kComplete");
        assert_eq!(TransferStatus::Unknown.status_to_string(), "kUnknown");
    }

    #[test]
    fn to_mojo_copies_the_fields() {
        let metadata = TransferMetadata::new(
            TransferStatus::InProgress,
            42.5,
            Some("1234".to_owned()),
            true,
            false,
        );
        let mojo = metadata.to_mojo();
        assert_eq!(mojo.status, MojoTransferStatus::InProgress);
        assert_eq!(mojo.progress, 42.5);
        assert_eq!(mojo.token.as_deref(), Some("1234"));
        assert!(mojo.is_original);
        assert!(!mojo.is_final_status);
        assert_eq!(metadata.token(), Some("1234"));
    }
}
