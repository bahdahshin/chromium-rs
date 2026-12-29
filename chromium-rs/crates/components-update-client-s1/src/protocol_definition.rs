// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/protocol_definition.h`.

use std::collections::BTreeMap;

use chromium_base::value::Dict;

use crate::activity_data_service::DATE_UNKNOWN;

/// `update_client::protocol_request`.
pub mod protocol_request {
    use super::{BTreeMap, Dict, DATE_UNKNOWN};

    pub const PROTOCOL_VERSION: &str = "4.0";

    /// `kProtocolMaxInt`: `1 << 53`.
    pub const PROTOCOL_MAX_INT: i64 = 1 << 53;

    pub const EVENT_INSTALL: i32 = 2;
    pub const EVENT_UPDATE: i32 = 3;
    pub const EVENT_UNINSTALL: i32 = 4;
    pub const EVENT_DOWNLOAD: i32 = 14;
    pub const EVENT_XZ: i32 = 60;
    pub const EVENT_ZUCCHINI: i32 = 61;
    pub const EVENT_PUFF: i32 = 62;
    pub const EVENT_CRX3: i32 = 63;
    pub const EVENT_UNKNOWN: i32 = 64;

    pub const EVENT_RESULT_ERROR: i32 = 0;
    pub const EVENT_RESULT_SUCCESS: i32 = 1;
    pub const EVENT_RESULT_CANCELLED: i32 = 4;

    pub const EVENT_APP_COMMAND_COMPLETE: i32 = 41;

    pub const EVENT_ACTION: i32 = 42;

    /// `HW`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct Hw {
        /// Physical memory rounded down to the closest GB.
        pub physmemory: u32,
        pub sse: bool,
        pub sse2: bool,
        pub sse3: bool,
        pub sse41: bool,
        pub sse42: bool,
        pub ssse3: bool,
        pub avx: bool,
    }

    /// `OS`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct Os {
        pub platform: String,
        pub version: String,
        pub service_pack: String,
        pub arch: String,
        pub device_form_factor: String,
    }

    /// `Updater`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct Updater {
        pub name: String,
        pub version: String,
        pub is_machine: bool,
        pub autoupdate_check_enabled: bool,
        pub last_started: Option<i32>,
        pub last_checked: Option<i32>,
        pub update_policy: i32,
    }

    /// `UpdateCheck`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct UpdateCheck {
        pub is_update_disabled: bool,
        pub target_version_prefix: String,
        pub rollback_allowed: bool,
        pub same_version_update_allowed: bool,
    }

    /// `Data`. `name` is either "install" or "untrusted", matching
    /// `install_data_index` or `untrusted_data`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct Data {
        pub name: String,
        pub install_data_index: String,
        pub untrusted_data: String,
    }

    /// `Ping`.
    #[derive(Clone, Debug, Default, PartialEq, Eq)]
    pub struct Ping {
        /// Preferred user count metrics ("ad" and "rd").
        pub date_last_active: Option<i32>,
        pub date_last_roll_call: Option<i32>,
        /// Legacy user count metrics ("a" and "r").
        pub days_since_last_active_ping: Option<i32>,
        pub days_since_last_roll_call: i32,
        pub ping_freshness: String,
    }

    /// `App`.
    #[derive(Clone, Debug)]
    pub struct App {
        pub app_id: String,
        pub version: String,
        pub ap: String,
        pub installer_attributes: BTreeMap<String, String>,
        pub lang: String,
        pub brand_code: String,
        pub install_date: i32,
        pub install_id: String,
        pub install_source: String,
        pub install_location: String,
        /// Opaque string.
        pub cohort: String,
        /// Server may use this to move the app to a new cohort.
        pub cohort_hint: String,
        /// Human-readable interpretation of the cohort.
        pub cohort_name: String,
        pub release_channel: String,
        pub enabled: Option<bool>,
        pub disabled_reasons: Option<Vec<i32>>,
        /// Optional update check.
        pub update_check: Option<UpdateCheck>,
        /// Optional `data` elements.
        pub data: Vec<Data>,
        /// Optional 'did run' ping.
        pub ping: Option<Ping>,
        /// Progress and result pings.
        pub events: Option<Vec<Dict>>,
        pub cached_hashes: Vec<String>,
    }

    impl Default for App {
        fn default() -> Self {
            Self {
                app_id: String::new(),
                version: String::new(),
                ap: String::new(),
                installer_attributes: BTreeMap::new(),
                lang: String::new(),
                brand_code: String::new(),
                install_date: DATE_UNKNOWN,
                install_id: String::new(),
                install_source: String::new(),
                install_location: String::new(),
                cohort: String::new(),
                cohort_hint: String::new(),
                cohort_name: String::new(),
                release_channel: String::new(),
                enabled: None,
                disabled_reasons: None,
                update_check: None,
                data: Vec::new(),
                ping: None,
                events: None,
                cached_hashes: Vec::new(),
            }
        }
    }

    /// `Request`. The Windows-only `is_wow64` field is not ported.
    #[derive(Clone, Debug, Default)]
    pub struct Request {
        pub protocol_version: String,
        /// True if the updater operates in the per-system configuration.
        pub is_machine: bool,
        /// Identifies the session, to correlate requests of one update.
        pub session_id: String,
        /// Identifies this request, so the server can match repeats.
        pub request_id: String,
        pub updatername: String,
        pub updaterversion: String,
        pub prodversion: String,
        pub updaterchannel: String,
        pub prodchannel: String,
        pub operating_system: String,
        pub arch: String,
        /// Hint for which download urls the server should return. Controlled by
        /// group policy.
        pub dlpref: String,
        /// True if this machine is part of a managed enterprise domain.
        pub domain_joined: Option<bool>,
        pub additional_attributes: BTreeMap<String, String>,
        pub hw: Hw,
        pub os: Os,
        pub updater: Option<Updater>,
        pub apps: Vec<App>,
    }
}

#[cfg(test)]
mod tests {
    use super::protocol_request::*;

    #[test]
    fn constants_match_cpp() {
        assert_eq!(PROTOCOL_VERSION, "4.0");
        assert_eq!(PROTOCOL_MAX_INT, 1i64 << 53);
        assert_eq!(App::default().install_date, -2);
    }
}
