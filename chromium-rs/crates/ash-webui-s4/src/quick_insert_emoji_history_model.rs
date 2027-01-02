// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/quick_insert/model/quick_insert_emoji_history_model.h` and `.cc`.

use chromium_base::time::{Clock, Time};
use chromium_base::value::{Dict, List, Value};
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use components_prefs_s2::value_conv::{time_to_value, value_to_time};
use ui_base_s4::emoji_panel_helper::EmojiPickerCategory;

/// `prefs::kEmojiPickerHistory` from `ash/constants/ash_pref_names.h`.
pub const EMOJI_PICKER_HISTORY: &str = "emoji_picker.history";

/// The most recent emojis that are kept per category (`kMaxRecentEmoji`).
const MAX_RECENT_EMOJI: usize = 20;

/// The key of the text in a history entry (`kEmojiHistoryValueFieldName`).
const EMOJI_HISTORY_VALUE_FIELD_NAME: &str = "text";
/// The key of the timestamp in a history entry
/// (`kEmojiHistoryTimestampFieldName`).
const EMOJI_HISTORY_TIMESTAMP_FIELD_NAME: &str = "timestamp";

/// `ConvertEmojiCategoryToString()`: the key of the category in the pref.
fn convert_emoji_category_to_string(category: EmojiPickerCategory) -> &'static str {
    match category {
        EmojiPickerCategory::Emojis => "emoji",
        EmojiPickerCategory::Symbols => "symbol",
        EmojiPickerCategory::Emoticons => "emoticon",
        EmojiPickerCategory::Gifs => "gif",
    }
}

/// `QuickInsertEmojiHistoryModel::EmojiHistoryItem`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmojiHistoryItem {
    pub text: String,
    pub category: EmojiPickerCategory,
    pub timestamp: Time,
}

/// `ash::QuickInsertEmojiHistoryModel`: the recently used emojis, kept in the
/// user's preferences.
pub struct QuickInsertEmojiHistoryModel<'a> {
    prefs: &'a PrefService,
    clock: &'a dyn Clock,
}

impl<'a> QuickInsertEmojiHistoryModel<'a> {
    /// Creates the model over `prefs`. The clock gives the time of each
    /// update. The C++ default clock (`base::DefaultClock`) is not in
    /// `chromium-base`, so the caller passes the clock.
    pub fn new(prefs: &'a PrefService, clock: &'a dyn Clock) -> Self {
        Self { prefs, clock }
    }

    /// Returns the list of recent emojis for `category`.
    ///
    /// Entries that are not dictionaries, or that have no string `text`, are
    /// skipped. A timestamp that is missing or not a time is the Unix epoch.
    pub fn get_recent_emojis(&self, category: EmojiPickerCategory) -> Vec<EmojiHistoryItem> {
        let history_dict: Dict = self.prefs.get_dict(EMOJI_PICKER_HISTORY);
        let Some(Value::List(history)) =
            history_dict.get(convert_emoji_category_to_string(category))
        else {
            return Vec::new();
        };

        let mut results = Vec::new();
        for item in history {
            let Value::Dict(value_dict) = item else {
                continue;
            };
            let text = match value_dict.get(EMOJI_HISTORY_VALUE_FIELD_NAME) {
                Some(Value::String(text)) => text,
                _ => continue,
            };
            let timestamp = value_dict
                .get(EMOJI_HISTORY_TIMESTAMP_FIELD_NAME)
                .and_then(value_to_time)
                .unwrap_or(Time::UNIX_EPOCH);
            results.push(EmojiHistoryItem {
                text: text.clone(),
                category,
                timestamp,
            });
        }
        results
    }

