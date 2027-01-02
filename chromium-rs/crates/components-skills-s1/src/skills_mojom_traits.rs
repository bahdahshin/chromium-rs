// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/skills/public/skills_mojom_traits.h` and `.cc`.
//!
//! The mojom bindings of `skill.mojom` are generated in C++ and are in no
//! crate. The `SkillDataView` and `TopicInfoDataView` readers are therefore the
//! traits [`SkillDataView`] and [`TopicInfoDataView`]: each read gives `None`
//! where the generated reader would return `false`. The `skills::proto::TopicInfo`
//! message is in no crate either, so [`TopicInfo`] holds its two fields.
//! `skills::mojom::SkillSource` is written here by hand.

use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::skill_specifics::SkillSource;
use components_on_device_translation_s1::skills_skill::Skill;
use url_s2::gurl::GURL;

/// `skills::mojom::SkillSource`, with the values of `skill.mojom`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MojomSkillSource {
    Unknown = 0,
    FirstParty = 1,
    UserCreated = 2,
    DerivedFromFirstParty = 3,
    Enterprise = 4,
    DerivedFromEnterprise = 5,
}

/// `EnumTraits<skills::mojom::SkillSource, sync_pb::SkillSource>::ToMojom`.
pub fn skill_source_to_mojom(input: SkillSource) -> Option<MojomSkillSource> {
    Some(match input {
        SkillSource::SKILL_SOURCE_UNKNOWN => MojomSkillSource::Unknown,
        SkillSource::SKILL_SOURCE_FIRST_PARTY => MojomSkillSource::FirstParty,
        SkillSource::SKILL_SOURCE_USER_CREATED => MojomSkillSource::UserCreated,
        SkillSource::SKILL_SOURCE_DERIVED_FROM_FIRST_PARTY => {
            MojomSkillSource::DerivedFromFirstParty
        }
        SkillSource::SKILL_SOURCE_ENTERPRISE => MojomSkillSource::Enterprise,
        SkillSource::SKILL_SOURCE_DERIVED_FROM_ENTERPRISE => {
            MojomSkillSource::DerivedFromEnterprise
        }
        _ => return None,
    })
}

/// `EnumTraits<skills::mojom::SkillSource, sync_pb::SkillSource>::FromMojom`.
pub fn skill_source_from_mojom(input: MojomSkillSource) -> SkillSource {
    match input {
        MojomSkillSource::Unknown => SkillSource::SKILL_SOURCE_UNKNOWN,
        MojomSkillSource::FirstParty => SkillSource::SKILL_SOURCE_FIRST_PARTY,
        MojomSkillSource::UserCreated => SkillSource::SKILL_SOURCE_USER_CREATED,
        MojomSkillSource::DerivedFromFirstParty => {
            SkillSource::SKILL_SOURCE_DERIVED_FROM_FIRST_PARTY
        }
        MojomSkillSource::Enterprise => SkillSource::SKILL_SOURCE_ENTERPRISE,
        MojomSkillSource::DerivedFromEnterprise => {
            SkillSource::SKILL_SOURCE_DERIVED_FROM_ENTERPRISE
        }
    }
}

/// `skills::proto::TopicInfo`: the fields that the mojom struct carries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TopicInfo {
    pub category_name: String,
    pub display_name: String,
}

/// The reads of `skills::mojom::SkillDataView`. Each returns `None` where the
/// generated reader fails. A nullable field is `Option<Option<T>>`: the outer
/// `None` is a failed read, and the inner one is a null value.
pub trait SkillDataView {
    fn read_id(&self) -> Option<String>;
    fn read_name(&self) -> Option<String>;
    fn read_icon(&self) -> Option<String>;
    fn read_source_skill_id(&self) -> Option<Option<String>>;
    fn read_prompt(&self) -> Option<String>;
    /// `ReadSource`: fails for a value that is not a `SkillSource`.
    fn read_source(&self) -> Option<MojomSkillSource>;
    fn read_description(&self) -> Option<String>;
    fn read_curated_by(&self) -> Option<Option<String>>;
    fn read_image_url(&self) -> Option<Option<GURL>>;
    fn read_category(&self) -> Option<Option<String>>;
    fn read_creation_time(&self) -> Option<Time>;
    fn read_last_update_time(&self) -> Option<Time>;
    fn enabled(&self) -> bool;
}

