// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/url_request/static_http_user_agent_settings.h` and
//! `net/url_request/static_http_user_agent_settings.cc`.

use net_base_s4::http_user_agent_settings::HttpUserAgentSettings;

/// `net::StaticHttpUserAgentSettings`: fixed `Accept-Language` and `User-Agent`
/// values. Only the `Accept-Language` value can be changed later.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StaticHttpUserAgentSettings {
    accept_language: String,
    user_agent: String,
}

impl StaticHttpUserAgentSettings {
    /// Creates the settings with the given header values.
    pub fn new(accept_language: &str, user_agent: &str) -> Self {
        Self {
            accept_language: accept_language.to_string(),
            user_agent: user_agent.to_string(),
        }
    }

    /// `set_accept_language`: replaces the `Accept-Language` value.
    pub fn set_accept_language(&mut self, new_accept_language: &str) {
        self.accept_language = new_accept_language.to_string();
    }
}

impl HttpUserAgentSettings for StaticHttpUserAgentSettings {
    fn get_accept_language(&self) -> String {
        self.accept_language.clone()
    }

    fn get_user_agent(&self) -> String {
        self.user_agent.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_the_values_it_was_given() {
        let settings = StaticHttpUserAgentSettings::new("en-US,en", "Agent/1.0");
        assert_eq!(settings.get_accept_language(), "en-US,en");
        assert_eq!(settings.get_user_agent(), "Agent/1.0");
    }

    #[test]
    fn set_accept_language_keeps_user_agent() {
        let mut settings = StaticHttpUserAgentSettings::new("en", "Agent/1.0");
        settings.set_accept_language("fr-FR");
        assert_eq!(settings.get_accept_language(), "fr-FR");
        assert_eq!(settings.get_user_agent(), "Agent/1.0");
    }
}
