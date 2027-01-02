// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/embedder_support/origin_trials/origin_trials_settings_storage.h`
//! and `.cc`: the origin trial settings of the browser process.
//!
//! `blink::mojom::OriginTrialsSettings` is a mojom struct with one field,
//! `disabled_tokens`, so it is ported here as [`OriginTrialsSettings`].

use chromium_base::value::{List, Value};

/// `kMaxDisabledTokens` in the `.cc`: a list longer than this is not stored.
pub const MAX_DISABLED_TOKENS: usize = 1024;

/// `blink::mojom::OriginTrialsSettings`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OriginTrialsSettings {
    pub disabled_tokens: Vec<String>,
}

/// `embedder_support::OriginTrialsSettingsStorage`.
#[derive(Debug, Default)]
pub struct OriginTrialsSettingsStorage {
    settings: OriginTrialsSettings,
}

impl OriginTrialsSettingsStorage {
    pub fn new() -> Self {
        Self::default()
    }

    /// `PopulateSettings`: takes the settings from the CLI flags or the
    /// PrefService.
    pub fn populate_settings(&mut self, disabled_tokens_list: &List) {
        self.set_disabled_tokens(disabled_tokens_list);
    }

    /// A copy of the settings. Changes to the copy do not reach the storage.
    pub fn get_settings(&self) -> OriginTrialsSettings {
        self.settings.clone()
    }

    fn set_disabled_tokens(&mut self, disabled_tokens_list: &List) {
        // A list over the limit is dropped, and the old settings stay.
        if disabled_tokens_list.len() > MAX_DISABLED_TOKENS {
            return;
        }

        // Items that are not strings are skipped.
        let disabled_tokens = disabled_tokens_list
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        self.settings.disabled_tokens = disabled_tokens;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(text: &str) -> Value {
        Value::String(text.to_owned())
    }

    fn create_max_tokens_list(initial_number: usize) -> List {
        (initial_number..MAX_DISABLED_TOKENS + initial_number)
            .map(|i| token(&i.to_string()))
            .collect()
    }

    fn list_of(items: &[&str]) -> List {
        items.iter().map(|item| token(item)).collect()
    }

    #[test]
    fn ensure_empty_valid_settings_on_creation() {
        let storage = OriginTrialsSettingsStorage::new();
        assert_eq!(0, storage.get_settings().disabled_tokens.len());
    }

    #[test]
    fn disabled_tokens_populated_in_settings() {
        let mut storage = OriginTrialsSettingsStorage::new();
        storage.populate_settings(&list_of(&["token 1"]));
        assert_eq!(
            vec!["token 1".to_owned()],
            storage.get_settings().disabled_tokens
        );
    }

    #[test]
    fn populate_empty_config_resets_existing_config() {
        let mut storage = OriginTrialsSettingsStorage::new();
        storage.populate_settings(&list_of(&["token 1"]));
        assert_eq!(
            vec!["token 1".to_owned()],
            storage.get_settings().disabled_tokens
        );
        storage.populate_settings(&List::new());
        assert!(storage.get_settings().disabled_tokens.is_empty());
    }

    #[test]
    fn clone_does_not_affect_settings_in_storage() {
        let mut storage = OriginTrialsSettingsStorage::new();
        storage.populate_settings(&list_of(&["token 1"]));
        // The clone of the initial settings.
        let settings1 = storage.get_settings();
        // Add new settings.
        storage.populate_settings(&list_of(&["token a"]));
        // The clone of the new settings.
        let settings2 = storage.get_settings();
        assert_eq!(vec!["token 1".to_owned()], settings1.disabled_tokens);
        assert_eq!(vec!["token a".to_owned()], settings2.disabled_tokens);
    }

    #[test]
    fn max_disabled_tokens_exist_in_settings() {
        let mut storage = OriginTrialsSettingsStorage::new();
        storage.populate_settings(&create_max_tokens_list(0));
        assert_eq!(
            MAX_DISABLED_TOKENS,
            storage.get_settings().disabled_tokens.len()
        );
    }

    #[test]
    fn populate_with_over_max_disabled_tokens_does_not_change_settings() {
        let mut storage = OriginTrialsSettingsStorage::new();
        let disabled_tokens_list_within_limit = create_max_tokens_list(0);
        storage.populate_settings(&disabled_tokens_list_within_limit);
        let initial_disabled_tokens = storage.get_settings().disabled_tokens;

        // A new list with MAX_DISABLED_TOKENS + 1 items.
        let mut disabled_tokens_list_over_limit = create_max_tokens_list(MAX_DISABLED_TOKENS);
        disabled_tokens_list_over_limit.push(token("-1"));
        assert_ne!(
            disabled_tokens_list_within_limit,
            disabled_tokens_list_over_limit
        );
        storage.populate_settings(&disabled_tokens_list_over_limit);

        let disabled_tokens_after_repopulate = storage.get_settings().disabled_tokens;
        assert_eq!(initial_disabled_tokens, disabled_tokens_after_repopulate);
        assert_eq!(MAX_DISABLED_TOKENS, initial_disabled_tokens.len());
    }
}
