// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/webui/ash/lobster/lobster_mojom_traits.h`.
//!
//! The C++ file holds the Mojo type traits between the generated `lobster::mojom`
//! types and the `ash` types. The generated bindings are not in `chromium-mojom`,
//! so the two enums of `lobster.mojom` that the traits use are declared in
//! [`mojom`], with the values of the `.mojom` file. The traits are functions.
//!
//! The `FromMojom` functions give `None` for the values that have no Rust result:
//! `kOk` of `StatusCode`, and `kUnknown` of `WebUIMetricEvent`. The data view of
//! `FeedbackPreviewDataView` is not in `chromium-mojom`, so `Read` has no input:
//! it always fails, as in C++.

use ash_public_s3::lobster_enums::LobsterErrorCode;
use ash_public_s3::lobster_feedback_preview::LobsterFeedbackPreview;
use ash_public_s3::lobster_metrics_state_enums::LobsterMetricState;
use chromium_base::strings::base64_encode;
use std::collections::BTreeMap;
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

/// The types of `chrome/browser/ui/webui/ash/lobster/lobster.mojom` that the
/// traits convert.
pub mod mojom {
    /// `lobster::mojom::StatusCode`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    #[repr(i32)]
    pub enum StatusCode {
        Unknown = 0,
        Ok = 1,
        BlockedOutputs = 2,
        NoInternetConnection = 3,
        ResourceExhausted = 4,
        InvalidArgument = 5,
        BackendFailure = 6,
        UnsupportedLanguage = 7,
        RestrictedRegion = 8,
        ContainsPeople = 9,
    }

    /// `lobster::mojom::WebUIMetricEvent`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    #[repr(i32)]
    pub enum WebUIMetricEvent {
        Unknown = 0,
        QueryPageImpression = 1,
        RequestInitialCandidates = 2,
        RequestInitialCandidatesSuccess = 3,
        RequestInitialCandidatesError = 4,
        InitialCandidatesImpression = 5,
        RequestMoreCandidates = 6,
        RequestMoreCandidatesSuccess = 7,
        RequestMoreCandidatesError = 8,
        MoreCandidatesAppended = 9,
        FeedbackThumbsUp = 10,
        FeedbackThumbsDown = 11,
    }
}

/// `EnumTraits<lobster::mojom::StatusCode, ash::LobsterErrorCode>::ToMojom`.
pub fn status_code_to_mojom(error_code: LobsterErrorCode) -> mojom::StatusCode {
    use mojom::StatusCode as S;
    use LobsterErrorCode as E;
    match error_code {
        E::BlockedOutputs => S::BlockedOutputs,
        E::NoInternetConnection => S::NoInternetConnection,
        E::Unknown => S::Unknown,
        E::ResourceExhausted => S::ResourceExhausted,
        E::InvalidArgument => S::InvalidArgument,
        E::BackendFailure => S::BackendFailure,
        E::UnsupportedLanguage => S::UnsupportedLanguage,
        E::RestrictedRegion => S::RestrictedRegion,
        E::ContainsPeople => S::ContainsPeople,
    }
}

/// `EnumTraits<lobster::mojom::StatusCode, ash::LobsterErrorCode>::FromMojom`.
/// `None` for `kOk`, which is no error code.
pub fn status_code_from_mojom(input: mojom::StatusCode) -> Option<LobsterErrorCode> {
    use mojom::StatusCode as S;
    use LobsterErrorCode as E;
    Some(match input {
        S::BlockedOutputs => E::BlockedOutputs,
        S::NoInternetConnection => E::NoInternetConnection,
        S::Unknown => E::Unknown,
        S::ResourceExhausted => E::ResourceExhausted,
        S::InvalidArgument => E::InvalidArgument,
        S::BackendFailure => E::BackendFailure,
        S::UnsupportedLanguage => E::UnsupportedLanguage,
        S::RestrictedRegion => E::RestrictedRegion,
        S::ContainsPeople => E::ContainsPeople,
        S::Ok => return None,
    })
}

