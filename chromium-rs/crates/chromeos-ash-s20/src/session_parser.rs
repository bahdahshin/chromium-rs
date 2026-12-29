// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/ash/components/boca/session_api/session_parser`: conversion
//! between the JSON of the Boca server and the `boca::Session` proto.

use std::collections::BTreeMap;

use ash_constants_s1::ash_features::is_boca_spotlight_enabled;
use chromeos_ash_s1::boca_constants::{
    ACCESS_CODE_GROUP_NAME, ACTIVE_BUNDLE, ACTIVE_TAB, ACTIVITY, CAPTIONS_CONFIG, CAPTIONS_ENABLED,
    CODE, CONTENT_CONFIGS, DEVICES, DEVICE_ID, DEVICE_STATUS_STATE, DURATION, EMAIL, FAV_ICON,
    FULL_NAME, GAIA_ID, GEMINI_ENABLEMENT_STATE, GEMINI_STATE_DISABLED, GEMINI_STATE_ENABLED,
    GROUP_SOURCE, JOIN_CODE, JOIN_CODE_ENABLED, LOCKED, LOCKED_NAVIGATION_OPTIONS,
    LOCK_TO_APP_HOME, MAIN_STUDENT_GROUP_NAME, NANOS, NAVIGATION_TYPE, ON_TASK_CONFIG, PHOTO_URL,
    ROSTER, ROSTER_TITLE, SECONDS, SERVICE_ACCOUNT, SESSION_ID, SESSION_STATE,
    SPOTLIGHT_CONNECTION_CODE, SPOTLIGHT_CONNECTION_PARAM, START_TIME, STUDENTS, STUDENT_GROUPS,
    STUDENT_GROUPS_CONFIG, STUDENT_GROUP_ID, STUDENT_GROUP_TITLE, STUDENT_STATUS,
    STUDENT_STATUS_STATE, TACHYON_GROUP_ID, TEACHER, TITLE, TRANSLATIONS_ENABLED, URL, URL_TYPE,
    USER, VIEW_SCREEN_CONFIG, VIEW_SCREEN_REQUESTER, VIEW_SCREEN_STATE,
};
use chromium_base::feature::FeatureList;
use chromium_base::strings::string_to_int;
use chromium_base::value::{Dict, List, Value};
use chromium_proto::chromeos::ash::components::boca::proto::bundle::{
    ContentConfig, ContentConfig_ContentOneof, LockedNavigationOptions,
    LockedNavigationOptions_NavigationType, UrlType,
};
use chromium_proto::chromeos::ash::components::boca::proto::roster::UserIdentity;
use chromium_proto::chromeos::ash::components::boca::proto::roster::{
    Roster, StudentGroup, StudentGroup_GroupSource,
};
use chromium_proto::chromeos::ash::components::boca::proto::session::{
    CaptionsConfig, ConnectionParameter, GeminiEnablementState, OnTaskConfig, Session,
    SessionConfig, Session_SessionState, StudentDevice_StudentDeviceState, StudentStatus,
    StudentStatus_StudentState, ViewScreenConfig_ViewScreenState, ViewScreenDevice,
};
use google_apis_common_s1::base_requests::parse_json;

use chromeos_ash_s6::json_proto_converters::convert_user_identity_json_to_proto;

/// `base::DictValue::FindDict`.
fn dict_of<'a>(dict: &'a Dict, key: &str) -> Option<&'a Dict> {
    dict.get(key)?.as_dict()
}

/// `base::DictValue::FindString`.
fn str_of<'a>(dict: &'a Dict, key: &str) -> Option<&'a str> {
    dict.get(key)?.as_str()
}

/// `base::DictValue::FindBool`.
fn bool_of(dict: &Dict, key: &str) -> Option<bool> {
    dict.get(key)?.as_bool()
}

/// `base::DictValue::FindInt`. Only an integer value is found, not a double.
fn int_of(dict: &Dict, key: &str) -> Option<i32> {
    dict.get(key)?.as_int()
}

/// `base::DictValue::FindList`.
fn list_of<'a>(dict: &'a Dict, key: &str) -> Option<&'a List> {
    dict.get(key)?.as_list()
}

/// `base::DictValue::Set`.
fn put(dict: &mut Dict, key: &str, value: impl Into<Value>) {
    dict.insert(key.to_owned(), value.into());
}

/// An empty dictionary. A list item that is not a dictionary is read as an
/// empty one, and its fields are then all missing.
static EMPTY_DICT: Dict = BTreeMap::new();

/// `GetIfDict()` on a list item, with an empty dictionary for other values.
fn item_dict(value: &Value) -> &Dict {
    value.as_dict().unwrap_or(&EMPTY_DICT)
}

/// The URL of a content config, or "" when the oneof holds something else.
fn content_url(content: &ContentConfig) -> &str {
    match &content.content {
        Some(ContentConfig_ContentOneof::Url(url)) => url,
        _ => "",
    }
}

// Enum translation.

