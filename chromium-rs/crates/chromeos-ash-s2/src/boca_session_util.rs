// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/boca_session_util.h` and `.cc`.
//!
//! Each function accepts a missing session (`None`, the C++ null pointer) and
//! returns an empty value for it.

use chromeos_ash_s1::boca_constants::MAIN_STUDENT_GROUP_NAME;
use chromium_proto::chromeos::ash::components::boca::proto::roster::{Roster, UserIdentity};
use chromium_proto::chromeos::ash::components::boca::proto::session::{Session, SessionConfig};

/// `GetSessionConfigSafe`: the config of the main student group, or an empty
/// config if there is none.
pub fn get_session_config_safe(session: Option<&Session>) -> SessionConfig {
    let Some(session) = session else {
        return SessionConfig::default();
    };
    session
        .student_group_configs
        .get(MAIN_STUDENT_GROUP_NAME)
        .cloned()
        .unwrap_or_default()
}

/// `GetStudentGroupsSafe`: the students of the first student group, or no students
/// if there are no student groups.
pub fn get_student_groups_safe(session: Option<&Session>) -> Vec<UserIdentity> {
    session
        .and_then(|session| session.roster().student_groups.first())
        .map(|group| group.students.clone())
        .unwrap_or_default()
}

/// `GetStudentGroupIdSafe`: the id of the first student group, or an empty string
/// if there are no student groups.
pub fn get_student_group_id_safe(session: Option<&Session>) -> String {
    session
        .and_then(|session| session.roster().student_groups.first())
        .map(|group| group.student_group_id.clone())
        .unwrap_or_default()
}

/// `GetRosterSafe`: the roster of the session, or an empty roster.
pub fn get_roster_safe(session: Option<&Session>) -> Roster {
    session
        .map(|session| session.roster().clone())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use chromium_proto::chromeos::ash::components::boca::proto::roster::StudentGroup;
    use chromium_proto::chromeos::ash::components::boca::proto::session::CaptionsConfig;
    use chromium_proto::wire::Message;

    use super::*;

    #[test]
    fn get_session_config_with_null_input_should_not_crash() {
        assert_eq!(
            SessionConfig::default().encode(),
            get_session_config_safe(None).encode()
        );

        let mut session = Session::default();
        assert_eq!(
            SessionConfig::default().encode(),
            get_session_config_safe(Some(&session)).encode()
        );

        session
            .student_group_configs
            .insert("test".to_string(), SessionConfig::default());
        assert_eq!(
            SessionConfig::default().encode(),
            get_session_config_safe(Some(&session)).encode()
        );

        let session_config = SessionConfig {
            captions_config: Some(CaptionsConfig {
                captions_enabled: true,
                ..Default::default()
            }),
            ..Default::default()
        };
        session
            .student_group_configs
            .insert(MAIN_STUDENT_GROUP_NAME.to_string(), session_config.clone());
        assert_eq!(
            session_config.encode(),
            get_session_config_safe(Some(&session)).encode()
        );
    }

    #[test]
    fn get_student_groups_with_null_input_should_not_crash() {
        assert_eq!(get_student_groups_safe(None).len(), 0);

        let mut session = Session::default();
        assert_eq!(get_student_groups_safe(Some(&session)).len(), 0);

        let group = StudentGroup {
            title: "main".to_string(),
            students: vec![UserIdentity {
                email: "test".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        session.roster = Some(Roster {
            student_groups: vec![group],
            ..Default::default()
        });
        assert_eq!(get_student_groups_safe(Some(&session)).len(), 1);
    }

    #[test]
    fn get_student_group_id_with_null_input_should_not_crash() {
        assert!(get_student_groups_safe(None).is_empty());

        let mut session = Session::default();
        assert!(get_student_group_id_safe(Some(&session)).is_empty());

        session.roster = Some(Roster {
            student_groups: vec![StudentGroup {
                title: "main".to_string(),
                student_group_id: "group_id".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        });
        assert_eq!(get_student_group_id_safe(Some(&session)), "group_id");
    }

    #[test]
    fn get_roster_with_null_input_should_not_crash() {
        assert_eq!(Roster::default().encode(), get_roster_safe(None).encode());

        let session = Session {
            roster: Some(Roster {
                roster_id: "123".to_string(),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(get_roster_safe(Some(&session)).roster_id, "123");
    }
}
