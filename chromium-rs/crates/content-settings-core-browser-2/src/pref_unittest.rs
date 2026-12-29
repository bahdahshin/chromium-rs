// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content_settings_pref_unittest.cc`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use chromium_mojom::components::content_settings::core::common::content_settings_enums::SessionModel;
use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;
use components_bookmarks_s1::content_settings_metadata::RuleMetaData;
use components_content_settings_s1::content_settings::ContentSetting;
use components_content_settings_s1::content_settings_pattern::ContentSettingsPattern;

use crate::pref::{ContentSettingsPref, PrefSettings};
use crate::pref_provider::PatternPairCodec;
use crate::test_support::{DictStore, OriginValueMap};

const TEST_PATTERN_CANONICAL_ALPHA: &str = "https://alpha.com,*";
const TEST_PATTERN_NON_CANONICAL_ALPHA1: &str = "https://%61lpha.com,*";
const TEST_PATTERN_NON_CANONICAL_ALPHA2: &str = "https://alph%61.com,*";
const TEST_PATTERN_CANONICAL_BETA: &str = "https://beta.com,*";
const TEST_PATTERN_NON_CANONICAL_BETA: &str = "https://bet%61.com,*";
const TEST_PATTERN_CANONICAL_GAMMA: &str = "https://gamma.com,*";
const TEST_PATTERN_CANONICAL_DELTA: &str = "https://delta.com,*";

const SETTING_KEY: &str = "setting";
const TAG_KEY: &str = "tag";
const LAST_MODIFIED_KEY: &str = "last_modified";
const EXPIRATION_KEY: &str = "expiration";
const SESSION_MODEL_KEY: &str = "model";
const DECIDED_BY_RELATED_WEBSITE_SETS: &str = "decided_by_related_website_sets";

type TestPref = ContentSettingsPref<PatternPairCodec, DictStore, OriginValueMap>;

fn obj(entries: &[(&str, Value)]) -> Value {
    Value::Dict(
        entries
            .iter()
            .map(|(key, value)| ((*key).to_string(), value.clone()))
            .collect(),
    )
}

fn string(text: &str) -> Value {
    Value::String(text.to_string())
}

/// `CreateDummyContentSettingValue`: a dictionary with a setting tagged with
/// `tag`.
fn create_dummy_content_setting_value(
    tag: &str,
    expired: bool,
    session_model: SessionModel,
    decided_by_related_website_sets: bool,
) -> Value {
    obj(&[
        (SETTING_KEY, obj(&[(TAG_KEY, string(tag))])),
        (LAST_MODIFIED_KEY, string("13189876543210000")),
        (
            EXPIRATION_KEY,
            string(if expired { "13189876543210001" } else { "0" }),
        ),
        (SESSION_MODEL_KEY, Value::Int(session_model as i32)),
        (
            DECIDED_BY_RELATED_WEBSITE_SETS,
            Value::Bool(decided_by_related_website_sets),
        ),
    ])
}

/// The tag of a setting dictionary, or the empty string.
fn tag_of_setting(setting: &Value) -> String {
    match setting {
        Value::Dict(dict) => match dict.get(TAG_KEY) {
            Some(Value::String(tag)) => tag.clone(),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

/// The tag of a pref value, read through its `setting` key.
fn tag_of_value(pref_value: &Value) -> String {
    match pref_value {
        Value::Dict(dict) => dict
            .get(SETTING_KEY)
            .map(tag_of_setting)
            .unwrap_or_default(),
        _ => String::new(),
    }
}

struct Fixture {
    dict: Rc<RefCell<Dict>>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            dict: Rc::new(RefCell::new(Dict::new())),
        }
    }

    fn set_pref_dict(&self, dict: Dict) {
        *self.dict.borrow_mut() = dict;
    }

    fn pref_dict(&self) -> Dict {
        self.dict.borrow().clone()
    }

    fn create(&self, content_type: ContentSettingsType) -> TestPref {
        self.create_with(content_type, false, false)
    }

    fn create_with(
        &self,
        content_type: ContentSettingsType,
        off_the_record: bool,
        restore_session: bool,
    ) -> TestPref {
        ContentSettingsPref::new(
            PrefSettings {
                content_type,
                off_the_record,
                restore_session,
                type_expires_actively: Rc::new(|_| false),
            },
            PatternPairCodec,
            DictStore(self.dict.clone()),
            OriginValueMap::default(),
            OriginValueMap::default(),
            Box::new(|_, _, _| {}),
        )
    }
}

/// The dictionary `{ key: value }`.
fn one_entry(key: &str, value: Value) -> Dict {
    BTreeMap::from([(key.to_string(), value)])
}

/// `{ key: { setting: setting } }`.
fn setting_entry(key: &str, setting: i32) -> Dict {
    one_entry(key, obj(&[(SETTING_KEY, Value::Int(setting))]))
}

fn rule_pairs(pref: &TestPref) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    if let Some(rules) = pref.get_rule_iterator(false) {
        for rule in rules {
            pairs.push((
                format!("{},{}", rule.primary_pattern, rule.secondary_pattern),
                tag_of_setting(&rule.value),
            ));
        }
    }
    pairs
}

