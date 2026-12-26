// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/feed/feed_feature_list.h` and `.cc`: the feed feature
//! flags and their field trial parameters, and
//! `GetConsentLevelNeededForPersonalizedFeed()`.
//!
//! The name of each feature is its C++ identifier without the leading `k`, and
//! the state is read from a [`FeatureList`] passed by the caller.

use chromium_base::feature::{Feature, FeatureParam};
use chromium_base::time::TimeDelta;
use components_signin_s1::consent_level::ConsentLevel;

pub const INTEREST_FEED_V2: Feature = Feature {
    name: "InterestFeedV2",
    enabled_by_default: true,
};

pub const DISCO_FEED_ENDPOINT: Feature = Feature {
    name: "DiscoFeedEndpoint",
    enabled_by_default: true,
};

pub const XSURFACE_METRICS_REPORTING: Feature = Feature {
    name: "XsurfaceMetricsReporting",
    enabled_by_default: false,
};

pub const FEED_LOADING_PLACEHOLDER: Feature = Feature {
    name: "FeedLoadingPlaceholder",
    enabled_by_default: false,
};

pub const FEED_IMAGE_MEMORY_CACHE_SIZE_PERCENTAGE: Feature = Feature {
    name: "FeedImageMemoryCacheSizePercentage",
    enabled_by_default: false,
};

pub const FEED_NO_VIEW_CACHE: Feature = Feature {
    name: "FeedNoViewCache",
    enabled_by_default: true,
};

pub const FEED_PERFORMANCE_STUDY: Feature = Feature {
    name: "FeedPerformanceStudy",
    enabled_by_default: false,
};

pub const SYNTHETIC_CAPABILITIES: Feature = Feature {
    name: "FeedSyntheticCapabilities",
    enabled_by_default: false,
};

pub const FEED_SIGNED_OUT_VIEW_DEMOTION: Feature = Feature {
    name: "FeedSignedOutViewDemotion",
    enabled_by_default: false,
};

pub const REFRESH_FEED_ON_RESTART: Feature = Feature {
    name: "RefreshFeedOnRestart",
    enabled_by_default: false,
};

pub const FEED_CONTAINMENT: Feature = Feature {
    name: "FeedContainment",
    enabled_by_default: true,
};

pub const FEED_CONTAINMENT_CLIP_FIRST_CARD: Feature = Feature {
    name: "FeedContainmentClipFirstCard",
    enabled_by_default: false,
};

pub const FEED_RECYCLER_BINDER_UNMOUNT_ON_DETACH: Feature = Feature {
    name: "FeedRecyclerBinderUnmountOnDetach",
    enabled_by_default: false,
};

pub const FEED_STREAMING: Feature = Feature {
    name: "FeedStreaming",
    enabled_by_default: false,
};

pub const FEED_AUDIO_OVERVIEWS: Feature = Feature {
    name: "FeedAudioOverviews",
    enabled_by_default: false,
};

pub const ANDROID_OPEN_INCOGNITO_AS_WINDOW: Feature = Feature {
    name: "AndroidOpenIncognitoAsWindow",
    enabled_by_default: true,
};

pub const WIDE_SCREEN_FEED_FOR_FOLDABLES: Feature = Feature {
    name: "WideScreenFeedForFoldables",
    enabled_by_default: false,
};

pub const ANDROID_FEEDS_VISIBILITY_SYNC_BY_FORM_FACTOR: Feature = Feature {
    name: "AndroidFeedsVisibilitySyncByFormFactor",
    enabled_by_default: true,
};

pub const FEED_NULL_ITEM_ANIMATOR_ON_SCROLL_RESTORE: Feature = Feature {
    name: "FeedNullItemAnimatorOnScrollRestore",
    enabled_by_default: false,
};

pub const FEED_CLOSE_REFRESH_DELAY: FeatureParam<TimeDelta> = FeatureParam {
    feature: &INTEREST_FEED_V2,
    name: "feed_close_refresh_delay",
    default: TimeDelta::from_minutes(15),
};

/// `GetConsentLevelNeededForPersonalizedFeed()`. Always the sign-in level.
pub fn get_consent_level_needed_for_personalized_feed() -> ConsentLevel {
    ConsentLevel::Signin
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::feature::FeatureList;

    #[test]
    fn defaults_follow_the_cc() {
        let features = FeatureList::default();
        assert!(features.is_enabled(&INTEREST_FEED_V2));
        assert!(!features.is_enabled(&FEED_LOADING_PLACEHOLDER));
        assert!(features.is_enabled(&FEED_CONTAINMENT));
        assert!(!features.is_enabled(&FEED_CONTAINMENT_CLIP_FIRST_CARD));
        assert_eq!(
            TimeDelta::from_minutes(15),
            FEED_CLOSE_REFRESH_DELAY.get(&features)
        );
    }

    #[test]
    fn feature_names() {
        assert_eq!("InterestFeedV2", INTEREST_FEED_V2.name);
        assert_eq!("FeedSyntheticCapabilities", SYNTHETIC_CAPABILITIES.name);
        assert_eq!("feed_close_refresh_delay", FEED_CLOSE_REFRESH_DELAY.name);
    }

    #[test]
    fn close_refresh_delay_falls_back_on_an_invalid_parameter() {
        let mut features = FeatureList::default();
        features.set_param(&INTEREST_FEED_V2, "feed_close_refresh_delay", "not a time");
        assert_eq!(
            TimeDelta::from_minutes(15),
            FEED_CLOSE_REFRESH_DELAY.get(&features)
        );
    }

    #[test]
    fn personalized_feed_needs_the_signin_level() {
        assert_eq!(
            ConsentLevel::Signin,
            get_consent_level_needed_for_personalized_feed()
        );
    }
}