/// The reads of `skills::mojom::TopicInfoDataView`.
pub trait TopicInfoDataView {
    fn read_category_name(&self) -> Option<String>;
    fn read_display_name(&self) -> Option<String>;
}

/// `base::Uuid::ParseCaseInsensitive(...).is_valid()`: 36 characters, with a
/// hyphen at 8, 13, 18 and 23, and hexadecimal digits elsewhere, in either case.
pub fn is_valid_case_insensitive_uuid(input: &[u8]) -> bool {
    const UUID_LENGTH: usize = 36;
    if input.len() != UUID_LENGTH {
        return false;
    }
    input.iter().enumerate().all(|(index, &c)| {
        if matches!(index, 8 | 13 | 18 | 23) {
            c == b'-'
        } else {
            c.is_ascii_hexdigit()
        }
    })
}

/// `StructTraits<skills::mojom::SkillDataView, skills::Skill>::Read`.
///
/// The source skill id must be empty, or a valid UUID on a skill derived from
/// a first-party skill. A derived skill must have one.
pub fn read_skill(data: &dyn SkillDataView) -> Option<Skill> {
    let id = data.read_id()?;
    let name = data.read_name()?;
    let icon = data.read_icon()?;
    let source_skill_id = data.read_source_skill_id()?;
    let prompt = data.read_prompt()?;
    let source = skill_source_from_mojom(data.read_source()?);
    let description = data.read_description()?;
    let curated_by = data.read_curated_by()?;
    let image_url = data.read_image_url()?;
    let creation_time = data.read_creation_time()?;
    let last_update_time = data.read_last_update_time()?;
    let category = data.read_category()?;

    let is_derived_from_first_party = source == SkillSource::SKILL_SOURCE_DERIVED_FROM_FIRST_PARTY;
    // If the source skill id is set, the source must be derived from a first
    // party skill, and the id must be a valid UUID.
    match source_skill_id.as_deref().filter(|id| !id.is_empty()) {
        Some(id) => {
            if !is_valid_case_insensitive_uuid(id.as_bytes()) || !is_derived_from_first_party {
                return None;
            }
        }
        // An empty id is invalid for a derived skill.
        None if is_derived_from_first_party => return None,
        None => {}
    }
    Some(Skill {
        id,
        name,
        icon,
        source_skill_id: source_skill_id.unwrap_or_default(),
        prompt,
        source,
        description,
        curated_by: curated_by.unwrap_or_default(),
        image_url: image_url.unwrap_or_default(),
        category: category.unwrap_or_default(),
        creation_time,
        last_update_time,
        enabled: data.enabled(),
    })
}

/// `StructTraits<skills::mojom::TopicInfoDataView, skills::proto::TopicInfo>::Read`.
pub fn read_topic_info(data: &dyn TopicInfoDataView) -> Option<TopicInfo> {
    Some(TopicInfo {
        category_name: data.read_category_name()?,
        display_name: data.read_display_name()?,
    })
}

/// The values that `StructTraits<SkillDataView, Skill>` gives to the
/// serializer: the nullable fields are null when they are empty.
#[derive(Clone, Debug, PartialEq)]
pub struct SerializedSkill {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub source_skill_id: String,
    pub prompt: String,
    pub source: MojomSkillSource,
    pub description: String,
    pub curated_by: Option<String>,
    pub image_url: Option<GURL>,
    pub category: Option<String>,
    pub creation_time: Time,
    pub last_update_time: Time,
    pub enabled: bool,
}