fn sorted(mut pairs: Vec<(String, String)>) -> Vec<(String, String)> {
    pairs.sort();
    pairs
}

fn pattern(text: &str) -> ContentSettingsPattern {
    ContentSettingsPattern::from_string(text)
}

#[test]
fn basic_read_write() {
    let fixture = Fixture::new();
    let pattern_pair = "http://example.com,*";

    fixture.set_pref_dict(setting_entry(pattern_pair, ContentSetting::Block as i32));
    let pref = fixture.create(ContentSettingsType::STORAGE_ACCESS);

    let check_value = |pref: &TestPref, expected: ContentSetting| {
        let mut rules = pref.get_rule_iterator(false).expect("one rule");
        let rule = rules.next().expect("one rule");
        assert_eq!(
            pattern_pair,
            format!("{},{}", rule.primary_pattern, rule.secondary_pattern)
        );
        assert_eq!(rule.value, Value::Int(expected as i32));
        assert!(rules.next().is_none());
    };

    check_value(&pref, ContentSetting::Block);

    let mut pref = pref;
    pref.set_website_setting(
        pattern("http://example.com"),
        ContentSettingsPattern::wildcard(),
        Value::Int(ContentSetting::Allow as i32),
        RuleMetaData::default(),
    );
    check_value(&pref, ContentSetting::Allow);

    // The pref has been updated.
    let pref_value = fixture.pref_dict();
    assert_eq!(pref_value.len(), 1);
    let setting = match pref_value.get(pattern_pair) {
        Some(Value::Dict(setting)) => setting.clone(),
        other => panic!("no setting: {other:?}"),
    };
    assert_eq!(
        setting.get(SETTING_KEY),
        Some(&Value::Int(ContentSetting::Allow as i32))
    );
}

#[test]
fn set_website_setting_should_remove_setting_if_empty() {
    let fixture = Fixture::new();
    fixture.set_pref_dict(setting_entry(
        "http://example.com,*",
        ContentSetting::Block as i32,
    ));
    let mut pref = fixture.create(ContentSettingsType::STORAGE_ACCESS);
    pref.set_website_setting(
        pattern("http://example.com"),
        ContentSettingsPattern::wildcard(),
        Value::Null,
        RuleMetaData::default(),
    );
    assert!(pref.get_rule_iterator(false).is_none());
    // The pref is empty.
    assert!(fixture.pref_dict().is_empty());
}

#[test]
fn set_website_setting_when_empty() {
    let fixture = Fixture::new();
    let mut pref = fixture.create(ContentSettingsType::STORAGE_ACCESS);
    pref.set_website_setting(
        pattern("http://example.com"),
        ContentSettingsPattern::wildcard(),
        Value::Int(ContentSetting::Allow as i32),
        RuleMetaData::default(),
    );

    assert_eq!(
        rule_pairs(&pref),
        vec![("http://example.com,*".to_string(), String::new())]
    );
    let mut rules = pref.get_rule_iterator(false).expect("one rule");
    let rule = rules.next().expect("one rule");
    assert_eq!(rule.value, Value::Int(ContentSetting::Allow as i32));
    assert!(rules.next().is_none());

    // The pref has the setting.
    let pref_value = fixture.pref_dict();
    assert_eq!(pref_value.len(), 1);
    let setting = match pref_value.get("http://example.com,*") {
        Some(Value::Dict(setting)) => setting.clone(),
        other => panic!("no setting: {other:?}"),
    };
    assert_eq!(
        setting.get(SETTING_KEY),
        Some(&Value::Int(ContentSetting::Allow as i32))
    );
}

