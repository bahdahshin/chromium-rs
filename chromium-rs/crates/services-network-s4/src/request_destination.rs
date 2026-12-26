// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/request_destination.{h,cc}`.

use chromium_mojom::services::network::public::mojom::fetch_api::RequestDestination;
use std::collections::BTreeSet;

/// C++ `RequestDestinationSet`, a `base::EnumSet` of destinations.
pub type RequestDestinationSet = BTreeSet<RequestDestination>;

/// C++ `EmptyRequestDestinationOption`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EmptyRequestDestinationOption {
    /// Use "".
    #[default]
    UseTheEmptyString,
    /// Use "empty".
    UseFiveCharEmptyString,
}

/// Destinations that were removed from the mojom enum but still have a
/// value below `kMaxValue`. They have no string.
const DEPRECATED_REQUEST_DESTINATION_VALUES: &[i32] = &[27]; // kSharedStorageWorklet

const FIVE_CHAR_EMPTY_STRING: &str = "empty";

/// The string for each destination (C++ `kRequestDestinationToStringMap`).
fn to_string_map(dest: RequestDestination) -> &'static str {
    match dest {
        RequestDestination::kEmpty => "",
        RequestDestination::kAudio => "audio",
        RequestDestination::kAudioWorklet => "audioworklet",
        RequestDestination::kDocument => "document",
        RequestDestination::kEmbed => "embed",
        RequestDestination::kFont => "font",
        RequestDestination::kFrame => "frame",
        RequestDestination::kIframe => "iframe",
        RequestDestination::kImage => "image",
        RequestDestination::kManifest => "manifest",
        RequestDestination::kObject => "object",
        RequestDestination::kPaintWorklet => "paintworklet",
        RequestDestination::kReport => "report",
        RequestDestination::kScript => "script",
        RequestDestination::kServiceWorker => "serviceworker",
        RequestDestination::kSharedWorker => "sharedworker",
        RequestDestination::kStyle => "style",
        RequestDestination::kText => "text",
        RequestDestination::kTrack => "track",
        RequestDestination::kVideo => "video",
        RequestDestination::kWebBundle => "webbundle",
        RequestDestination::kWorker => "worker",
        RequestDestination::kXslt => "xslt",
        RequestDestination::kFencedframe => "fencedframe",
        RequestDestination::kWebIdentity => "webidentity",
        RequestDestination::kEmailVerification => "email-verification",
        RequestDestination::kCompressionDictionary => "compression-dictionary",
        RequestDestination::kSpeculationRules => "speculationrules",
        RequestDestination::kJson => "json",
    }
}

/// Every destination that has a string, in the order of the C++ map.
const ALL_WITH_STRING: &[RequestDestination] = &[
    RequestDestination::kEmpty,
    RequestDestination::kAudio,
    RequestDestination::kAudioWorklet,
    RequestDestination::kDocument,
    RequestDestination::kEmbed,
    RequestDestination::kFont,
    RequestDestination::kFrame,
    RequestDestination::kIframe,
    RequestDestination::kImage,
    RequestDestination::kManifest,
    RequestDestination::kObject,
    RequestDestination::kPaintWorklet,
    RequestDestination::kReport,
    RequestDestination::kScript,
    RequestDestination::kServiceWorker,
    RequestDestination::kSharedWorker,
    RequestDestination::kStyle,
    RequestDestination::kTrack,
    RequestDestination::kVideo,
    RequestDestination::kWebBundle,
    RequestDestination::kWorker,
    RequestDestination::kXslt,
    RequestDestination::kFencedframe,
    RequestDestination::kWebIdentity,
    RequestDestination::kEmailVerification,
    RequestDestination::kCompressionDictionary,
    RequestDestination::kSpeculationRules,
    RequestDestination::kJson,
    RequestDestination::kText,
];

/// C++ `RequestDestinationToString`.
pub fn RequestDestinationToString(
    dest: RequestDestination,
    option: EmptyRequestDestinationOption,
) -> &'static str {
    if option == EmptyRequestDestinationOption::UseFiveCharEmptyString
        && dest == RequestDestination::kEmpty
    {
        return FIVE_CHAR_EMPTY_STRING;
    }
    to_string_map(dest)
}

/// C++ `RequestDestinationFromString`.
pub fn RequestDestinationFromString(
    dest_str: &str,
    option: EmptyRequestDestinationOption,
) -> Option<RequestDestination> {
    if option == EmptyRequestDestinationOption::UseFiveCharEmptyString {
        if dest_str == FIVE_CHAR_EMPTY_STRING {
            return Some(RequestDestination::kEmpty);
        }
        if dest_str.is_empty() {
            return None;
        }
    }
    ALL_WITH_STRING
        .iter()
        .copied()
        .find(|&dest| to_string_map(dest) == dest_str)
}

