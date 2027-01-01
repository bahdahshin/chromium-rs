// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/loader/loading_behavior_flag.h`.
//!
//! The C++ `enum LoadingBehaviorFlag : uint32_t` is a bit set. The values are
//! kept as `u32` constants, and `|` and `|=` are the operators of the C++
//! header.

use std::ops::{BitOr, BitOrAssign};

/// A set of loading behaviour flags, the C++ `LoadingBehaviorFlag` values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct LoadingBehaviorFlag(pub u32);

impl LoadingBehaviorFlag {
    pub const NONE: Self = Self(0);
    /// DEPRECATED, feature has been turned down.
    pub const DOCUMENT_WRITE_EVALUATOR: Self = Self(1 << 0);
    /// The page is controlled by a Service Worker.
    pub const SERVICE_WORKER_CONTROLLED: Self = Self(1 << 1);
    /// The page has a synchronous, cross-origin document.written script.
    pub const DOCUMENT_WRITE_BLOCK: Self = Self(1 << 2);
    /// DEPRECATED, metrics using this have been removed.
    pub const DOCUMENT_WRITE_BLOCK_RELOAD: Self = Self(1 << 3);
    /// The page loaded external CSS that generated a PreloadRequest.
    pub const CSS_PRELOAD_FOUND: Self = Self(1 << 4);
    /// DEPRECATED, metrics using this have been removed.
    pub const DOCUMENT_WRITE_BLOCK_DIFFERENT_SCHEME: Self = Self(1 << 5);
    /// A subresource on the page matched the subresource filtering rules.
    pub const SUBRESOURCE_FILTER_MATCH: Self = Self(1 << 6);
    /// The page is an AMP document, with <html amp> tag.
    pub const AMP_DOCUMENT_LOADED: Self = Self(1 << 7);
    /// An async script was ready to execute before the script element's node
    /// document has finished parsing.
    pub const ASYNC_SCRIPT_READY_BEFORE_DOCUMENT_FINISHED_PARSING: Self = Self(1 << 8);
    /// Competing low priority requests were delayed. See https://crbug.com/1112515.
    pub const COMPETING_LOW_PRIORITY_REQUESTS_DELAYED: Self = Self(1 << 9);
    /// The page is controlled by a Service Worker, but the fetch handler is
    /// considered skippable.
    pub const SERVICE_WORKER_FETCH_HANDLER_SKIPPABLE: Self = Self(1 << 10);
    /// The main resource fetch for the page controlled by a service worker at
    /// the navigation time fell back to the network.
    pub const SERVICE_WORKER_MAIN_RESOURCE_FETCH_FALLBACK: Self = Self(1 << 11);
    /// The RaceNetworkRequest is dispatched for the main and subresources.
    pub const SERVICE_WORKER_RACE_NETWORK_REQUEST: Self = Self(1 << 12);
    /// The SyntheticResponse is used for the main resource.
    pub const SERVICE_WORKER_SYNTHETIC_RESPONSE: Self = Self(1 << 13);

    /// Whether every flag of `other` is also set here.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl BitOr for LoadingBehaviorFlag {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for LoadingBehaviorFlag {
    fn bitor_assign(&mut self, rhs: Self) {
        *self = *self | rhs;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_single_bits_in_order() {
        assert_eq!(LoadingBehaviorFlag::NONE.0, 0);
        assert_eq!(LoadingBehaviorFlag::DOCUMENT_WRITE_EVALUATOR.0, 1);
        assert_eq!(LoadingBehaviorFlag::SERVICE_WORKER_CONTROLLED.0, 2);
        assert_eq!(
            LoadingBehaviorFlag::SERVICE_WORKER_SYNTHETIC_RESPONSE.0,
            1 << 13
        );
    }

    #[test]
    fn or_combines_flags() {
        let mut flags = LoadingBehaviorFlag::NONE;
        flags |= LoadingBehaviorFlag::CSS_PRELOAD_FOUND;
        let both = flags | LoadingBehaviorFlag::AMP_DOCUMENT_LOADED;
        flags = both;
        assert!(flags.contains(LoadingBehaviorFlag::CSS_PRELOAD_FOUND));
        assert!(flags.contains(LoadingBehaviorFlag::AMP_DOCUMENT_LOADED));
        assert!(!flags.contains(LoadingBehaviorFlag::SUBRESOURCE_FILTER_MATCH));
        assert_eq!(flags.0, (1 << 4) | (1 << 7));
    }
}
