// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/process_allocation_context.h` and
//! `process_allocation_context.cc`.
//!
//! The context of a call that allocates a render process: where the call came
//! from, and for a navigation, which stage of the navigation it was at.

use chromium_base::feature::{Feature, FeatureList};

/// `kTreatRFHInitRootAsForNavigation`: when enabled, a process allocation from
/// the initialization of a root frame counts as a navigation. Disabled by
/// default.
pub const TREAT_RFH_INIT_ROOT_AS_FOR_NAVIGATION: Feature = Feature {
    name: "TreatRFHInitRootAsForNavigation",
    enabled_by_default: false,
};

/// `base::StrongAlias<RequiresNewProcessForCoopTag, bool>`: whether the
/// allocation is caused by a COOP header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RequiresNewProcessForCoop(pub bool);

/// `base::StrongAlias<IsOutermostMainFrameTag, bool>`: whether the navigation
/// is for an outermost main frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IsOutermostMainFrame(pub bool);

/// `ProcessAllocationSource`: the caller that allocates a process. The value 6
/// is deprecated, and is not used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ProcessAllocationSource {
    /// `kRFHInitRoot`.
    RfhInitRoot = 0,
    /// `kNavigationRequest`.
    NavigationRequest = 1,
    /// `kOverrideNavigationParams`.
    OverrideNavigationParams = 2,
    /// `kCanRequestURL`.
    CanRequestUrl = 3,
    /// `kAuctionProcessManager`.
    AuctionProcessManager = 4,
    /// `kServiceWorkerProcessManager`.
    ServiceWorkerProcessManager = 5,
    /// `kSharedWorker`.
    SharedWorker = 7,
    /// `kNoProcessCreationExpected`: a call site that is not expected to create
    /// a new process.
    NoProcessCreationExpected = 8,
    /// `kTest`.
    Test = 9,
    /// `kEmbedder`.
    Embedder = 10,
}

impl ProcessAllocationSource {
    /// `kMaxValue`, which is `kEmbedder`.
    pub const MAX_VALUE: Self = Self::Embedder;
}

/// `ProcessAllocationNavigationStage`: the stage of a navigation that allocates
/// a process.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ProcessAllocationNavigationStage {
    /// `kNoURLLoader`.
    NoUrlLoader = 0,
    /// `kBeforeNetworkRequest`.
    BeforeNetworkRequest = 1,
    /// `kAfterNetworkRequest`.
    AfterNetworkRequest = 2,
    /// `kHandlingEarlyHints`.
    HandlingEarlyHints = 3,
    /// `kAfterResponse`.
    AfterResponse = 4,
    /// `kAfterFailure`.
    AfterFailure = 5,
}

impl ProcessAllocationNavigationStage {
    /// `kMaxValue`, which is `kAfterFailure`.
    pub const MAX_VALUE: Self = Self::AfterFailure;
}

/// `NavigationProcessAllocationContext`. All fields are set by the constructor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavigationProcessAllocationContext {
    /// The stage of the navigation.
    pub stage: ProcessAllocationNavigationStage,
    /// The navigation ID that triggered the process allocation.
    pub navigation_id: i64,
    /// Whether the process allocation is caused by a COOP header.
    pub requires_new_process_for_coop: bool,
    /// Whether the navigation is for an outermost main frame.
    pub is_outermost_main_frame: bool,
}

impl NavigationProcessAllocationContext {
    /// The constructor, which takes every field.
    pub fn new(
        stage: ProcessAllocationNavigationStage,
        navigation_id: i64,
        requires_new_process_for_coop: RequiresNewProcessForCoop,
        is_outermost_main_frame: IsOutermostMainFrame,
    ) -> Self {
        Self {
            stage,
            navigation_id,
            requires_new_process_for_coop: requires_new_process_for_coop.0,
            is_outermost_main_frame: is_outermost_main_frame.0,
        }
    }
}

/// `ProcessAllocationContext`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProcessAllocationContext {
    /// The caller that allocates the process.
    pub source: ProcessAllocationSource,
    /// Only set when `source` is [`ProcessAllocationSource::NavigationRequest`].
    pub navigation_context: Option<NavigationProcessAllocationContext>,
}

