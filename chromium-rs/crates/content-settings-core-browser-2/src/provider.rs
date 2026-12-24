// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content_settings_provider.{h,cc}`: the interface that every
//! content settings provider implements, and the default `GetRule` lookup.

use chromium_base::time::{Clock, Time};
use chromium_base::value::Value;

/// `content_settings::Rule`: one pattern per URL, a value and metadata.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule<P, M> {
    pub primary_pattern: P,
    pub secondary_pattern: P,
    pub value: Value,
    pub metadata: M,
}

/// `ContentSettingsPattern::Matches`. The caller supplies the pattern type,
/// because pattern parsing is not part of this crate.
pub trait PatternMatch<Url> {
    fn matches(&self, url: &Url) -> bool;
}

/// `RuleMetaData::IsExpired`. `now` is the time that the C++ reads from its
/// clock.
pub trait RuleExpiry {
    fn is_expired(&self, now: Time) -> bool;
}

/// Rule type used by [`ProviderInterface`] implementations.
pub type RuleOf<T> = Rule<<T as ProviderInterface>::Pattern, <T as ProviderInterface>::Metadata>;

/// `content_settings::ProviderInterface`.
///
/// The C++ methods that are documented as UI-thread only take `&mut self`
/// here. The methods that are documented as thread-safe take `&self`.
pub trait ProviderInterface {
    /// The URL type that patterns match against (`GURL` in C++).
    type Url;
    /// `ContentSettingsType`. Only needs to be comparable and copyable.
    type ContentType: Copy;
    /// `ContentSettingsPattern`.
    type Pattern: PatternMatch<Self::Url>;
    /// `RuleMetaData`.
    type Metadata: RuleExpiry;
    /// `ContentSettingConstraints`.
    type Constraints;

    /// `ShouldTypeExpireActively`. This function is defined outside this
    /// crate, because it depends on feature flags and on the types that
    /// expire actively.
    fn type_expires_actively(content_type: Self::ContentType) -> bool;

    /// Returns an iterator over the rules of this provider for `content_type`,
    /// or `None` if the iterator is empty. If `off_the_record` is true, only
    /// the rules that differ from the normal mode are returned.
    fn get_rule_iterator(
        &self,
        content_type: Self::ContentType,
        off_the_record: bool,
    ) -> Option<Box<dyn Iterator<Item = RuleOf<Self>> + '_>>;

    /// Returns the first rule that matches both URLs. Expired rules are skipped
    /// unless the type expires actively. Providers can override this to do a
    /// faster lookup.
    fn get_rule(
        &self,
        primary_url: &Self::Url,
        secondary_url: &Self::Url,
        content_type: Self::ContentType,
        off_the_record: bool,
        clock: &dyn Clock,
    ) -> Option<RuleOf<Self>> {
        // The C++ checks the patterns first, then the expiry. It reads the
        // clock once per rule, so do the same here.
        let mut rules = self.get_rule_iterator(content_type, off_the_record)?;
        rules.find(|rule| {
            rule.primary_pattern.matches(primary_url)
                && rule.secondary_pattern.matches(secondary_url)
                && (Self::type_expires_actively(content_type)
                    || !rule.metadata.is_expired(clock.now()))
        })
    }

    /// Asks the provider to store a setting. Returns `true` if the provider
    /// accepts the setting, so that lower-priority providers do not need to
    /// handle it. A `Null` value means "delete the setting".
    fn set_website_setting(
        &mut self,
        primary_pattern: &Self::Pattern,
        secondary_pattern: &Self::Pattern,
        content_type: Self::ContentType,
        value: &Value,
        constraints: &Self::Constraints,
    ) -> bool;

    /// Resets all rules for `content_type` to the default.
    fn clear_all_content_settings_rules(&mut self, content_type: Self::ContentType);

    /// Detaches the provider from the profile objects. Afterwards the
    /// UI-thread methods must not be called.
    fn shutdown_on_ui_thread(&mut self);
}

#[cfg(test)]
#[allow(clippy::indexing_slicing)]
mod tests {
    use std::collections::BTreeMap;

    use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
    use chromium_base::value::Value;

    use super::*;

    const CONTENT_SETTING_DEFAULT: i32 = 0;
    const CONTENT_SETTING_ALLOW: i32 = 1;
    const CONTENT_SETTING_BLOCK: i32 = 2;

    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    enum TestType {
        Notifications,
        Geolocation,
    }

