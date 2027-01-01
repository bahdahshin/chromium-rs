// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/on_device_ai/ai_utils.{h,cc}`.
//!
//! The Blink mojom types of `third_party/blink/public/mojom/ai` are not in any
//! crate yet. So the error types are generic parameters, and
//! [`ModelStreamingResponseStatus`] lists only the values that
//! [`convert_on_device_error`] returns.
//!
//! A `mojo::Remote` that is not bound is `None` here, as in the C++
//! `if (client_remote)` checks. A raw responder pointer that is null is also
//! `None`. So the two C++ overloads of `SendStreamingStatus` are one function.

use std::collections::BTreeSet;

use chromium_base::feature::{FeatureList, FeatureParam};
use chromium_base::strings::trim_ascii_whitespace;
use components_optimization_guide_s3::on_device_capability::OnDeviceError;

/// `LanguageCodes`: an optional list of language codes. `None` means that
/// every language is supported.
pub type LanguageCodes<L> = Option<Vec<L>>;

/// `blink::mojom::ModelStreamingResponseStatus`, for the values that
/// [`convert_on_device_error`] returns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelStreamingResponseStatus {
    ErrorInvalidRequest,
    ErrorGenericFailure,
    ErrorUnsupportedLanguage,
    ErrorFiltered,
    ErrorDisabled,
    ErrorCancelled,
    ErrorResponseLowQuality,
    ErrorResponseParsingFailed,
    ErrorFailedToRunSafety,
}

/// The `OnError` method of a client or responder interface. `E` is the error
/// type of the interface, and `Q` is its quota error information.
pub trait OnErrorReceiver<E, Q> {
    /// `OnError(error, quota_error_info)`.
    fn on_error(&self, error: E, quota_error_info: Option<Q>);
}

/// `SendClientRemoteError`: reports `error` to the client, if it is bound.
pub fn send_client_remote_error<C, E, Q>(
    client_remote: Option<&C>,
    error: E,
    quota_error_info: Option<Q>,
) where
    C: OnErrorReceiver<E, Q>,
{
    if let Some(client) = client_remote {
        client.on_error(error, quota_error_info);
    }
}

/// `SendStreamingStatus`: reports `status` to the responder, if there is one.
/// This covers both C++ overloads: the `mojo::Remote` and the raw pointer.
pub fn send_streaming_status<R, Q>(
    responder: Option<&R>,
    status: ModelStreamingResponseStatus,
    quota_error_info: Option<Q>,
) where
    R: OnErrorReceiver<ModelStreamingResponseStatus, Q>,
{
    if let Some(responder) = responder {
        responder.on_error(status, quota_error_info);
    }
}

/// `ConvertOnDeviceError`: the streaming status for an on-device error.
pub fn convert_on_device_error(error: OnDeviceError) -> ModelStreamingResponseStatus {
    match error {
        OnDeviceError::InvalidRequest => ModelStreamingResponseStatus::ErrorInvalidRequest,
        OnDeviceError::GenericFailure => ModelStreamingResponseStatus::ErrorGenericFailure,
        OnDeviceError::UnsupportedLanguage => {
            ModelStreamingResponseStatus::ErrorUnsupportedLanguage
        }
        OnDeviceError::Filtered => ModelStreamingResponseStatus::ErrorFiltered,
        OnDeviceError::Disabled => ModelStreamingResponseStatus::ErrorDisabled,
        OnDeviceError::Cancelled => ModelStreamingResponseStatus::ErrorCancelled,
        OnDeviceError::ResponseLowQuality => ModelStreamingResponseStatus::ErrorResponseLowQuality,
        OnDeviceError::ResponseParsingFailed => {
            ModelStreamingResponseStatus::ErrorResponseParsingFailed
        }
        OnDeviceError::FailedToRunSafety => ModelStreamingResponseStatus::ErrorFailedToRunSafety,
    }
}

/// `GetEnabledLanguagesForFeature`: the languages that are enabled by the
/// parameter of a feature, together with `default_supported`.
///
/// The parameter is a comma-separated list. Whitespace around each language is
/// removed, and empty entries are skipped. The value `*` enables every
/// language, which gives `None`.
///
/// The C++ logs the languages of the parameter that are not in
/// `default_supported`, and the empty result. Those logs are not ported.
pub fn get_enabled_languages_for_feature(
    default_supported: &BTreeSet<String>,
    feature_param: &FeatureParam<&'static str>,
    features: &FeatureList,
) -> Option<BTreeSet<String>> {
    let value = feature_param.get_string(features);
    if value == "*" {
        return None;
    }
    let mut all_enabled_languages = default_supported.clone();
    for language in value.split(',') {
        let language = trim_ascii_whitespace(language);
        if !language.is_empty() {
            all_enabled_languages.insert(language.to_owned());
        }
    }
    Some(all_enabled_languages)
}

#[cfg(test)]
mod tests {
    use chromium_base::feature::Feature;

    use super::*;