#[test]
fn clear_all_content_settings_rules() {
    let fixture = Fixture::new();
    fixture.set_pref_dict(setting_entry(
        TEST_PATTERN_CANONICAL_ALPHA,
        ContentSetting::Block as i32,
    ));
    let mut pref = fixture.create(ContentSettingsType::STORAGE_ACCESS);
    pref.clear_all_content_settings_rules();

    assert!(pref.get_rule_iterator(false).is_none());
    assert!(fixture.pref_dict().is_empty());
}

#[test]
fn get_num_exceptions() {
    let fixture = Fixture::new();
    let mut dict = setting_entry(TEST_PATTERN_CANONICAL_ALPHA, ContentSetting::Block as i32);
    dict.extend(setting_entry(
        TEST_PATTERN_CANONICAL_BETA,
        ContentSetting::Block as i32,
    ));
    fixture.set_pref_dict(dict);

    let pref = fixture.create(ContentSettingsType::STORAGE_ACCESS);
    // It counts all exceptions in the single pref store.
    assert_eq!(pref.get_num_exceptions(), 2);
}

#[test]
fn canonicalization_while_reading_from_prefs() {
    // Canonical and non-canonical patterns that are stored in the pref.
    let original_patterns = [
        TEST_PATTERN_NON_CANONICAL_ALPHA1,
        TEST_PATTERN_NON_CANONICAL_ALPHA2,
        TEST_PATTERN_CANONICAL_BETA,
        TEST_PATTERN_NON_CANONICAL_BETA,
    ];

    // NonCanonicalAlpha1 and NonCanonicalAlpha2 both map to CanonicalAlpha, so
    // the value of the last one read is kept. NonCanonicalBeta is dropped,
    // because CanonicalBeta already exists.
    let expected_patterns_to_tags = vec![
        (
            TEST_PATTERN_CANONICAL_ALPHA.to_string(),
            TEST_PATTERN_NON_CANONICAL_ALPHA2.to_string(),
        ),
        (
            TEST_PATTERN_CANONICAL_BETA.to_string(),
            TEST_PATTERN_CANONICAL_BETA.to_string(),
        ),
    ];

    let mut original = Dict::new();
    for pattern in original_patterns {
        original.insert(
            pattern.to_string(),
            create_dummy_content_setting_value(pattern, false, SessionModel::DURABLE, false),
        );
    }

    let fixture = Fixture::new();
    fixture.set_pref_dict(original);
    let pref = fixture.create(ContentSettingsType::MEDIA_ENGAGEMENT);

    // The rules in memory have the expected patterns and tags.
    assert_eq!(
        sorted(rule_pairs(&pref)),
        sorted(expected_patterns_to_tags.clone())
    );

    // The pref has them too.
    let mut in_prefs: Vec<(String, String)> = fixture
        .pref_dict()
        .iter()
        .map(|(key, value)| (key.clone(), tag_of_value(value)))
        .collect();
    in_prefs.sort();
    assert_eq!(in_prefs, sorted(expected_patterns_to_tags));
}

