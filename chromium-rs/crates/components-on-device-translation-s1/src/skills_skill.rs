// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/skills/public/skill.{h,cc}`.

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::sync::protocol::skill_specifics::SkillSource;
use url_s2::gurl::GURL;

/// `Skill`: a skill that the user can use.
#[derive(Clone, Debug)]
pub struct Skill {
    /// A unique identifier for the skill. It is a GUID now, but can be other IDs
    /// in the future.
    pub id: String,
    /// The ID of the source skill this skill is derived from.
    pub source_skill_id: String,
    /// The user-facing name of the skill.
    pub name: String,
    /// The icon for the skill.
    pub icon: String,
    /// The underlying LLM prompt for the skill.
    pub prompt: String,
    /// The description of the skill.
    pub description: String,
    /// The name of the curator for this skill, if any.
    pub curated_by: String,
    /// The image URL associated with the skill.
    pub image_url: GURL,
    /// The category of the skill.
    pub category: String,
    /// The source of the skill, which can be 1P or user created.
    pub source: SkillSource,
    /// The time when the skill was created.
    pub creation_time: Time,
    /// The time when the skill was last updated.
    pub last_update_time: Time,
    /// Whether the skill is enabled.
    pub enabled: bool,
}

impl Skill {
    /// The longest name of a skill.
    pub const MAX_NAME_LENGTH: usize = 20;
    /// The longest description of a skill.
    pub const MAX_DESCRIPTION_LENGTH: usize = 100;
    /// The longest prompt of a skill.
    pub const MAX_PROMPT_LENGTH: usize = 20000;

    /// `Skill(id, name, icon, prompt)`: a user created skill with the other
    /// fields at their defaults.
    pub fn new(id: &str, name: &str, icon: &str, prompt: &str) -> Skill {
        Skill::with_details(
            id,
            name,
            icon,
            prompt,
            "",
            "",
            GURL::default(),
            SkillSource::SKILL_SOURCE_USER_CREATED,
            "",
        )
    }

    /// `Skill(id, name, icon, prompt, description, curated_by, image_url, source,
    /// category)`. The creation time is now, and the last update time is the
    /// creation time.
    #[allow(clippy::too_many_arguments)]
    pub fn with_details(
        id: &str,
        name: &str,
        icon: &str,
        prompt: &str,
        description: &str,
        curated_by: &str,
        image_url: GURL,
        source: SkillSource,
        category: &str,
    ) -> Skill {
        let now = time_now();
        Skill {
            id: id.to_owned(),
            name: name.to_owned(),
            icon: icon.to_owned(),
            prompt: prompt.to_owned(),
            description: description.to_owned(),
            curated_by: curated_by.to_owned(),
            image_url,
            category: category.to_owned(),
            source,
            creation_time: now,
            last_update_time: now,
            ..Skill::blank()
        }
    }

    /// The skill of `Skill()`: empty text, no image, a user created source, now
    /// as the creation and update time, and enabled.
    fn blank() -> Skill {
        let now = time_now();
        Skill {
            id: String::new(),
            source_skill_id: String::new(),
            name: String::new(),
            icon: String::new(),
            prompt: String::new(),
            description: String::new(),
            curated_by: String::new(),
            image_url: GURL::default(),
            category: String::new(),
            source: SkillSource::SKILL_SOURCE_USER_CREATED,
            creation_time: now,
            last_update_time: now,
            enabled: true,
        }
    }
}

impl Default for Skill {
    /// `Skill()`.
    fn default() -> Self {
        Skill::blank()
    }
}

impl fmt::Display for Skill {
    /// `operator<<`. A boolean is written as 0 or 1, as C++ writes it without
    /// `boolalpha`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{id: \"{}\", name: \"{}\", icon: \"{}\", prompt: \"{}\", description: \"{}\", \
             source_skill_id: \"{}\", source: {}, category: \"{}\", enabled: {}}}",
            self.id,
            self.name,
            self.icon,
            self.prompt,
            self.description,
            self.source_skill_id,
            self.source.0,
            self.category,
            u8::from(self.enabled)
        )
    }
}

/// `base::Time::Now()`: the wall-clock time now.
fn time_now() -> Time {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn construction_sets_the_fields() {
        let mut skill = Skill::new("test_id", "test_name", "test_icon", "test_prompt");
        skill.source_skill_id = "test_source_skill_id".to_owned();
        skill.category = "test_category".to_owned();
        assert_eq!(skill.id, "test_id");
        assert_eq!(skill.source_skill_id, "test_source_skill_id");
        assert_eq!(skill.name, "test_name");
        assert_eq!(skill.icon, "test_icon");
        assert_eq!(skill.prompt, "test_prompt");
        assert_eq!(skill.category, "test_category");
        assert!(skill.enabled);
    }

    #[test]
    fn display_writes_the_fields_as_the_cpp_does() {
        let skill = Skill::new("id", "name", "icon", "prompt");
        assert_eq!(
            skill.to_string(),
            "{id: \"id\", name: \"name\", icon: \"icon\", prompt: \"prompt\", description: \"\", \
             source_skill_id: \"\", source: 2, category: \"\", enabled: 1}"
        );
    }
}