    static TEST_FEATURE: Feature = Feature {
        name: "OnDeviceAiLanguages",
        enabled_by_default: false,
    };

    static LANGUAGES: FeatureParam<&'static str> = FeatureParam {
        feature: &TEST_FEATURE,
        name: "languages",
        default: "",
    };

    #[derive(Debug, PartialEq, Eq)]
    struct RecordedError {
        error: &'static str,
        quota: Option<u32>,
    }

    #[derive(Default)]
    struct FakeClient {
        errors: std::cell::RefCell<Vec<RecordedError>>,
    }

    impl OnErrorReceiver<&'static str, u32> for FakeClient {
        fn on_error(&self, error: &'static str, quota_error_info: Option<u32>) {
            self.errors.borrow_mut().push(RecordedError {
                error,
                quota: quota_error_info,
            });
        }
    }

    impl OnErrorReceiver<ModelStreamingResponseStatus, u32> for FakeClient {
        fn on_error(&self, error: ModelStreamingResponseStatus, quota: Option<u32>) {
            let name = match error {
                ModelStreamingResponseStatus::ErrorFiltered => "filtered",
                _ => "other",
            };
            self.errors
                .borrow_mut()
                .push(RecordedError { error: name, quota });
        }
    }

    fn languages(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn convert_maps_every_error() {
        assert_eq!(
            convert_on_device_error(OnDeviceError::InvalidRequest),
            ModelStreamingResponseStatus::ErrorInvalidRequest
        );
        assert_eq!(
            convert_on_device_error(OnDeviceError::GenericFailure),
            ModelStreamingResponseStatus::ErrorGenericFailure
        );
        assert_eq!(
            convert_on_device_error(OnDeviceError::UnsupportedLanguage),
            ModelStreamingResponseStatus::ErrorUnsupportedLanguage
        );
        assert_eq!(
            convert_on_device_error(OnDeviceError::Filtered),
            ModelStreamingResponseStatus::ErrorFiltered
        );
        assert_eq!(
            convert_on_device_error(OnDeviceError::Disabled),
            ModelStreamingResponseStatus::ErrorDisabled
        );
        assert_eq!(
            convert_on_device_error(OnDeviceError::Cancelled),
            ModelStreamingResponseStatus::ErrorCancelled
        );
        assert_eq!(
            convert_on_device_error(OnDeviceError::ResponseLowQuality),
            ModelStreamingResponseStatus::ErrorResponseLowQuality
        );
        assert_eq!(
            convert_on_device_error(OnDeviceError::ResponseParsingFailed),
            ModelStreamingResponseStatus::ErrorResponseParsingFailed
        );
        assert_eq!(
            convert_on_device_error(OnDeviceError::FailedToRunSafety),
            ModelStreamingResponseStatus::ErrorFailedToRunSafety
        );
    }

    #[test]
    fn send_client_remote_error_only_reaches_a_bound_client() {
        let client = FakeClient::default();
        send_client_remote_error(Some(&client), "quota", Some(7_u32));
        send_client_remote_error::<FakeClient, &'static str, u32>(None, "dropped", None);
        assert_eq!(
            *client.errors.borrow(),
            vec![RecordedError {
                error: "quota",
                quota: Some(7),
            }]
        );
    }

    #[test]
    fn send_streaming_status_reports_to_the_responder() {
        let responder = FakeClient::default();
        send_streaming_status::<_, u32>(
            Some(&responder),
            ModelStreamingResponseStatus::ErrorFiltered,
            None,
        );
        send_streaming_status::<FakeClient, u32>(
            None,
            ModelStreamingResponseStatus::ErrorFiltered,
            None,
        );
        assert_eq!(
            *responder.errors.borrow(),
            vec![RecordedError {
                error: "filtered",
                quota: None,
            }]
        );
    }

    #[test]
    fn enabled_languages_add_to_the_defaults() {
        let defaults = languages(&["en", "fr"]);
        let mut features = FeatureList::default();
        features.set_enabled(&TEST_FEATURE, true);
        features.set_param(&TEST_FEATURE, "languages", " de ,, ja,en ");
        assert_eq!(
            get_enabled_languages_for_feature(&defaults, &LANGUAGES, &features),
            Some(languages(&["de", "en", "fr", "ja"]))
        );
    }

    #[test]
    fn star_enables_every_language() {
        let defaults = languages(&["en"]);
        let mut features = FeatureList::default();
        features.set_enabled(&TEST_FEATURE, true);
        features.set_param(&TEST_FEATURE, "languages", "*");
        assert_eq!(
            get_enabled_languages_for_feature(&defaults, &LANGUAGES, &features),
            None
        );
    }

    #[test]
    fn unset_parameter_gives_the_defaults() {
        let defaults = languages(&["en"]);
        let features = FeatureList::default();
        assert_eq!(
            get_enabled_languages_for_feature(&defaults, &LANGUAGES, &features),
            Some(languages(&["en"]))
        );
    }
}
