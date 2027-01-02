// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/secure_channel/public/cpp/shared/connection_priority.{h,cc}`.

use std::fmt;

/// Sets the order in which connection attempts are made when system resources
/// are shared. For connection mediums that do not use limited resources, the
/// priority is ignored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ConnectionPriority {
    /// For attempts without latency requirements, such as background scans.
    Low = 1,
    /// For attempts that should complete in a reasonable time but are not
    /// urgent, such as heartbeat messages.
    Medium = 2,
    /// For attempts that the user is waiting on directly.
    High = 3,
}

/// `operator<<` for `ConnectionPriority`.
impl fmt::Display for ConnectionPriority {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Low => "[low priority]",
            Self::Medium => "[medium priority]",
            Self::High => "[high priority]",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_order() {
        assert_eq!(1, ConnectionPriority::Low as i32);
        assert_eq!(2, ConnectionPriority::Medium as i32);
        assert_eq!(3, ConnectionPriority::High as i32);
        assert!(ConnectionPriority::Low < ConnectionPriority::High);
    }

    #[test]
    fn log_strings() {
        assert_eq!("[low priority]", ConnectionPriority::Low.to_string());
        assert_eq!("[medium priority]", ConnectionPriority::Medium.to_string());
        assert_eq!("[high priority]", ConnectionPriority::High.to_string());
    }
}
