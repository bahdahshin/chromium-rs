// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/content_settings/core/common/content_settings_mojom_traits.{h,cc}`.
//!
//! Each `StructTraits` and `EnumTraits` specialization of the C++ file is a
//! struct here with the same name. Its functions have the names of the C++
//! static members. `to_mojom` is the serialization, built from the getters,
//! and `from_mojom` is the C++ `Read`.
//!
//! Ported: `PatternParts`, `ContentSettingsPattern`, `ContentSetting`,
//! `RuleMetaData`, `ContentSettingPatternSource` and
//! `RendererContentSettingRules`. `ContentSettingsPattern` is read and built
//! through its public `parts()`, `is_valid()` and `from_parts()`.

use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::Value;
use chromium_mojom::components::content_settings::core::common::content_settings as mojom;
use chromium_mojom::components::content_settings::core::common::content_settings_enums::ProviderType;
use chromium_mojom::components::content_settings::core::common::content_settings_enums::{
    SessionModel, TpcdMetadataCohort, TpcdMetadataRuleSource,
};
use components_bookmarks_s1::content_settings_metadata::RuleMetaData;
use components_content_settings_s1::content_settings::{
    ContentSetting, ContentSettingPatternSource, RendererContentSettingRules,
};
use components_content_settings_s1::content_settings_pattern::{
    ContentSettingsPattern, PatternParts,
};

/// `StructTraits<content_settings::mojom::PatternPartsDataView,
/// ContentSettingsPattern::PatternParts>`.
pub struct PatternPartsTraits;

impl PatternPartsTraits {
    /// `StructTraits::scheme`.
    pub fn scheme(r: &PatternParts) -> &str {
        &r.scheme
    }

    /// `StructTraits::is_scheme_wildcard`.
    pub fn is_scheme_wildcard(r: &PatternParts) -> bool {
        r.is_scheme_wildcard
    }

    /// `StructTraits::host`.
    pub fn host(r: &PatternParts) -> &str {
        &r.host
    }

    /// `StructTraits::has_domain_wildcard`.
    pub fn has_domain_wildcard(r: &PatternParts) -> bool {
        r.has_domain_wildcard
    }

    /// `StructTraits::port`.
    pub fn port(r: &PatternParts) -> &str {
        &r.port
    }

    /// `StructTraits::is_port_wildcard`.
    pub fn is_port_wildcard(r: &PatternParts) -> bool {
        r.is_port_wildcard
    }

    /// `StructTraits::path`.
    pub fn path(r: &PatternParts) -> &str {
        &r.path
    }

    /// `StructTraits::is_path_wildcard`.
    pub fn is_path_wildcard(r: &PatternParts) -> bool {
        r.is_path_wildcard
    }

    /// The serialization: the getters of the C++ traits, one field each.
    pub fn to_mojom(r: &PatternParts) -> mojom::PatternParts {
        mojom::PatternParts {
            scheme: Self::scheme(r).to_owned(),
            is_scheme_wildcard: Self::is_scheme_wildcard(r),
            host: Self::host(r).to_owned(),
            has_domain_wildcard: Self::has_domain_wildcard(r),
            port: Self::port(r).to_owned(),
            is_port_wildcard: Self::is_port_wildcard(r),
            path: Self::path(r).to_owned(),
            is_path_wildcard: Self::is_path_wildcard(r),
        }
    }

    /// `StructTraits::Read`. The C++ reads can fail only when a string is not
    /// valid UTF-8. A Rust `String` is always valid, so the read always
    /// succeeds here.
    pub fn from_mojom(data: mojom::PatternParts) -> PatternParts {
        PatternParts {
            scheme: data.scheme,
            is_scheme_wildcard: data.is_scheme_wildcard,
            host: data.host,
            has_domain_wildcard: data.has_domain_wildcard,
            port: data.port,
            is_port_wildcard: data.is_port_wildcard,
            path: data.path,
            is_path_wildcard: data.is_path_wildcard,
        }
    }
}

/// `EnumTraits<content_settings::mojom::ContentSetting, ContentSetting>`.
pub struct ContentSettingEnumTraits;

impl ContentSettingEnumTraits {
    /// `EnumTraits::ToMojom`. `NumSettings` is `NOTREACHED()` in C++, which ends
    /// the process. Here it gives `None`, so that the caller decides.
    pub fn to_mojom(setting: ContentSetting) -> Option<mojom::ContentSetting> {
        match setting {
            ContentSetting::Default => Some(mojom::ContentSetting::DEFAULT),
            ContentSetting::Allow => Some(mojom::ContentSetting::ALLOW),
            ContentSetting::Block => Some(mojom::ContentSetting::BLOCK),
            ContentSetting::Ask => Some(mojom::ContentSetting::ASK),
            ContentSetting::SessionOnly => Some(mojom::ContentSetting::SESSION_ONLY),
            ContentSetting::NumSettings => None,
        }
    }

