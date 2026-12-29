// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of components/domain_reliability/config.{h,cc}.

use chromium_base::value::{JsonOptions, Value};
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `DomainReliabilityConfig`. Parsed from JSON by `from_json`.
#[derive(Clone, Debug)]
pub struct Config {
    pub origin: Origin,
    pub include_subdomains: bool,
    /// Each entry must have scheme https.
    pub collectors: Vec<GURL>,
    pub success_sample_rate: f64,
    pub failure_sample_rate: f64,
    pub path_prefixes: Vec<String>,
}

impl Default for Config {
    /// `DomainReliabilityConfig()`: an opaque origin, no collectors, and sample
    /// rates of -1, which make the config invalid.
    fn default() -> Self {
        Self {
            origin: Origin::new(),
            include_subdomains: false,
            collectors: Vec::new(),
            success_sample_rate: -1.0,
            failure_sample_rate: -1.0,
            path_prefixes: Vec::new(),
        }
    }
}

/// `ConvertURL`: a string that parses to a valid URL.
fn convert_url(value: &Value) -> Option<GURL> {
    let url = url_parse_s1::gurl(value.as_str()?);
    url.is_valid().then_some(url)
}

/// `ConvertOrigin`: an https origin with no credentials, path other than "/",
/// query or fragment.
fn convert_origin(value: &Value) -> Option<Origin> {
    let url = convert_url(value)?;
    if !url.has_username()
        && !url.has_password()
        && url.scheme_is(b"https")
        && url.path() == b"/"
        && !url.has_query()
        && !url.has_ref()
    {
        Some(Origin::create(&Url::default(), &url))
    } else {
        None
    }
}

/// `IsValidSampleRate`. NaN is not valid.
fn is_valid_sample_rate(p: f64) -> bool {
    (0.0..=1.0).contains(&p)
}

/// Fills `config` from `value` as `JSONValueConverter` does with the fields of
/// `RegisterJSONConverter`. A missing field keeps its default. A field of the
/// wrong type fails the whole conversion.
fn convert(value: &Value, config: &mut Config) -> bool {
    let Some(dict) = value.as_dict() else {
        return false;
    };
    if let Some(field) = dict.get("origin") {
        let Some(origin) = convert_origin(field) else {
            return false;
        };
        config.origin = origin;
    }
    if let Some(field) = dict.get("include_subdomains") {
        let Some(flag) = field.as_bool() else {
            return false;
        };
        config.include_subdomains = flag;
    }
    if let Some(field) = dict.get("collectors") {
        let Some(list) = field.as_list() else {
            return false;
        };
        let mut collectors = Vec::with_capacity(list.len());
        for item in list {
            let Some(url) = convert_url(item) else {
                return false;
            };
            collectors.push(url);
        }
        config.collectors = collectors;
    }
    if let Some(field) = dict.get("path_prefixes") {
        let Some(list) = field.as_list() else {
            return false;
        };
        let mut path_prefixes = Vec::with_capacity(list.len());
        for item in list {
            let Some(prefix) = item.as_str() else {
                return false;
            };
            path_prefixes.push(prefix.to_string());
        }
        config.path_prefixes = path_prefixes;
    }
    if let Some(field) = dict.get("success_sample_rate") {
        let Some(rate) = field.as_double() else {
            return false;
        };
        config.success_sample_rate = rate;
    }
    if let Some(field) = dict.get("failure_sample_rate") {
        let Some(rate) = field.as_double() else {
            return false;
        };
        config.failure_sample_rate = rate;
    }
    true
}

impl Config {
    /// `DomainReliabilityConfig::FromJSON`. Returns `None` if the JSON does not
    /// parse, does not convert, or is not a valid config.
    pub fn from_json(json: &str) -> Option<Config> {
        let value = Value::from_json_with(json, JsonOptions::CHROMIUM_EXTENSIONS)?;
        let mut config = Config::default();
        if convert(&value, &mut config) && config.is_valid() {
            Some(config)
        } else {
            None
        }
    }