fn student_status_json_to_proto(status: &str) -> StudentStatus_StudentState {
    match status {
        "STUDENT_STATE_UNKNOWN" => StudentStatus_StudentState::STUDENT_STATE_UNKNOWN,
        "ADDED" => StudentStatus_StudentState::ADDED,
        "ACTIVE" => StudentStatus_StudentState::ACTIVE,
        "REMOVED_BY_OTHER_SESSION" => StudentStatus_StudentState::REMOVED_BY_OTHER_SESSION,
        "REMOVED_BY_BEING_TEACHER" => StudentStatus_StudentState::REMOVED_BY_BEING_TEACHER,
        "REMOVED_BY_TEACHER" => StudentStatus_StudentState::REMOVED_BY_TEACHER,
        "NOT_ADDED_CONFIGURED_AS_TEACHER" => {
            StudentStatus_StudentState::NOT_ADDED_CONFIGURED_AS_TEACHER
        }
        "NOT_ADDED_NOT_CONFIGURED" => StudentStatus_StudentState::NOT_ADDED_NOT_CONFIGURED,
        _ => StudentStatus_StudentState::STUDENT_STATE_UNKNOWN,
    }
}

fn device_status_json_to_proto(status: &str) -> StudentDevice_StudentDeviceState {
    match status {
        "STUDENT_DEVICE_STATE_UNKNOWN" => {
            StudentDevice_StudentDeviceState::STUDENT_DEVICE_STATE_UNKNOWN
        }
        "ACTIVE" => StudentDevice_StudentDeviceState::ACTIVE,
        "INACTIVE" => StudentDevice_StudentDeviceState::INACTIVE,
        _ => StudentDevice_StudentDeviceState::STUDENT_DEVICE_STATE_UNKNOWN,
    }
}

fn session_state_json_to_proto(state: &str) -> Session_SessionState {
    match state {
        "SESSION_STATE_UNKNOWN" => Session_SessionState::SESSION_STATE_UNKNOWN,
        "PLANNING" => Session_SessionState::PLANNING,
        "ACTIVE" => Session_SessionState::ACTIVE,
        "PAST" => Session_SessionState::PAST,
        _ => Session_SessionState::SESSION_STATE_UNKNOWN,
    }
}

fn navigation_type_json_to_proto(kind: &str) -> LockedNavigationOptions_NavigationType {
    match kind {
        "NAVIGATION_TYPE_UNKNOWN" => {
            LockedNavigationOptions_NavigationType::NAVIGATION_TYPE_UNKNOWN
        }
        "OPEN_NAVIGATION" => LockedNavigationOptions_NavigationType::OPEN_NAVIGATION,
        "BLOCK_NAVIGATION" => LockedNavigationOptions_NavigationType::BLOCK_NAVIGATION,
        "DOMAIN_NAVIGATION" => LockedNavigationOptions_NavigationType::DOMAIN_NAVIGATION,
        "LIMITED_NAVIGATION" => LockedNavigationOptions_NavigationType::LIMITED_NAVIGATION,
        "SAME_DOMAIN_OPEN_OTHER_DOMAIN_LIMITED_NAVIGATION" => {
            LockedNavigationOptions_NavigationType::SAME_DOMAIN_OPEN_OTHER_DOMAIN_LIMITED_NAVIGATION
        }
        "WORKSPACE_NAVIGATION" => LockedNavigationOptions_NavigationType::WORKSPACE_NAVIGATION,
        _ => LockedNavigationOptions_NavigationType::NAVIGATION_TYPE_UNKNOWN,
    }
}

fn group_source_json_to_proto(kind: &str) -> StudentGroup_GroupSource {
    match kind {
        "GROUP_SOURCE_UNKNOWN" => StudentGroup_GroupSource::GROUP_SOURCE_UNKNOWN,
        "CLASSROOM" => StudentGroup_GroupSource::CLASSROOM,
        "JOIN_CODE" => StudentGroup_GroupSource::JOIN_CODE,
        // By default return roster source for backward compatibility.
        _ => StudentGroup_GroupSource::CLASSROOM,
    }
}

fn view_screen_state_json_to_proto(kind: &str) -> ViewScreenConfig_ViewScreenState {
    match kind {
        "REQUESTED" => ViewScreenConfig_ViewScreenState::REQUESTED,
        "AVAILABLE" => ViewScreenConfig_ViewScreenState::AVAILABLE,
        "ACTIVE" => ViewScreenConfig_ViewScreenState::ACTIVE,
        "INACTIVE" => ViewScreenConfig_ViewScreenState::INACTIVE,
        _ => ViewScreenConfig_ViewScreenState::UNKNOWN,
    }
}

fn url_type_json_to_proto(url_type: &str) -> UrlType {
    match url_type {
        "URL_TYPE_GEMINI_REGULAR" => UrlType::URL_TYPE_GEMINI_REGULAR,
        "URL_TYPE_GEMINI_GUIDED_LEARNING" => UrlType::URL_TYPE_GEMINI_GUIDED_LEARNING,
        _ => UrlType::URL_TYPE_UNSPECIFIED,
    }
}

fn gemini_enablement_state_json_to_proto(state: &str) -> GeminiEnablementState {
    if state == GEMINI_STATE_ENABLED {
        GeminiEnablementState::GEMINI_ENABLEMENT_STATE_ENABLED
    } else if state == GEMINI_STATE_DISABLED {
        GeminiEnablementState::GEMINI_ENABLEMENT_STATE_DISABLED
    } else {
        GeminiEnablementState::GEMINI_ENABLEMENT_STATE_UNSPECIFIED
    }
}

