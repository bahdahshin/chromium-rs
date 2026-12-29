// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content_settings_pref.{h,cc}`: the class [`ContentSettingsPref`],
//! which keeps the settings of one content type that are stored in one pref,
//! and the logic that reads one pref dictionary. [`read_settings`] decides
//! which rules are loaded, which entries are removed, and which entries are
//! re-keyed to their canonical pattern. The class applies those changes to the
//! pref through [`PrefStore`], and [`apply_edits`] does the same on a plain
//! [`Dict`].
//!
//! The class is generic over its pref ([`PrefStore`]), its rule map
//! ([`ValueMap`]) and its pattern parser ([`PatternCodec`]), because the
//! `PrefService`, `OriginValueMap` and `ContentSettingsPattern` it uses are
//! not in this crate.

use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use chromium_base::strings::string_to_int;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::value::{Dict, Value};

use crate::provider::{PatternMatch, Rule};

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

/// `content_settings::mojom::SessionModel`, from the mojom types. Its numbers
/// are stored on disk. The value 2 was removed and is not a known value.
pub use chromium_mojom::components::content_settings::core::common::content_settings_enums::SessionModel;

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
    SessionModel::from_i32(stored)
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
        SessionModel::DURABLE => false,
        SessionModel::USER_SESSION | SessionModel::ONE_TIME => !options.restore_session,
    }
}

/// `ParsePatternString` and `CreatePatternString`. Patterns are parsed from
/// the key of a pref entry, which is a pair of pattern strings.
pub trait PatternCodec {
    /// The pattern type. This crate does not parse patterns itself.
    type Pattern: PartialEq + Clone;

    /// Parses a key. `None` means that either pattern is invalid.
    fn parse(&self, text: &str) -> Option<(Self::Pattern, Self::Pattern)>;

    /// The canonical key for a pair of patterns.
    fn canonical_string(&self, primary: &Self::Pattern, secondary: &Self::Pattern) -> String;

    /// `ContentSettingsPattern::Wildcard()`.
    fn wildcard(&self) -> Self::Pattern;
}

/// The rules that a [`ValueMap`] iterator yields.
pub type RuleIter<'a, P, M> = Box<dyn Iterator<Item = Rule<P, M>> + 'a>;

/// The observers of a [`ContentSettingsPref`]: called with the two patterns
/// and the content type.
pub type NotifyCallback<P, T> = Box<dyn FnMut(&P, &P, T)>;

/// `PrefService` as the content settings pref uses it: the dictionary of one
/// pref. Writes go through [`PrefStore::update`], which is the
/// `ScopedDictionaryPrefUpdate` of the C++ code.
pub trait PrefStore {
    /// `PrefService::GetDict`: a copy of the stored dictionary.
    fn get_dict(&self) -> Dict;

    /// `ScopedDictionaryPrefUpdate`: applies `edit` to the stored dictionary.
    /// The observers of the pref are told after `edit` returns.
    fn update(&mut self, edit: &mut dyn FnMut(&mut Dict));
}

/// `RuleMetaData`: the metadata of one rule. Only its fields are used here.
pub trait RuleMetadata: Clone {
    /// Builds the metadata of a rule that was read from the pref. This is
    /// `RuleMetaData::set_*` with the values from `stored`.
    fn from_stored<P>(stored: &StoredRule<P>) -> Self;

    fn last_modified(&self) -> Time;
    fn expiration(&self) -> Time;
    fn session_model(&self) -> SessionModel;
    fn last_used(&self) -> Time;
    fn last_visited(&self) -> Time;
    fn lifetime(&self) -> TimeDelta;
    fn autorevocation_bypassed_by_user(&self) -> bool;
}

/// `OriginValueMap`: the in-memory rules of one pref. It keeps the rules of
/// every content type of its pref. The C++ lock is not needed, because the
/// class owns the map and changes it through `&mut self`.
pub trait ValueMap {
    /// The URL type that patterns match against.
    type Url;
    /// `ContentSettingsType`.
    type ContentType: Copy + PartialEq;
    /// `ContentSettingsPattern`.
    type Pattern: PatternMatch<Self::Url>;
    /// `RuleMetaData`.
    type Metadata: RuleMetadata;

    /// `SetValue`. Returns false when the map does not change.
    fn set_value(
        &mut self,
        primary_pattern: Self::Pattern,
        secondary_pattern: Self::Pattern,
        content_type: Self::ContentType,
        value: Value,
        metadata: Self::Metadata,
    ) -> bool;

