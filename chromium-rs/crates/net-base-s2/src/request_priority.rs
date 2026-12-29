// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/request_priority.h` and `net/base/request_priority.cc`.

/// `net::RequestPriority`: the priority of a request, used for connections
/// and for resource loading. The values are persisted, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum RequestPriority {
    /// Signals that resources should be kept for following, higher priority
    /// requests.
    Throttled = 0,
    /// The default "as resources are available" level.
    Idle = 1,
    Lowest = 2,
    Low = 3,
    Medium = 4,
    Highest = 5,
}

/// `net::MINIMUM_PRIORITY`.
pub const MINIMUM_PRIORITY: RequestPriority = RequestPriority::Throttled;
/// `net::DEFAULT_PRIORITY`.
pub const DEFAULT_PRIORITY: RequestPriority = RequestPriority::Lowest;
/// `net::MAXIMUM_PRIORITY`.
pub const MAXIMUM_PRIORITY: RequestPriority = RequestPriority::Highest;
/// `net::NUM_PRIORITIES`: the number of priorities, for arrays indexed by them.
pub const NUM_PRIORITIES: usize = 6;

/// `net::kDefaultPriorityIncremental`: the default incremental flag of HTTP
/// extensible priorities (RFC 9218).
pub const DEFAULT_PRIORITY_INCREMENTAL: bool = true;

/// `net::RequestPriorityToString`.
pub fn request_priority_to_string(priority: RequestPriority) -> &'static str {
    match priority {
        RequestPriority::Throttled => "THROTTLED",
        RequestPriority::Idle => "IDLE",
        RequestPriority::Lowest => "LOWEST",
        RequestPriority::Low => "LOW",
        RequestPriority::Medium => "MEDIUM",
        RequestPriority::Highest => "HIGHEST",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_bounds() {
        assert_eq!("THROTTLED", request_priority_to_string(MINIMUM_PRIORITY));
        assert_eq!("LOWEST", request_priority_to_string(DEFAULT_PRIORITY));
        assert_eq!("HIGHEST", request_priority_to_string(MAXIMUM_PRIORITY));
        assert_eq!(NUM_PRIORITIES, MAXIMUM_PRIORITY as usize + 1);
        assert!(MINIMUM_PRIORITY < MAXIMUM_PRIORITY);
    }
}
