// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/actor/actor_task_metadata.{h,cc}`.
//!
//! `ActorTaskMetadata` keeps the writable mainframe origins and the agent
//! container configuration of an actor task. They come from the `Actions`
//! message.
//!
//! `AgentContainerConfig`, `LocationRule` and the related messages are the
//! generated types of `common_quality_data.proto`. `actions_data.proto` is not
//! generated in `chromium-proto`. This module writes the three messages that this
//! file reads: `Actions` (only its `task_metadata` field), `TaskMetadata` and
//! `SecurityMetadata`. The other fields of `Actions` are kept as unknown bytes,
//! as an unknown field is in the generated code. No other field of
//! `actions_data.proto` is read here.
//!
//! The origins are `url::Origin` values, created with `url_parse_s1::Url`. An
//! origin that is opaque is not kept, as in C++.

use chromium_proto::components::optimization_guide::proto::features::common_quality_data::AgentContainerConfig;
use chromium_proto::wire::{self, Message};
use url_parse_s1::{gurl, Url};
use url_s3::origin::Origin;

/// `optimization_guide::proto::SecurityMetadata`, from `actions_data.proto`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SecurityMetadata {
    pub added_writable_mainframe_origins: Vec<String>,
    pub agent_container_config: Option<AgentContainerConfig>,
    pub unknown_fields: Vec<u8>,
}

impl SecurityMetadata {
    /// `has_agent_container_config()`.
    pub fn has_agent_container_config(&self) -> bool {
        self.agent_container_config.is_some()
    }
}

impl Message for SecurityMetadata {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_rep::<wire::Str>(
                &mut self.added_writable_mainframe_origins,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            2 => wire::get_opt::<wire::Msg<AgentContainerConfig>>(
                &mut self.agent_container_config,
                2,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            _ => Ok(false),
        }
    }

    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }

    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_rep::<wire::Str>(w, 1, &self.added_writable_mainframe_origins);
        wire::put_opt::<wire::Msg<AgentContainerConfig>>(w, 2, &self.agent_container_config);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<SecurityMetadata> =
            std::sync::LazyLock::new(<SecurityMetadata as Default>::default);
        &DEFAULT
    }
}

/// `optimization_guide::proto::TaskMetadata`, from `actions_data.proto`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TaskMetadata {
    pub security: Option<SecurityMetadata>,
    pub unknown_fields: Vec<u8>,
}

impl TaskMetadata {
    /// `has_security()`.
    pub fn has_security(&self) -> bool {
        self.security.is_some()
    }
}

impl Message for TaskMetadata {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            1 => wire::get_opt::<wire::Msg<SecurityMetadata>>(
                &mut self.security,
                1,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            _ => Ok(false),
        }
    }

    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }

    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Msg<SecurityMetadata>>(w, 1, &self.security);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<TaskMetadata> =
            std::sync::LazyLock::new(<TaskMetadata as Default>::default);
        &DEFAULT
    }
}

/// `optimization_guide::proto::Actions`, from `actions_data.proto`. Only the
/// `task_metadata` field is kept. The other fields are unknown here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Actions {
    pub task_metadata: Option<TaskMetadata>,
    pub unknown_fields: Vec<u8>,
}

impl Actions {
    /// `has_task_metadata()`.
    pub fn has_task_metadata(&self) -> bool {
        self.task_metadata.is_some()
    }
}

impl Message for Actions {
    fn merge_field(
        &mut self,
        number: u32,
        wire: u8,
        r: &mut wire::Reader<'_>,
    ) -> Result<bool, wire::Error> {
        match number {
            4 => wire::get_opt::<wire::Msg<TaskMetadata>>(
                &mut self.task_metadata,
                4,
                wire,
                r,
                &mut self.unknown_fields,
            ),
            _ => Ok(false),
        }
    }

    fn unknown_mut(&mut self) -> &mut Vec<u8> {
        &mut self.unknown_fields
    }

    fn encode_to(&self, w: &mut Vec<u8>) {
        wire::put_opt::<wire::Msg<TaskMetadata>>(w, 4, &self.task_metadata);
        w.extend_from_slice(&self.unknown_fields);
    }