    /// A pattern "[*.]domain". It matches the host `domain` and any subdomain.
    #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
    struct TestPattern(String);

    impl TestPattern {
        fn from_string(text: &str) -> Self {
            Self(text.trim_start_matches("[*.]").to_string())
        }
    }

    impl PatternMatch<String> for TestPattern {
        fn matches(&self, host: &String) -> bool {
            host == &self.0 || host.ends_with(&format!(".{}", self.0))
        }
    }

    #[derive(Clone, Debug, PartialEq)]
    struct TestMetadata {
        expiration: Option<Time>,
    }

    impl RuleExpiry for TestMetadata {
        fn is_expired(&self, now: Time) -> bool {
            self.expiration.is_some_and(|expiration| expiration <= now)
        }
    }

    /// `MockProvider` from the C++ tests. Every rule is kept in one map.
    /// `set_website_setting` fails when read only.
    struct MockProvider {
        read_only: bool,
        rules: BTreeMap<(String, String, TestType), Rule<TestPattern, TestMetadata>>,
    }

    impl MockProvider {
        fn new(read_only: bool) -> Self {
            Self {
                read_only,
                rules: BTreeMap::new(),
            }
        }
    }

    impl ProviderInterface for MockProvider {
        type Url = String;
        type ContentType = TestType;
        type Pattern = TestPattern;
        type Metadata = TestMetadata;
        type Constraints = ();

        fn type_expires_actively(_content_type: TestType) -> bool {
            false
        }

        fn get_rule_iterator(
            &self,
            content_type: TestType,
            _off_the_record: bool,
        ) -> Option<Box<dyn Iterator<Item = RuleOf<Self>> + '_>> {
            let rules: Vec<_> = self
                .rules
                .iter()
                .filter(|((_, _, ty), _)| *ty == content_type)
                .map(|(_, rule)| rule.clone())
                .collect();
            Some(Box::new(rules.into_iter()))
        }

        fn set_website_setting(
            &mut self,
            primary_pattern: &TestPattern,
            secondary_pattern: &TestPattern,
            content_type: TestType,
            value: &Value,
            _constraints: &(),
        ) -> bool {
            if self.read_only {
                return false;
            }
            let key = (
                primary_pattern.0.clone(),
                secondary_pattern.0.clone(),
                content_type,
            );
            if matches!(value, Value::Null) {
                self.rules.remove(&key);
            } else {
                self.rules.insert(
                    key,
                    Rule {
                        primary_pattern: primary_pattern.clone(),
                        secondary_pattern: secondary_pattern.clone(),
                        value: value.clone(),
                        metadata: TestMetadata { expiration: None },
                    },
                );
            }
            true
        }

        fn clear_all_content_settings_rules(&mut self, content_type: TestType) {
            self.rules.retain(|(_, _, ty), _| *ty != content_type);
        }