/// Proto to JSON, the teacher is not written here. See
/// `ParseTeacherProtoFromJson`.
pub fn parse_teacher_proto_from_json(session_dict: &Dict, session: &mut Session) {
    let Some(teacher_dict) = dict_of(session_dict, TEACHER) else {
        return;
    };
    session.teacher = Some(convert_user_identity_json_to_proto(teacher_dict));
}

/// `ParseJoinCodeProtoFromJson`.
pub fn parse_join_code_proto_from_json(session_dict: &Dict, session: &mut Session) {
    let Some(join_dict) = dict_of(session_dict, JOIN_CODE) else {
        return;
    };
    let join_code = session.join_code.get_or_insert_default();
    join_code.enabled = bool_of(join_dict, JOIN_CODE_ENABLED).unwrap_or(false);
    if let Some(code) = str_of(join_dict, CODE) {
        join_code.code = code.to_owned();
    }
}

/// `ParseRosterProtoFromJson`.
pub fn parse_roster_proto_from_json(session_dict: &Dict, session: &mut Session) {
    let Some(roster_dict) = dict_of(session_dict, ROSTER) else {
        return;
    };
    let roster = session.roster.get_or_insert_default();
    if let Some(title) = str_of(roster_dict, ROSTER_TITLE) {
        roster.title = title.to_owned();
    }
    let Some(groups) = list_of(roster_dict, STUDENT_GROUPS) else {
        return;
    };
    for item in groups {
        let group_dict = item_dict(item);
        let mut group = StudentGroup::default();
        if let Some(title) = str_of(group_dict, STUDENT_GROUP_TITLE) {
            group.title = title.to_owned();
        }
        group.group_source = match str_of(group_dict, GROUP_SOURCE) {
            Some(source) => group_source_json_to_proto(source),
            // By default set to classroom for backward compatibility.
            None => StudentGroup_GroupSource::CLASSROOM,
        };
        if let Some(id) = str_of(group_dict, STUDENT_GROUP_ID) {
            group.student_group_id = id.to_owned();
        }
        if let Some(students) = list_of(group_dict, STUDENTS) {
            for student in students {
                group
                    .students
                    .push(convert_user_identity_json_to_proto(item_dict(student)));
            }
        }
        roster.student_groups.push(group);
    }
}

/// `ParseSessionConfigProtoFromJson`.
pub fn parse_session_config_proto_from_json(
    session_dict: &Dict,
    session: &mut Session,
    is_producer: bool,
) {
    let Some(groups_dict) = dict_of(session_dict, STUDENT_GROUPS_CONFIG) else {
        return;
    };
    let config_dict = if is_producer {
        dict_of(groups_dict, MAIN_STUDENT_GROUP_NAME)
    } else {
        // For consumer, the group name will be masked, also fetch the first item.
        groups_dict.values().next().and_then(Value::as_dict)
    };
    let Some(config_dict) = config_dict else {
        return;
    };
    let mut session_config = SessionConfig::default();

    if let Some(caption_dict) = dict_of(config_dict, CAPTIONS_CONFIG) {
        let captions = session_config.captions_config.get_or_insert_default();
        captions.captions_enabled = bool_of(caption_dict, CAPTIONS_ENABLED).unwrap_or(false);
        captions.translations_enabled =
            bool_of(caption_dict, TRANSLATIONS_ENABLED).unwrap_or(false);
    }
    if let Some(on_task_dict) = dict_of(config_dict, ON_TASK_CONFIG) {
        if let Some(bundle_dict) = dict_of(on_task_dict, ACTIVE_BUNDLE) {
            let on_task_config = session_config.on_task_config.get_or_insert_default();
            let active_bundle = on_task_config.active_bundle.get_or_insert_default();
            active_bundle.locked = bool_of(bundle_dict, LOCKED).unwrap_or(false);
            active_bundle.lock_to_app_home =
                bool_of(bundle_dict, LOCK_TO_APP_HOME).unwrap_or(false);
            if let Some(items) = list_of(bundle_dict, CONTENT_CONFIGS) {
                for item in items {
                    let item_dict = item_dict(item);
                    let mut content = ContentConfig::default();
                    if let Some(url) = str_of(item_dict, URL) {
                        content.content = Some(ContentConfig_ContentOneof::Url(url.to_owned()));
                    }
                    if let Some(title) = str_of(item_dict, TITLE) {
                        content.title = title.to_owned();
                    }
                    if let Some(favicon) = str_of(item_dict, FAV_ICON) {
                        content.favicon_url = favicon.to_owned();
                    }
                    if let Some(url_type) = str_of(item_dict, URL_TYPE) {
                        content.url_type = url_type_json_to_proto(url_type);
                    }
                    if let Some(nav_dict) = dict_of(item_dict, LOCKED_NAVIGATION_OPTIONS) {
                        if let Some(kind) = str_of(nav_dict, NAVIGATION_TYPE) {
                            content.locked_navigation_options = Some(LockedNavigationOptions {
                                navigation_type: navigation_type_json_to_proto(kind),
                                ..Default::default()
                            });
                        }
                    }
                    active_bundle.content_configs.push(content);
                }
            }
        }
    }
    session
        .student_group_configs
        .insert(MAIN_STUDENT_GROUP_NAME.to_owned(), session_config);
}

