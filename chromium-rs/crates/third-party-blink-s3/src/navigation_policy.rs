// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The types and methods of `third_party/blink/public/common/navigation/navigation_policy.h`
//! and `third_party/blink/common/navigation/navigation_policy.cc` that the mojom
//! traits of [`crate::navigation_policy_mojom_traits`] use.
//!
//! The `InputStartPresence` enum of the header is ported too. The
//! `ResourceInterceptPolicy` enum comes from
//! `third_party/blink/public/common/navigation/resource_intercept_policy.h`, which
//! no other crate has.
//!
//! The functions of `navigation_policy.cc` that use the command line, the
//! histograms and the network features are not ported: the methods below only
//! do the bitset work.

/// `blink::ResourceInterceptPolicy` from `resource_intercept_policy.h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum ResourceInterceptPolicy {
    /// `kAllowAll`: allow all type of interceptions.
    #[default]
    AllowAll = 0,
    /// `kAllowNone`: disallow any type of interceptions.
    AllowNone = 1,
    /// `kAllowPluginOnly`: only allow intercepting as stream.
    AllowPluginOnly = 2,
}

/// `blink::NavigationDownloadType`. The values are the bit positions of
/// [`NavigationDownloadTypes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NavigationDownloadType {
    /// The navigation is a view-source navigation.
    ViewSource = 0,
    /// The navigation was initiated on a cross-origin opener.
    OpenerCrossOrigin = 1,
    /// The navigation was initiated from or occurred in an ad frame without
    /// user activation.
    AdFrameNoGesture = 2,
    /// The navigation was initiated from or occurred in an ad frame.
    AdFrame = 3,
    /// The navigation was initiated from or occurred in an iframe with the
    /// downloads sandbox flag set.
    Sandbox = 4,
    /// The navigation was initiated without user activation.
    NoGesture = 5,
    /// The navigation was initiated from an ad script.
    AdScript = 6,
}

impl NavigationDownloadType {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::AdScript;
}

/// `blink::InputStartPresence`: whether the old or the new input start time is
/// present. `kMaxValue` is `kBoth`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum InputStartPresence {
    /// `kNone = 0`.
    None = 0,
    /// `kOnlyOld = 1`.
    OnlyOld = 1,
    /// `kOnlyNew = 2`.
    OnlyNew = 2,
    /// `kBoth = 3`.
    Both = 3,
}

impl InputStartPresence {
    /// `kMaxValue`, which is `kBoth`.
    pub const MAX_VALUE: Self = Self::Both;
}

/// `NavigationDownloadPolicy::NavigationDownloadTypes`: a bitset of
/// `kMaxValue + 1` bits, here a `u8` with the bits of the types.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NavigationDownloadTypes(u8);

impl NavigationDownloadTypes {
    /// `set(static_cast<size_t>(type))`.
    pub fn set(&mut self, download_type: NavigationDownloadType) {
        self.0 |= 1 << (download_type as u8);
    }

    /// `test(static_cast<size_t>(type))`.
    pub fn test(self, download_type: NavigationDownloadType) -> bool {
        self.0 & (1 << (download_type as u8)) != 0
    }

    /// `any()`: whether any bit is set.
    pub fn any(self) -> bool {
        self.0 != 0
    }

    /// `none()`: whether no bit is set.
    pub fn none(self) -> bool {
        self.0 == 0
    }
}

/// `blink::NavigationDownloadPolicy`. The methods of `navigation_policy.cc` are
/// ported as methods of this struct.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NavigationDownloadPolicy {
    /// The types observed that may be of interest to the download metrics.
    pub observed_types: NavigationDownloadTypes,
    /// The types observed where a download is dropped.
    pub disallowed_types: NavigationDownloadTypes,
}

impl NavigationDownloadPolicy {
    /// `SetAllowed`: stores `type` to `observed_types`.
    pub fn set_allowed(&mut self, download_type: NavigationDownloadType) {
        self.observed_types.set(download_type);
    }

    /// `SetDisallowed`: stores `type` to both `observed_types` and
    /// `disallowed_types`.
    pub fn set_disallowed(&mut self, download_type: NavigationDownloadType) {
        self.observed_types.set(download_type);
        self.disallowed_types.set(download_type);
    }

    /// `IsType`: whether `observed_types` contains `type`.
    pub fn is_type(&self, download_type: NavigationDownloadType) -> bool {
        self.observed_types.test(download_type)
    }

    /// `GetResourceInterceptPolicy`: the policy derived from `disallowed_types`.
    pub fn get_resource_intercept_policy(&self) -> ResourceInterceptPolicy {
        if self.disallowed_types.test(NavigationDownloadType::Sandbox)
            || self
                .disallowed_types
                .test(NavigationDownloadType::OpenerCrossOrigin)
            || self.disallowed_types.test(NavigationDownloadType::AdFrame)
            || self
                .disallowed_types
                .test(NavigationDownloadType::AdFrameNoGesture)
        {
            return ResourceInterceptPolicy::AllowPluginOnly;
        }
        if self.disallowed_types.any() {
            ResourceInterceptPolicy::AllowNone
        } else {
            ResourceInterceptPolicy::AllowAll
        }
    }

    /// `IsDownloadAllowed`: whether a download is allowed by `disallowed_types`.
    pub fn is_download_allowed(&self) -> bool {
        self.disallowed_types.none()
    }