        fn shutdown_on_ui_thread(&mut self) {}
    }

    /// `TestUtils::GetContentSettingValue`: the value of the matching rule, or
    /// `Null` when there is none.
    fn get_content_setting_value(
        provider: &MockProvider,
        url: &str,
        content_type: TestType,
        clock: &dyn Clock,
    ) -> Value {
        let url = url.to_string();
        provider
            .get_rule(&url, &url, content_type, false, clock)
            .map(|rule| rule.value)
            .unwrap_or(Value::Null)
    }

    /// `TestUtils::GetContentSetting`: the value as a setting, or `DEFAULT`.
    fn get_content_setting(
        provider: &MockProvider,
        url: &str,
        content_type: TestType,
        clock: &dyn Clock,
    ) -> i32 {
        get_content_setting_value(provider, url, content_type, clock)
            .as_int()
            .unwrap_or(CONTENT_SETTING_DEFAULT)
    }

    #[test]
    fn mock() {
        let clock = TestClock::default();
        let pattern = TestPattern::from_string("[*.]youtube.com");
        let url = "http://www.youtube.com";
        let mut mock_provider = MockProvider::new(false);
        mock_provider.set_website_setting(
            &pattern,
            &pattern,
            TestType::Notifications,
            &Value::Int(CONTENT_SETTING_BLOCK),
            &(),
        );
        assert_eq!(
            CONTENT_SETTING_BLOCK,
            get_content_setting(&mock_provider, url, TestType::Notifications, &clock)
        );
        assert_eq!(
            Value::Int(CONTENT_SETTING_BLOCK),
            get_content_setting_value(&mock_provider, url, TestType::Notifications, &clock)
        );
        assert_eq!(
            CONTENT_SETTING_DEFAULT,
            get_content_setting(&mock_provider, url, TestType::Geolocation, &clock)
        );
        assert_eq!(
            Value::Null,
            get_content_setting_value(&mock_provider, url, TestType::Geolocation, &clock)
        );
        let owned = mock_provider.set_website_setting(
            &pattern,
            &pattern,
            TestType::Notifications,
            &Value::Int(CONTENT_SETTING_ALLOW),
            &(),
        );
        assert!(owned);
        assert_eq!(
            CONTENT_SETTING_ALLOW,
            get_content_setting(&mock_provider, url, TestType::Notifications, &clock)
        );
        mock_provider.read_only = true;
        let owned = mock_provider.set_website_setting(
            &pattern,
            &pattern,
            TestType::Notifications,
            &Value::Int(CONTENT_SETTING_BLOCK),
            &(),
        );
        assert!(!owned);
        assert_eq!(
            CONTENT_SETTING_ALLOW,
            get_content_setting(&mock_provider, url, TestType::Notifications, &clock)
        );
        assert!(mock_provider.read_only);
        mock_provider.read_only = false;
        let owned = mock_provider.set_website_setting(
            &pattern,
            &pattern,
            TestType::Notifications,
            &Value::Int(CONTENT_SETTING_BLOCK),
            &(),
        );
        assert!(owned);
        assert_eq!(
            CONTENT_SETTING_BLOCK,
            get_content_setting(&mock_provider, url, TestType::Notifications, &clock)
        );
    }

    /// A provider with one rule that expires at `expiration`. The const
    /// parameter is what `type_expires_actively` returns.
    struct ExpiringProvider<const EXPIRES_ACTIVELY: bool> {
        expiration: Time,
    }

    impl<const EXPIRES_ACTIVELY: bool> ProviderInterface for ExpiringProvider<EXPIRES_ACTIVELY> {
        type Url = String;
        type ContentType = TestType;
        type Pattern = TestPattern;
        type Metadata = TestMetadata;
        type Constraints = ();

        fn type_expires_actively(_content_type: TestType) -> bool {
            EXPIRES_ACTIVELY
        }

        fn get_rule_iterator(
            &self,
            _content_type: TestType,
            _off_the_record: bool,
        ) -> Option<Box<dyn Iterator<Item = RuleOf<Self>> + '_>> {
            let rule = Rule {
                primary_pattern: TestPattern::from_string("example.com"),
                secondary_pattern: TestPattern::from_string("example.com"),
                value: Value::Int(CONTENT_SETTING_ALLOW),
                metadata: TestMetadata {
                    expiration: Some(self.expiration),
                },
            };
            Some(Box::new(std::iter::once(rule)))
        }

        fn set_website_setting(
            &mut self,
            _: &TestPattern,
            _: &TestPattern,
            _: TestType,
            _: &Value,
            _: &(),
        ) -> bool {
            false
        }

        fn clear_all_content_settings_rules(&mut self, _: TestType) {}

        fn shutdown_on_ui_thread(&mut self) {}
    }

    /// Derived from the default `GetRule`: a rule whose expiration is not in
    /// the future is skipped, unless the type expires actively. The C++ has no
    /// test for this in this file.
    #[test]
    fn default_get_rule_skips_expired_rules() {
        let clock = TestClock::default();
        let now = clock.now();
        let url = "example.com".to_string();

        // An expiration equal to now counts as expired.
        let expired = ExpiringProvider::<false> { expiration: now };
        assert!(expired
            .get_rule(&url, &url, TestType::Notifications, false, &clock)
            .is_none());

        // An actively expiring type keeps the rule without reading the expiry.
        let active = ExpiringProvider::<true> { expiration: now };
        assert!(active
            .get_rule(&url, &url, TestType::Notifications, false, &clock)
            .is_some());

        // A rule that expires later is still active.
        let later = ExpiringProvider::<false> {
            expiration: now + TimeDelta::from_secs(1),
        };
        assert!(later
            .get_rule(&url, &url, TestType::Notifications, false, &clock)
            .is_some());
    }
}
