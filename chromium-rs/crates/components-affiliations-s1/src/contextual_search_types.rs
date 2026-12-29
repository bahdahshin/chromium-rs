// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/contextual_search/contextual_search_types.{h,cc}`.
//!
//! The C++ `lens::ContextualInputData` (`components/lens/contextual_input.h`)
//! is not in any crate. `FileInfo` uses only its copy and its
//! `modality_chip_props`, so those are the trait [`ContextualInputData`].
//!
//! `SANITIZED_OBJECT()` is a debugging macro of the C++ class, with no effect
//! on its behaviour, and is not ported.
//!
//! Deviation: `FileInfo::file_token` is an `Option`. A default-constructed
//! `base::UnguessableToken` is the empty token, and `chromium-base` has no
//! empty token; `None` stands for it.

use chromium_base::time::Time;
use chromium_base::token::UnguessableToken;
use components_feature_engagement_s1::session_id::SessionID;
use url_s2::gurl::GURL;

use chromium_proto::third_party::lens_server_proto::lens_overlay_request_id::LensOverlayRequestId;

use crate::lens_overlay_mime_type::MimeType;

/// `contextual_search::ContextUploadStatus`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ContextUploadStatus {
    /// Not uploaded.
    NotUploaded = 0,
    /// File being processed.
    Processing = 1,
    /// Failed validation. Terminal for this file attempt.
    ValidationFailed = 2,
    /// Request sent to the Lens server.
    UploadStarted = 3,
    /// The server confirmed receipt.
    UploadSuccessful = 4,
    /// Server or network error during upload. Terminal for this file attempt.
    UploadFailed = 5,
    /// File expired.
    UploadExpired = 6,
    /// File being processed, and suggest signals are ready.
    ProcessingSuggestSignalsReady = 7,
    /// File is being replaced.
    UploadReplaced = 8,
}

impl ContextUploadStatus {
    /// `ContextUploadStatus::kMaxValue`: the last valid value.
    pub const MAX_VALUE: ContextUploadStatus = ContextUploadStatus::UploadReplaced;
}

/// `contextual_search::ContextUploadErrorType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ContextUploadErrorType {
    /// Unknown.
    Unknown = 0,
    /// Browser error before or during the request, not covered by validation.
    BrowserProcessingError = 1,
    /// Network-level issue (no connectivity, DNS failure).
    NetworkError = 2,
    /// The server returned an error (5xx, or a specific API error).
    ServerError = 3,
    /// The server rejected the size after an upload attempt. Terminal.
    ServerSizeLimitExceeded = 4,
    /// Upload aborted by user deletion or session end.
    Aborted = 5,
    /// Image processing error.
    ImageProcessingError = 6,
    /// Browser processing error: the file is too large.
    BrowserProcessingFileTooLargeError = 7,
    /// Browser processing error: the file is empty.
    BrowserProcessingFileEmptyError = 8,
    /// Browser processing error: the maximum number of files is exceeded.
    BrowserProcessingMaxFilesExceededError = 9,
    /// Browser processing error: the file type is not supported.
    BrowserProcessingUnsupportedFileTypeError = 10,
    /// Browser processing error: file upload is not allowed.
    BrowserProcessingFileUploadNotAllowedError = 11,
    /// Browser processing error: the maximum number of images is exceeded.
    BrowserProcessingMaxImagesExceededError = 12,
    /// Browser processing error: the maximum number of PDFs is exceeded.
    BrowserProcessingMaxPdfsExceededError = 13,
}

impl ContextUploadErrorType {
    /// `ContextUploadErrorType::kMaxValue`: the last valid value.
    pub const MAX_VALUE: ContextUploadErrorType =
        ContextUploadErrorType::BrowserProcessingMaxPdfsExceededError;
}

/// `contextual_search::ContextualTasksRemovedContextReason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ContextualTasksRemovedContextReason {
    UserDeselected = 0,
    BrowserTabClosed = 1,
    BrowserTabNavigated = 2,
    SmartTabSharingDisabled = 3,
}