    fn default_instance() -> &'static Self {
        static DEFAULT: std::sync::LazyLock<Actions> =
            std::sync::LazyLock::new(<Actions as Default>::default);
        &DEFAULT
    }
}

/// `ActorTaskMetadata`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActorTaskMetadata {
    /// The origins are kept without duplicates, as in the C++ set.
    added_writable_mainframe_origins: Vec<Origin>,
    agent_container_config: Option<AgentContainerConfig>,
}

impl ActorTaskMetadata {
    /// `ActorTaskMetadata()`: no origins and no configuration.
    pub fn new() -> Self {
        Self::default()
    }

    /// `explicit ActorTaskMetadata(const Actions& actions)`.
    ///
    /// Origins that are not valid URLs are parsed to opaque origins, and those
    /// are left out.
    pub fn from_actions(actions: &Actions) -> Self {
        let mut metadata = Self::new();
        let Some(task_metadata) = actions.task_metadata.as_ref() else {
            return metadata;
        };
        let Some(security) = task_metadata.security.as_ref() else {
            return metadata;
        };
        for added_origin in &security.added_writable_mainframe_origins {
            let parsed_origin = Origin::create(&Url::default(), &gurl(added_origin));
            if parsed_origin.opaque() {
                continue;
            }
            if !metadata
                .added_writable_mainframe_origins
                .contains(&parsed_origin)
            {
                metadata
                    .added_writable_mainframe_origins
                    .push(parsed_origin);
            }
        }
        if security.has_agent_container_config() {
            metadata.agent_container_config = security.agent_container_config.clone();
        }
        metadata
    }

    /// `WithAddedWritableMainframeOriginsForTesting(origins)`.
    pub fn with_added_writable_mainframe_origins_for_testing(origins: Vec<Origin>) -> Self {
        let mut metadata = Self::new();
        for origin in origins {
            if !metadata.added_writable_mainframe_origins.contains(&origin) {
                metadata.added_writable_mainframe_origins.push(origin);
            }
        }
        metadata
    }

    /// `WithAgentContainerConfigForTesting(config_proto)`.
    pub fn with_agent_container_config_for_testing(config_proto: AgentContainerConfig) -> Self {
        let mut metadata = Self::new();
        metadata.agent_container_config = Some(config_proto);
        metadata
    }

    /// `added_writable_mainframe_origins()`.
    pub fn added_writable_mainframe_origins(&self) -> &[Origin] {
        &self.added_writable_mainframe_origins
    }

