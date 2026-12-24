// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the logic in `content_settings_pref.cc` that reads one content
//! setting pref dictionary. It decides which rules are loaded, which entries
//! are removed, and which entries are re-keyed to their canonical pattern.
//!
//! The class `ContentSettingsPref` itself is not ported. It writes to a
//! `PrefService`, which is not part of this crate. The caller applies the
//! [`PrefEdit`]s returned by [`read_settings`] to the real pref, and only when
//! the profile is not off the record. [`apply_edits`] is the same change on a
//! plain [`Dict`], for callers that keep the pref as a value.

use chromium_base::strings::string_to_int;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::{Dict, Value};

const EXPIRATION_KEY: &str = "expiration";
const LAST_USED_KEY: &str = "last_used";
const LAST_VISIT_KEY: &str = "last_visit";
const SESSION_MODEL_KEY: &str = "model";
const SETTING_KEY: &str = "setting";
const LAST_MODIFIED_KEY: &str = "last_modified";
const LIFETIME_KEY: &str = "lifetime";
const DECIDED_BY_RELATED_WEBSITE_SETS_KEY: &str = "decided_by_related_website_sets";
const AUTOREVOCATION_BYPASSED_BY_USER_KEY: &str = "autorevocation_bypassed_by_user";

/// A permission that was used more than this long ago loses its `last_used`.
const LAST_USED_PERMISSION_EXPIRATION: TimeDelta = TimeDelta::from_hours(24);

/// `content_settings::mojom::SessionModel`. The numbers are stored on disk, so
/// they must not change. Value 2 was a removed model and is not a known value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionModel {
    /// Persists until the expiry date, if one is set.
    Durable,
    /// Persists no longer than the user session.
    UserSession,
    /// Persists for the current tab session.
    OneTime,
}

impl SessionModel {
    /// `mojom::IsKnownEnumValue` for the stored integer.
    fn from_stored(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Durable),
            1 => Some(Self::UserSession),
            3 => Some(Self::OneTime),
            _ => None,
        }
    }
}

/// `ValueToTime`. A time is stored as a decimal string of microseconds since
/// the Windows epoch. Any other value gives `None`.
///
/// The encoding is the one used by `base/json/values_util`, which is outside
/// this crate. The conversion is written here because the read logic needs it.
pub fn value_to_time(value: &Value) -> Option<Time> {
    match value {
        Value::String(text) => {
            let micros: i64 = string_to_int(text)?;
            Some(Time::from_origin(TimeDelta::from_micros(micros)))
        }
        _ => None,
    }
}

/// `ValueToTimeDelta`. A delta is stored as a decimal string of microseconds.
pub fn value_to_time_delta(value: &Value) -> Option<TimeDelta> {
    match value {
        Value::String(text) => Some(TimeDelta::from_micros(string_to_int(text)?)),
        _ => None,
    }
}

/// `GetTimeFromDictKey`. Gives the null time when the key is missing or
/// invalid.
fn time_from_dict_key(dict: &Dict, key: &str) -> Time {
    dict.get(key).and_then(value_to_time).unwrap_or_default()
}

/// `GetTimeDeltaFromDictKey`. Gives a zero delta when the key is missing or
/// invalid.
fn time_delta_from_dict_key(dict: &Dict, key: &str) -> TimeDelta {
    dict.get(key)
        .and_then(value_to_time_delta)
        .unwrap_or(TimeDelta::ZERO)
}