/// The `StructTraits` getters of `skills::Skill`.
///
/// # Panics
///
/// If the skill's source has no `skills::mojom::SkillSource`. The C++
/// `EnumTraits::ToMojom` has `NOTREACHED()` for such a value.
pub fn serialize_skill(skill: &Skill) -> SerializedSkill {
    let source = match skill_source_to_mojom(skill.source) {
        Some(source) => source,
        None => panic!("no skills::mojom::SkillSource for {:?}", skill.source),
    };
    SerializedSkill {
        id: skill.id.clone(),
        name: skill.name.clone(),
        icon: skill.icon.clone(),
        source_skill_id: skill.source_skill_id.clone(),
        prompt: skill.prompt.clone(),
        source,
        description: skill.description.clone(),
        curated_by: (!skill.curated_by.is_empty()).then(|| skill.curated_by.clone()),
        image_url: (!skill.image_url.is_empty()).then(|| skill.image_url.clone()),
        category: (!skill.category.is_empty()).then(|| skill.category.clone()),
        creation_time: skill.creation_time,
        last_update_time: skill.last_update_time,
        enabled: skill.enabled,
    }
}

impl SkillDataView for SerializedSkill {
    fn read_id(&self) -> Option<String> {
        Some(self.id.clone())
    }
    fn read_name(&self) -> Option<String> {
        Some(self.name.clone())
    }
    fn read_icon(&self) -> Option<String> {
        Some(self.icon.clone())
    }
    fn read_source_skill_id(&self) -> Option<Option<String>> {
        Some(Some(self.source_skill_id.clone()))
    }
    fn read_prompt(&self) -> Option<String> {
        Some(self.prompt.clone())
    }
    fn read_source(&self) -> Option<MojomSkillSource> {
        Some(self.source)
    }
    fn read_description(&self) -> Option<String> {
        Some(self.description.clone())
    }
    fn read_curated_by(&self) -> Option<Option<String>> {
        Some(self.curated_by.clone())
    }
    fn read_image_url(&self) -> Option<Option<GURL>> {
        Some(self.image_url.clone())
    }
    fn read_category(&self) -> Option<Option<String>> {
        Some(self.category.clone())
    }
    fn read_creation_time(&self) -> Option<Time> {
        Some(self.creation_time)
    }
    fn read_last_update_time(&self) -> Option<Time> {
        Some(self.last_update_time)
    }
    fn enabled(&self) -> bool {
        self.enabled
    }
}

#[cfg(test)]
mod tests {
    use chromium_base::time::TimeDelta;

    use super::*;

    /// The serialized form of a topic, with its two fields.
    struct SerializedTopic {
        category_name: Option<String>,
        display_name: Option<String>,
    }

    impl TopicInfoDataView for SerializedTopic {
        fn read_category_name(&self) -> Option<String> {
            self.category_name.clone()
        }
        fn read_display_name(&self) -> Option<String> {
            self.display_name.clone()
        }
    }

    fn topic(category_name: &str, display_name: &str) -> TopicInfo {
        TopicInfo {
            category_name: category_name.to_owned(),
            display_name: display_name.to_owned(),
        }
    }

    fn sample_skill() -> Skill {
        Skill {
            id: "6f9619ff-8b86-4d11-b42d-00c04fc964ff".to_owned(),
            name: "Summarize".to_owned(),
            icon: "icon".to_owned(),
            prompt: "Summarize the page.".to_owned(),
            description: "Makes a summary".to_owned(),
            curated_by: "Curator".to_owned(),
            image_url: url_parse_s1::gurl("https://example.com/image.png"),
            category: "Writing".to_owned(),
            creation_time: Time::UNIX_EPOCH + TimeDelta::from_secs(1_000),
            last_update_time: Time::UNIX_EPOCH + TimeDelta::from_secs(2_000),
            source: SkillSource::SKILL_SOURCE_USER_CREATED,
            enabled: false,
            ..Default::default()
        }
    }

    #[test]
    fn topic_info_roundtrip() {
        let original = topic("Category", "Display");
        let serialized = SerializedTopic {
            category_name: Some(original.category_name.clone()),
            display_name: Some(original.display_name.clone()),
        };
        assert_eq!(Some(original), read_topic_info(&serialized));
    }

    #[test]
    fn topic_info_fails_when_a_field_does_not_read() {
        let serialized = SerializedTopic {
            category_name: Some("Category".to_owned()),
            display_name: None,
        };
        assert_eq!(None, read_topic_info(&serialized));
    }

