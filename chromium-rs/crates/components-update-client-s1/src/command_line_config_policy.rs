// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/command_line_config_policy.h` and `.cc`.

use chromium_base::time::TimeDelta;
use url_s2::gurl::GURL;

/// `CommandLineConfigPolicy`. The defaults are the values of the C++ class.
/// Implementations override the methods that their configuration sets.
pub trait CommandLineConfigPolicy {
    /// If true, background downloads are enabled. Only Windows enables them.
    fn background_downloads_enabled(&self) -> bool {
        cfg!(windows)
    }

    /// If true, differential updates are enabled.
    fn delta_updates_enabled(&self) -> bool {
        true
    }

    /// If true, speed up the initial update checking.
    fn fast_update(&self) -> bool {
        false
    }

    /// If true, pings are enabled.
    fn pings_enabled(&self) -> bool {
        true
    }

    /// If true, add the "testrequest" attribute to update check requests.
    fn test_request(&self) -> bool {
        false
    }

    /// The override URL for updates. Can be empty.
    fn url_source_override(&self) -> GURL {
        GURL::default()
    }

    /// If non-zero, the time interval until the first component update check.
    fn initial_delay(&self) -> TimeDelta {
        TimeDelta::from_secs(0)
    }
}

/// The policy with all default values. `CommandLineConfigPolicy` has no state.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultCommandLineConfigPolicy;

impl CommandLineConfigPolicy for DefaultCommandLineConfigPolicy {}
