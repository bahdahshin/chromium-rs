// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/web_applications/model/app_installed_by.{h,cc}`.

use chrome_browser_s25::launchpad_task::{LocalTimeZone, UtcLocalTime};
use chromium_base::time::Time;
use chromium_base::value::{Dict, Value};
use components_sync_s1::base::time::{proto_time_to_time, time_to_proto_time};
use url_s2::gurl::GURL;

/// `proto::InstalledBy` of `web_app.proto`. `chromium-proto` has no module
/// for that file, so the two fields that this file uses are written here.
/// Each field is unset when the proto does not have it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstalledBy {
    /// The `install_api_call_time` field: milliseconds since the Unix epoch, as
    /// `syncer::TimeToProtoTime` writes them.
    pub install_api_call_time: Option<i64>,
    /// The `requesting_url` field.
    pub requesting_url: Option<String>,
}

/// `AppInstalledBy`: when an app was installed through the Web Install API,
/// and the URL of the page that asked for it.
#[derive(Clone, Debug, PartialEq)]
pub struct AppInstalledBy {
    install_api_call_time: Time,
    requesting_url: GURL,
}

impl AppInstalledBy {
    /// `AppInstalledBy(install_api_call_time, requesting_url)`.
    ///
    /// # Panics
    ///
    /// Panics if `install_api_call_time` is null or `requesting_url` is not
    /// valid (`CHECK`).
    pub fn new(install_api_call_time: Time, requesting_url: GURL) -> Self {
        assert!(
            !install_api_call_time.is_null(),
            "The API call time must not be null"
        );
        assert!(requesting_url.is_valid(), "Requesting URL must be valid");
        Self {
            install_api_call_time,
            requesting_url,
        }
    }

    /// `AppInstalledBy::Parse()`. Returns `None` if either field is not set, if
    /// the time is null, or if the URL is empty or not valid.
    pub fn parse(proto: &InstalledBy) -> Option<Self> {
        let (Some(proto_time), Some(url)) = (proto.install_api_call_time, &proto.requesting_url)
        else {
            return None;
        };
        // Parse the URL from the proto.
        let requesting_url = url_parse_s1::gurl(url);
        if !requesting_url.is_valid() {
            return None;
        }
        let install_api_call_time = proto_time_to_time(proto_time);
        if install_api_call_time.is_null() {
            return None;
        }
        Some(Self::new(install_api_call_time, requesting_url))
    }

    /// `ToProto()`: the fields as the proto has them.
    pub fn to_proto(&self) -> InstalledBy {
        InstalledBy {
            install_api_call_time: Some(time_to_proto_time(self.install_api_call_time)),
            // A valid URL spec is canonical ASCII.
            requesting_url: Some(String::from_utf8_lossy(self.requesting_url.spec()).into_owned()),
        }
    }

    /// `InstalledByToDebugValue()`.
    pub fn installed_by_to_debug_value(&self) -> Value {
        let mut dict = Dict::new();
        dict.insert(
            "install_api_call_time".to_owned(),
            Value::String(time_to_string(self.install_api_call_time)),
        );
        dict.insert(
            "requesting_url".to_owned(),
            Value::String(
                String::from_utf8_lossy(self.requesting_url.possibly_invalid_spec()).into_owned(),
            ),
        );
        Value::Dict(dict)
    }

    /// `install_api_call_time()`: the time when the installation was attempted.
    pub fn install_api_call_time(&self) -> Time {
        self.install_api_call_time
    }

    /// `requesting_url()`: the URL of the page that attempted the installation.
    pub fn requesting_url(&self) -> &GURL {
        &self.requesting_url
    }
}

/// `base::ToString(Time)`, which is `operator<<(std::ostream&, Time)`:
/// `YYYY-MM-DD HH:MM:SS.uuuuuu UTC`.
fn time_to_string(time: Time) -> String {
    let exploded = UtcLocalTime.local_explode(time);
    let microseconds = time.since_origin().in_micros() % 1_000_000;
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:06} UTC",
        exploded.year,
        exploded.month,
        exploded.day_of_month,
        exploded.hour,
        exploded.minute,
        exploded.second,
        microseconds
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_round_trips_through_the_proto() {
        let installed = AppInstalledBy::new(
            Time::from_time_t(1_800_000_000),
            url_parse_s1::gurl("https://example.com/install"),
        );
        let proto = installed.to_proto();
        assert_eq!(AppInstalledBy::parse(&proto), Some(installed));
    }

    #[test]
    fn parse_refuses_unset_fields() {
        assert_eq!(AppInstalledBy::parse(&InstalledBy::default()), None);
        let no_url = InstalledBy {
            install_api_call_time: Some(1),
            requesting_url: None,
        };
        assert_eq!(AppInstalledBy::parse(&no_url), None);
    }

    #[test]
    fn parse_refuses_an_invalid_url() {
        let bad_url = InstalledBy {
            install_api_call_time: Some(1),
            requesting_url: Some("not a url".to_owned()),
        };
        assert_eq!(AppInstalledBy::parse(&bad_url), None);
    }

    #[test]
    fn parse_refuses_a_null_time() {
        // Milliseconds from the Unix epoch that give the null time.
        let null_time = InstalledBy {
            install_api_call_time: Some(-11_644_473_600_000),
            requesting_url: Some("https://example.com/".to_owned()),
        };
        assert_eq!(AppInstalledBy::parse(&null_time), None);
    }

    #[test]
    fn proto_time_zero_is_the_unix_epoch() {
        let zero = InstalledBy {
            install_api_call_time: Some(0),
            requesting_url: Some("https://example.com/".to_owned()),
        };
        let parsed =
            AppInstalledBy::parse(&zero).map(|installed| installed.install_api_call_time());
        assert_eq!(parsed, Some(Time::UNIX_EPOCH));
    }

    #[test]
    fn debug_value_names_the_time_and_url() {
        let installed =
            AppInstalledBy::new(Time::UNIX_EPOCH, url_parse_s1::gurl("https://example.com/"));
        let Value::Dict(dict) = installed.installed_by_to_debug_value() else {
            panic!("the debug value is a dictionary");
        };
        assert_eq!(
            dict.get("install_api_call_time"),
            Some(&Value::String("1970-01-01 00:00:00.000000 UTC".to_owned()))
        );
        assert_eq!(
            dict.get("requesting_url"),
            Some(&Value::String("https://example.com/".to_owned()))
        );
    }
}