/// `StructTraits<FeedbackPreviewDataView, ash::LobsterFeedbackPreview>::preview_data_url`.
pub fn feedback_preview_data_url(feedback_preview: &LobsterFeedbackPreview) -> GURL {
    gurl(&format!(
        "data:image/jpeg;base64,{}",
        base64_encode(&feedback_preview.preview_image_bytes)
    ))
}

/// `StructTraits<FeedbackPreviewDataView, ash::LobsterFeedbackPreview>::fields`.
pub fn feedback_preview_fields(
    feedback_preview: &LobsterFeedbackPreview,
) -> &BTreeMap<String, String> {
    &feedback_preview.fields
}

/// `StructTraits<FeedbackPreviewDataView, ash::LobsterFeedbackPreview>::Read`.
/// `LobsterFeedbackPreview` is only sent from C++ to WebUI, so reading one always
/// fails.
pub fn feedback_preview_read() -> bool {
    false
}

/// `EnumTraits<lobster::mojom::WebUIMetricEvent, ash::LobsterMetricState>::ToMojom`.
/// The states that the page does not show have the event `kUnknown`.
pub fn web_ui_metric_event_to_mojom(state: LobsterMetricState) -> mojom::WebUIMetricEvent {
    use mojom::WebUIMetricEvent as W;
    use LobsterMetricState as M;
    match state {
        M::QueryPageImpression => W::QueryPageImpression,
        M::RequestInitialCandidates => W::RequestInitialCandidates,
        M::RequestInitialCandidatesSuccess => W::RequestInitialCandidatesSuccess,
        M::RequestInitialCandidatesError => W::RequestInitialCandidatesError,
        M::InitialCandidatesImpression => W::InitialCandidatesImpression,
        M::RequestMoreCandidates => W::RequestMoreCandidates,
        M::RequestMoreCandidatesSuccess => W::RequestMoreCandidatesSuccess,
        M::RequestMoreCandidatesError => W::RequestMoreCandidatesError,
        M::MoreCandidatesAppended => W::MoreCandidatesAppended,
        M::FeedbackThumbsUp => W::FeedbackThumbsUp,
        M::FeedbackThumbsDown => W::FeedbackThumbsDown,
        M::ShownOpportunity
        | M::Blocked
        | M::RightClickTriggerImpression
        | M::RightClickTriggerFired
        | M::RightClickTriggerNeedsConsent
        | M::QuickInsertTriggerImpression
        | M::QuickInsertTriggerFired
        | M::QuickInsertTriggerNeedsConsent
        | M::ConsentScreenImpression
        | M::ConsentAccepted
        | M::ConsentRejected
        | M::CandidateDownload
        | M::CandidateDownloadSuccess
        | M::CandidateDownloadError
        | M::CommitAsDownload
        | M::CommitAsDownloadSuccess
        | M::CommitAsDownloadError
        | M::CommitAsInsert
        | M::CommitAsInsertSuccess
        | M::CommitAsInsertError
        | M::BlockedByConsent
        | M::BlockedByAccountCapabilities
        | M::BlockedByAccountType
        | M::BlockedByGeolocation
        | M::BlockedByInputField
        | M::BlockedBySettings
        | M::BlockedByInternetConnection
        | M::BlockedByInputMethod
        | M::BlockedByFeatureFlags
        | M::BlockedByHardware
        | M::BlockedByKioskMode
        | M::BlockedByFormFactor
        | M::BlockedByPolicy => W::Unknown,
    }
}