    /// `ApplyDownloadFramePolicy`: sets the impacted types in `observed_types`
    /// and `disallowed_types`. `openee_can_access_opener_origin` only matters
    /// if `is_opener_navigation` is true.
    pub fn apply_download_frame_policy(
        &mut self,
        is_opener_navigation: bool,
        has_gesture: bool,
        openee_can_access_opener_origin: bool,
        has_download_sandbox_flag: bool,
        from_ad_frame: bool,
        is_ad_script_in_stack: bool,
    ) {
        if !has_gesture {
            self.set_allowed(NavigationDownloadType::NoGesture);
        }

        // Disallow downloads on an opener if the requestor is cross origin.
        // See crbug.com/632514.
        if is_opener_navigation && !openee_can_access_opener_origin {
            self.set_disallowed(NavigationDownloadType::OpenerCrossOrigin);
        }

        if has_download_sandbox_flag {
            self.set_disallowed(NavigationDownloadType::Sandbox);
        }

        if from_ad_frame {
            self.set_allowed(NavigationDownloadType::AdFrame);
            if !has_gesture {
                self.set_disallowed(NavigationDownloadType::AdFrameNoGesture);
            }
        }

        if is_ad_script_in_stack {
            self.set_allowed(NavigationDownloadType::AdScript);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_intercept_policy_values() {
        assert_eq!(ResourceInterceptPolicy::AllowAll as u8, 0);
        assert_eq!(ResourceInterceptPolicy::AllowNone as u8, 1);
        assert_eq!(ResourceInterceptPolicy::AllowPluginOnly as u8, 2);
        assert_eq!(
            ResourceInterceptPolicy::default(),
            ResourceInterceptPolicy::AllowAll
        );
    }

    #[test]
    fn input_start_presence_values() {
        assert_eq!(InputStartPresence::None as u8, 0);
        assert_eq!(InputStartPresence::OnlyOld as u8, 1);
        assert_eq!(InputStartPresence::OnlyNew as u8, 2);
        assert_eq!(InputStartPresence::Both as u8, 3);
        assert_eq!(InputStartPresence::MAX_VALUE, InputStartPresence::Both);
    }

    #[test]
    fn set_allowed_and_disallowed() {
        let mut policy = NavigationDownloadPolicy::default();
        assert!(policy.is_download_allowed());
        assert!(!policy.is_type(NavigationDownloadType::NoGesture));

        policy.set_allowed(NavigationDownloadType::NoGesture);
        assert!(policy.is_type(NavigationDownloadType::NoGesture));
        assert!(policy.is_download_allowed());
        assert_eq!(
            policy.get_resource_intercept_policy(),
            ResourceInterceptPolicy::AllowAll
        );

        policy.set_disallowed(NavigationDownloadType::ViewSource);
        assert!(policy.is_type(NavigationDownloadType::ViewSource));
        assert!(!policy.is_download_allowed());
        assert_eq!(
            policy.get_resource_intercept_policy(),
            ResourceInterceptPolicy::AllowNone
        );
    }

    #[test]
    fn intercept_policy_plugin_only_for_sandbox_and_ad_frames() {
        for download_type in [
            NavigationDownloadType::Sandbox,
            NavigationDownloadType::OpenerCrossOrigin,
            NavigationDownloadType::AdFrame,
            NavigationDownloadType::AdFrameNoGesture,
        ] {
            let mut policy = NavigationDownloadPolicy::default();
            policy.set_disallowed(download_type);
            assert_eq!(
                policy.get_resource_intercept_policy(),
                ResourceInterceptPolicy::AllowPluginOnly
            );
        }
    }

    #[test]
    fn apply_download_frame_policy_without_gesture_in_ad_frame() {
        let mut policy = NavigationDownloadPolicy::default();
        policy.apply_download_frame_policy(false, false, true, false, true, true);
        assert!(policy.is_type(NavigationDownloadType::NoGesture));
        assert!(policy.is_type(NavigationDownloadType::AdFrame));
        assert!(policy.is_type(NavigationDownloadType::AdScript));
        assert!(policy.is_type(NavigationDownloadType::AdFrameNoGesture));
        assert!(!policy.is_download_allowed());
        assert!(!policy
            .disallowed_types
            .test(NavigationDownloadType::AdFrame));
        assert!(!policy
            .disallowed_types
            .test(NavigationDownloadType::NoGesture));
        assert_eq!(
            policy.get_resource_intercept_policy(),
            ResourceInterceptPolicy::AllowPluginOnly
        );
    }

    #[test]
    fn apply_download_frame_policy_opener_and_sandbox() {
        let mut policy = NavigationDownloadPolicy::default();
        policy.apply_download_frame_policy(true, true, false, true, false, false);
        assert!(policy.is_type(NavigationDownloadType::OpenerCrossOrigin));
        assert!(policy.is_type(NavigationDownloadType::Sandbox));
        assert!(!policy.is_type(NavigationDownloadType::NoGesture));
        assert!(!policy.is_type(NavigationDownloadType::AdFrame));
        assert!(!policy.is_download_allowed());
        assert_eq!(
            policy.get_resource_intercept_policy(),
            ResourceInterceptPolicy::AllowPluginOnly
        );
    }

    #[test]
    fn apply_download_frame_policy_opener_same_origin_allowed() {
        let mut policy = NavigationDownloadPolicy::default();
        policy.apply_download_frame_policy(true, true, true, false, false, false);
        assert!(!policy.is_type(NavigationDownloadType::OpenerCrossOrigin));
        assert!(policy.is_download_allowed());
        assert_eq!(
            policy.get_resource_intercept_policy(),
            ResourceInterceptPolicy::AllowAll
        );
    }
}