    /// `DeleteValue`. Returns false when there was no such rule.
    fn delete_value(
        &mut self,
        primary_pattern: &Self::Pattern,
        secondary_pattern: &Self::Pattern,
        content_type: Self::ContentType,
    ) -> bool;

    /// `DeleteValues`: removes every rule of `content_type`.
    fn delete_values(&mut self, content_type: Self::ContentType);

    /// `clear`: removes every rule.
    fn clear(&mut self);

    /// `size`: the number of rules.
    fn size(&self) -> usize;

    /// `GetRuleIterator`. `None` when there are no rules of `content_type`.
    fn get_rule_iterator(
        &self,
        content_type: Self::ContentType,
    ) -> Option<RuleIter<'_, Self::Pattern, Self::Metadata>>;

    /// `GetRule`: the rule that matches both URLs, if any.
    fn get_rule(
        &self,
        primary_url: &Self::Url,
        secondary_url: &Self::Url,
        content_type: Self::ContentType,
    ) -> Option<Rule<Self::Pattern, Self::Metadata>>;

    /// `SetClockForTesting`.
    fn set_clock_for_testing(&mut self, clock: Rc<dyn Clock>);
}

/// `base::DefaultClock`: the system clock. Its times are the same as those of
/// `base::Time::Now()` and `base::TimeTicks::Now()`.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultClock;

impl Clock for DefaultClock {
    fn now(&self) -> Time {
        let since_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_micros())
            .unwrap_or(0);
        Time::UNIX_EPOCH + TimeDelta::from_micros(i64::try_from(since_unix).unwrap_or(i64::MAX))
    }

    fn now_ticks(&self) -> TimeTicks {
        static START: OnceLock<Instant> = OnceLock::new();
        let start = START.get_or_init(Instant::now);
        let elapsed = i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX);
        TimeTicks::default() + TimeDelta::from_micros(elapsed)
    }
}

/// `base::TimeToValue`: the microseconds since the Windows epoch, as a string.
pub fn time_to_value(time: Time) -> Value {
    Value::String(time.since_origin().in_micros().to_string())
}

/// `base::TimeDeltaToValue`: the microseconds, as a string.
pub fn time_delta_to_value(delta: TimeDelta) -> Value {
    Value::String(delta.in_micros().to_string())
}

fn is_none(value: &Value) -> bool {
    matches!(value, Value::Null)
}

/// Sets, or with a `None` value clears, the fields of one pattern entry of the
/// pref dictionary. This is `ContentSettingsPref::UpdatePref`.
fn update_pattern_entry<M: RuleMetadata>(
    dict: &mut Dict,
    pattern_str: String,
    value: &Value,
    metadata: &M,
) {
    // `GetDictionaryWithoutPathExpansion` finds only a dictionary. For a value
    // that is not a dictionary, the C++ code replaces it with an empty one.
    if !is_none(value) && !matches!(dict.get(&pattern_str), Some(Value::Dict(_))) {
        dict.insert(pattern_str.clone(), Value::Dict(Dict::new()));
    }
    let Some(Value::Dict(settings)) = dict.get_mut(&pattern_str) else {
        return;
    };
    if is_none(value) {
        for key in [
            SETTING_KEY,
            LAST_MODIFIED_KEY,
            LAST_USED_KEY,
            LAST_VISIT_KEY,
            EXPIRATION_KEY,
            SESSION_MODEL_KEY,
            LIFETIME_KEY,
            DECIDED_BY_RELATED_WEBSITE_SETS_KEY,
            AUTOREVOCATION_BYPASSED_BY_USER_KEY,
        ] {
            settings.remove(key);
        }
    } else {
        settings.insert(SETTING_KEY.to_string(), value.clone());
        if metadata.last_modified() != Time::default() {
            settings.insert(
                LAST_MODIFIED_KEY.to_string(),
                time_to_value(metadata.last_modified()),
            );
        }
        if metadata.expiration() != Time::default() {
            settings.insert(
                EXPIRATION_KEY.to_string(),
                time_to_value(metadata.expiration()),
            );
        }
        if metadata.session_model() != SessionModel::DURABLE {
            settings.insert(
                SESSION_MODEL_KEY.to_string(),
                Value::Int(metadata.session_model() as i32),
            );
        }
        if metadata.last_used() != Time::default() {
            settings.insert(
                LAST_USED_KEY.to_string(),
                time_to_value(metadata.last_used()),
            );
        }
        if metadata.last_visited() != Time::default() {
            settings.insert(
                LAST_VISIT_KEY.to_string(),
                time_to_value(metadata.last_visited()),
            );
        }
        if metadata.lifetime() != TimeDelta::ZERO {
            settings.insert(
                LIFETIME_KEY.to_string(),
                time_delta_to_value(metadata.lifetime()),
            );
        }
        if metadata.autorevocation_bypassed_by_user() {
            settings.insert(
                AUTOREVOCATION_BYPASSED_BY_USER_KEY.to_string(),
                Value::Bool(true),
            );
        }
    }
    let empty = settings.is_empty();
    if empty {
        dict.remove(&pattern_str);
    }
}