/// `ParseStudentStatusProtoFromJson`.
pub fn parse_student_status_proto_from_json(
    session_dict: &Dict,
    session: &mut Session,
    is_producer: bool,
    features: &FeatureList,
) {
    let Some(status_dict) = dict_of(session_dict, STUDENT_STATUS) else {
        return;
    };
    if is_producer {
        // Roster feature is disabled, always fetch the first item.
        if let Some(roster) = &session.roster {
            for group in &roster.student_groups {
                for id in &group.students {
                    if let Some(dict) = dict_of(status_dict, &id.gaia_id) {
                        let mut student_status = StudentStatus::default();
                        parse_individual_student_status_from_json(
                            &mut student_status,
                            dict,
                            features,
                        );
                        session
                            .student_statuses
                            .insert(id.gaia_id.clone(), student_status);
                    }
                }
            }
        }
    } else if let Some((key, value)) = status_dict.iter().next() {
        // The roster entry is empty for students. For students the only student
        // status returned to them from the server is their own student status.
        if let Some(dict) = value.as_dict() {
            let mut student_status = StudentStatus::default();
            parse_individual_student_status_from_json(&mut student_status, dict, features);
            session.student_statuses.insert(key.clone(), student_status);
        }
    }
}

/// `ParseIndividualStudentStatusFromJson`.
pub fn parse_individual_student_status_from_json(
    student_status: &mut StudentStatus,
    student_status_dict: &Dict,
    features: &FeatureList,
) {
    if let Some(state) = str_of(student_status_dict, STUDENT_STATUS_STATE) {
        student_status.state = student_status_json_to_proto(state);
    }
    if let Some(gemini_state) = str_of(student_status_dict, GEMINI_ENABLEMENT_STATE) {
        student_status.gemini_enablement_state =
            gemini_enablement_state_json_to_proto(gemini_state);
    }
    // Parse and set the devices.
    let Some(devices) = dict_of(student_status_dict, DEVICES) else {
        return;
    };
    for (device_id, device_value) in devices {
        let Some(device_dict) = device_value.as_dict() else {
            continue;
        };
        let device_entry = student_status.devices.entry(device_id.clone()).or_default();
        if let Some(state) = str_of(device_dict, DEVICE_STATUS_STATE) {
            device_entry.state = device_status_json_to_proto(state);
        }
        // Parse and set ActiveTab from StudentDeviceActivity.
        if let Some(activity) = dict_of(device_dict, ACTIVITY) {
            if let Some(active_tab) = dict_of(activity, ACTIVE_TAB) {
                device_entry
                    .activity
                    .get_or_insert_default()
                    .active_tab
                    .get_or_insert_default()
                    .title = str_of(active_tab, TITLE).unwrap_or("").to_owned();
            }
        }
        if let Some(info) = dict_of(device_dict, "info") {
            if let Some(id) = str_of(info, DEVICE_ID) {
                device_entry.info.get_or_insert_default().device_id = id.to_owned();
            }
        }

        if is_boca_spotlight_enabled(features) {
            if let Some(view_screen_dict) = dict_of(device_dict, VIEW_SCREEN_CONFIG) {
                let view_screen_config = device_entry.view_screen_config.get_or_insert_default();
                if let Some(state) = str_of(view_screen_dict, VIEW_SCREEN_STATE) {
                    view_screen_config.view_screen_state = view_screen_state_json_to_proto(state);
                }
                if let Some(connection_param) =
                    dict_of(view_screen_dict, SPOTLIGHT_CONNECTION_PARAM)
                {
                    if let Some(code) = str_of(connection_param, SPOTLIGHT_CONNECTION_CODE) {
                        let param: &mut ConnectionParameter =
                            view_screen_config.connection_param.get_or_insert_default();
                        param.connection_code = code.to_owned();
                    }
                }
                if let Some(requester_dict) = dict_of(view_screen_dict, VIEW_SCREEN_REQUESTER) {
                    if let Some(user_dict) = dict_of(requester_dict, USER) {
                        let requester: &mut ViewScreenDevice = view_screen_config
                            .view_screen_requester
                            .get_or_insert_default();
                        requester.user = Some(convert_user_identity_json_to_proto(user_dict));
                    }
                    if let Some(account_dict) = dict_of(requester_dict, SERVICE_ACCOUNT) {
                        if let Some(email) = str_of(account_dict, EMAIL) {
                            let requester: &mut ViewScreenDevice = view_screen_config
                                .view_screen_requester
                                .get_or_insert_default();
                            let account: &mut UserIdentity =
                                requester.service_account.get_or_insert_default();
                            account.email = email.to_owned();
                        }
                    }
                }
            }
        }
    }
}