    /// `agent_container_config()`: `std::optional`, so `None` when not set.
    pub fn agent_container_config(&self) -> Option<&AgentContainerConfig> {
        self.agent_container_config.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::optimization_guide::proto::features::common_quality_data::{
        Location, LocationRule, Location_IdentifierOneofOneof, Protocol, RuleMetadata,
        RuleMetadata_ActuationCapability, RuleMetadata_AgentResource, Site,
    };

    fn origin(spec: &str) -> Origin {
        Origin::create(&Url::default(), &gurl(spec))
    }

    #[test]
    fn added_writable_mainframe_origins() {
        // Empty ActorTaskMetadata.
        {
            let metadata = ActorTaskMetadata::new();
            assert_eq!(metadata.added_writable_mainframe_origins().len(), 0);
        }
        // Actions proto does not have TaskMetadata.
        {
            let actions = Actions::default();
            let metadata = ActorTaskMetadata::from_actions(&actions);
            assert_eq!(metadata.added_writable_mainframe_origins().len(), 0);
        }
        // Actions proto does not have SecurityMetadata.
        {
            let actions = Actions {
                task_metadata: Some(TaskMetadata::default()),
                ..Actions::default()
            };
            let metadata = ActorTaskMetadata::from_actions(&actions);
            assert_eq!(metadata.added_writable_mainframe_origins().len(), 0);
        }
        // Actions has SecurityMetadata with no added origins.
        {
            let actions = Actions {
                task_metadata: Some(TaskMetadata {
                    security: Some(SecurityMetadata::default()),
                    ..TaskMetadata::default()
                }),
                ..Actions::default()
            };
            let metadata = ActorTaskMetadata::from_actions(&actions);
            assert_eq!(metadata.added_writable_mainframe_origins().len(), 0);
        }
        // Actions adds writable mainframe origins.
        {
            let actions = Actions {
                task_metadata: Some(TaskMetadata {
                    security: Some(SecurityMetadata {
                        added_writable_mainframe_origins: vec![
                            "https://a.foo.com".to_string(),
                            "https://b.bar.com".to_string(),
                        ],
                        ..SecurityMetadata::default()
                    }),
                    ..TaskMetadata::default()
                }),
                ..Actions::default()
            };
            let metadata = ActorTaskMetadata::from_actions(&actions);
            let origins = metadata.added_writable_mainframe_origins();
            assert_eq!(origins.len(), 2);
            assert!(origins.contains(&origin("https://a.foo.com")));
            assert!(origins.contains(&origin("https://b.bar.com")));
        }
    }

    #[test]
    fn opaque_origins_are_left_out() {
        let actions = Actions {
            task_metadata: Some(TaskMetadata {
                security: Some(SecurityMetadata {
                    added_writable_mainframe_origins: vec![
                        "not a url".to_string(),
                        "https://a.foo.com".to_string(),
                    ],
                    ..SecurityMetadata::default()
                }),
                ..TaskMetadata::default()
            }),
            ..Actions::default()
        };
        let metadata = ActorTaskMetadata::from_actions(&actions);
        assert_eq!(metadata.added_writable_mainframe_origins().len(), 1);
        assert!(metadata
            .added_writable_mainframe_origins()
            .contains(&origin("https://a.foo.com")));
    }

    #[test]
    fn agent_container_config() {
        let config = AgentContainerConfig {
            location_rules: vec![LocationRule {
                location: Some(Location {
                    identifier_oneof: Some(Location_IdentifierOneofOneof::Site(Site {
                        protocol: Some(Protocol::PROTOCOL_HTTPS),
                        domain: Some("example.com".to_string()),
                        ..Site::default()
                    })),
                    ..Location::default()
                }),
                metadata: Some(RuleMetadata {
                    capabilities: vec![RuleMetadata_ActuationCapability::CAPABILITY_ALL],
                    accessible_resources: vec![RuleMetadata_AgentResource::RESOURCE_SESSION],
                    ..RuleMetadata::default()
                }),
                ..LocationRule::default()
            }],
            ..AgentContainerConfig::default()
        };
        let actions = Actions {
            task_metadata: Some(TaskMetadata {
                security: Some(SecurityMetadata {
                    agent_container_config: Some(config.clone()),
                    ..SecurityMetadata::default()
                }),
                ..TaskMetadata::default()
            }),
            ..Actions::default()
        };
        let metadata = ActorTaskMetadata::from_actions(&actions);
        assert!(metadata.agent_container_config().is_some());
        assert_eq!(metadata.agent_container_config(), Some(&config));
    }

    #[test]
    fn agent_container_config_is_absent_without_it() {
        let actions = Actions {
            task_metadata: Some(TaskMetadata {
                security: Some(SecurityMetadata::default()),
                ..TaskMetadata::default()
            }),
            ..Actions::default()
        };
        let metadata = ActorTaskMetadata::from_actions(&actions);
        assert!(metadata.agent_container_config().is_none());
    }

    #[test]
    fn actions_round_trip_through_the_wire() {
        let actions = Actions {
            task_metadata: Some(TaskMetadata {
                security: Some(SecurityMetadata {
                    added_writable_mainframe_origins: vec!["https://a.foo.com".to_string()],
                    ..SecurityMetadata::default()
                }),
                ..TaskMetadata::default()
            }),
            ..Actions::default()
        };
        let bytes = actions.encode();
        let decoded = <Actions as Message>::decode(&bytes).unwrap_or_default();
        assert_eq!(decoded, actions);
    }
}