fn bool_from_dict_key(dict: &Dict, key: &str) -> bool {
    dict.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn get_last_modified(dict: &Dict) -> Time {
    time_from_dict_key(dict, LAST_MODIFIED_KEY)
}

fn get_expiration(dict: &Dict) -> Time {
    time_from_dict_key(dict, EXPIRATION_KEY)
}

fn get_last_used(dict: &Dict) -> Time {
    time_from_dict_key(dict, LAST_USED_KEY)
}

fn get_last_visit(dict: &Dict) -> Time {
    time_from_dict_key(dict, LAST_VISIT_KEY)
}

fn get_lifetime(dict: &Dict) -> TimeDelta {
    time_delta_from_dict_key(dict, LIFETIME_KEY)
}

fn get_decided_by_related_website_sets(dict: &Dict) -> bool {
    bool_from_dict_key(dict, DECIDED_BY_RELATED_WEBSITE_SETS_KEY)
}

fn get_autorevocation_bypassed_by_user(dict: &Dict) -> bool {
    bool_from_dict_key(dict, AUTOREVOCATION_BYPASSED_BY_USER_KEY)
}

/// `GetSessionModel`. A missing or non-integer model is `Durable`. An unknown
/// integer gives `None`.
fn get_session_model(dict: &Dict) -> Option<SessionModel> {
    let stored = dict
        .get(SESSION_MODEL_KEY)
        .and_then(Value::as_int)
        .unwrap_or(0);
    SessionModel::from_stored(stored)
}

/// `RuleMetaData::ComputeLifetime`. The C++ reads `base::Time::Now()` for the
/// fallback. `wall_now` is that value.
pub fn compute_lifetime(lifetime: TimeDelta, expiration: Time, wall_now: Time) -> TimeDelta {
    // A non-zero lifetime with no expiration is corrupt. The expiration wins,
    // and the lifetime is dropped. Temporary settings can then become
    // permanent, which the C++ has always done.
    if lifetime != TimeDelta::ZERO && expiration.is_null() {
        return TimeDelta::ZERO;
    }
    if expiration.is_null() {
        return TimeDelta::ZERO;
    }
    if lifetime != TimeDelta::ZERO {
        return lifetime;
    }
    let remaining = expiration - wall_now;
    if remaining < TimeDelta::ZERO {
        // A non-null expiration needs a non-zero lifetime. Use one microsecond.
        return TimeDelta::from_micros(1);
    }
    remaining
}

/// Settings that the read needs from the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadOptions {
    /// The profile is off the record. Timestamps are not copied, and the pref
    /// is not changed.
    pub off_the_record: bool,
    /// The session is restored. User-session settings are kept.
    pub restore_session: bool,
    /// `ShouldTypeExpireActively` for the content type of the pref.
    pub type_expires_actively: bool,
    /// The clock that the provider reads (`clock_->Now()`).
    pub now: Time,
    /// `base::Time::Now()`, used by [`compute_lifetime`].
    pub wall_now: Time,
}

/// `ShouldRemoveSetting`. The caller has already parsed the session model.
pub fn should_remove_setting(
    expiration: Time,
    session_model: Option<SessionModel>,
    options: &ReadOptions,
) -> bool {
    let Some(session_model) = session_model else {
        return true;
    };
    if !options.type_expires_actively && !expiration.is_null() && expiration < options.now {
        // An expiry date in the past.
        return true;
    }
    // Off-the-record settings are inherited from the parent profile, which has
    // already been cleaned up.
    if options.off_the_record {
        return false;
    }
    // Remove user-session settings when the session is not restored. Durable
    // settings are kept.
    match session_model {
        SessionModel::Durable => false,
        SessionModel::UserSession | SessionModel::OneTime => !options.restore_session,
    }
}

/// `ParsePatternString` and `CreatePatternString`. Patterns are parsed from
/// the key of a pref entry, which is a pair of pattern strings.
pub trait PatternCodec {
    /// The pattern type. This crate does not parse patterns itself.
    type Pattern;

    /// Parses a key. `None` means that either pattern is invalid.
    fn parse(&self, text: &str) -> Option<(Self::Pattern, Self::Pattern)>;

    /// The canonical key for a pair of patterns.
    fn canonical_string(&self, primary: &Self::Pattern, secondary: &Self::Pattern) -> String;
}

/// A rule read from the pref, before it is turned into rule metadata.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredRule<P> {
    pub primary_pattern: P,
    pub secondary_pattern: P,
    pub value: Value,
    pub last_modified: Time,
    pub last_used: Time,
    pub last_visited: Time,
    pub autorevocation_bypassed_by_user: bool,
    pub expiration: Time,
    pub lifetime: TimeDelta,
    pub session_model: SessionModel,
}

/// A change to the pref. The changes are kept in the order that the C++ makes
/// them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrefEdit {
    /// Removes the entry under this key.
    RemoveEntry(String),
    /// Removes one key from the entry under `pattern`, if that entry is a dict.
    RemoveEntryKey { pattern: String, key: &'static str },
    /// Moves the entry from one key to another. The C++ does this even when
    /// the entry under `from` was removed earlier, and then stores `Null` under
    /// `to`. `apply_edits` does the same.
    Rekey { from: String, to: String },
}