impl ContextualTasksRemovedContextReason {
    /// `ContextualTasksRemovedContextReason::kMaxValue`.
    pub const MAX_VALUE: ContextualTasksRemovedContextReason =
        ContextualTasksRemovedContextReason::SmartTabSharingDisabled;
}

/// `contextual_search::ContextualSearchErrorPage`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ContextualSearchErrorPage {
    Unknown = 0,
    PageContextNotEligible = 1,
}

impl ContextualSearchErrorPage {
    /// `ContextualSearchErrorPage::kMaxValue`.
    pub const MAX_VALUE: ContextualSearchErrorPage =
        ContextualSearchErrorPage::PageContextNotEligible;
}

/// `IsTerminalContextStatus`: true for the statuses that end an attempt.
pub fn is_terminal_context_status(status: ContextUploadStatus) -> bool {
    matches!(
        status,
        ContextUploadStatus::UploadFailed
            | ContextUploadStatus::UploadSuccessful
            | ContextUploadStatus::ValidationFailed
            | ContextUploadStatus::UploadExpired
            | ContextUploadStatus::UploadReplaced
    )
}

/// `IsValidContextUploadStatusForMultimodalRequest`: true for the statuses a
/// multimodal request may carry.
pub fn is_valid_context_upload_status_for_multimodal_request(
    upload_status: ContextUploadStatus,
) -> bool {
    matches!(
        upload_status,
        ContextUploadStatus::Processing
            | ContextUploadStatus::ProcessingSuggestSignalsReady
            | ContextUploadStatus::UploadStarted
            | ContextUploadStatus::UploadSuccessful
    )
}

/// The parts of `lens::ContextualInputData` that [`FileInfo`] uses.
pub trait ContextualInputData: Clone {
    /// `modality_chip_props`: `None` if the optional is empty.
    fn modality_chip_props(&self) -> Option<ModalityChipProps>;
}

/// The part of `lens::ModalityChipProps` that [`FileInfo`] reads.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModalityChipProps {
    /// `id()`, present only if `has_id()`.
    pub id: Option<String>,
}

/// `contextual_search::FileInfo`: one file of a contextual search request.
#[derive(Clone, Debug)]
pub struct FileInfo<I: ContextualInputData> {
    /// Client-side unique identifier. `None` is the empty token.
    pub file_token: Option<UnguessableToken>,
    /// Name of the selected file.
    pub file_name: String,
    /// Size in bytes of the file.
    pub file_size_bytes: u64,
    /// The time the file was selected.
    pub selection_time: Time,
    /// The mime type of the file.
    pub mime_type: MimeType,
    /// The upload status of the file. Do not modify this field directly.
    pub upload_status: ContextUploadStatus,
    /// The error type if the upload failed. Do not modify this field directly.
    pub upload_error_type: ContextUploadErrorType,
    /// If populated, the url of the tab corresponding to this uploaded file.
    pub tab_url: Option<GURL>,
    /// If populated, the title of the tab corresponding to this uploaded file.
    pub tab_title: Option<String>,
    /// If populated, the session id corresponding to the tab.
    pub tab_session_id: Option<SessionID>,
    /// The request ID for this request. Updated by the context controller when
    /// the file upload is started.
    pub request_id: Option<LensOverlayRequestId>,
    /// The request ID for the viewport image of this request, if separate
    /// viewport request IDs are enabled.
    pub viewport_request_id: Option<LensOverlayRequestId>,
    /// The raw response bodies from the upload requests.
    pub response_bodies: Vec<String>,
    /// The input data associated with this file.
    pub input_data: Option<Box<I>>,
    /// Whether this file was superseded by a new file upload with the same
    /// context id.
    pub is_superceded: bool,
    /// Whether this file is an implicit upload, such as a viewport screenshot
    /// from the Lens overlay contextual searchbox.
    pub is_implicit_upload: bool,
    /// The mime type string of the file, if known.
    pub mime_type_string: Option<String>,
}

