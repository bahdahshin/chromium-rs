// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/media_router/common/media_route_provider_helper.h` and
//! `.cc`.

/// `mojom::MediaRouteProviderId`, from `media_route_provider_id.mojom`. No crate
/// generates it yet, so it is written out here with the same values.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaRouteProviderId {
    WiredDisplay = 0,
    Cast = 1,
    Dial = 2,
    AndroidCaf = 3,
    Redirection = 4,
    Test = 5,
}

const WIRED_DISPLAY: &str = "WIRED_DISPLAY";
const DIAL: &str = "DIAL";
const CAST: &str = "CAST";
const ANDROID_CAF: &str = "ANDROID_CAF";
const REDIRECTION: &str = "REDIRECTION";
const TEST: &str = "TEST";

/// `ProviderIdToString()`.
pub fn provider_id_to_string(provider_id: MediaRouteProviderId) -> &'static str {
    match provider_id {
        MediaRouteProviderId::WiredDisplay => WIRED_DISPLAY,
        MediaRouteProviderId::Cast => CAST,
        MediaRouteProviderId::Dial => DIAL,
        MediaRouteProviderId::AndroidCaf => ANDROID_CAF,
        MediaRouteProviderId::Redirection => REDIRECTION,
        MediaRouteProviderId::Test => TEST,
    }
}

/// `ProviderIdFromString()`: `None` for a name that is not listed.
pub fn provider_id_from_string(provider_id: &str) -> Option<MediaRouteProviderId> {
    if provider_id == WIRED_DISPLAY {
        Some(MediaRouteProviderId::WiredDisplay)
    } else if provider_id == CAST {
        Some(MediaRouteProviderId::Cast)
    } else if provider_id == DIAL {
        Some(MediaRouteProviderId::Dial)
    } else if provider_id == ANDROID_CAF {
        Some(MediaRouteProviderId::AndroidCaf)
    } else if provider_id == REDIRECTION {
        Some(MediaRouteProviderId::Redirection)
    } else if provider_id == TEST {
        Some(MediaRouteProviderId::Test)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        let all = [
            MediaRouteProviderId::WiredDisplay,
            MediaRouteProviderId::Cast,
            MediaRouteProviderId::Dial,
            MediaRouteProviderId::AndroidCaf,
            MediaRouteProviderId::Redirection,
            MediaRouteProviderId::Test,
        ];
        for id in all {
            assert_eq!(provider_id_from_string(provider_id_to_string(id)), Some(id));
        }
        assert_eq!(provider_id_from_string("cast"), None);
        assert_eq!(provider_id_from_string(""), None);
    }
}