    /// `DomainReliabilityConfig::IsValid`.
    pub fn is_valid(&self) -> bool {
        if self.origin.opaque()
            || self.collectors.is_empty()
            || !is_valid_sample_rate(self.success_sample_rate)
            || !is_valid_sample_rate(self.failure_sample_rate)
        {
            return false;
        }
        self.collectors
            .iter()
            .all(|url| url.scheme_is(b"https") && url.is_valid())
    }

    /// `DomainReliabilityConfig::GetSampleRate`.
    pub fn get_sample_rate(&self, request_successful: bool) -> f64 {
        if request_successful {
            self.success_sample_rate
        } else {
            self.failure_sample_rate
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_base_config() -> Config {
        let config = Config {
            origin: Origin::create(&Url::default(), &url_parse_s1::gurl("https://example/")),
            include_subdomains: false,
            collectors: vec![url_parse_s1::gurl("https://example/upload")],
            success_sample_rate: 0.0,
            failure_sample_rate: 1.0,
            path_prefixes: Vec::new(),
        };
        assert!(config.is_valid());
        config
    }

    fn make_sample_config() -> Config {
        let mut config = make_base_config();
        config.path_prefixes.push("/css/".to_string());
        config.path_prefixes.push("/js/".to_string());
        assert!(config.is_valid());
        config
    }

    #[test]
    fn is_valid() {
        let mut config = make_sample_config();
        assert!(config.is_valid());

        config = make_sample_config();
        config.origin = Origin::new();
        assert!(!config.is_valid());

        config = make_sample_config();
        config.collectors.clear();
        assert!(!config.is_valid());

        config = make_sample_config();
        config.collectors[0] = GURL::default();
        assert!(!config.is_valid());

        config = make_sample_config();
        config.failure_sample_rate = 2.0;
        assert!(!config.is_valid());

        config = make_sample_config();
        config.success_sample_rate = 2.0;
        assert!(!config.is_valid());
    }

    #[test]
    fn from_json() {
        let config_json = "{ \"origin\": \"https://example/\",\
              \"include_subdomains\": false,\
              \"collectors\": [ \"https://example/upload\" ],\
              \"path_prefixes\": [\
                \"/css/\",\
                \"/js/\"\
              ],\
              \"failure_sample_rate\": 0.10,\
              \"success_sample_rate\": 0.01\
            }";
        let config = Config::from_json(config_json).expect("valid config");
        assert_eq!(config.origin.serialize(), b"https://example");
        assert!(!config.include_subdomains);
        assert_eq!(config.collectors.len(), 1);
        assert_eq!(config.collectors[0].spec(), b"https://example/upload");
        assert_eq!(config.path_prefixes, ["/css/", "/js/"]);
        assert_eq!(config.failure_sample_rate, 0.10);
        assert_eq!(config.success_sample_rate, 0.01);
    }

    #[test]
    fn from_json_rejects_bad_input() {
        // Not JSON.
        assert!(Config::from_json("{").is_none());
        // The origin has a path.
        assert!(Config::from_json(
            "{\"origin\": \"https://example/a\", \"collectors\": [\"https://example/u\"], \
             \"success_sample_rate\": 0.5, \"failure_sample_rate\": 0.5}"
        )
        .is_none());
        // A collector is not https.
        assert!(Config::from_json(
            "{\"origin\": \"https://example/\", \"collectors\": [\"http://example/u\"], \
             \"success_sample_rate\": 0.5, \"failure_sample_rate\": 0.5}"
        )
        .is_none());
        // A rate has the wrong type.
        assert!(Config::from_json(
            "{\"origin\": \"https://example/\", \"collectors\": [\"https://example/u\"], \
             \"success_sample_rate\": \"0.5\", \"failure_sample_rate\": 0.5}"
        )
        .is_none());
        // Missing rates keep the default, which is invalid.
        assert!(Config::from_json(
            "{\"origin\": \"https://example/\", \"collectors\": [\"https://example/u\"]}"
        )
        .is_none());
    }
}