/// The settings that `ContentSettingsPref` is created with.
#[derive(Clone)]
pub struct PrefSettings<T> {
    /// The content type that the pref stores.
    pub content_type: T,
    /// The profile is off the record.
    pub off_the_record: bool,
    /// The session is restored. User-session settings are kept.
    pub restore_session: bool,
    /// `ShouldTypeExpireActively`. It depends on the feature list, so it is a
    /// closure and not a plain function.
    pub type_expires_actively: Rc<dyn Fn(T) -> bool>,
}

/// `ContentSettingsPref`: the settings of one content type that are stored in
/// one pref. `S` is the pref, `V` is the in-memory rule map and `C` parses the
/// pattern keys of the pref.
///
/// The C++ class also keeps a registrar for the pref and a list of observers.
/// Here the owner calls [`ContentSettingsPref::on_pref_changed`] when the pref
/// changes, and it is given `notify_callback` for the observers.
pub struct ContentSettingsPref<C, S, V>
where
    C: PatternCodec,
    S: PrefStore,
    V: ValueMap<Pattern = C::Pattern>,
{
    content_type: V::ContentType,
    codec: C,
    /// `prefs_`. `None` after [`ContentSettingsPref::on_shutdown`].
    prefs: Option<S>,
    off_the_record: bool,
    restore_session: bool,
    /// Set while this object writes the pref, so that the change is ignored.
    updating_preferences: bool,
    value_map: V,
    off_the_record_value_map: V,
    notify_callback: NotifyCallback<C::Pattern, V::ContentType>,
    type_expires_actively: Rc<dyn Fn(V::ContentType) -> bool>,
    clock: Rc<dyn Clock>,
}

