// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/browser/autocomplete_controller_config.h`.

use chromium_base::time::TimeDelta;

/// `AutocompleteControllerConfig`, with the C++ default member values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutocompleteControllerConfig {
    pub provider_types: i32,
    pub stop_timer_duration: TimeDelta,
    pub unscoped_open_tab_suggestions: bool,
    pub disable_ml: bool,
    pub show_iph_matches: bool,
}

impl Default for AutocompleteControllerConfig {
    fn default() -> Self {
        Self {
            provider_types: 0,
            stop_timer_duration: TimeDelta::from_millis(1500),
            unscoped_open_tab_suggestions: false,
            disable_ml: false,
            show_iph_matches: true,
        }
    }
}