/// `GetSessionProtoFromJson`. Returns `None` when the JSON is not a dictionary.
pub fn get_session_proto_from_json(
    json: &[u8],
    is_producer: bool,
    features: &FeatureList,
) -> Option<Box<Session>> {
    let raw_value = parse_json(json)?;
    let session_dict = raw_value.as_dict()?;

    let mut session = Box::new(Session::default());

    if let Some(id) = str_of(session_dict, SESSION_ID) {
        session.session_id = id.to_owned();
    }

    if let Some(duration_dict) = dict_of(session_dict, DURATION) {
        let duration = session.duration.get_or_insert_default();
        if let Some(seconds) = str_of(duration_dict, SECONDS) {
            if let Some(output) = string_to_int::<i64>(seconds) {
                duration.seconds = output;
            }
        }
        duration.nanos = int_of(duration_dict, NANOS).unwrap_or(0);
    }

    if let Some(start_dict) = dict_of(session_dict, START_TIME) {
        let start_time = session.start_time.get_or_insert_default();
        if let Some(seconds) = str_of(start_dict, SECONDS) {
            if let Some(output) = string_to_int::<i64>(seconds) {
                start_time.seconds = output;
            }
        }
        start_time.nanos = int_of(start_dict, NANOS).unwrap_or(0);
    }

    if let Some(state) = str_of(session_dict, SESSION_STATE) {
        session.session_state = session_state_json_to_proto(state);
    }

    if let Some(group_id) = str_of(session_dict, TACHYON_GROUP_ID) {
        session.tachyon_group_id = group_id.to_owned();
    }

    parse_teacher_proto_from_json(session_dict, &mut session);
    parse_join_code_proto_from_json(session_dict, &mut session);
    parse_roster_proto_from_json(session_dict, &mut session);
    parse_session_config_proto_from_json(session_dict, &mut session, is_producer);
    parse_student_status_proto_from_json(session_dict, &mut session, is_producer, features);

    Some(session)
}

/// `ParseRosterJsonFromProto`. The main group takes the first student group of
/// the roster. The access code group is always added.
pub fn parse_roster_json_from_proto(roster: Option<&Roster>, roster_dict: &mut Dict) {
    let mut student_groups: List = Vec::new();
    if let Some(roster) = roster {
        // Only handle main roster student for now.
        if let Some(first) = roster.student_groups.first() {
            let mut main_group = Dict::new();
            put(&mut main_group, TITLE, MAIN_STUDENT_GROUP_NAME);
            let mut students: List = Vec::new();
            for student in &first.students {
                let mut item = Dict::new();
                put(&mut item, GAIA_ID, student.gaia_id.as_str());
                put(&mut item, EMAIL, student.email.as_str());
                put(&mut item, FULL_NAME, student.full_name.as_str());
                put(&mut item, PHOTO_URL, student.photo_url.as_str());
                students.push(Value::Dict(item));
            }
            put(&mut main_group, STUDENTS, students);
            student_groups.push(Value::Dict(main_group));
        }
    }
    // Always create empty group for join code.
    let mut access_code_group = Dict::new();
    put(&mut access_code_group, TITLE, ACCESS_CODE_GROUP_NAME);
    put(
        &mut access_code_group,
        GROUP_SOURCE,
        StudentGroup_GroupSource::JOIN_CODE.0,
    );
    student_groups.push(Value::Dict(access_code_group));
    put(roster_dict, STUDENT_GROUPS, student_groups);
}

/// `ParseOnTaskConfigJsonFromProto`.
pub fn parse_on_task_config_json_from_proto(
    on_task_config: Option<&OnTaskConfig>,
    on_task_config_dict: &mut Dict,
) {
    let Some(bundle) = on_task_config.and_then(|config| config.active_bundle.as_ref()) else {
        return;
    };
    let mut bundle_dict = Dict::new();
    put(&mut bundle_dict, LOCKED, bundle.locked);
    put(&mut bundle_dict, LOCK_TO_APP_HOME, bundle.lock_to_app_home);
    let mut content_configs: List = Vec::new();
    for content in &bundle.content_configs {
        let mut item = Dict::new();
        put(&mut item, URL, content_url(content));
        put(&mut item, TITLE, content.title.as_str());
        put(&mut item, FAV_ICON, content.favicon_url.as_str());
        if content.url_type != UrlType::URL_TYPE_UNSPECIFIED {
            put(&mut item, URL_TYPE, content.url_type.0);
        }
        if let Some(options) = &content.locked_navigation_options {
            let mut navigation_type = Dict::new();
            put(
                &mut navigation_type,
                NAVIGATION_TYPE,
                options.navigation_type.0,
            );
            put(&mut item, LOCKED_NAVIGATION_OPTIONS, navigation_type);
        }
        content_configs.push(Value::Dict(item));
    }
    put(&mut bundle_dict, CONTENT_CONFIGS, content_configs);
    put(on_task_config_dict, ACTIVE_BUNDLE, bundle_dict);
}