impl<I: ContextualInputData> Default for FileInfo<I> {
    /// `FileInfo::FileInfo()`.
    fn default() -> Self {
        Self {
            file_token: None,
            file_name: String::new(),
            file_size_bytes: 0,
            selection_time: Time::default(),
            mime_type: MimeType::Unknown,
            upload_status: ContextUploadStatus::NotUploaded,
            upload_error_type: ContextUploadErrorType::Unknown,
            tab_url: None,
            tab_title: None,
            tab_session_id: None,
            request_id: None,
            viewport_request_id: None,
            response_bodies: Vec::new(),
            input_data: None,
            is_superceded: false,
            is_implicit_upload: false,
            mime_type_string: None,
        }
    }
}

impl<I: ContextualInputData> FileInfo<I> {
    /// `GetContextId`: the context id of the request, if there is a request id.
    pub fn get_context_id(&self) -> Option<i64> {
        self.request_id
            .as_ref()
            .map(|request_id| request_id.context_id())
    }

    /// `GetInjectedInputId`: the id of the modality chip, if the input data
    /// has modality chip props with an id.
    pub fn get_injected_input_id(&self) -> Option<String> {
        let props = self.input_data.as_ref()?.modality_chip_props()?;
        props.id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug)]
    struct FakeInput(Option<ModalityChipProps>);

    impl ContextualInputData for FakeInput {
        fn modality_chip_props(&self) -> Option<ModalityChipProps> {
            self.0.clone()
        }
    }

    #[test]
    fn terminal_statuses() {
        assert!(is_terminal_context_status(
            ContextUploadStatus::UploadFailed
        ));
        assert!(is_terminal_context_status(
            ContextUploadStatus::UploadReplaced
        ));
        assert!(!is_terminal_context_status(ContextUploadStatus::Processing));
        assert!(!is_terminal_context_status(
            ContextUploadStatus::UploadStarted
        ));
    }

    #[test]
    fn multimodal_statuses() {
        assert!(is_valid_context_upload_status_for_multimodal_request(
            ContextUploadStatus::ProcessingSuggestSignalsReady
        ));
        assert!(!is_valid_context_upload_status_for_multimodal_request(
            ContextUploadStatus::UploadExpired
        ));
    }

    #[test]
    fn injected_input_id_needs_props_with_an_id() {
        let mut info: FileInfo<FakeInput> = FileInfo::default();
        assert_eq!(info.get_injected_input_id(), None);
        info.input_data = Some(Box::new(FakeInput(Some(ModalityChipProps { id: None }))));
        assert_eq!(info.get_injected_input_id(), None);
        info.input_data = Some(Box::new(FakeInput(Some(ModalityChipProps {
            id: Some("chip".to_string()),
        }))));
        assert_eq!(info.get_injected_input_id().as_deref(), Some("chip"));
    }

    #[test]
    fn context_id_comes_from_the_request_id() {
        let mut info: FileInfo<FakeInput> = FileInfo::default();
        assert_eq!(info.get_context_id(), None);
        info.request_id = Some(LensOverlayRequestId {
            context_id: Some(42),
            ..Default::default()
        });
        assert_eq!(info.get_context_id(), Some(42));
    }

    #[test]
    fn copy_keeps_every_field() {
        let info: FileInfo<FakeInput> = FileInfo {
            file_name: "a.pdf".to_string(),
            file_size_bytes: 7,
            mime_type: MimeType::Pdf,
            upload_status: ContextUploadStatus::UploadSuccessful,
            response_bodies: vec!["body".to_string()],
            input_data: Some(Box::new(FakeInput(None))),
            ..Default::default()
        };
        let copy = info.clone();
        assert_eq!(copy.file_name, "a.pdf");
        assert_eq!(copy.file_size_bytes, 7);
        assert_eq!(copy.mime_type, MimeType::Pdf);
        assert_eq!(copy.upload_status, ContextUploadStatus::UploadSuccessful);
        assert_eq!(copy.response_bodies, vec!["body".to_string()]);
        assert!(copy.input_data.is_some());
    }
}