    /// `EnumTraits::FromMojom`.
    pub fn from_mojom(setting: mojom::ContentSetting) -> ContentSetting {
        match setting {
            mojom::ContentSetting::DEFAULT => ContentSetting::Default,
            mojom::ContentSetting::ALLOW => ContentSetting::Allow,
            mojom::ContentSetting::BLOCK => ContentSetting::Block,
            mojom::ContentSetting::ASK => ContentSetting::Ask,
            mojom::ContentSetting::SESSION_ONLY => ContentSetting::SessionOnly,
        }
    }
}

/// `StructTraits<content_settings::mojom::RuleMetaDataDataView,
/// content_settings::RuleMetaData>`.
pub struct RuleMetaDataTraits;

impl RuleMetaDataTraits {
    /// `StructTraits::last_modified`.
    pub fn last_modified(r: &RuleMetaData) -> Time {
        r.last_modified()
    }

    /// `StructTraits::last_used`.
    pub fn last_used(r: &RuleMetaData) -> Time {
        r.last_used()
    }

    /// `StructTraits::last_visited`.
    pub fn last_visited(r: &RuleMetaData) -> Time {
        r.last_visited()
    }

    /// `StructTraits::expiration`.
    pub fn expiration(r: &RuleMetaData) -> Time {
        r.expiration()
    }

    /// `StructTraits::session_model`.
    pub fn session_model(r: &RuleMetaData) -> SessionModel {
        r.session_model()
    }

    /// `StructTraits::lifetime`.
    pub fn lifetime(r: &RuleMetaData) -> TimeDelta {
        r.lifetime()
    }

    /// `StructTraits::tpcd_metadata_rule_source`.
    pub fn tpcd_metadata_rule_source(r: &RuleMetaData) -> TpcdMetadataRuleSource {
        r.tpcd_metadata_rule_source()
    }

    /// `StructTraits::tpcd_metadata_cohort`.
    pub fn tpcd_metadata_cohort(r: &RuleMetaData) -> TpcdMetadataCohort {
        r.tpcd_metadata_cohort()
    }

    /// `StructTraits::autorevocation_bypassed_by_user`.
    pub fn autorevocation_bypassed_by_user(r: &RuleMetaData) -> bool {
        r.autorevocation_bypassed_by_user()
    }

    /// The serialization: the getters of the C++ traits, one field each.
    pub fn to_mojom(r: &RuleMetaData) -> mojom::RuleMetaData {
        mojom::RuleMetaData {
            last_modified: Self::last_modified(r),
            last_used: Self::last_used(r),
            last_visited: Self::last_visited(r),
            expiration: Self::expiration(r),
            session_model: Self::session_model(r),
            lifetime: Self::lifetime(r),
            tpcd_metadata_rule_source: Self::tpcd_metadata_rule_source(r),
            tpcd_metadata_cohort: Self::tpcd_metadata_cohort(r),
            autorevocation_bypassed_by_user: Self::autorevocation_bypassed_by_user(r),
        }
    }

    /// `StructTraits::Read`. Returns `None` where the C++ returns false: when
    /// the expiration and the lifetime do not agree (one is zero or null and
    /// the other is not), or when the lifetime is negative. The enum values
    /// are always valid here, since they are Rust enums.
    pub fn from_mojom(data: mojom::RuleMetaData) -> Option<RuleMetaData> {
        let expiration = data.expiration;
        let lifetime = data.lifetime;
        if (lifetime == TimeDelta::ZERO) != expiration.is_null() || lifetime < TimeDelta::ZERO {
            return None;
        }
        let mut out = RuleMetaData::default();
        out.set_expiration_and_lifetime(expiration, lifetime);
        out.set_autorevocation_bypassed_by_user(data.autorevocation_bypassed_by_user);
        out.set_last_modified(data.last_modified);
        out.set_last_used(data.last_used);
        out.set_last_visited(data.last_visited);
        out.set_session_model(data.session_model);
        out.set_tpcd_metadata_rule_source(data.tpcd_metadata_rule_source);
        out.set_tpcd_metadata_cohort(data.tpcd_metadata_cohort);
        Some(out)
    }
}

/// `StructTraits<content_settings::mojom::ContentSettingsPatternDataView,
/// ContentSettingsPattern>`.
pub struct ContentSettingsPatternTraits;