    /// Puts `latest_emoji` first in the recent emojis of `category`, removes
    /// its older copy, and keeps at most 20 entries.
    pub fn update_recent_emoji(&self, category: EmojiPickerCategory, latest_emoji: &str) {
        let history = self.get_recent_emojis(category);

        let mut history_value: List = Vec::new();
        let mut latest = Dict::new();
        latest.insert(
            EMOJI_HISTORY_VALUE_FIELD_NAME.to_owned(),
            Value::String(latest_emoji.to_owned()),
        );
        latest.insert(
            EMOJI_HISTORY_TIMESTAMP_FIELD_NAME.to_owned(),
            time_to_value(self.clock.now()),
        );
        history_value.push(Value::Dict(latest));

        for item in &history {
            if item.text == latest_emoji {
                continue;
            }
            let mut entry = Dict::new();
            entry.insert(
                EMOJI_HISTORY_VALUE_FIELD_NAME.to_owned(),
                Value::String(item.text.clone()),
            );
            entry.insert(
                EMOJI_HISTORY_TIMESTAMP_FIELD_NAME.to_owned(),
                time_to_value(item.timestamp),
            );
            history_value.push(Value::Dict(entry));
            if history_value.len() == MAX_RECENT_EMOJI {
                break;
            }
        }

        ScopedDictPrefUpdate::new(self.prefs, EMOJI_PICKER_HISTORY).get(|dict| {
            dict.insert(
                convert_emoji_category_to_string(category).to_owned(),
                Value::List(history_value),
            );
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::{TestClock, TimeDelta};
    use std::rc::Rc;

    /// `TimeFromMicroSeconds()`: `base::Time::FromDeltaSinceWindowsEpoch`.
    fn time_from_micro_seconds(microseconds: i64) -> Time {
        Time::from_origin(TimeDelta::from_micros(microseconds))
    }

    use crate::test_pref_store::make_prefs_with;

    /// The fixture: a service with the history pref registered as a dictionary.
    fn make_prefs() -> Rc<PrefService> {
        make_prefs_with(|registry| {
            // `RegisterDictionaryPref`: an empty dictionary is the default, and
            // the registration flags are `NO_REGISTRATION_FLAGS`, which is 0.
            registry.register_preference(
                EMOJI_PICKER_HISTORY,
                Value::Dict(Dict::new()),
                0,
                components_prefs_s1::pref_registry::RegisteredPrefType::Other,
            );
        })
    }

    /// Sets `emoji` to the entries `(text, timestamp)`, as the C++ test does.
    fn set_history(prefs: &PrefService, entries: &[(&str, &str)]) {
        let list: List = entries
            .iter()
            .map(|(text, timestamp)| {
                let mut dict = Dict::new();
                dict.insert("text".to_owned(), Value::String((*text).to_owned()));
                dict.insert(
                    "timestamp".to_owned(),
                    Value::String((*timestamp).to_owned()),
                );
                Value::Dict(dict)
            })
            .collect();
        ScopedDictPrefUpdate::new(prefs, EMOJI_PICKER_HISTORY).get(|dict| {
            dict.insert("emoji".to_owned(), Value::List(list));
        });
    }

    fn item(text: &str, micros: i64) -> EmojiHistoryItem {
        EmojiHistoryItem {
            text: text.to_owned(),
            category: EmojiPickerCategory::Emojis,
            timestamp: time_from_micro_seconds(micros),
        }
    }

    #[test]
    fn returns_recent_emojis_from_prefs() {
        let prefs = make_prefs();
        set_history(&prefs, &[("abc", "10"), ("xyz", "5")]);

        let clock = TestClock::default();
        let model = QuickInsertEmojiHistoryModel::new(&prefs, &clock);
        assert_eq!(
            model.get_recent_emojis(EmojiPickerCategory::Emojis),
            vec![item("abc", 10), item("xyz", 5)]
        );
    }

    #[test]
    fn adds_new_recent_emoji() {
        let prefs = make_prefs();
        set_history(&prefs, &[("abc", "10"), ("xyz", "5")]);

        let clock = TestClock::default();
        clock.set_now(time_from_micro_seconds(20));
        let model = QuickInsertEmojiHistoryModel::new(&prefs, &clock);
        model.update_recent_emoji(EmojiPickerCategory::Emojis, "def");
        assert_eq!(
            model.get_recent_emojis(EmojiPickerCategory::Emojis),
            vec![item("def", 20), item("abc", 10), item("xyz", 5)]
        );
    }

    #[test]
    fn adds_existing_recent_emoji() {
        let prefs = make_prefs();
        set_history(&prefs, &[("abc", "10"), ("xyz", "5")]);

        let clock = TestClock::default();
        clock.set_now(time_from_micro_seconds(20));
        let model = QuickInsertEmojiHistoryModel::new(&prefs, &clock);
        model.update_recent_emoji(EmojiPickerCategory::Emojis, "xyz");
        assert_eq!(
            model.get_recent_emojis(EmojiPickerCategory::Emojis),
            vec![item("xyz", 20), item("abc", 10)]
        );
    }

    #[test]
    fn adds_recent_emoji_empty_history() {
        let prefs = make_prefs();

        let clock = TestClock::default();
        clock.set_now(time_from_micro_seconds(5));
        let model = QuickInsertEmojiHistoryModel::new(&prefs, &clock);
        model.update_recent_emoji(EmojiPickerCategory::Emojis, "abc");
        assert_eq!(
            model.get_recent_emojis(EmojiPickerCategory::Emojis),
            vec![item("abc", 5)]
        );
    }
}
