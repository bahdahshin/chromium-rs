// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/sync/protocol/collaboration_metadata.{h,cc}`.

use chromium_proto::components::sync::protocol::entity_metadata::{
    EntityMetadata_CollaborationMetadata, EntityMetadata_CollaborationMetadata_Attribution,
};
use chromium_proto::components::sync::protocol::sync_entity::{
    SyncEntity_CollaborationMetadata, SyncEntity_CollaborationMetadata_Attribution,
};
use components_sync_s4::base::collaboration_id::CollaborationId;
use google_apis_gaia_s1::gaia_id::GaiaId;

/// `syncer::CollaborationMetadata`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CollaborationMetadata {
    /// The account that created the entity (may be empty).
    created_by: GaiaId,
    /// The account that last updated the entity (may be empty).
    last_updated_by: GaiaId,
    /// The collaboration ID of the entity.
    collaboration_id: CollaborationId,
}

impl CollaborationMetadata {
    /// `FromRemoteProto`.
    pub fn from_remote_proto(remote_proto: &SyncEntity_CollaborationMetadata) -> Self {
        Self {
            created_by: GaiaId::new(
                remote_proto
                    .creation_attribution()
                    .obfuscated_gaia_id()
                    .to_owned(),
            ),
            last_updated_by: GaiaId::new(
                remote_proto
                    .last_update_attribution()
                    .obfuscated_gaia_id()
                    .to_owned(),
            ),
            collaboration_id: CollaborationId::new(remote_proto.collaboration_id().to_owned()),
        }
    }

    /// `FromLocalProto`.
    pub fn from_local_proto(local_proto: &EntityMetadata_CollaborationMetadata) -> Self {
        Self {
            created_by: GaiaId::new(
                local_proto
                    .creation_attribution()
                    .obfuscated_gaia_id()
                    .to_owned(),
            ),
            last_updated_by: GaiaId::new(
                local_proto
                    .last_update_attribution()
                    .obfuscated_gaia_id()
                    .to_owned(),
            ),
            collaboration_id: CollaborationId::new(local_proto.collaboration_id().to_owned()),
        }
    }

    /// `ForLocalChange`. For a new entity, `changed_by` is used for both
    /// `created_by` and `last_updated_by`.
    pub fn for_local_change(changed_by: &GaiaId, collaboration_id: &CollaborationId) -> Self {
        Self {
            created_by: changed_by.clone(),
            last_updated_by: changed_by.clone(),
            collaboration_id: collaboration_id.clone(),
        }
    }

    /// `created_by()`.
    pub fn created_by(&self) -> &GaiaId {
        &self.created_by
    }

    /// `last_updated_by()`.
    pub fn last_updated_by(&self) -> &GaiaId {
        &self.last_updated_by
    }

    /// `collaboration_id()`.
    pub fn collaboration_id(&self) -> &CollaborationId {
        &self.collaboration_id
    }

    /// `ToRemoteProto`. An empty ID gives no attribution message.
    pub fn to_remote_proto(&self) -> SyncEntity_CollaborationMetadata {
        let attribution = |id: &GaiaId| {
            (!id.empty()).then(|| SyncEntity_CollaborationMetadata_Attribution {
                obfuscated_gaia_id: Some(id.as_str().to_owned()),
                ..Default::default()
            })
        };
        SyncEntity_CollaborationMetadata {
            creation_attribution: attribution(&self.created_by),
            last_update_attribution: attribution(&self.last_updated_by),
            collaboration_id: Some(self.collaboration_id.value().to_owned()),
            ..Default::default()
        }
    }

    /// `ToLocalProto`. An empty ID gives no attribution message.
    pub fn to_local_proto(&self) -> EntityMetadata_CollaborationMetadata {
        let attribution = |id: &GaiaId| {
            (!id.empty()).then(|| EntityMetadata_CollaborationMetadata_Attribution {
                obfuscated_gaia_id: Some(id.as_str().to_owned()),
                ..Default::default()
            })
        };
        EntityMetadata_CollaborationMetadata {
            creation_attribution: attribution(&self.created_by),
            last_update_attribution: attribution(&self.last_updated_by),
            collaboration_id: Some(self.collaboration_id.value().to_owned()),
            ..Default::default()
        }
    }

    /// `PrintTo`: the text that gtest prints for the value.
    pub fn print_to(&self) -> String {
        format!(
            "{{ collaboration_id: '{}', created_by: '{}', last_updated_by: '{}'}}",
            self.collaboration_id.value(),
            self.created_by.as_str(),
            self.last_updated_by.as_str(),
        )
    }