/// The result of [`read_settings`].
#[derive(Clone, Debug, PartialEq)]
pub struct ReadOutcome<P> {
    /// Rules to load, in key order.
    pub rules: Vec<StoredRule<P>>,
    /// Changes to make to the pref. Always empty when off the record.
    pub edits: Vec<PrefEdit>,
}

/// `ContentSettingsPref::ReadSettingsFromDictionary`, without the pref
/// writes. The caller clears its value map first.
pub fn read_settings<C: PatternCodec>(
    codec: &C,
    all_settings: &Dict,
    options: &ReadOptions,
) -> ReadOutcome<C::Pattern> {
    // Non-canonical keys whose canonical key is also in the pref. The
    // canonical entry wins, and the non-canonical one is removed.
    let mut non_canonical_to_remove = Vec::new();
    // Entries that are expired, or that are decided by related website sets.
    let mut expired_to_remove = Vec::new();
    // Entries whose `last_used` is too old.
    let mut expired_usage_to_remove = Vec::new();
    // Non-canonical keys whose canonical key is not in the pref. Their entries
    // move to the canonical key, in order.
    let mut rekey = Vec::new();
    let mut rules = Vec::new();

    for (pattern_str, entry) in all_settings {
        let Some((primary, secondary)) = codec.parse(pattern_str) else {
            // The C++ logs this and skips it.
            continue;
        };
        let canonical = codec.canonical_string(&primary, &secondary);
        if canonical != *pattern_str {
            if all_settings.contains_key(&canonical) {
                non_canonical_to_remove.push(pattern_str.clone());
                continue;
            }
            // This is queued before the dict check below, so a non-dict entry
            // is still moved.
            rekey.push((pattern_str.clone(), canonical));
        }

        let Value::Dict(settings) = entry else {
            continue;
        };

        let expiration = get_expiration(settings);
        let session_model = get_session_model(settings);
        if should_remove_setting(expiration, session_model, options)
            || get_decided_by_related_website_sets(settings)
        {
            expired_to_remove.push(pattern_str.clone());
            continue;
        }
        // The check above returns true for a missing model, so this is always
        // Some when reached.
        let Some(session_model) = session_model else {
            continue;
        };

        // Users may edit the stored fields directly, so each field may be
        // missing or wrong.
        let lifetime = compute_lifetime(get_lifetime(settings), expiration, options.wall_now);

        let Some(value) = settings.get(SETTING_KEY) else {
            continue;
        };

        let mut last_modified = Time::default();
        let mut last_used = Time::default();
        let mut last_visited = Time::default();
        let mut autorevocation_bypassed_by_user = false;
        if !options.off_the_record {
            // Off-the-record profiles do not copy these timestamps. Some
            // features rely on that to tell inherited permissions from new ones.
            last_modified = get_last_modified(settings);
            last_used = get_last_used(settings);
            if last_used != Time::default()
                && options.now - last_used >= LAST_USED_PERMISSION_EXPIRATION
            {
                expired_usage_to_remove.push(pattern_str.clone());
                last_used = Time::default();
            }
            last_visited = get_last_visit(settings);
            autorevocation_bypassed_by_user = get_autorevocation_bypassed_by_user(settings);
        }

        rules.push(StoredRule {
            primary_pattern: primary,
            secondary_pattern: secondary,
            value: value.clone(),
            last_modified,
            last_used,
            last_visited,
            autorevocation_bypassed_by_user,
            expiration,
            lifetime,
            session_model,
        });
    }

    let mut edits = Vec::new();
    // The C++ applies these only when the profile is not off the record.
    if !options.off_the_record {
        edits.extend(
            non_canonical_to_remove
                .into_iter()
                .map(PrefEdit::RemoveEntry),
        );
        edits.extend(expired_to_remove.into_iter().map(PrefEdit::RemoveEntry));
        edits.extend(
            expired_usage_to_remove
                .into_iter()
                .map(|pattern| PrefEdit::RemoveEntryKey {
                    pattern,
                    key: LAST_USED_KEY,
                }),
        );
        edits.extend(
            rekey
                .into_iter()
                .map(|(from, to)| PrefEdit::Rekey { from, to }),
        );
    }

    ReadOutcome { rules, edits }
}

