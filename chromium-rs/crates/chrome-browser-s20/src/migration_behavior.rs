// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chrome/browser/web_applications/model/migration_behavior.{h,cc}`: converts
//! between the blink migration behaviour and its stored proto form.

pub use third_party_blink_s1::manifest_types::ManifestMigrationBehavior as MigrationBehavior;

/// `web_app::proto::WebAppMigrationBehavior`, from
/// `chrome/browser/web_applications/proto/web_app.proto`. That proto has no
/// generated module in `chromium-proto`, so the values are written here as the
/// .proto file gives them. Like every proto enum, it can hold any number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct WebAppMigrationBehavior(pub i32);

impl WebAppMigrationBehavior {
    pub const WEB_APP_MIGRATION_BEHAVIOR_UNSPECIFIED: Self = Self(0);
    pub const WEB_APP_MIGRATION_BEHAVIOR_FORCE: Self = Self(1);
    pub const WEB_APP_MIGRATION_BEHAVIOR_SUGGEST: Self = Self(2);
}

/// `web_app::ToProtoMigrationBehavior`.
pub fn to_proto_migration_behavior(behavior: MigrationBehavior) -> WebAppMigrationBehavior {
    match behavior {
        MigrationBehavior::Force => WebAppMigrationBehavior::WEB_APP_MIGRATION_BEHAVIOR_FORCE,
        MigrationBehavior::Suggest => WebAppMigrationBehavior::WEB_APP_MIGRATION_BEHAVIOR_SUGGEST,
    }
}

/// `web_app::IsValidProtoMigrationBehavior`: true only for FORCE and SUGGEST.
/// UNSPECIFIED and numbers that the enum does not have are not valid.
pub fn is_valid_proto_migration_behavior(proto_behavior: WebAppMigrationBehavior) -> bool {
    matches!(
        proto_behavior,
        WebAppMigrationBehavior::WEB_APP_MIGRATION_BEHAVIOR_FORCE
            | WebAppMigrationBehavior::WEB_APP_MIGRATION_BEHAVIOR_SUGGEST
    )
}

/// `web_app::FromProtoMigrationBehavior`.
///
/// # Panics
///
/// Panics for UNSPECIFIED, and for numbers that the enum does not have. The
/// C++ code has `NOTREACHED()` there, which ends the process.
pub fn from_proto_migration_behavior(proto_behavior: WebAppMigrationBehavior) -> MigrationBehavior {
    match proto_behavior {
        WebAppMigrationBehavior::WEB_APP_MIGRATION_BEHAVIOR_FORCE => MigrationBehavior::Force,
        WebAppMigrationBehavior::WEB_APP_MIGRATION_BEHAVIOR_SUGGEST => MigrationBehavior::Suggest,
        other => panic!("unexpected proto migration behavior {}", other.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_both_ways() {
        assert_eq!(
            to_proto_migration_behavior(MigrationBehavior::Force),
            WebAppMigrationBehavior::WEB_APP_MIGRATION_BEHAVIOR_FORCE
        );
        assert_eq!(
            to_proto_migration_behavior(MigrationBehavior::Suggest),
            WebAppMigrationBehavior::WEB_APP_MIGRATION_BEHAVIOR_SUGGEST
        );
        assert_eq!(
            from_proto_migration_behavior(
                WebAppMigrationBehavior::WEB_APP_MIGRATION_BEHAVIOR_FORCE
            ),
            MigrationBehavior::Force
        );
        assert_eq!(
            from_proto_migration_behavior(
                WebAppMigrationBehavior::WEB_APP_MIGRATION_BEHAVIOR_SUGGEST
            ),
            MigrationBehavior::Suggest
        );
    }

    #[test]
    fn only_force_and_suggest_are_valid() {
        assert!(is_valid_proto_migration_behavior(
            WebAppMigrationBehavior::WEB_APP_MIGRATION_BEHAVIOR_FORCE
        ));
        assert!(is_valid_proto_migration_behavior(
            WebAppMigrationBehavior::WEB_APP_MIGRATION_BEHAVIOR_SUGGEST
        ));
        assert!(!is_valid_proto_migration_behavior(
            WebAppMigrationBehavior::WEB_APP_MIGRATION_BEHAVIOR_UNSPECIFIED
        ));
        assert!(!is_valid_proto_migration_behavior(WebAppMigrationBehavior(
            3
        )));
    }

    #[test]
    #[should_panic]
    fn unspecified_is_not_reached() {
        from_proto_migration_behavior(
            WebAppMigrationBehavior::WEB_APP_MIGRATION_BEHAVIOR_UNSPECIFIED,
        );
    }
}