/// C++ `RequestDestinationToStringForHistogram`.
pub fn RequestDestinationToStringForHistogram(dest: RequestDestination) -> &'static str {
    RequestDestinationToString(dest, EmptyRequestDestinationOption::UseFiveCharEmptyString)
}

/// C++ `CountDeprecatedRequestDestinationValues`.
pub fn CountDeprecatedRequestDestinationValues(max_value: i32) -> usize {
    DEPRECATED_REQUEST_DESTINATION_VALUES
        .iter()
        .filter(|&&value| value < max_value)
        .count()
}

/// C++ `IsRequestDestinationEmbeddedFrame`.
pub fn IsRequestDestinationEmbeddedFrame(dest: RequestDestination) -> bool {
    matches!(
        dest,
        RequestDestination::kFrame | RequestDestination::kIframe | RequestDestination::kFencedframe
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use EmptyRequestDestinationOption::{UseFiveCharEmptyString, UseTheEmptyString};

    #[test]
    fn to_string_use_the_empty_string() {
        let cases: &[(RequestDestination, &str)] = &[
            (RequestDestination::kEmpty, ""),
            (RequestDestination::kAudio, "audio"),
            (RequestDestination::kAudioWorklet, "audioworklet"),
            (RequestDestination::kDocument, "document"),
            (RequestDestination::kEmbed, "embed"),
            (RequestDestination::kFont, "font"),
            (RequestDestination::kFrame, "frame"),
            (RequestDestination::kIframe, "iframe"),
            (RequestDestination::kImage, "image"),
            (RequestDestination::kJson, "json"),
            (RequestDestination::kManifest, "manifest"),
            (RequestDestination::kObject, "object"),
            (RequestDestination::kPaintWorklet, "paintworklet"),
            (RequestDestination::kReport, "report"),
            (RequestDestination::kScript, "script"),
            (RequestDestination::kServiceWorker, "serviceworker"),
            (RequestDestination::kSharedWorker, "sharedworker"),
            (RequestDestination::kStyle, "style"),
            (RequestDestination::kTrack, "track"),
            (RequestDestination::kVideo, "video"),
            (RequestDestination::kWebBundle, "webbundle"),
            (RequestDestination::kWorker, "worker"),
            (RequestDestination::kXslt, "xslt"),
            (RequestDestination::kFencedframe, "fencedframe"),
            (RequestDestination::kWebIdentity, "webidentity"),
            (RequestDestination::kEmailVerification, "email-verification"),
            (
                RequestDestination::kCompressionDictionary,
                "compression-dictionary",
            ),
            (RequestDestination::kSpeculationRules, "speculationrules"),
        ];
        for &(dest, expected) in cases {
            assert_eq!(
                RequestDestinationToString(dest, UseTheEmptyString),
                expected
            );
        }
    }

    #[test]
    fn to_string_use_five_char_empty_string() {
        // Same table as above, except that kEmpty is "empty".
        let cases: &[(RequestDestination, &str)] = &[
            (RequestDestination::kEmpty, "empty"),
            (RequestDestination::kAudio, "audio"),
            (RequestDestination::kAudioWorklet, "audioworklet"),
            (RequestDestination::kDocument, "document"),
            (RequestDestination::kEmbed, "embed"),
            (RequestDestination::kFont, "font"),
            (RequestDestination::kFrame, "frame"),
            (RequestDestination::kIframe, "iframe"),
            (RequestDestination::kImage, "image"),
            (RequestDestination::kJson, "json"),
            (RequestDestination::kManifest, "manifest"),
            (RequestDestination::kObject, "object"),
            (RequestDestination::kPaintWorklet, "paintworklet"),
            (RequestDestination::kReport, "report"),
            (RequestDestination::kScript, "script"),
            (RequestDestination::kServiceWorker, "serviceworker"),
            (RequestDestination::kSharedWorker, "sharedworker"),
            (RequestDestination::kStyle, "style"),
            (RequestDestination::kTrack, "track"),
            (RequestDestination::kVideo, "video"),
            (RequestDestination::kWebBundle, "webbundle"),
            (RequestDestination::kWorker, "worker"),
            (RequestDestination::kXslt, "xslt"),
            (RequestDestination::kFencedframe, "fencedframe"),
            (RequestDestination::kWebIdentity, "webidentity"),
            (RequestDestination::kEmailVerification, "email-verification"),
            (
                RequestDestination::kCompressionDictionary,
                "compression-dictionary",
            ),
            (RequestDestination::kSpeculationRules, "speculationrules"),
        ];
        for &(dest, expected) in cases {
            assert_eq!(
                RequestDestinationToString(dest, UseFiveCharEmptyString),
                expected
            );
            assert_eq!(RequestDestinationToStringForHistogram(dest), expected);
        }
    }

    #[test]
    fn from_string_use_the_empty_string() {
        let cases: &[(&str, Option<RequestDestination>)] = &[
            ("", Some(RequestDestination::kEmpty)),
            ("empty", None),
            ("audio", Some(RequestDestination::kAudio)),
            ("audioworklet", Some(RequestDestination::kAudioWorklet)),
            ("document", Some(RequestDestination::kDocument)),
            ("embed", Some(RequestDestination::kEmbed)),
            ("font", Some(RequestDestination::kFont)),
            ("frame", Some(RequestDestination::kFrame)),
            ("iframe", Some(RequestDestination::kIframe)),
            ("image", Some(RequestDestination::kImage)),
            ("json", Some(RequestDestination::kJson)),
            ("manifest", Some(RequestDestination::kManifest)),
            ("object", Some(RequestDestination::kObject)),
            ("paintworklet", Some(RequestDestination::kPaintWorklet)),
            ("report", Some(RequestDestination::kReport)),
            ("script", Some(RequestDestination::kScript)),
            ("serviceworker", Some(RequestDestination::kServiceWorker)),
            ("sharedworker", Some(RequestDestination::kSharedWorker)),
            ("style", Some(RequestDestination::kStyle)),
            ("track", Some(RequestDestination::kTrack)),
            ("video", Some(RequestDestination::kVideo)),
            ("webbundle", Some(RequestDestination::kWebBundle)),
            ("worker", Some(RequestDestination::kWorker)),
            ("xslt", Some(RequestDestination::kXslt)),
            ("fencedframe", Some(RequestDestination::kFencedframe)),
            ("webidentity", Some(RequestDestination::kWebIdentity)),
            (
                "email-verification",
                Some(RequestDestination::kEmailVerification),
            ),
            (
                "compression-dictionary",
                Some(RequestDestination::kCompressionDictionary),
            ),
            (
                "speculationrules",
                Some(RequestDestination::kSpeculationRules),
            ),
            ("unknown", None),
        ];
        for &(input, expected) in cases {
            assert_eq!(
                RequestDestinationFromString(input, UseTheEmptyString),
                expected
            );
        }
    }

    #[test]
    fn from_string_use_five_char_empty_string() {
        let cases: &[(&str, Option<RequestDestination>)] = &[
            ("empty", Some(RequestDestination::kEmpty)),
            ("", None),
            ("audio", Some(RequestDestination::kAudio)),
            ("audioworklet", Some(RequestDestination::kAudioWorklet)),
            ("document", Some(RequestDestination::kDocument)),
            ("embed", Some(RequestDestination::kEmbed)),
            ("font", Some(RequestDestination::kFont)),
            ("frame", Some(RequestDestination::kFrame)),
            ("iframe", Some(RequestDestination::kIframe)),
            ("image", Some(RequestDestination::kImage)),
            ("json", Some(RequestDestination::kJson)),
            ("manifest", Some(RequestDestination::kManifest)),
            ("object", Some(RequestDestination::kObject)),
            ("paintworklet", Some(RequestDestination::kPaintWorklet)),
            ("report", Some(RequestDestination::kReport)),
            ("script", Some(RequestDestination::kScript)),
            ("serviceworker", Some(RequestDestination::kServiceWorker)),
            ("sharedworker", Some(RequestDestination::kSharedWorker)),
            ("style", Some(RequestDestination::kStyle)),
            ("track", Some(RequestDestination::kTrack)),
            ("video", Some(RequestDestination::kVideo)),
            ("webbundle", Some(RequestDestination::kWebBundle)),
            ("worker", Some(RequestDestination::kWorker)),
            ("xslt", Some(RequestDestination::kXslt)),
            ("fencedframe", Some(RequestDestination::kFencedframe)),
            ("webidentity", Some(RequestDestination::kWebIdentity)),
            (
                "email-verification",
                Some(RequestDestination::kEmailVerification),
            ),
            (
                "compression-dictionary",
                Some(RequestDestination::kCompressionDictionary),
            ),
            (
                "speculationrules",
                Some(RequestDestination::kSpeculationRules),
            ),
            ("unknown", None),
        ];
        for &(input, expected) in cases {
            assert_eq!(
                RequestDestinationFromString(input, UseFiveCharEmptyString),
                expected
            );
        }
    }

    #[test]
    fn embedded_frame_and_deprecated_count() {
        assert!(IsRequestDestinationEmbeddedFrame(
            RequestDestination::kFrame
        ));
        assert!(IsRequestDestinationEmbeddedFrame(
            RequestDestination::kIframe
        ));
        assert!(IsRequestDestinationEmbeddedFrame(
            RequestDestination::kFencedframe
        ));
        assert!(!IsRequestDestinationEmbeddedFrame(
            RequestDestination::kDocument
        ));
        assert_eq!(CountDeprecatedRequestDestinationValues(29), 1);
        assert_eq!(CountDeprecatedRequestDestinationValues(27), 0);
    }
}