impl ContentSettingsPatternTraits {
    /// `StructTraits::parts`.
    pub fn parts(r: &ContentSettingsPattern) -> &PatternParts {
        r.parts()
    }

    /// `StructTraits::is_valid`.
    pub fn is_valid(r: &ContentSettingsPattern) -> bool {
        r.is_valid()
    }

    /// The serialization: the getters of the C++ traits.
    pub fn to_mojom(r: &ContentSettingsPattern) -> mojom::ContentSettingsPattern {
        mojom::ContentSettingsPattern {
            parts: PatternPartsTraits::to_mojom(Self::parts(r)),
            is_valid: Self::is_valid(r),
        }
    }

    /// `StructTraits::Read`. Always succeeds here, like
    /// `PatternPartsTraits::from_mojom`.
    pub fn from_mojom(data: mojom::ContentSettingsPattern) -> ContentSettingsPattern {
        ContentSettingsPattern::from_parts(
            PatternPartsTraits::from_mojom(data.parts),
            data.is_valid,
        )
    }
}

/// `StructTraits<content_settings::mojom::ContentSettingPatternSourceDataView,
/// ContentSettingPatternSource>`.
pub struct ContentSettingPatternSourceTraits;

impl ContentSettingPatternSourceTraits {
    /// `StructTraits::primary_pattern`.
    pub fn primary_pattern(r: &ContentSettingPatternSource) -> &ContentSettingsPattern {
        &r.primary_pattern
    }

    /// `StructTraits::secondary_pattern`.
    pub fn secondary_pattern(r: &ContentSettingPatternSource) -> &ContentSettingsPattern {
        &r.secondary_pattern
    }

    /// `StructTraits::setting_value`.
    pub fn setting_value(r: &ContentSettingPatternSource) -> &Value {
        &r.setting_value
    }

    /// `StructTraits::metadata`.
    pub fn metadata(r: &ContentSettingPatternSource) -> &RuleMetaData {
        &r.metadata
    }

    /// `StructTraits::source`.
    pub fn source(r: &ContentSettingPatternSource) -> ProviderType {
        r.source
    }

    /// `StructTraits::incognito`.
    pub fn incognito(r: &ContentSettingPatternSource) -> bool {
        r.incognito
    }

    /// The serialization: the getters of the C++ traits.
    pub fn to_mojom(r: &ContentSettingPatternSource) -> mojom::ContentSettingPatternSource {
        mojom::ContentSettingPatternSource {
            primary_pattern: ContentSettingsPatternTraits::to_mojom(Self::primary_pattern(r)),
            secondary_pattern: ContentSettingsPatternTraits::to_mojom(Self::secondary_pattern(r)),
            setting_value: Self::setting_value(r).clone(),
            metadata: RuleMetaDataTraits::to_mojom(Self::metadata(r)),
            source: Self::source(r),
            incognito: Self::incognito(r),
        }
    }

    /// `StructTraits::Read`. Returns `None` where the C++ returns false: when
    /// the metadata is not valid.
    pub fn from_mojom(
        data: mojom::ContentSettingPatternSource,
    ) -> Option<ContentSettingPatternSource> {
        Some(ContentSettingPatternSource {
            primary_pattern: ContentSettingsPatternTraits::from_mojom(data.primary_pattern),
            secondary_pattern: ContentSettingsPatternTraits::from_mojom(data.secondary_pattern),
            setting_value: data.setting_value,
            metadata: RuleMetaDataTraits::from_mojom(data.metadata)?,
            source: data.source,
            incognito: data.incognito,
        })
    }
}

/// `StructTraits<content_settings::mojom::RendererContentSettingRulesDataView,
/// RendererContentSettingRules>`.
pub struct RendererContentSettingRulesTraits;

impl RendererContentSettingRulesTraits {
    /// `StructTraits::mixed_content_rules`.
    pub fn mixed_content_rules(r: &RendererContentSettingRules) -> &[ContentSettingPatternSource] {
        &r.mixed_content_rules
    }

    /// The serialization: the getters of the C++ traits.
    pub fn to_mojom(r: &RendererContentSettingRules) -> mojom::RendererContentSettingRules {
        mojom::RendererContentSettingRules {
            mixed_content_rules: Self::mixed_content_rules(r)
                .iter()
                .map(ContentSettingPatternSourceTraits::to_mojom)
                .collect(),
        }
    }

    /// `StructTraits::Read`. Returns `None` where the C++ returns false: when
    /// one of the rules is not valid.
    pub fn from_mojom(
        data: mojom::RendererContentSettingRules,
    ) -> Option<RendererContentSettingRules> {
        let mixed_content_rules = data
            .mixed_content_rules
            .into_iter()
            .map(ContentSettingPatternSourceTraits::from_mojom)
            .collect::<Option<Vec<_>>>()?;
        Some(RendererContentSettingRules {
            mixed_content_rules,
        })
    }
}