/// `EnumTraits<lobster::mojom::WebUIMetricEvent, ash::LobsterMetricState>::FromMojom`.
/// `None` for `kUnknown`, which is no state.
pub fn web_ui_metric_event_from_mojom(
    event: mojom::WebUIMetricEvent,
) -> Option<LobsterMetricState> {
    use mojom::WebUIMetricEvent as W;
    use LobsterMetricState as M;
    Some(match event {
        W::Unknown => return None,
        W::QueryPageImpression => M::QueryPageImpression,
        W::RequestInitialCandidates => M::RequestInitialCandidates,
        W::RequestInitialCandidatesSuccess => M::RequestInitialCandidatesSuccess,
        W::RequestInitialCandidatesError => M::RequestInitialCandidatesError,
        W::InitialCandidatesImpression => M::InitialCandidatesImpression,
        W::RequestMoreCandidates => M::RequestMoreCandidates,
        W::RequestMoreCandidatesSuccess => M::RequestMoreCandidatesSuccess,
        W::RequestMoreCandidatesError => M::RequestMoreCandidatesError,
        W::MoreCandidatesAppended => M::MoreCandidatesAppended,
        W::FeedbackThumbsUp => M::FeedbackThumbsUp,
        W::FeedbackThumbsDown => M::FeedbackThumbsDown,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_codes_map_both_ways() {
        let pairs = [
            (
                LobsterErrorCode::BlockedOutputs,
                mojom::StatusCode::BlockedOutputs,
            ),
            (
                LobsterErrorCode::NoInternetConnection,
                mojom::StatusCode::NoInternetConnection,
            ),
            (LobsterErrorCode::Unknown, mojom::StatusCode::Unknown),
            (
                LobsterErrorCode::ResourceExhausted,
                mojom::StatusCode::ResourceExhausted,
            ),
            (
                LobsterErrorCode::InvalidArgument,
                mojom::StatusCode::InvalidArgument,
            ),
            (
                LobsterErrorCode::BackendFailure,
                mojom::StatusCode::BackendFailure,
            ),
            (
                LobsterErrorCode::UnsupportedLanguage,
                mojom::StatusCode::UnsupportedLanguage,
            ),
            (
                LobsterErrorCode::RestrictedRegion,
                mojom::StatusCode::RestrictedRegion,
            ),
            (
                LobsterErrorCode::ContainsPeople,
                mojom::StatusCode::ContainsPeople,
            ),
        ];
        for (error_code, status) in pairs {
            assert_eq!(status_code_to_mojom(error_code), status);
            assert_eq!(status_code_from_mojom(status), Some(error_code));
        }
        assert_eq!(status_code_from_mojom(mojom::StatusCode::Ok), None);
    }

    #[test]
    fn status_code_values_follow_the_mojom_file() {
        assert_eq!(mojom::StatusCode::Unknown as i32, 0);
        assert_eq!(mojom::StatusCode::Ok as i32, 1);
        assert_eq!(mojom::StatusCode::ContainsPeople as i32, 9);
    }

    #[test]
    fn metric_events_map_both_ways() {
        assert_eq!(
            web_ui_metric_event_to_mojom(LobsterMetricState::FeedbackThumbsUp),
            mojom::WebUIMetricEvent::FeedbackThumbsUp
        );
        assert_eq!(
            web_ui_metric_event_to_mojom(LobsterMetricState::Blocked),
            mojom::WebUIMetricEvent::Unknown
        );
        assert_eq!(
            web_ui_metric_event_from_mojom(mojom::WebUIMetricEvent::RequestMoreCandidatesError),
            Some(LobsterMetricState::RequestMoreCandidatesError)
        );
        assert_eq!(
            web_ui_metric_event_from_mojom(mojom::WebUIMetricEvent::Unknown),
            None
        );
        assert_eq!(mojom::WebUIMetricEvent::FeedbackThumbsDown as i32, 11);
    }

    #[test]
    fn preview_data_url_is_the_base64_image() {
        let preview = LobsterFeedbackPreview::new(
            BTreeMap::from([("a".to_owned(), "b".to_owned())]),
            vec![0xff, 0xd8],
        );
        assert_eq!(
            feedback_preview_data_url(&preview).spec(),
            b"data:image/jpeg;base64,/9g="
        );
        assert_eq!(feedback_preview_fields(&preview).len(), 1);
        assert!(!feedback_preview_read());
    }
}