/// If settings are read from the prefs and some of them have expired, they are
/// removed, so that the pref does not grow without bound.
#[test]
fn expiration_while_reading_from_prefs() {
    let expected_patterns_to_tags = vec![(
        TEST_PATTERN_CANONICAL_BETA.to_string(),
        TEST_PATTERN_CANONICAL_BETA.to_string(),
    )];

    // One entry that is expired, one that never expires, one that is not
    // restored (its decision comes from the related website sets), and two
    // more of the same kinds.
    let mut original = Dict::new();
    original.insert(
        TEST_PATTERN_CANONICAL_ALPHA.to_string(),
        create_dummy_content_setting_value(
            TEST_PATTERN_CANONICAL_ALPHA,
            true,
            SessionModel::DURABLE,
            false,
        ),
    );
    original.insert(
        TEST_PATTERN_CANONICAL_BETA.to_string(),
        create_dummy_content_setting_value(
            TEST_PATTERN_CANONICAL_BETA,
            false,
            SessionModel::DURABLE,
            false,
        ),
    );
    original.insert(
        TEST_PATTERN_CANONICAL_GAMMA.to_string(),
        create_dummy_content_setting_value(
            TEST_PATTERN_CANONICAL_GAMMA,
            true,
            SessionModel::DURABLE,
            true,
        ),
    );
    original.insert(
        TEST_PATTERN_CANONICAL_DELTA.to_string(),
        create_dummy_content_setting_value(
            TEST_PATTERN_CANONICAL_DELTA,
            false,
            SessionModel::DURABLE,
            true,
        ),
    );

    let fixture = Fixture::new();
    fixture.set_pref_dict(original);
    let pref = fixture.create(ContentSettingsType::MEDIA_ENGAGEMENT);

    assert_eq!(
        sorted(rule_pairs(&pref)),
        sorted(expected_patterns_to_tags.clone())
    );

    let mut in_prefs: Vec<(String, String)> = fixture
        .pref_dict()
        .iter()
        .map(|(key, value)| (key.clone(), tag_of_value(value)))
        .collect();
    in_prefs.sort();
    assert_eq!(in_prefs, sorted(expected_patterns_to_tags));
}

/// Last-modified values that were stored with `base::Time::ToInternalValue`
/// are still read correctly.
#[test]
fn legacy_last_modified_load() {
    let pattern_pair = "http://example.com,*";
    let last_modified = Time::from_origin(TimeDelta::from_micros(13_189_876_543_210_000));

    // One entry with the old internal value of last_modified.
    let pref_value = obj(&[
        (LAST_MODIFIED_KEY, string("13189876543210000")),
        (SETTING_KEY, Value::Int(ContentSetting::Block as i32)),
        (EXPIRATION_KEY, string("0")),
    ]);
    let fixture = Fixture::new();
    fixture.set_pref_dict(one_entry(pattern_pair, pref_value));

    let pref = fixture.create(ContentSettingsType::STORAGE_ACCESS);

    // The last_modified time is read correctly.
    assert_eq!(pref.get_num_exceptions(), 1);
    let mut rules = pref.get_rule_iterator(false).expect("one rule");
    let rule = rules.next().expect("one rule");
    assert_eq!(last_modified, rule.metadata.last_modified());
}

/// A session model that is no longer known removes the entry, even when the
/// session is restored.
#[test]
fn delete_pref_with_deprecated_session_model_value() {
    let fixture = Fixture::new();
    fixture.set_pref_dict(one_entry(
        TEST_PATTERN_CANONICAL_ALPHA,
        obj(&[
            (SETTING_KEY, Value::Int(ContentSetting::Block as i32)),
            (SESSION_MODEL_KEY, Value::Int(2)),
        ]),
    ));

    let pref = fixture.create_with(ContentSettingsType::STORAGE_ACCESS, false, true);

    assert!(pref.get_rule_iterator(false).is_none());
    // The pref is empty.
    assert!(fixture.pref_dict().is_empty());
}

#[test]
fn delete_setting_removes_all_metadata_keys() {
    let fixture = Fixture::new();
    let mut pref = fixture.create(ContentSettingsType::MEDIASTREAM_CAMERA);
    let primary = pattern("https://alpha.com");
    let secondary = ContentSettingsPattern::wildcard();

    let mut metadata = RuleMetaData::default();
    metadata.set_last_used(crate::pref::DefaultClock.now());
    metadata.set_autorevocation_bypassed_by_user(true);
    pref.set_website_setting(
        primary.clone(),
        secondary.clone(),
        Value::Int(ContentSetting::Allow as i32),
        metadata,
    );

    // Baseline: both metadata keys are stored in the pref.
    let initial = fixture.pref_dict();
    let initial_dict = match initial.get(TEST_PATTERN_CANONICAL_ALPHA) {
        Some(Value::Dict(dict)) => dict.clone(),
        other => panic!("no entry: {other:?}"),
    };
    assert!(initial_dict.contains_key("last_used"));
    assert_eq!(
        initial_dict.get("autorevocation_bypassed_by_user"),
        Some(&Value::Bool(true))
    );

    // Deleting the setting removes the whole pattern dictionary.
    pref.set_website_setting(primary, secondary, Value::Null, RuleMetaData::default());
    assert!(pref.get_rule_iterator(false).is_none());
    assert!(fixture.pref_dict().is_empty());
}