#[cfg(test)]
mod tests {
    use chromium_mojom::components::content_settings::core::common::content_settings_enums::{
        SessionModel, TpcdMetadataCohort, TpcdMetadataRuleSource,
    };

    use super::*;

    /// `Roundtrips_PatternParts`.
    #[test]
    fn roundtrips_pattern_parts() {
        let original = PatternParts {
            has_domain_wildcard: true,
            is_path_wildcard: true,
            is_port_wildcard: true,
            is_scheme_wildcard: true,
            port: "8080".to_owned(),
            scheme: "scheme".to_owned(),
            path: "path".to_owned(),
            ..PatternParts::default()
        };
        let round_tripped = PatternPartsTraits::from_mojom(PatternPartsTraits::to_mojom(&original));
        assert_eq!(original, round_tripped);
    }

    /// `Roundtrips_ContentSetting`.
    #[test]
    fn roundtrips_content_setting() {
        for original in [
            ContentSetting::Default,
            ContentSetting::Allow,
            ContentSetting::Block,
            ContentSetting::Ask,
            ContentSetting::SessionOnly,
        ] {
            let mojom_value = ContentSettingEnumTraits::to_mojom(original);
            assert!(mojom_value.is_some());
            let Some(mojom_value) = mojom_value else {
                continue;
            };
            assert_eq!(ContentSettingEnumTraits::from_mojom(mojom_value), original);
        }
    }

    /// `Roundtrips_RuleMetadata`.
    #[test]
    fn roundtrips_rule_metadata() {
        let mut original = RuleMetaData::default();
        original.set_last_modified(Time::UNIX_EPOCH + TimeDelta::from_secs(123));
        original.set_last_visited(Time::UNIX_EPOCH + TimeDelta::from_secs(234));
        original.set_expiration_and_lifetime(
            Time::UNIX_EPOCH + TimeDelta::from_secs(345),
            TimeDelta::from_days(2),
        );
        original.set_session_model(SessionModel::USER_SESSION);
        original.set_tpcd_metadata_rule_source(TpcdMetadataRuleSource::SOURCE_TEST);
        original.set_tpcd_metadata_cohort(TpcdMetadataCohort::GRACE_PERIOD_FORCED_OFF);
        original.set_autorevocation_bypassed_by_user(true);
        let round_tripped = RuleMetaDataTraits::from_mojom(RuleMetaDataTraits::to_mojom(&original));
        assert_eq!(Some(original), round_tripped);
    }

    /// `Roundtrips_ContentSettingsPattern`.
    #[test]
    fn roundtrips_content_settings_pattern() {
        let original = ContentSettingsPattern::from_string("https://example.com:*");
        let round_tripped = ContentSettingsPatternTraits::from_mojom(
            ContentSettingsPatternTraits::to_mojom(&original),
        );
        assert_eq!(original, round_tripped);
    }

    /// `Roundtrips_ContentSettingPatternSource`.
    #[test]
    fn roundtrips_content_setting_pattern_source() {
        let mut metadata = RuleMetaData::default();
        metadata.set_expiration_and_lifetime(
            Time::UNIX_EPOCH + TimeDelta::from_secs(234),
            TimeDelta::from_days(2),
        );
        let original = ContentSettingPatternSource {
            primary_pattern: ContentSettingsPattern::from_string("https://example.com:*"),
            secondary_pattern: ContentSettingsPattern::from_string("https://foo.com:*"),
            setting_value: Value::from(123),
            metadata,
            source: ProviderType::kNone,
            incognito: true,
        };
        let round_tripped = ContentSettingPatternSourceTraits::from_mojom(
            ContentSettingPatternSourceTraits::to_mojom(&original),
        );
        assert_eq!(Some(original), round_tripped);
    }

    /// `Roundtrips_RendererContentSettingRules`.
    #[test]
    fn roundtrips_renderer_content_setting_rules() {
        let source = ContentSettingPatternSource {
            primary_pattern: ContentSettingsPattern::from_string("https://mixed-content.com:*"),
            secondary_pattern: ContentSettingsPattern::new(),
            setting_value: Value::default(),
            metadata: RuleMetaData::default(),
            source: ProviderType::default(),
            incognito: false,
        };
        let original = RendererContentSettingRules {
            mixed_content_rules: vec![source],
        };
        let round_tripped = RendererContentSettingRulesTraits::from_mojom(
            RendererContentSettingRulesTraits::to_mojom(&original),
        );
        assert_eq!(Some(original), round_tripped);
    }
}
