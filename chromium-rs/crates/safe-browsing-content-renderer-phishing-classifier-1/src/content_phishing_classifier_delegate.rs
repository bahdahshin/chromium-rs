// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The free functions and enums of `content_phishing_classifier_delegate.{h,cc}`.
//!
//! The `ContentPhishingClassifierDelegate` class is not ported. It is a
//! `RenderFrameObserver` with Mojo receivers, a scorer observer, retry timers
//! and UMA metrics. Only the helpers that do not need those are here.

use chromium_base::metrics::Histograms;
use chromium_mojom::components::safe_browsing::content::common::safe_browsing::ClientSideDetectionType as MojomClientSideDetectionType;
use chromium_proto::components::safe_browsing::core::common::proto::csd::ClientSideDetectionType as ProtoClientSideDetectionType;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;

/// Histogram name of [`log_classification_retry_within_timeout`].
pub const READY_AFTER_RETRY_TIMEOUT_HISTOGRAM: &str =
    "SBClientPhishing.Classifier.ReadyAfterRetryTimeout";

/// Events that are recorded for the phishing classifier. Values match the
/// C++ enum `SBPhishingClassifierEvent`, which is persisted in UMA. The C++
/// `kMaxValue` sentinel is not ported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SBPhishingClassifierEvent {
    PhishingDetectionRequested = 0,
    PageTextCaptured = 1,
    /// Phishing detection could not start because the page text was not loaded.
    PageTextNotLoaded = 2,
    /// Phishing detection could not start because the url was not specified to be
    /// classified.
    UrlShouldNotBeClassified = 3,
    /// Phishing detection could not finish because the class was destructed.
    DestructedBeforeClassificationDone = 4,
    /// Scorer is updated and classifier is ready within timeout.
    ScorerUpdatedWithinRetryTimeout = 5,
    /// Phishing classifier begins.
    ClassificationBegin = 6,
    /// Phishing classifier completes.
    ClassificationComplete = 7,
    /// Phishing classifier callback is empty on classification completion.
    PhishingClasifierCallbackEmptyOnCompletion = 8,
    /// Phishing classification request responded.
    PhishingClassifierRequestResponded = 9,
    /// Renderer frame layout has finished loading as
    /// WebMeaningfulLayout::kFinishedLoading.
    PhishingClassifierPageFinishedLoading = 10,
    /// Renderer frame layout has finished loading during classification.
    PhishingClassifierPageFinishedLoadingAgainDuringClassification = 11,
    /// There is an ongoing classification at the time of classification start
    /// request.
    OngoingClassificationAtAnotherClassificationRequest = 12,
    /// A new page has loaded while the browser request has been waiting for page
    /// to finish loading in order to start classification.
    NewPageLoadWhileBrowserRequestWaitsForLoad = 13,
}

/// Why a classification was cancelled. Values match the C++ enum
/// `CancelClassificationReason`, which is persisted in UMA. The C++
/// `kMaxValue` sentinel is not ported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelClassificationReason {
    NavigateAway = 0,
    NavigateWithinPage = 1,
    PageRecaptured = 2,
    Shutdown = 3,
    NewPhishingScorerUpdate = 4,
    ScorerCleared = 5,
    NewRequestFromBrowser = 6,
}

/// Returns `url` without its fragment. `deps` supplies the URL canonicalizers,
/// as in [`GURL::get_without_ref`].
///
/// Matches `StripRef` in both `content_phishing_classifier_delegate.cc` and
/// `content_phishing_image_embedder_delegate.cc`, which are the same function.
pub fn strip_ref<D: UrlFunctions>(url: &GURL, deps: &D) -> GURL {
    url.get_without_ref(deps)
}

/// Records whether the classifier was ready after the retry timeout.
pub fn log_classification_retry_within_timeout(histograms: &Histograms, success: bool) {
    histograms.record(READY_AFTER_RETRY_TIMEOUT_HISTOGRAM, i64::from(success));
}

/// Returns the name of a request type, as it appears in logs. The names are
/// fixed and must not change.
pub fn get_request_type_name(
    client_side_detection_type: MojomClientSideDetectionType,
) -> &'static str {
    match client_side_detection_type {
        MojomClientSideDetectionType::kForceRequest => "ForceRequest",
        MojomClientSideDetectionType::kNotificationPermissionPrompt => {
            "NotificationPermissionPrompt"
        }
        MojomClientSideDetectionType::kTriggerModels => "TriggerModel",
        MojomClientSideDetectionType::kKeyboardLock => "KeyboardLockRequested",
        MojomClientSideDetectionType::kPointerLock => "PointerLockRequested",
        MojomClientSideDetectionType::kVibrationApi => "VibrationApi",
        MojomClientSideDetectionType::kFullscreen => "FullscreenApi",
        MojomClientSideDetectionType::kPasswordProtection => "PasswordProtection",
        MojomClientSideDetectionType::kClipboardCopyApi => "ClipboardCopyApi",
        MojomClientSideDetectionType::kCreditCardForm => "CreditCardForm",
        MojomClientSideDetectionType::kImageEmbeddingMatch => "ImageEmbeddingMatch",
        MojomClientSideDetectionType::kUserReport => "UserReport",
        MojomClientSideDetectionType::kUnfamiliarLoginPage => "UnfamiliarLoginPage",
    }
}