impl<C, S, V> ContentSettingsPref<C, S, V>
where
    C: PatternCodec,
    S: PrefStore,
    V: ValueMap<Pattern = C::Pattern>,
{
    /// `ContentSettingsPref::ContentSettingsPref`. It reads the pref at once,
    /// so `value_map` and `off_the_record_value_map` must be empty.
    /// The clock is `DefaultClock`; the maps should use the same clock.
    pub fn new(
        settings: PrefSettings<V::ContentType>,
        codec: C,
        prefs: S,
        value_map: V,
        off_the_record_value_map: V,
        notify_callback: NotifyCallback<C::Pattern, V::ContentType>,
    ) -> Self {
        let mut pref = Self {
            content_type: settings.content_type,
            codec,
            prefs: Some(prefs),
            off_the_record: settings.off_the_record,
            restore_session: settings.restore_session,
            updating_preferences: false,
            value_map,
            off_the_record_value_map,
            notify_callback,
            type_expires_actively: settings.type_expires_actively,
            clock: Rc::new(DefaultClock),
        };
        pref.read_content_settings_from_pref();
        pref
    }

    /// The options for one read, with the times the read needs.
    fn read_options(&self) -> ReadOptions {
        ReadOptions {
            off_the_record: self.off_the_record,
            restore_session: self.restore_session,
            type_expires_actively: (self.type_expires_actively)(self.content_type),
            now: self.clock.now(),
            wall_now: DefaultClock.now(),
        }
    }

    /// `GetRuleIterator`. `None` when there are no rules.
    pub fn get_rule_iterator(
        &self,
        off_the_record: bool,
    ) -> Option<RuleIter<'_, C::Pattern, V::Metadata>> {
        if off_the_record {
            self.off_the_record_value_map
                .get_rule_iterator(self.content_type)
        } else {
            self.value_map.get_rule_iterator(self.content_type)
        }
    }

    /// `GetRule`: the rule that matches both URLs, from the chosen map.
    pub fn get_rule(
        &self,
        primary_url: &V::Url,
        secondary_url: &V::Url,
        off_the_record: bool,
    ) -> Option<Rule<C::Pattern, V::Metadata>> {
        if off_the_record {
            self.off_the_record_value_map
                .get_rule(primary_url, secondary_url, self.content_type)
        } else {
            self.value_map
                .get_rule(primary_url, secondary_url, self.content_type)
        }
    }

    /// `SetWebsiteSetting`. A `Null` value deletes the rule. Off the record the
    /// rule is kept only in memory; otherwise the pref is written too.
    ///
    /// # Panics
    ///
    /// Panics when the pref is written while the profile is off the record,
    /// which the C++ `CHECK` in `UpdatePref` also forbids.
    pub fn set_website_setting(
        &mut self,
        primary_pattern: C::Pattern,
        secondary_pattern: C::Pattern,
        value: Value,
        metadata: V::Metadata,
    ) {
        let wildcard = self.codec.wildcard();
        debug_assert!(primary_pattern != wildcard || secondary_pattern != wildcard);
        let content_type = self.content_type;
        let map = if self.off_the_record {
            &mut self.off_the_record_value_map
        } else {
            &mut self.value_map
        };
        if is_none(&value) {
            if !map.delete_value(&primary_pattern, &secondary_pattern, content_type) {
                return;
            }
        } else if !map.set_value(
            primary_pattern.clone(),
            secondary_pattern.clone(),
            content_type,
            value.clone(),
            metadata.clone(),
        ) {
            return;
        }
        if !self.off_the_record {
            self.update_pref(&primary_pattern, &secondary_pattern, value, &metadata);
        }
        (self.notify_callback)(&primary_pattern, &secondary_pattern, content_type);
    }

    /// `ClearAllContentSettingsRules`: removes every rule of this content type,
    /// and clears the pref when not off the record.
    pub fn clear_all_content_settings_rules(&mut self) {
        let content_type = self.content_type;
        let map = if self.off_the_record {
            &mut self.off_the_record_value_map
        } else {
            &mut self.value_map
        };
        map.delete_values(content_type);
        if !self.off_the_record {
            self.updating_preferences = true;
            if let Some(prefs) = self.prefs.as_mut() {
                prefs.update(&mut |dict| dict.clear());
            }
            self.updating_preferences = false;
        }
        let wildcard = self.codec.wildcard();
        (self.notify_callback)(&wildcard, &wildcard, content_type);
    }

    /// `OnShutdown`: forgets the pref. Later reads see an empty pref, and
    /// writes do nothing.
    pub fn on_shutdown(&mut self) {
        self.prefs = None;
    }

    /// `GetNumExceptions`: the number of rules in the normal map.
    pub fn get_num_exceptions(&self) -> usize {
        self.value_map.size()
    }

    /// `TryLockForTesting`. The map has no lock, so no other caller can hold
    /// it, and this always succeeds.
    pub fn try_lock_for_testing(&self) -> bool {
        true
    }

    /// `SetClockForTesting`: the clock of this object and of both maps.
    pub fn set_clock_for_testing(&mut self, clock: Rc<dyn Clock>) {
        self.value_map.set_clock_for_testing(clock.clone());
        self.off_the_record_value_map
            .set_clock_for_testing(clock.clone());
        self.clock = clock;
    }

    /// `ReadContentSettingsFromPref`: clears the normal map and loads the
    /// pref into it. Changes made to the pref while reading are not seen as
    /// external changes.
    fn read_content_settings_from_pref(&mut self) {
        self.updating_preferences = true;
        self.value_map.clear();
        let dict = self
            .prefs
            .as_ref()
            .map(PrefStore::get_dict)
            .unwrap_or_default();
        if !dict.is_empty() {
            self.read_settings_from_dictionary(&dict);
        }
        self.updating_preferences = false;
    }

    /// `ReadSettingsFromDictionary`: loads the rules, then applies the edits
    /// to the pref.
    fn read_settings_from_dictionary(&mut self, all_settings: &Dict) {
        let options = self.read_options();
        let outcome = read_settings(&self.codec, all_settings, &options);
        for rule in outcome.rules {
            let metadata = V::Metadata::from_stored(&rule);
            self.value_map.set_value(
                rule.primary_pattern,
                rule.secondary_pattern,
                self.content_type,
                rule.value,
                metadata,
            );
        }
        if !outcome.edits.is_empty() {
            if let Some(prefs) = self.prefs.as_mut() {
                let edits = &outcome.edits;
                prefs.update(&mut |dict| apply_edits(dict, edits));
            }
        }
    }

    /// `OnPrefChanged`: reloads the pref, unless this object is the one that
    /// changed it.
    pub fn on_pref_changed(&mut self) {
        if self.updating_preferences {
            return;
        }
        self.read_content_settings_from_pref();
        let wildcard = self.codec.wildcard();
        (self.notify_callback)(&wildcard, &wildcard, self.content_type);
    }

    /// `UpdatePref`: writes one rule to the pref dictionary.
    ///
    /// # Panics
    ///
    /// Panics when the profile is off the record, like the C++ `CHECK`.
    fn update_pref(
        &mut self,
        primary_pattern: &C::Pattern,
        secondary_pattern: &C::Pattern,
        value: Value,
        metadata: &V::Metadata,
    ) {
        assert!(!self.off_the_record, "UpdatePref while off the record");
        self.updating_preferences = true;
        let codec = &self.codec;
        if let Some(prefs) = self.prefs.as_mut() {
            prefs.update(&mut |dict| {
                let pattern_str = codec.canonical_string(primary_pattern, secondary_pattern);
                update_pattern_entry(dict, pattern_str, &value, metadata);
            });
        }
        self.updating_preferences = false;
    }

    /// `AssertLockNotHeld`. The C++ check is that the map lock is free. The
    /// borrow checker already stops this object from using the map while
    /// `update_pref` runs, so nothing is needed here.
    pub fn assert_lock_not_held(&self) {}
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
        // The C++ `SetExpirationAndLifetime` CHECKs that the expiration is null
        // exactly when the lifetime is zero, and that the lifetime is not
        // negative. An entry that breaks this is not loaded, so that reading
        // stored data never panics.
        if expiration.is_null() != (lifetime == TimeDelta::ZERO) || lifetime < TimeDelta::ZERO {
            continue;
        }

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