/// `ParseCaptionConfigJsonFromProto`.
pub fn parse_caption_config_json_from_proto(
    captions_config: Option<&CaptionsConfig>,
    caption_config_dict: &mut Dict,
) {
    if let Some(captions) = captions_config {
        put(
            caption_config_dict,
            CAPTIONS_ENABLED,
            captions.captions_enabled,
        );
        put(
            caption_config_dict,
            TRANSLATIONS_ENABLED,
            captions.translations_enabled,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ash_constants_s1::ash_features::BOCA_SPOTLIGHT;

    const FULL_SESSION_RESPONSE: &str = r#"
  {
  "startTime":{ "seconds": 1723773909 },
  "sessionId": "111",
  "duration": { "seconds": 120 },
  "joinCode":{ "enabled":true, "code":"testCode" },
  "studentStatuses": {
    "2": { "state": "ADDED", "geminiEnablementState": "GEMINI_ENABLEMENT_STATE_DISABLED" },
    "3": {
      "state": "ACTIVE",
      "geminiEnablementState": "GEMINI_ENABLEMENT_STATE_ENABLED",
      "devices": {
        "kDummyDeviceId": {
          "info": {"deviceId":"kDummyDeviceId"},
          "state":"INACTIVE",
          "activity": { "activeTab": { "title": "google" } },
          "viewScreenConfig": {
            "viewScreenState": "AVAILABLE",
            "connectionParam": { "connectionCode": "0123456789" },
            "viewScreenRequester": {
              "user": {
                "email": "requester@email.com",
                "fullName": "requester",
                "gaiaId": "456",
                "photoUrl": "data:image/456"
              },
              "serviceAccount" : { "email": "robot@email.com" }
            }
          }
        }
      }
    },
    "22": { "state": "ADDED" }
  },
  "roster": {
    "studentGroups": [
      {
        "students": [
          { "email": "cat@gmail.com", "fullName": "cat", "gaiaId": "2", "photoUrl": "data:image/123" },
          { "email": "dog@gmail.com", "fullName": "dog", "gaiaId": "3", "photoUrl": "data:image/123" }
        ],
        "title": "main"
      },
      {
        "students": [
          { "email": "cat1@gmail.com", "fullName": "cat1", "gaiaId": "22", "photoUrl": "data:image/123" },
          { "email": "dog1@gmail.com", "fullName": "dog1", "gaiaId": "33", "photoUrl": "data:image/123" }
        ],
        "groupSource":"JOIN_CODE",
        "title": "accessCode"
      }
    ]
  },
  "sessionState": "ACTIVE",
  "studentGroupConfigs": {
    "main": {
      "captionsConfig": { "captionsEnabled": true, "translationsEnabled": true },
      "onTaskConfig": {
        "activeBundle": {
          "contentConfigs": [
            {
              "faviconUrl": "data:image/123",
              "lockedNavigationOptions": { "navigationType": "OPEN_NAVIGATION" },
              "title": "google",
              "url": "https://google.com"
            },
            {
              "faviconUrl": "data:image/123",
              "lockedNavigationOptions": { "navigationType": "BLOCK_NAVIGATION" },
              "title": "youtube",
              "url": "https://youtube.com"
            }
          ],
          "locked": true,
          "lockToAppHome": true
        }
      }
    }
  },
  "teacher": {
    "email": "teacher@gmail.com",
    "fullName": "teacher",
    "gaiaId": "1",
    "photoUrl": "data:image/123"
  }
}
"#;

    const PARTIAL_RESPONSE: &str = r#"
{
  "sessionId": "111",
  "duration": { "seconds": 120 },
  "studentStatuses": {
    "3": {
      "state": "ACTIVE",
      "geminiEnablementState": "GEMINI_ENABLEMENT_STATE_ENABLED",
      "devices": {
        "kDummyDeviceId": {
          "info": {"device_id":"kDummyDeviceId"},
          "state":"INACTIVE",
          "activity": { "activeTab": { "title": "google" } },
          "viewScreenConfig": {
            "viewScreenState": "REQUESTED",
            "viewScreenRequester": { "serviceAccount" : { "email": "robot@email.com" } }
          }
        }
      }
    }
  },
  "roster": { "studentGroups": [] },
  "sessionState": "ACTIVE",
  "studentGroupConfigs": {
    "main": {
      "captionsConfig": {},
      "onTaskConfig": { "activeBundle": { "contentConfigs": [] } }
    }
  },
  "teacher": { "gaiaId": "1" }
}
"#;

    fn parse(json: &str) -> Dict {
        parse_json(json.as_bytes())
            .and_then(|value| value.as_dict().cloned())
            .expect("test JSON is a dictionary")
    }

    fn enabled() -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&BOCA_SPOTLIGHT, true);
        features
    }

    #[test]
    fn test_parse_teacher_proto_from_json() {
        let full_dict = parse(FULL_SESSION_RESPONSE);
        let mut session_full = Session::default();
        parse_teacher_proto_from_json(&full_dict, &mut session_full);
        assert_eq!("teacher@gmail.com", session_full.teacher().email);
        assert_eq!("teacher", session_full.teacher().full_name);
        assert_eq!("1", session_full.teacher().gaia_id);
        assert_eq!("data:image/123", session_full.teacher().photo_url);

        let partial_dict = parse(PARTIAL_RESPONSE);
        let mut session_partial = Session::default();
        parse_teacher_proto_from_json(&partial_dict, &mut session_partial);
        assert_eq!("1", session_partial.teacher().gaia_id);
    }

    #[test]
    fn test_parse_join_code_proto_from_json() {
        let full_dict = parse(FULL_SESSION_RESPONSE);
        let mut session_full = Session::default();
        parse_join_code_proto_from_json(&full_dict, &mut session_full);
        assert!(session_full.join_code().enabled);
        assert_eq!("testCode", session_full.join_code().code);
    }

    #[test]
    fn test_parse_roster_proto_from_json() {
        let full_dict = parse(FULL_SESSION_RESPONSE);
        let mut session_full = Session::default();
        parse_roster_proto_from_json(&full_dict, &mut session_full);
        let groups = &session_full.roster().student_groups;
        assert_eq!(2, groups.len());

        assert_eq!(2, groups[0].students.len());
        assert_eq!(MAIN_STUDENT_GROUP_NAME, groups[0].title);
        assert_eq!(StudentGroup_GroupSource::CLASSROOM, groups[0].group_source);
        assert_eq!("cat@gmail.com", groups[0].students[0].email);
        assert_eq!("cat", groups[0].students[0].full_name);
        assert_eq!("2", groups[0].students[0].gaia_id);
        assert_eq!("data:image/123", groups[0].students[0].photo_url);
        assert_eq!("dog@gmail.com", groups[0].students[1].email);
        assert_eq!("dog", groups[0].students[1].full_name);
        assert_eq!("3", groups[0].students[1].gaia_id);
        assert_eq!("data:image/123", groups[0].students[1].photo_url);

        assert_eq!(2, groups[1].students.len());
        assert_eq!(ACCESS_CODE_GROUP_NAME, groups[1].title);
        assert_eq!(StudentGroup_GroupSource::JOIN_CODE, groups[1].group_source);
        assert_eq!("cat1@gmail.com", groups[1].students[0].email);
        assert_eq!("cat1", groups[1].students[0].full_name);
        assert_eq!("22", groups[1].students[0].gaia_id);
        assert_eq!("data:image/123", groups[1].students[0].photo_url);
        assert_eq!("dog1@gmail.com", groups[1].students[1].email);
        assert_eq!("dog1", groups[1].students[1].full_name);
        assert_eq!("33", groups[1].students[1].gaia_id);
        assert_eq!("data:image/123", groups[1].students[1].photo_url);

        let partial_dict = parse(PARTIAL_RESPONSE);
        let mut session_partial = Session::default();
        parse_roster_proto_from_json(&partial_dict, &mut session_partial);
        assert!(session_partial.roster().student_groups.is_empty());
    }

    #[test]
    fn test_parse_session_config_proto_from_json() {
        // For producer.
        let full_dict = parse(FULL_SESSION_RESPONSE);
        let mut session_full = Session::default();
        parse_session_config_proto_from_json(&full_dict, &mut session_full, true);
        assert_eq!(1, session_full.student_group_configs.len());
        let config = &session_full.student_group_configs[MAIN_STUDENT_GROUP_NAME];
        assert!(config.captions_config().captions_enabled);
        assert!(config.captions_config().translations_enabled);
        assert!(config.on_task_config().active_bundle().locked);
        assert!(config.on_task_config().active_bundle().lock_to_app_home);

        let contents = &config.on_task_config().active_bundle().content_configs;
        assert_eq!(2, contents.len());
        assert_eq!("data:image/123", contents[0].favicon_url);
        assert_eq!("google", contents[0].title);
        assert_eq!("https://google.com", content_url(&contents[0]));
        assert_eq!(
            LockedNavigationOptions_NavigationType::OPEN_NAVIGATION,
            contents[0]
                .locked_navigation_options
                .clone()
                .unwrap_or_default()
                .navigation_type
        );
        assert_eq!("data:image/123", contents[1].favicon_url);
        assert_eq!("youtube", contents[1].title);
        assert_eq!("https://youtube.com", content_url(&contents[1]));
        assert_eq!(
            LockedNavigationOptions_NavigationType::BLOCK_NAVIGATION,
            contents[1]
                .locked_navigation_options
                .clone()
                .unwrap_or_default()
                .navigation_type
        );

        let partial_dict = parse(PARTIAL_RESPONSE);
        let mut session_partial = Session::default();
        parse_session_config_proto_from_json(&partial_dict, &mut session_partial, true);
        assert_eq!(1, session_partial.student_group_configs.len());
        let config = &session_partial.student_group_configs[MAIN_STUDENT_GROUP_NAME];
        assert!(config
            .on_task_config()
            .active_bundle()
            .content_configs
            .is_empty());
        assert!(!config.captions_config().captions_enabled);
        assert!(!config.captions_config().translations_enabled);
        assert!(!config.on_task_config().active_bundle().locked);
    }

    #[test]
    fn test_parse_student_status_proto_from_json() {
        let features = enabled();
        // Student status depends on roster info.
        let full_dict = parse(FULL_SESSION_RESPONSE);
        let mut session_full = Session::default();
        parse_roster_proto_from_json(&full_dict, &mut session_full);
        parse_student_status_proto_from_json(&full_dict, &mut session_full, true, &features);
        assert_eq!(3, session_full.student_statuses.len());
        let status_2 = &session_full.student_statuses["2"];
        assert_eq!(StudentStatus_StudentState::ADDED, status_2.state);
        assert_eq!(
            GeminiEnablementState::GEMINI_ENABLEMENT_STATE_DISABLED,
            status_2.gemini_enablement_state
        );
        let status_3 = &session_full.student_statuses["3"];
        assert_eq!(StudentStatus_StudentState::ACTIVE, status_3.state);
        assert_eq!(
            GeminiEnablementState::GEMINI_ENABLEMENT_STATE_ENABLED,
            status_3.gemini_enablement_state
        );
        let device = &status_3.devices["kDummyDeviceId"];
        assert_eq!("google", device.activity().active_tab().title);
        assert_eq!("kDummyDeviceId", device.info().device_id);
        assert_eq!(
            ViewScreenConfig_ViewScreenState::AVAILABLE,
            device.view_screen_config().view_screen_state
        );
        assert_eq!(
            "0123456789",
            device
                .view_screen_config()
                .connection_param()
                .connection_code
        );
        assert_eq!(
            "robot@email.com",
            device
                .view_screen_config()
                .view_screen_requester()
                .service_account()
                .email
        );
        assert_eq!(
            "requester@email.com",
            device
                .view_screen_config()
                .view_screen_requester()
                .user()
                .email
        );
        assert_eq!(
            StudentStatus_StudentState::ADDED,
            session_full.student_statuses["22"].state
        );

        let partial_dict = parse(PARTIAL_RESPONSE);
        let mut session_partial = Session::default();
        parse_student_status_proto_from_json(&partial_dict, &mut session_partial, false, &features);
        let partial_3 = &session_partial.student_statuses["3"];
        assert_eq!(StudentStatus_StudentState::ACTIVE, partial_3.state);
        assert_eq!(
            GeminiEnablementState::GEMINI_ENABLEMENT_STATE_ENABLED,
            partial_3.gemini_enablement_state
        );
        let partial_device = &partial_3.devices["kDummyDeviceId"];
        assert_eq!("google", partial_device.activity().active_tab().title);
        assert_eq!(
            StudentDevice_StudentDeviceState::INACTIVE,
            partial_device.state
        );
        assert_eq!(
            ViewScreenConfig_ViewScreenState::REQUESTED,
            partial_device.view_screen_config().view_screen_state
        );
        // The C++ test reads the full session here, not the partial one.
        assert_eq!(
            "robot@email.com",
            session_full.student_statuses["3"].devices["kDummyDeviceId"]
                .view_screen_config()
                .view_screen_requester()
                .service_account()
                .email
        );
    }

    /// `kSessionResponseWithUrlTypeTemplate` with `$1` replaced by `url_type`.
    fn url_type_session(url_type: &str) -> String {
        format!(
            r#"{{
            "sessionId": "111",
            "duration": {{ "seconds": 120 }},
            "sessionState": "ACTIVE",
            "studentGroupConfigs": {{
              "main": {{
                "onTaskConfig": {{
                  "activeBundle": {{
                    "contentConfigs": [
                      {{
                        "title": "gemini",
                        "url": "https://gemini.google.com",
                        "urlType": "{url_type}"
                      }}
                    ]
                  }}
                }}
              }}
            }},
            "teacher": {{ "gaiaId": "1" }}
          }}"#
        )
    }

    fn check_url_type(url_type: &str, expected: UrlType) {
        let dict = parse(&url_type_session(url_type));
        let mut session = Session::default();
        parse_session_config_proto_from_json(&dict, &mut session, true);
        assert!(session
            .student_group_configs
            .contains_key(MAIN_STUDENT_GROUP_NAME));
        let contents = &session.student_group_configs[MAIN_STUDENT_GROUP_NAME]
            .on_task_config()
            .active_bundle()
            .content_configs;
        assert_eq!(1, contents.len());
        assert_eq!("gemini", contents[0].title);
        assert_eq!("https://gemini.google.com", content_url(&contents[0]));
        assert_eq!(expected, contents[0].url_type);
    }

    #[test]
    fn test_parse_session_config_url_type_gemini_regular() {
        check_url_type("URL_TYPE_GEMINI_REGULAR", UrlType::URL_TYPE_GEMINI_REGULAR);
    }

    #[test]
    fn test_parse_session_config_url_type_gemini_guided_learning() {
        check_url_type(
            "URL_TYPE_GEMINI_GUIDED_LEARNING",
            UrlType::URL_TYPE_GEMINI_GUIDED_LEARNING,
        );
    }

    #[test]
    fn test_parse_session_config_url_type_unspecified() {
        check_url_type("URL_TYPE_UNSPECIFIED", UrlType::URL_TYPE_UNSPECIFIED);
    }

    #[test]
    fn test_parse_session_config_url_type_invalid() {
        check_url_type("INVALID_TYPE", UrlType::URL_TYPE_UNSPECIFIED);
    }

    #[test]
    fn roster_json_from_proto_empty_adds_join_code_group() {
        let mut dict = Dict::new();
        parse_roster_json_from_proto(None, &mut dict);
        assert_eq!(
            Value::Dict(dict).to_json(),
            r#"{"studentGroups":[{"groupSource":2,"title":"accessCode"}]}"#
        );
    }
}