/// Applies `edits` to a pref dictionary, in order.
pub fn apply_edits(dict: &mut Dict, edits: &[PrefEdit]) {
    for edit in edits {
        match edit {
            PrefEdit::RemoveEntry(pattern) => {
                dict.remove(pattern);
            }
            PrefEdit::RemoveEntryKey { pattern, key } => {
                if let Some(Value::Dict(entry)) = dict.get_mut(pattern) {
                    entry.remove(*key);
                }
            }
            PrefEdit::Rekey { from, to } => {
                // A missing source gives Null, as the C++ does.
                let moved = dict.remove(from).unwrap_or(Value::Null);
                dict.insert(to.clone(), moved);
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)]
mod tests {
    use std::collections::BTreeMap;

    use chromium_base::time::{Time, TimeDelta};
    use chromium_base::value::{Dict, Value};

    use super::*;

    /// A codec for keys like "A.com|*". Both halves must be non-empty.
    /// The canonical form is lower case.
    struct TestCodec;

    impl PatternCodec for TestCodec {
        type Pattern = String;

        fn parse(&self, text: &str) -> Option<(String, String)> {
            let (primary, secondary) = text.split_once('|')?;
            if primary.is_empty() || secondary.is_empty() {
                return None;
            }
            Some((primary.to_string(), secondary.to_string()))
        }

        fn canonical_string(&self, primary: &String, secondary: &String) -> String {
            format!("{}|{}", primary.to_lowercase(), secondary.to_lowercase())
        }
    }

    fn now() -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_days(20_000)
    }

    /// Times are stored as decimal microseconds since the Windows epoch.
    fn stored_time(time: Time) -> Value {
        Value::String(time.since_origin().in_micros().to_string())
    }

    fn stored_delta(delta: TimeDelta) -> Value {
        Value::String(delta.in_micros().to_string())
    }

    fn entry(fields: &[(&str, Value)]) -> Value {
        let dict: Dict = fields
            .iter()
            .map(|(key, value)| (key.to_string(), value.clone()))
            .collect::<BTreeMap<_, _>>();
        Value::Dict(dict)
    }

    fn pref(entries: &[(&str, Value)]) -> Dict {
        entries
            .iter()
            .map(|(key, value)| (key.to_string(), value.clone()))
            .collect()
    }

    fn options() -> ReadOptions {
        ReadOptions {
            off_the_record: false,
            restore_session: false,
            type_expires_actively: false,
            now: now(),
            wall_now: now(),
        }
    }

    #[test]
    fn session_model_values_match_mojom() {
        assert_eq!(SessionModel::from_stored(0), Some(SessionModel::Durable));
        assert_eq!(
            SessionModel::from_stored(1),
            Some(SessionModel::UserSession)
        );
        // 2 was removed from the enum.
        assert_eq!(SessionModel::from_stored(2), None);
        assert_eq!(SessionModel::from_stored(3), Some(SessionModel::OneTime));
        assert_eq!(SessionModel::from_stored(4), None);
        assert_eq!(SessionModel::from_stored(-1), None);
    }

    #[test]
    fn stored_times_and_deltas_need_strings() {
        let t = now();
        assert_eq!(value_to_time(&stored_time(t)), Some(t));
        assert_eq!(value_to_time(&Value::Int(5)), None);
        assert_eq!(value_to_time(&Value::String("x".to_string())), None);
        assert_eq!(
            value_to_time_delta(&stored_delta(TimeDelta::from_secs(7))),
            Some(TimeDelta::from_secs(7))
        );
        assert_eq!(value_to_time_delta(&Value::Bool(true)), None);
    }

    #[test]
    fn compute_lifetime_cases() {
        let wall = now();
        // A lifetime with no expiration is corrupt, so it is dropped.
        assert_eq!(
            compute_lifetime(TimeDelta::from_secs(5), Time::default(), wall),
            TimeDelta::ZERO
        );
        // No expiration: no lifetime.
        assert_eq!(
            compute_lifetime(TimeDelta::ZERO, Time::default(), wall),
            TimeDelta::ZERO
        );
        // A stored lifetime is used as it is.
        assert_eq!(
            compute_lifetime(
                TimeDelta::from_secs(5),
                wall + TimeDelta::from_days(1),
                wall
            ),
            TimeDelta::from_secs(5)
        );
        // Without a lifetime, the time left until expiry is used.
        assert_eq!(
            compute_lifetime(TimeDelta::ZERO, wall + TimeDelta::from_hours(2), wall),
            TimeDelta::from_hours(2)
        );
        // An expiry in the past gives one microsecond.
        assert_eq!(
            compute_lifetime(TimeDelta::ZERO, wall - TimeDelta::from_hours(2), wall),
            TimeDelta::from_micros(1)
        );
    }

    #[test]
    fn should_remove_setting_cases() {
        let opts = options();
        let future = now() + TimeDelta::from_hours(1);
        let past = now() - TimeDelta::from_hours(1);
        // A missing or unknown model is always removed.
        assert!(should_remove_setting(future, None, &opts));
        // An expiry in the past is removed.
        assert!(should_remove_setting(
            past,
            Some(SessionModel::Durable),
            &opts
        ));
        // A null expiry is never removed for expiry.
        assert!(!should_remove_setting(
            Time::default(),
            Some(SessionModel::Durable),
            &opts
        ));
        // A user-session setting is kept only when the session is restored.
        assert!(should_remove_setting(
            future,
            Some(SessionModel::UserSession),
            &opts
        ));
        let restored = ReadOptions {
            restore_session: true,
            ..opts
        };
        assert!(!should_remove_setting(
            future,
            Some(SessionModel::UserSession),
            &restored
        ));
        assert!(should_remove_setting(
            future,
            Some(SessionModel::OneTime),
            &opts
        ));
        // An off-the-record profile keeps everything that is not expired.
        let otr = ReadOptions {
            off_the_record: true,
            ..opts
        };
        assert!(!should_remove_setting(
            future,
            Some(SessionModel::OneTime),
            &otr
        ));
        // An actively expiring type ignores the expiry date.
        let active = ReadOptions {
            type_expires_actively: true,
            ..opts
        };
        assert!(!should_remove_setting(
            past,
            Some(SessionModel::Durable),
            &active
        ));
    }

    #[test]
    fn non_canonical_key_moves_to_canonical_key() {
        let dict = pref(&[("A.com|*", entry(&[("setting", Value::Int(1))]))]);
        let outcome = read_settings(&TestCodec, &dict, &options());
        assert_eq!(outcome.rules.len(), 1);
        assert_eq!(outcome.rules[0].primary_pattern, "A.com");
        assert_eq!(
            outcome.edits,
            vec![PrefEdit::Rekey {
                from: "A.com|*".to_string(),
                to: "a.com|*".to_string(),
            }]
        );
        let mut applied = dict.clone();
        apply_edits(&mut applied, &outcome.edits);
        assert_eq!(
            applied,
            pref(&[("a.com|*", entry(&[("setting", Value::Int(1))]))])
        );
    }

    #[test]
    fn non_canonical_key_is_dropped_when_canonical_key_exists() {
        let dict = pref(&[
            ("A.com|*", entry(&[("setting", Value::Int(1))])),
            ("a.com|*", entry(&[("setting", Value::Int(2))])),
        ]);
        let outcome = read_settings(&TestCodec, &dict, &options());
        assert_eq!(outcome.rules.len(), 1);
        assert_eq!(outcome.rules[0].primary_pattern, "a.com");
        assert_eq!(outcome.rules[0].value, Value::Int(2));
        assert_eq!(
            outcome.edits,
            vec![PrefEdit::RemoveEntry("A.com|*".to_string())]
        );
    }

    #[test]
    fn non_dict_entry_is_still_rekeyed() {
        // The C++ queues the re-key before it checks that the entry is a dict.
        let dict = pref(&[("C.com|*", Value::Int(5))]);
        let outcome = read_settings(&TestCodec, &dict, &options());
        assert!(outcome.rules.is_empty());
        assert_eq!(
            outcome.edits,
            vec![PrefEdit::Rekey {
                from: "C.com|*".to_string(),
                to: "c.com|*".to_string(),
            }]
        );
    }

    #[test]
    fn invalid_key_and_missing_setting_are_skipped() {
        let dict = pref(&[
            ("|*", entry(&[("setting", Value::Int(1))])),
            ("b.com|*", entry(&[("last_used", stored_time(now()))])),
        ]);
        let outcome = read_settings(&TestCodec, &dict, &options());
        assert!(outcome.rules.is_empty());
        assert!(outcome.edits.is_empty());
    }

    #[test]
    fn expired_entries_are_removed() {
        let dict = pref(&[(
            "a.com|*",
            entry(&[
                ("setting", Value::Int(1)),
                ("expiration", stored_time(now() - TimeDelta::from_secs(1))),
            ]),
        )]);
        let outcome = read_settings(&TestCodec, &dict, &options());
        assert!(outcome.rules.is_empty());
        assert_eq!(
            outcome.edits,
            vec![PrefEdit::RemoveEntry("a.com|*".to_string())]
        );
    }

    #[test]
    fn expired_actively_expiring_type_keeps_entry_with_one_microsecond_lifetime() {
        let dict = pref(&[(
            "a.com|*",
            entry(&[
                ("setting", Value::Int(1)),
                ("expiration", stored_time(now() - TimeDelta::from_hours(1))),
            ]),
        )]);
        let opts = ReadOptions {
            type_expires_actively: true,
            ..options()
        };
        let outcome = read_settings(&TestCodec, &dict, &opts);
        assert_eq!(outcome.rules.len(), 1);
        assert_eq!(outcome.rules[0].lifetime, TimeDelta::from_micros(1));
        assert!(outcome.edits.is_empty());
    }

    #[test]
    fn unknown_and_user_session_models_are_removed_without_restore() {
        let dict = pref(&[
            (
                "a.com|*",
                entry(&[("setting", Value::Int(1)), ("model", Value::Int(0))]),
            ),
            (
                "b.com|*",
                entry(&[("setting", Value::Int(1)), ("model", Value::Int(1))]),
            ),
            (
                "c.com|*",
                entry(&[("setting", Value::Int(1)), ("model", Value::Int(2))]),
            ),
            (
                "d.com|*",
                entry(&[("setting", Value::Int(1)), ("model", Value::Int(3))]),
            ),
        ]);
        let outcome = read_settings(&TestCodec, &dict, &options());
        let primaries: Vec<_> = outcome
            .rules
            .iter()
            .map(|rule| rule.primary_pattern.as_str())
            .collect();
        assert_eq!(primaries, vec!["a.com"]);
        assert_eq!(
            outcome.edits,
            vec![
                PrefEdit::RemoveEntry("b.com|*".to_string()),
                PrefEdit::RemoveEntry("c.com|*".to_string()),
                PrefEdit::RemoveEntry("d.com|*".to_string()),
            ]
        );

        let restored = ReadOptions {
            restore_session: true,
            ..options()
        };
        let outcome = read_settings(&TestCodec, &dict, &restored);
        let primaries: Vec<_> = outcome
            .rules
            .iter()
            .map(|rule| rule.primary_pattern.as_str())
            .collect();
        // OneTime (3) is removed without restore, and it is kept with restore.
        assert_eq!(primaries, vec!["a.com", "b.com", "d.com"]);
        assert_eq!(
            outcome.edits,
            vec![PrefEdit::RemoveEntry("c.com|*".to_string())]
        );
    }

    #[test]
    fn related_website_sets_decision_removes_entry() {
        let dict = pref(&[(
            "a.com|*",
            entry(&[
                ("setting", Value::Int(1)),
                ("decided_by_related_website_sets", Value::Bool(true)),
            ]),
        )]);
        let outcome = read_settings(&TestCodec, &dict, &options());
        assert!(outcome.rules.is_empty());
        assert_eq!(
            outcome.edits,
            vec![PrefEdit::RemoveEntry("a.com|*".to_string())]
        );
    }

    #[test]
    fn old_last_used_is_cleared_and_recent_one_is_kept() {
        let dict = pref(&[
            (
                "a.com|*",
                entry(&[
                    ("setting", Value::Int(1)),
                    ("last_used", stored_time(now() - TimeDelta::from_hours(25))),
                ]),
            ),
            (
                "b.com|*",
                entry(&[
                    ("setting", Value::Int(1)),
                    ("last_used", stored_time(now() - TimeDelta::from_hours(23))),
                ]),
            ),
        ]);
        let outcome = read_settings(&TestCodec, &dict, &options());
        assert_eq!(outcome.rules.len(), 2);
        assert_eq!(outcome.rules[0].last_used, Time::default());
        assert_eq!(
            outcome.rules[1].last_used,
            now() - TimeDelta::from_hours(23)
        );
        assert_eq!(
            outcome.edits,
            vec![PrefEdit::RemoveEntryKey {
                pattern: "a.com|*".to_string(),
                key: "last_used",
            }]
        );
        let mut applied = dict.clone();
        apply_edits(&mut applied, &outcome.edits);
        assert_eq!(
            applied.get("a.com|*"),
            Some(&entry(&[("setting", Value::Int(1))]))
        );
    }

    #[test]
    fn normal_profile_reads_all_metadata() {
        let expiration = now() + TimeDelta::from_hours(1);
        let dict = pref(&[(
            "a.com|*",
            entry(&[
                ("setting", Value::Int(1)),
                (
                    "last_modified",
                    stored_time(now() - TimeDelta::from_days(2)),
                ),
                ("last_visit", stored_time(now() - TimeDelta::from_hours(3))),
                ("expiration", stored_time(expiration)),
                ("lifetime", stored_delta(TimeDelta::from_hours(1))),
                ("model", Value::Int(0)),
                ("autorevocation_bypassed_by_user", Value::Bool(true)),
            ]),
        )]);
        let outcome = read_settings(&TestCodec, &dict, &options());
        assert_eq!(outcome.rules.len(), 1);
        let rule = &outcome.rules[0];
        assert_eq!(rule.last_modified, now() - TimeDelta::from_days(2));
        assert_eq!(rule.last_visited, now() - TimeDelta::from_hours(3));
        assert_eq!(rule.last_used, Time::default());
        assert!(rule.autorevocation_bypassed_by_user);
        assert_eq!(rule.expiration, expiration);
        assert_eq!(rule.lifetime, TimeDelta::from_hours(1));
        assert_eq!(rule.session_model, SessionModel::Durable);
        assert!(outcome.edits.is_empty());
    }

    #[test]
    fn off_the_record_skips_timestamps_and_edits() {
        let dict = pref(&[(
            "A.com|*",
            entry(&[
                ("setting", Value::Int(1)),
                (
                    "last_modified",
                    stored_time(now() - TimeDelta::from_days(2)),
                ),
                ("last_used", stored_time(now() - TimeDelta::from_hours(25))),
                ("last_visit", stored_time(now() - TimeDelta::from_hours(3))),
                ("autorevocation_bypassed_by_user", Value::Bool(true)),
            ]),
        )]);
        let otr = ReadOptions {
            off_the_record: true,
            ..options()
        };
        let outcome = read_settings(&TestCodec, &dict, &otr);
        assert_eq!(outcome.rules.len(), 1);
        let rule = &outcome.rules[0];
        assert_eq!(rule.primary_pattern, "A.com");
        assert_eq!(rule.last_modified, Time::default());
        assert_eq!(rule.last_used, Time::default());
        assert_eq!(rule.last_visited, Time::default());
        assert!(!rule.autorevocation_bypassed_by_user);
        assert!(outcome.edits.is_empty());
    }

    #[test]
    fn expired_non_canonical_entry_ends_as_null_under_canonical_key() {
        // Both edits are queued: the entry is removed, and then re-keyed. The
        // re-key finds nothing and stores Null, which is what the C++ does.
        let dict = pref(&[(
            "A.com|*",
            entry(&[
                ("setting", Value::Int(1)),
                ("expiration", stored_time(now() - TimeDelta::from_secs(1))),
            ]),
        )]);
        let outcome = read_settings(&TestCodec, &dict, &options());
        assert!(outcome.rules.is_empty());
        assert_eq!(
            outcome.edits,
            vec![
                PrefEdit::RemoveEntry("A.com|*".to_string()),
                PrefEdit::Rekey {
                    from: "A.com|*".to_string(),
                    to: "a.com|*".to_string(),
                },
            ]
        );
        let mut applied = dict.clone();
        apply_edits(&mut applied, &outcome.edits);
        assert_eq!(applied, pref(&[("a.com|*", Value::Null)]));
    }
}