/// `PermissionSettingsRegistry::Get(type)` with the delegate's `FromValue`
/// and `IsValid`. This crate has no permission registry, so the lookup is a
/// trait.
pub trait PermissionValidity<T> {
    /// `None` when `content_type` has no permission info. Otherwise whether
    /// `value` converts to a setting of that type, and the setting is valid.
    fn permission_accepts(&self, content_type: T, value: &Value) -> Option<bool>;
}

/// `IsValueAllowedForType`. A content type without permission info accepts
/// any dictionary. The C++ uses it only in `DCHECK`s.
pub fn is_value_allowed_for_type<T, R: PermissionValidity<T>>(
    registry: &R,
    value: &Value,
    content_type: T,
) -> bool {
    match registry.permission_accepts(content_type, value) {
        Some(allowed) => allowed,
        None => matches!(value, Value::Dict(_)),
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

        fn wildcard(&self) -> String {
            "*".to_string()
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
        assert_eq!(SessionModel::from_i32(0), Some(SessionModel::DURABLE));
        assert_eq!(SessionModel::from_i32(1), Some(SessionModel::USER_SESSION));
        // 2 was removed from the enum.
        assert_eq!(SessionModel::from_i32(2), None);
        assert_eq!(SessionModel::from_i32(3), Some(SessionModel::ONE_TIME));
        assert_eq!(SessionModel::from_i32(4), None);
        assert_eq!(SessionModel::from_i32(-1), None);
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
            Some(SessionModel::DURABLE),
            &opts
        ));
        // A null expiry is never removed for expiry.
        assert!(!should_remove_setting(
            Time::default(),
            Some(SessionModel::DURABLE),
            &opts
        ));
        // A user-session setting is kept only when the session is restored.
        assert!(should_remove_setting(
            future,
            Some(SessionModel::USER_SESSION),
            &opts
        ));
        let restored = ReadOptions {
            restore_session: true,
            ..opts
        };
        assert!(!should_remove_setting(
            future,
            Some(SessionModel::USER_SESSION),
            &restored
        ));
        assert!(should_remove_setting(
            future,
            Some(SessionModel::ONE_TIME),
            &opts
        ));
        // An off-the-record profile keeps everything that is not expired.
        let otr = ReadOptions {
            off_the_record: true,
            ..opts
        };
        assert!(!should_remove_setting(
            future,
            Some(SessionModel::ONE_TIME),
            &otr
        ));
        // An actively expiring type ignores the expiry date.
        let active = ReadOptions {
            type_expires_actively: true,
            ..opts
        };
        assert!(!should_remove_setting(
            past,
            Some(SessionModel::DURABLE),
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
        assert_eq!(rule.session_model, SessionModel::DURABLE);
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
    fn inconsistent_lifetime_is_not_loaded() {
        // An expiration that is now gives a zero lifetime. A stored negative
        // lifetime is also inconsistent. Neither entry is loaded, and neither
        // panics.
        let dict = pref(&[
            (
                "a.com|*",
                entry(&[
                    ("setting", Value::Int(1)),
                    ("expiration", stored_time(now())),
                ]),
            ),
            (
                "b.com|*",
                entry(&[
                    ("setting", Value::Int(1)),
                    ("expiration", stored_time(now() + TimeDelta::from_hours(1))),
                    ("lifetime", stored_delta(TimeDelta::from_micros(-5))),
                ]),
            ),
            (
                "c.com|*",
                entry(&[
                    ("setting", Value::Int(1)),
                    ("expiration", stored_time(now() + TimeDelta::from_hours(1))),
                ]),
            ),
        ]);
        let outcome = read_settings(&TestCodec, &dict, &options());
        let keys: Vec<String> = outcome
            .rules
            .iter()
            .map(|rule| rule.primary_pattern.clone())
            .collect();
        assert_eq!(keys, vec!["c.com".to_string()]);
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

#[cfg(test)]
#[allow(clippy::indexing_slicing)]
mod class_tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use chromium_base::time::{TestClock, Time, TimeDelta};
    use chromium_base::value::{Dict, Value};

    use super::*;

    type Log = Rc<RefCell<Vec<(String, String)>>>;

    /// A codec for keys like "a.com|*". Both halves must be non-empty.
    struct Codec;

    impl PatternCodec for Codec {
        type Pattern = String;

        fn parse(&self, text: &str) -> Option<(String, String)> {
            let (primary, secondary) = text.split_once('|')?;
            if primary.is_empty() || secondary.is_empty() {
                return None;
            }
            Some((primary.to_string(), secondary.to_string()))
        }

        fn canonical_string(&self, primary: &String, secondary: &String) -> String {
            format!("{primary}|{secondary}")
        }

        fn wildcard(&self) -> String {
            "*".to_string()
        }
    }

    impl PatternMatch<String> for String {
        fn matches(&self, url: &String) -> bool {
            self == url
        }
    }

    #[derive(Clone, Debug, PartialEq)]
    struct Meta {
        last_modified: Time,
        expiration: Time,
        session_model: SessionModel,
        last_used: Time,
        last_visited: Time,
        lifetime: TimeDelta,
        autorevocation: bool,
    }

    impl Meta {
        fn durable() -> Self {
            Self {
                last_modified: Time::default(),
                expiration: Time::default(),
                session_model: SessionModel::DURABLE,
                last_used: Time::default(),
                last_visited: Time::default(),
                lifetime: TimeDelta::ZERO,
                autorevocation: false,
            }
        }
    }

    impl RuleMetadata for Meta {
        fn from_stored<P>(stored: &StoredRule<P>) -> Self {
            Self {
                last_modified: stored.last_modified,
                expiration: stored.expiration,
                session_model: stored.session_model,
                last_used: stored.last_used,
                last_visited: stored.last_visited,
                lifetime: stored.lifetime,
                autorevocation: stored.autorevocation_bypassed_by_user,
            }
        }

        fn last_modified(&self) -> Time {
            self.last_modified
        }
        fn expiration(&self) -> Time {
            self.expiration
        }
        fn session_model(&self) -> SessionModel {
            self.session_model
        }
        fn last_used(&self) -> Time {
            self.last_used
        }
        fn last_visited(&self) -> Time {
            self.last_visited
        }
        fn lifetime(&self) -> TimeDelta {
            self.lifetime
        }
        fn autorevocation_bypassed_by_user(&self) -> bool {
            self.autorevocation
        }
    }

    /// The rules of one pref, keyed by the two pattern strings.
    #[derive(Default)]
    struct Map {
        rules: BTreeMap<(String, String), (Value, Meta)>,
    }

    impl ValueMap for Map {
        type Url = String;
        type ContentType = ();
        type Pattern = String;
        type Metadata = Meta;

        fn set_value(
            &mut self,
            primary_pattern: String,
            secondary_pattern: String,
            _content_type: (),
            value: Value,
            metadata: Meta,
        ) -> bool {
            self.rules
                .insert((primary_pattern, secondary_pattern), (value, metadata));
            true
        }

        fn delete_value(&mut self, primary: &String, secondary: &String, _: ()) -> bool {
            self.rules
                .remove(&(primary.clone(), secondary.clone()))
                .is_some()
        }

        fn delete_values(&mut self, _content_type: ()) {
            self.rules.clear();
        }

        fn clear(&mut self) {
            self.rules.clear();
        }

        fn size(&self) -> usize {
            self.rules.len()
        }

        fn get_rule_iterator(
            &self,
            _content_type: (),
        ) -> Option<Box<dyn Iterator<Item = Rule<String, Meta>> + '_>> {
            if self.rules.is_empty() {
                return None;
            }
            let rules: Vec<_> = self
                .rules
                .iter()
                .map(|((primary, secondary), (value, metadata))| Rule {
                    primary_pattern: primary.clone(),
                    secondary_pattern: secondary.clone(),
                    value: value.clone(),
                    metadata: metadata.clone(),
                })
                .collect();
            Some(Box::new(rules.into_iter()))
        }

        fn get_rule(
            &self,
            primary_url: &String,
            secondary_url: &String,
            _: (),
        ) -> Option<Rule<String, Meta>> {
            self.get_rule_iterator(())?.find(|rule| {
                rule.primary_pattern.matches(primary_url)
                    && rule.secondary_pattern.matches(secondary_url)
            })
        }

        fn set_clock_for_testing(&mut self, _clock: Rc<dyn Clock>) {}
    }

    /// The pref dictionary, shared with the test so that it can be read.
    #[derive(Clone)]
    struct Store(Rc<RefCell<Dict>>);

    impl PrefStore for Store {
        fn get_dict(&self) -> Dict {
            self.0.borrow().clone()
        }

        fn update(&mut self, edit: &mut dyn FnMut(&mut Dict)) {
            edit(&mut self.0.borrow_mut());
        }
    }

    fn settings(off_the_record: bool) -> PrefSettings<()> {
        PrefSettings {
            content_type: (),
            off_the_record,
            restore_session: false,
            type_expires_actively: Rc::new(|_| false),
        }
    }

    struct Fixture {
        pref: ContentSettingsPref<Codec, Store, Map>,
        dict: Rc<RefCell<Dict>>,
        log: Log,
    }

    fn fixture(initial: Dict, off_the_record: bool) -> Fixture {
        let dict = Rc::new(RefCell::new(initial));
        let log: Log = Rc::new(RefCell::new(Vec::new()));
        let notify_log = log.clone();
        let pref = ContentSettingsPref::new(
            settings(off_the_record),
            Codec,
            Store(dict.clone()),
            Map::default(),
            Map::default(),
            Box::new(move |primary, secondary, _| {
                notify_log
                    .borrow_mut()
                    .push((primary.clone(), secondary.clone()));
            }),
        );
        Fixture { pref, dict, log }
    }

    fn setting_entry(value: i32) -> Value {
        Value::Dict(BTreeMap::from([("setting".to_string(), Value::Int(value))]))
    }

    #[test]
    fn constructor_reads_the_pref() {
        let initial = BTreeMap::from([("a.com|*".to_string(), setting_entry(1))]);
        let fixture = fixture(initial, false);
        assert_eq!(fixture.pref.get_num_exceptions(), 1);
        let rule = fixture
            .pref
            .get_rule(&"a.com".to_string(), &"*".to_string(), false);
        assert_eq!(rule.map(|rule| rule.value), Some(Value::Int(1)));
        assert!(fixture.log.borrow().is_empty());
    }

    #[test]
    fn set_website_setting_writes_the_pref_and_notifies() {
        let mut fixture = fixture(BTreeMap::new(), false);
        fixture.pref.set_website_setting(
            "b.com".to_string(),
            "*".to_string(),
            Value::Int(2),
            Meta::durable(),
        );
        assert_eq!(fixture.pref.get_num_exceptions(), 1);
        assert_eq!(
            fixture.dict.borrow().get("b.com|*"),
            Some(&setting_entry(2))
        );
        assert_eq!(
            fixture.log.borrow().as_slice(),
            [("b.com".to_string(), "*".to_string())]
        );
    }

    #[test]
    fn off_the_record_keeps_the_rule_out_of_the_pref() {
        let mut fixture = fixture(BTreeMap::new(), true);
        fixture.pref.set_website_setting(
            "b.com".to_string(),
            "*".to_string(),
            Value::Int(2),
            Meta::durable(),
        );
        assert!(fixture.dict.borrow().is_empty());
        assert!(fixture
            .pref
            .get_rule(&"b.com".to_string(), &"*".to_string(), true)
            .is_some());
        assert!(fixture
            .pref
            .get_rule(&"b.com".to_string(), &"*".to_string(), false)
            .is_none());
    }

    #[test]
    fn null_value_deletes_the_entry() {
        let initial = BTreeMap::from([("a.com|*".to_string(), setting_entry(1))]);
        let mut fixture = fixture(initial, false);
        fixture.pref.set_website_setting(
            "a.com".to_string(),
            "*".to_string(),
            Value::Null,
            Meta::durable(),
        );
        assert!(fixture.dict.borrow().is_empty());
        assert_eq!(fixture.pref.get_num_exceptions(), 0);
    }

    #[test]
    fn metadata_is_written_only_when_set() {
        let mut fixture = fixture(BTreeMap::new(), false);
        let meta = Meta {
            session_model: SessionModel::USER_SESSION,
            autorevocation: true,
            lifetime: TimeDelta::from_secs(5),
            ..Meta::durable()
        };
        fixture
            .pref
            .set_website_setting("c.com".to_string(), "*".to_string(), Value::Int(3), meta);
        let dict = fixture.dict.borrow();
        let Some(Value::Dict(entry)) = dict.get("c.com|*") else {
            panic!("missing entry");
        };
        assert_eq!(entry.get("model"), Some(&Value::Int(1)));
        assert_eq!(
            entry.get("autorevocation_bypassed_by_user"),
            Some(&Value::Bool(true))
        );
        assert_eq!(
            entry.get("lifetime"),
            Some(&Value::String("5000000".to_string()))
        );
        assert!(!entry.contains_key("last_modified"));
        assert!(!entry.contains_key("expiration"));
    }

    #[test]
    fn set_website_setting_replaces_a_non_dict_entry() {
        let mut initial = BTreeMap::new();
        initial.insert("c.com|*".to_string(), Value::String("junk".to_string()));
        let mut fixture = fixture(initial, false);
        fixture.pref.set_website_setting(
            "c.com".to_string(),
            "*".to_string(),
            Value::Int(3),
            Meta::durable(),
        );
        let dict = fixture.dict.borrow();
        let Some(Value::Dict(entry)) = dict.get("c.com|*") else {
            panic!("the entry should be a dictionary");
        };
        assert_eq!(entry.get("setting"), Some(&Value::Int(3)));
    }

    #[test]
    fn clear_all_empties_map_and_pref() {
        let initial = BTreeMap::from([("a.com|*".to_string(), setting_entry(1))]);
        let mut fixture = fixture(initial, false);
        fixture.pref.clear_all_content_settings_rules();
        assert!(fixture.dict.borrow().is_empty());
        assert_eq!(fixture.pref.get_num_exceptions(), 0);
        assert_eq!(
            fixture.log.borrow().as_slice(),
            [("*".to_string(), "*".to_string())]
        );
    }

    #[test]
    fn on_pref_changed_reloads_and_notifies() {
        let mut fixture = fixture(BTreeMap::new(), false);
        fixture
            .dict
            .borrow_mut()
            .insert("d.com|*".to_string(), setting_entry(4));
        fixture.pref.on_pref_changed();
        assert_eq!(fixture.pref.get_num_exceptions(), 1);
        assert_eq!(fixture.log.borrow().len(), 1);
    }

    #[test]
    fn shutdown_makes_writes_do_nothing_to_the_pref() {
        let mut fixture = fixture(BTreeMap::new(), false);
        fixture.pref.on_shutdown();
        fixture.pref.set_website_setting(
            "e.com".to_string(),
            "*".to_string(),
            Value::Int(1),
            Meta::durable(),
        );
        assert!(fixture.dict.borrow().is_empty());
        assert_eq!(fixture.pref.get_num_exceptions(), 1);
    }

    #[test]
    fn set_clock_for_testing_does_not_panic_and_try_lock_succeeds() {
        let mut fixture = fixture(BTreeMap::new(), false);
        let clock = TestClock::default();
        fixture.pref.set_clock_for_testing(Rc::new(clock));
        assert!(fixture.pref.try_lock_for_testing());
        fixture.pref.assert_lock_not_held();
    }

    #[test]
    fn default_clock_is_after_the_epoch() {
        assert!(DefaultClock.now() > Time::UNIX_EPOCH);
        assert!(DefaultClock.now_ticks() >= TimeTicks::default());
    }

    struct Permissions;

    impl PermissionValidity<u8> for Permissions {
        fn permission_accepts(&self, content_type: u8, value: &Value) -> Option<bool> {
            match content_type {
                0 => None,
                1 => Some(value.as_int().is_some_and(|n| (0..=2).contains(&n))),
                _ => Some(false),
            }
        }
    }

    #[test]
    fn is_value_allowed_for_type_cases() {
        // No permission info: only dictionaries are allowed.
        assert!(is_value_allowed_for_type(
            &Permissions,
            &Value::Dict(Dict::new()),
            0
        ));
        assert!(!is_value_allowed_for_type(&Permissions, &Value::Int(1), 0));
        // With permission info: the delegate decides.
        assert!(is_value_allowed_for_type(&Permissions, &Value::Int(2), 1));
        assert!(!is_value_allowed_for_type(&Permissions, &Value::Int(3), 1));
        assert!(!is_value_allowed_for_type(
            &Permissions,
            &Value::Dict(Dict::new()),
            2
        ));
    }
}