impl ProcessAllocationContext {
    /// `CreateForNavigationRequest`: a context for a navigation request. The
    /// COOP flag is false.
    pub fn create_for_navigation_request(
        stage: ProcessAllocationNavigationStage,
        navigation_id: i64,
        is_outermost_main_frame: bool,
    ) -> Self {
        Self {
            source: ProcessAllocationSource::NavigationRequest,
            navigation_context: Some(NavigationProcessAllocationContext::new(
                stage,
                navigation_id,
                RequiresNewProcessForCoop(false),
                IsOutermostMainFrame(is_outermost_main_frame),
            )),
        }
    }

    /// `IsForNavigation()`. The `RfhInitRoot` source counts as a navigation only
    /// when [`TREAT_RFH_INIT_ROOT_AS_FOR_NAVIGATION`] is enabled in `features`.
    /// The C++ reads the global feature list, which is passed here instead.
    pub fn is_for_navigation(&self, features: &FeatureList) -> bool {
        match self.source {
            ProcessAllocationSource::RfhInitRoot => {
                features.is_enabled(&TREAT_RFH_INIT_ROOT_AS_FOR_NAVIGATION)
            }
            ProcessAllocationSource::NavigationRequest => true,
            ProcessAllocationSource::OverrideNavigationParams
            | ProcessAllocationSource::CanRequestUrl
            | ProcessAllocationSource::AuctionProcessManager
            | ProcessAllocationSource::ServiceWorkerProcessManager
            | ProcessAllocationSource::SharedWorker
            | ProcessAllocationSource::NoProcessCreationExpected
            | ProcessAllocationSource::Test
            | ProcessAllocationSource::Embedder => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_values_are_frozen() {
        assert_eq!(ProcessAllocationSource::RfhInitRoot as u8, 0);
        assert_eq!(ProcessAllocationSource::SharedWorker as u8, 7);
        assert_eq!(ProcessAllocationSource::Embedder as u8, 10);
        assert_eq!(
            ProcessAllocationSource::MAX_VALUE,
            ProcessAllocationSource::Embedder
        );
        assert_eq!(ProcessAllocationNavigationStage::NoUrlLoader as u8, 0);
        assert_eq!(ProcessAllocationNavigationStage::AfterFailure as u8, 5);
        assert_eq!(
            ProcessAllocationNavigationStage::MAX_VALUE,
            ProcessAllocationNavigationStage::AfterFailure
        );
    }

    #[test]
    fn create_for_navigation_request_sets_fields() {
        let context = ProcessAllocationContext::create_for_navigation_request(
            ProcessAllocationNavigationStage::AfterResponse,
            42,
            true,
        );
        assert_eq!(context.source, ProcessAllocationSource::NavigationRequest);
        assert_eq!(
            context.navigation_context,
            Some(NavigationProcessAllocationContext {
                stage: ProcessAllocationNavigationStage::AfterResponse,
                navigation_id: 42,
                requires_new_process_for_coop: false,
                is_outermost_main_frame: true,
            })
        );
    }

    #[test]
    fn is_for_navigation_by_source() {
        let features = FeatureList::default();
        let context = |source| ProcessAllocationContext {
            source,
            navigation_context: None,
        };
        assert!(context(ProcessAllocationSource::NavigationRequest).is_for_navigation(&features));
        assert!(!context(ProcessAllocationSource::CanRequestUrl).is_for_navigation(&features));
        assert!(!context(ProcessAllocationSource::Test).is_for_navigation(&features));
        assert!(!context(ProcessAllocationSource::RfhInitRoot).is_for_navigation(&features));
    }

    #[test]
    fn rfh_init_root_follows_the_feature() {
        let mut features = FeatureList::default();
        let context = ProcessAllocationContext {
            source: ProcessAllocationSource::RfhInitRoot,
            navigation_context: None,
        };
        assert!(!context.is_for_navigation(&features));
        features.set_enabled(&TREAT_RFH_INIT_ROOT_AS_FOR_NAVIGATION, true);
        assert!(context.is_for_navigation(&features));
    }
}
