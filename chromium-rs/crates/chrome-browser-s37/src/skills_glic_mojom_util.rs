// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/skills/skills_glic_mojom_util.{h,cc}`.
//!
//! The Glic mojom types (`glic::mojom::SkillSource` and `SkillPreview`, from
//! `chrome/browser/glic/host/glic.mojom`) have no Rust form in `chromium-mojom`,
//! so the module `glic_mojom` below holds the variants and fields that these
//! functions use, with the names of the mojom. The Rust enum has no numeric
//! values; the mojom numbers its variants 0 to 5 in the order used here.

use chromium_base::time::Time;
use chromium_proto::components::sync::protocol::skill_specifics::SkillSource as SyncPbSkillSource;
use components_on_device_translation_s1::skills_skill::Skill;
use url_s2::gurl::GURL;

/// Stand-in for `glic::mojom`: the skill source and preview types.
pub mod glic_mojom {
    use super::{Time, GURL};

    /// `glic::mojom::SkillSource`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum SkillSource {
        Unknown,
        FirstParty,
        UserCreated,
        DerivedFromFirstParty,
        Enterprise,
        DerivedFromEnterprise,
    }

    /// `glic::mojom::SkillPreview`, as `SkillPreview::New` takes its fields.
    #[derive(Clone, Debug, PartialEq)]
    pub struct SkillPreview {
        pub id: String,
        pub name: String,
        pub icon: String,
        pub source: SkillSource,
        pub description: String,
        pub curated_by: Option<String>,
        pub image_url: Option<GURL>,
        pub category: Option<String>,
        pub creation_time: Option<Time>,
        pub enabled: bool,
    }
}

use glic_mojom::{SkillPreview, SkillSource};

/// `SyncPbToGlicMojomSkillSource()`. A value outside the enum is a
/// `NOTREACHED()`, which panics.
pub fn sync_pb_to_glic_mojom_skill_source(source: SyncPbSkillSource) -> SkillSource {
    match source {
        SyncPbSkillSource::SKILL_SOURCE_UNKNOWN => SkillSource::Unknown,
        SyncPbSkillSource::SKILL_SOURCE_FIRST_PARTY => SkillSource::FirstParty,
        SyncPbSkillSource::SKILL_SOURCE_USER_CREATED => SkillSource::UserCreated,
        SyncPbSkillSource::SKILL_SOURCE_DERIVED_FROM_FIRST_PARTY => {
            SkillSource::DerivedFromFirstParty
        }
        SyncPbSkillSource::SKILL_SOURCE_ENTERPRISE => SkillSource::Enterprise,
        SyncPbSkillSource::SKILL_SOURCE_DERIVED_FROM_ENTERPRISE => {
            SkillSource::DerivedFromEnterprise
        }
        other => panic!("unknown skill source {}", other.0),
    }
}

/// `GlicMojomToSyncPbSkillSource()`.
pub fn glic_mojom_to_sync_pb_skill_source(source: SkillSource) -> SyncPbSkillSource {
    match source {
        SkillSource::Unknown => SyncPbSkillSource::SKILL_SOURCE_UNKNOWN,
        SkillSource::FirstParty => SyncPbSkillSource::SKILL_SOURCE_FIRST_PARTY,
        SkillSource::UserCreated => SyncPbSkillSource::SKILL_SOURCE_USER_CREATED,
        SkillSource::DerivedFromFirstParty => {
            SyncPbSkillSource::SKILL_SOURCE_DERIVED_FROM_FIRST_PARTY
        }
        SkillSource::Enterprise => SyncPbSkillSource::SKILL_SOURCE_ENTERPRISE,
        SkillSource::DerivedFromEnterprise => {
            SyncPbSkillSource::SKILL_SOURCE_DERIVED_FROM_ENTERPRISE
        }
    }
}

/// `SkillToGlicMojomSkillPreview()`. The C++ `CHECK(skill)` is the caller's
/// reference here. Empty text fields become `None`, as in the C++.
pub fn skill_to_glic_mojom_skill_preview(skill: &Skill) -> Box<SkillPreview> {
    let image_url = (!skill.image_url.is_empty()).then(|| skill.image_url.clone());
    let curated_by = (!skill.curated_by.is_empty()).then(|| skill.curated_by.clone());
    let category = (!skill.category.is_empty()).then(|| skill.category.clone());
    let creation_time = (!skill.creation_time.is_null()).then_some(skill.creation_time);
    Box::new(SkillPreview {
        id: skill.id.clone(),
        name: skill.name.clone(),
        icon: skill.icon.clone(),
        source: sync_pb_to_glic_mojom_skill_source(skill.source),
        description: skill.description.clone(),
        curated_by,
        image_url,
        category,
        creation_time,
        enabled: skill.enabled,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    const ALL_SYNC: [(SyncPbSkillSource, SkillSource); 6] = [
        (
            SyncPbSkillSource::SKILL_SOURCE_UNKNOWN,
            SkillSource::Unknown,
        ),
        (
            SyncPbSkillSource::SKILL_SOURCE_FIRST_PARTY,
            SkillSource::FirstParty,
        ),
        (
            SyncPbSkillSource::SKILL_SOURCE_USER_CREATED,
            SkillSource::UserCreated,
        ),
        (
            SyncPbSkillSource::SKILL_SOURCE_DERIVED_FROM_FIRST_PARTY,
            SkillSource::DerivedFromFirstParty,
        ),
        (
            SyncPbSkillSource::SKILL_SOURCE_ENTERPRISE,
            SkillSource::Enterprise,
        ),
        (
            SyncPbSkillSource::SKILL_SOURCE_DERIVED_FROM_ENTERPRISE,
            SkillSource::DerivedFromEnterprise,
        ),
    ];

    #[test]
    fn sources_map_both_ways() {
        for (sync, glic) in ALL_SYNC {
            assert_eq!(sync_pb_to_glic_mojom_skill_source(sync), glic);
            assert_eq!(glic_mojom_to_sync_pb_skill_source(glic), sync);
        }
    }

    #[test]
    #[should_panic(expected = "unknown skill source")]
    fn unknown_source_value_panics() {
        let _ = sync_pb_to_glic_mojom_skill_source(SyncPbSkillSource(99));
    }

    #[test]
    fn preview_keeps_set_fields_and_drops_empty_ones() {
        let mut skill = Skill::new("id-1", "Name", "icon", "prompt");
        skill.enabled = true;
        skill.creation_time = Time::default();
        let preview = skill_to_glic_mojom_skill_preview(&skill);
        assert_eq!(preview.id, "id-1");
        assert_eq!(preview.name, "Name");
        assert_eq!(preview.icon, "icon");
        assert_eq!(preview.source, SkillSource::UserCreated);
        assert_eq!(preview.curated_by, None);
        assert_eq!(preview.image_url, None);
        assert_eq!(preview.category, None);
        assert_eq!(preview.creation_time, None);
        assert!(preview.enabled);

        skill.creation_time = Time::from_origin(TimeDelta::from_secs(5));
        skill.image_url = GURL::default();
        let preview = skill_to_glic_mojom_skill_preview(&skill);
        assert_eq!(preview.creation_time, Some(skill.creation_time));
    }
}