/// Converts the Mojo request type to the protobuf type. Password protection
/// has no protobuf value any more, so it becomes the unspecified type.
pub fn mojom_to_proto_client_side_detection_type(
    mojom_type: MojomClientSideDetectionType,
) -> ProtoClientSideDetectionType {
    match mojom_type {
        MojomClientSideDetectionType::kForceRequest => ProtoClientSideDetectionType::FORCE_REQUEST,
        MojomClientSideDetectionType::kTriggerModels => {
            ProtoClientSideDetectionType::TRIGGER_MODELS
        }
        MojomClientSideDetectionType::kNotificationPermissionPrompt => {
            ProtoClientSideDetectionType::NOTIFICATION_PERMISSION_PROMPT
        }
        MojomClientSideDetectionType::kKeyboardLock => {
            ProtoClientSideDetectionType::KEYBOARD_LOCK_REQUESTED
        }
        MojomClientSideDetectionType::kPointerLock => {
            ProtoClientSideDetectionType::POINTER_LOCK_REQUESTED
        }
        MojomClientSideDetectionType::kVibrationApi => ProtoClientSideDetectionType::VIBRATION_API,
        MojomClientSideDetectionType::kFullscreen => ProtoClientSideDetectionType::FULLSCREEN_API,
        MojomClientSideDetectionType::kPasswordProtection => {
            ProtoClientSideDetectionType::CLIENT_SIDE_DETECTION_TYPE_UNSPECIFIED
        }
        MojomClientSideDetectionType::kClipboardCopyApi => {
            ProtoClientSideDetectionType::CLIPBOARD_COPY_API
        }
        MojomClientSideDetectionType::kCreditCardForm => {
            ProtoClientSideDetectionType::CREDIT_CARD_FORM
        }
        MojomClientSideDetectionType::kImageEmbeddingMatch => {
            ProtoClientSideDetectionType::IMAGE_EMBEDDING_MATCH
        }
        MojomClientSideDetectionType::kUserReport => ProtoClientSideDetectionType::USER_REPORT,
        MojomClientSideDetectionType::kUnfamiliarLoginPage => {
            ProtoClientSideDetectionType::UNFAMILIAR_LOGIN_PAGE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    #[test]
    fn strip_ref_removes_fragment_only() {
        let deps = url_parse_s1::Url::default();
        let url = gurl("https://a.com/p?q=1#frag");
        assert_eq!(strip_ref(&url, &deps).spec(), &b"https://a.com/p?q=1"[..]);
        let no_ref = gurl("https://a.com/");
        assert_eq!(strip_ref(&no_ref, &deps).spec(), &b"https://a.com/"[..]);
    }

    #[test]
    fn retry_histogram_records_boolean() {
        let histograms = Histograms::default();
        log_classification_retry_within_timeout(&histograms, true);
        log_classification_retry_within_timeout(&histograms, false);
        assert_eq!(
            histograms.samples(READY_AFTER_RETRY_TIMEOUT_HISTOGRAM),
            vec![1, 0]
        );
    }

    #[test]
    fn request_type_names_match_cpp() {
        assert_eq!(
            get_request_type_name(MojomClientSideDetectionType::kForceRequest),
            "ForceRequest"
        );
        assert_eq!(
            get_request_type_name(MojomClientSideDetectionType::kTriggerModels),
            "TriggerModel"
        );
        assert_eq!(
            get_request_type_name(MojomClientSideDetectionType::kPasswordProtection),
            "PasswordProtection"
        );
        assert_eq!(
            get_request_type_name(MojomClientSideDetectionType::kUnfamiliarLoginPage),
            "UnfamiliarLoginPage"
        );
    }

    #[test]
    fn mojom_types_map_to_proto_types() {
        assert_eq!(
            mojom_to_proto_client_side_detection_type(MojomClientSideDetectionType::kTriggerModels),
            ProtoClientSideDetectionType::TRIGGER_MODELS
        );
        assert_eq!(
            mojom_to_proto_client_side_detection_type(
                MojomClientSideDetectionType::kPasswordProtection
            ),
            ProtoClientSideDetectionType::CLIENT_SIDE_DETECTION_TYPE_UNSPECIFIED
        );
        assert_eq!(
            mojom_to_proto_client_side_detection_type(MojomClientSideDetectionType::kUserReport),
            ProtoClientSideDetectionType::USER_REPORT
        );
    }
}