    #[test]
    fn skill_roundtrip() {
        let skill = sample_skill();
        let read = read_skill(&serialize_skill(&skill)).expect("the skill reads back");
        assert_eq!(skill.id, read.id);
        assert_eq!(skill.name, read.name);
        assert_eq!(skill.icon, read.icon);
        assert_eq!(skill.prompt, read.prompt);
        assert_eq!(skill.description, read.description);
        assert_eq!(skill.curated_by, read.curated_by);
        assert_eq!(skill.image_url, read.image_url);
        assert_eq!(skill.source, read.source);
        assert_eq!(skill.category, read.category);
        assert_eq!(skill.enabled, read.enabled);
        assert_eq!(skill.creation_time, read.creation_time);
        assert_eq!(skill.last_update_time, read.last_update_time);
    }

    #[test]
    fn skill_derived_roundtrip() {
        let mut skill = sample_skill();
        skill.source = SkillSource::SKILL_SOURCE_DERIVED_FROM_FIRST_PARTY;
        skill.source_skill_id = "6F9619FF-8B86-4D11-B42D-00C04FC964FF".to_owned();
        let read = read_skill(&serialize_skill(&skill)).expect("the skill reads back");
        assert_eq!(skill.id, read.id);
        assert_eq!(skill.source_skill_id, read.source_skill_id);
        assert_eq!(skill.source, read.source);
    }

    #[test]
    fn skill_invalid_derived_no_id() {
        let mut skill = sample_skill();
        skill.source = SkillSource::SKILL_SOURCE_DERIVED_FROM_FIRST_PARTY;
        assert!(read_skill(&serialize_skill(&skill)).is_none());
    }

    #[test]
    fn skill_invalid_derived_invalid_id() {
        let mut skill = sample_skill();
        skill.source = SkillSource::SKILL_SOURCE_DERIVED_FROM_FIRST_PARTY;
        skill.source_skill_id = "not-a-uuid".to_owned();
        assert!(read_skill(&serialize_skill(&skill)).is_none());
    }

    #[test]
    fn skill_invalid_non_derived_with_id() {
        let mut skill = sample_skill();
        skill.source = SkillSource::SKILL_SOURCE_USER_CREATED;
        skill.source_skill_id = "6f9619ff-8b86-4d11-b42d-00c04fc964ff".to_owned();
        assert!(read_skill(&serialize_skill(&skill)).is_none());
    }

    #[test]
    fn skill_source_values_are_paired() {
        for (source, mojom) in [
            (SkillSource::SKILL_SOURCE_UNKNOWN, MojomSkillSource::Unknown),
            (
                SkillSource::SKILL_SOURCE_FIRST_PARTY,
                MojomSkillSource::FirstParty,
            ),
            (
                SkillSource::SKILL_SOURCE_USER_CREATED,
                MojomSkillSource::UserCreated,
            ),
            (
                SkillSource::SKILL_SOURCE_DERIVED_FROM_FIRST_PARTY,
                MojomSkillSource::DerivedFromFirstParty,
            ),
            (
                SkillSource::SKILL_SOURCE_ENTERPRISE,
                MojomSkillSource::Enterprise,
            ),
            (
                SkillSource::SKILL_SOURCE_DERIVED_FROM_ENTERPRISE,
                MojomSkillSource::DerivedFromEnterprise,
            ),
        ] {
            assert_eq!(Some(mojom), skill_source_to_mojom(source));
            assert_eq!(source, skill_source_from_mojom(mojom));
        }
    }

    #[test]
    fn uuid_format() {
        assert!(is_valid_case_insensitive_uuid(
            b"6f9619ff-8b86-4d11-b42d-00c04fc964ff"
        ));
        assert!(!is_valid_case_insensitive_uuid(
            b"6f9619ff-8b86-4d11-b42d-00c04fc964fg"
        ));
        assert!(!is_valid_case_insensitive_uuid(
            b"6f9619ff08b8-6d11-b42d-00c04fc964ff0"
        ));
        assert!(!is_valid_case_insensitive_uuid(b""));
    }
}