    /// `EstimateMemoryUsage()`: the memory that the three strings use on the
    /// heap. The estimate of a `std::string` is `capacity + 1` bytes, or 0 for
    /// a string kept inside the object (small-string optimisation). Rust has
    /// no such optimisation, so a string with no capacity counts 0 and any
    /// other string counts `capacity + 1`.
    pub fn estimate_memory_usage(&self) -> usize {
        string_memory_usage(self.created_by.text_capacity())
            .saturating_add(string_memory_usage(self.last_updated_by.text_capacity()))
            .saturating_add(string_memory_usage(self.collaboration_id.text_capacity()))
    }
}

/// The estimate of one string from its capacity, as `EstimateMemoryUsage` of
/// a `std::string` gives it.
fn string_memory_usage(capacity: usize) -> usize {
    if capacity == 0 {
        0
    } else {
        capacity.saturating_add(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLLABORATION_ID: &str = "collaboration";
    const CREATOR_ID: &str = "creator_id";
    const UPDATER_ID: &str = "updater_id";

    fn gaia(id: &str) -> GaiaId {
        GaiaId::new(id.to_owned())
    }

    fn collab(id: &str) -> CollaborationId {
        CollaborationId::new(id.to_owned())
    }

    #[test]
    fn serialize_and_deserialize_local_proto() {
        let local_proto = EntityMetadata_CollaborationMetadata {
            collaboration_id: Some(COLLABORATION_ID.to_owned()),
            creation_attribution: Some(EntityMetadata_CollaborationMetadata_Attribution {
                obfuscated_gaia_id: Some(CREATOR_ID.to_owned()),
                ..Default::default()
            }),
            last_update_attribution: Some(EntityMetadata_CollaborationMetadata_Attribution {
                obfuscated_gaia_id: Some(UPDATER_ID.to_owned()),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            CollaborationMetadata::from_local_proto(&local_proto).to_local_proto(),
            local_proto
        );
    }

    #[test]
    fn serialize_and_deserialize_remote_proto() {
        let remote_proto = SyncEntity_CollaborationMetadata {
            collaboration_id: Some(COLLABORATION_ID.to_owned()),
            creation_attribution: Some(SyncEntity_CollaborationMetadata_Attribution {
                obfuscated_gaia_id: Some(CREATOR_ID.to_owned()),
                ..Default::default()
            }),
            last_update_attribution: Some(SyncEntity_CollaborationMetadata_Attribution {
                obfuscated_gaia_id: Some(UPDATER_ID.to_owned()),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(
            CollaborationMetadata::from_remote_proto(&remote_proto).to_remote_proto(),
            remote_proto
        );
    }

    #[test]
    fn estimate_memory_usage_counts_string_capacities() {
        assert_eq!(CollaborationMetadata::default().estimate_memory_usage(), 0);
        // The metadata copies the IDs, and a copy of a `String` allocates only
        // its length, so each capacity is the length of the text.
        let metadata =
            CollaborationMetadata::for_local_change(&gaia(CREATOR_ID), &collab(COLLABORATION_ID));
        // Created by and last updated by are the same string.
        let expected = 2 * (CREATOR_ID.len() + 1) + (COLLABORATION_ID.len() + 1);
        assert_eq!(metadata.estimate_memory_usage(), expected);
    }

    #[test]
    fn serialize_local_change_to_protos() {
        // Creator and updater are the same for the local change.
        let metadata =
            CollaborationMetadata::for_local_change(&gaia(CREATOR_ID), &collab(COLLABORATION_ID));
        let expected_local_proto = EntityMetadata_CollaborationMetadata {
            collaboration_id: Some(COLLABORATION_ID.to_owned()),
            creation_attribution: Some(EntityMetadata_CollaborationMetadata_Attribution {
                obfuscated_gaia_id: Some(CREATOR_ID.to_owned()),
                ..Default::default()
            }),
            last_update_attribution: Some(EntityMetadata_CollaborationMetadata_Attribution {
                obfuscated_gaia_id: Some(CREATOR_ID.to_owned()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let expected_remote_proto = SyncEntity_CollaborationMetadata {
            collaboration_id: Some(COLLABORATION_ID.to_owned()),
            creation_attribution: Some(SyncEntity_CollaborationMetadata_Attribution {
                obfuscated_gaia_id: Some(CREATOR_ID.to_owned()),
                ..Default::default()
            }),
            last_update_attribution: Some(SyncEntity_CollaborationMetadata_Attribution {
                obfuscated_gaia_id: Some(CREATOR_ID.to_owned()),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(metadata.to_local_proto(), expected_local_proto);
        assert_eq!(metadata.to_remote_proto(), expected_remote_proto);
    }
}
