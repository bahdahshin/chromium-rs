// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/continuous_search/renderer/config.{h,cc}`: the class
//! names and ids of the related searches page.
//!
//! The C++ keeps one process-wide config, read with `GetConfig()`. Here it is a
//! `Mutex`, and `get_config` returns a copy.

use std::sync::{Mutex, OnceLock};

/// `continuous_search::Config`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// The ID of the related searches container.
    pub related_searches_id: String,
    /// The class name of the anchor of a related search.
    pub related_searches_anchor_classname: String,
    /// The class name of the title of a related search.
    pub related_searches_title_classname: String,
}

impl Config {
    /// The values of `Config()` for Android (`BUILDFLAG(IS_ANDROID)`).
    pub fn android() -> Self {
        Self {
            related_searches_id: "rso".to_string(),
            related_searches_anchor_classname: "h9P1Xd".to_string(),
            related_searches_title_classname: "kTSm7b".to_string(),
        }
    }
}

impl Default for Config {
    /// The values of `Config()` for the platforms other than Android, which
    /// include Linux and ChromeOS.
    fn default() -> Self {
        Self {
            related_searches_id: "bres".to_string(),
            related_searches_anchor_classname: "k8XOCe".to_string(),
            related_searches_title_classname: "s75CSd".to_string(),
        }
    }
}

fn config_cell() -> &'static Mutex<Config> {
    static CONFIG: OnceLock<Mutex<Config>> = OnceLock::new();
    CONFIG.get_or_init(|| Mutex::new(Config::default()))
}

/// `GetConfig`: a copy of the process-wide config.
pub fn get_config() -> Config {
    match config_cell().lock() {
        Ok(config) => config.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    }
}

/// `SetConfigForTesting`.
pub fn set_config_for_testing(config: &Config) {
    match config_cell().lock() {
        Ok(mut current) => *current = config.clone(),
        Err(poisoned) => *poisoned.into_inner() = config.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_values_are_the_desktop_values() {
        let config = Config::default();
        assert_eq!(config.related_searches_id, "bres");
        assert_eq!(config.related_searches_anchor_classname, "k8XOCe");
        assert_eq!(config.related_searches_title_classname, "s75CSd");
    }

    #[test]
    fn android_values() {
        let config = Config::android();
        assert_eq!(config.related_searches_id, "rso");
        assert_eq!(config.related_searches_anchor_classname, "h9P1Xd");
        assert_eq!(config.related_searches_title_classname, "kTSm7b");
    }

    #[test]
    fn set_config_for_testing_replaces_the_config() {
        let original = get_config();
        let mut changed = original.clone();
        changed.related_searches_id = "test-id".to_string();
        set_config_for_testing(&changed);
        assert_eq!(get_config(), changed);
        set_config_for_testing(&original);
        assert_eq!(get_config(), original);
    }
}
