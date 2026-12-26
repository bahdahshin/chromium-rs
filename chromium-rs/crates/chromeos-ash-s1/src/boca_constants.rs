// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/session_api/constants.h` and `.cc`.
//!
//! The URL templates keep the `$1`, `$2`, ... placeholders of the C++ code.
//! The caller replaces them, as the C++ `base::ReplaceStringPlaceholders` does.

use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};

pub const CREATE_SESSION_URL_TEMPLATE: &str = "v1/teachers/$1/sessions";
pub const CONTENT_TYPE_APPLICATION_JSON: &str = "application/json";
pub const MAIN_STUDENT_GROUP_NAME: &str = "main";
pub const ACCESS_CODE_GROUP_NAME: &str = "accessCode";
pub const SCHOOL_TOOLS_AUTH_SCOPE: &str = "https://www.googleapis.com/auth/chromeosschooltools";
pub const GET_SESSION_URL_TEMPLATE: &str = "v1/users/$1/sessions:getActive?device.device_id=$2";
pub const GET_GEMINI_STATUS_URL_TEMPLATE: &str = "v1/users/$1:getGeminiStatus";
pub const UPLOAD_FCM_TOKEN_TEMPLATE: &str = "v1/users/$1";
pub const UPDATE_SESSION_URL_TEMPLATE: &str = "v1/teachers/$1/sessions/$2?updateMask=$3";
pub const UPDATE_SESSION_CONFIG_URL_TEMPLATE: &str = "v1/teachers/$1/sessions/$2:updateConfig";
pub const UPDATE_SESSION_CONFIG_URL_TEMPLATE_WITH_UPDATE_MASK: &str =
    "v1/teachers/$1/sessions/$2:updateConfig?updateMask=$3";
pub const INSERT_STUDENT_ACTIVITY: &str = "v1/sessions/$1/students/$2/devices/$3/activities:insert";
pub const REMOVE_STUDENT_URL_TEMPLATE: &str = "v1/teachers/$1/sessions/$2/students:remove";
pub const ADD_STUDENTS_URL_TEMPLATE: &str = "v1/teachers/$1/sessions/$2/students:add";
pub const JOIN_TACHYON_GROUP_URL_TEMPLATE: &str = "/v1/students/$1/sessions/$2/tachyon:join";
pub const JOIN_SESSION_URL_TEMPLATE: &str = "v1/students/$1/session:join";
pub const VIEW_SCREEN_URL_TEMPLATE: &str = "v1/sessions/$1/viewScreen:initiate";
pub const REGISTER_SCREEN_URL_TEMPLATE: &str = "v1/sessions/$1/viewScreen:register";
pub const UPDATE_VIEW_SCREEN_STATE_URL_TEMPLATE: &str = "v1/sessions/$1/viewScreen:updateState";
pub const STUDENT_HEARTBEAT_URL_TEMPLATE: &str =
    "v1/sessions/$1/students/$2/devices/$3:heartbeat?studentGroupId=$4";
pub const NOTIFY_GET_ACTIVE_SESSION: &str =
    "v1/teachers/$1/sessions/$2/students:notifyGetActiveSession";
pub const GET_KIOSK_RECEIVER_WITHOUT_CONNECTION_ID_URL_TEMPLATE: &str = "/v1/receivers/$1";
pub const GET_KIOSK_RECEIVER_URL_TEMPLATE: &str = "/v1/receivers/$1?connectionId=$2";
pub const START_KIOSK_RECEIVER_URL_TEMPLATE: &str = "/v1/receivers/$1:start";
pub const SESSION_ID: &str = "sessionId";
pub const TEACHER: &str = "teacher";
pub const ROSTER: &str = "roster";
pub const ROSTER_TITLE: &str = "title";
pub const STUDENT_GROUP_TITLE: &str = "title";
pub const STUDENT_GROUPS: &str = "studentGroups";
pub const STUDENT_GROUP_IDS: &str = "studentGroupIds";
pub const STUDENTS: &str = "students";
pub const GAIA_ID: &str = "gaiaId";
pub const EMAIL: &str = "email";
pub const FULL_NAME: &str = "fullName";
pub const PHOTO_URL: &str = "photoUrl";
pub const STUDENT_GROUPS_CONFIG: &str = "studentGroupConfigs";
pub const START_TIME: &str = "startTime";
pub const DURATION: &str = "duration";
pub const SESSION_STATE: &str = "sessionState";
pub const ON_TASK_CONFIG: &str = "onTaskConfig";
pub const SESSION_CONFIG: &str = "sessionConfig";
pub const CAPTIONS_CONFIG: &str = "captionsConfig";
pub const CAPTIONS_ENABLED: &str = "captionsEnabled";
pub const TRANSLATIONS_ENABLED: &str = "translationsEnabled";
pub const STUDENT_STATUS: &str = "studentStatuses";
pub const STUDENT_STATUS_STATE: &str = "state";
pub const DEVICE_STATUS_STATE: &str = "state";
pub const RECEIVER_CONNECTION_STATE: &str = "receiverConnectionState";
pub const GEMINI_ENABLEMENT_STATE: &str = "geminiEnablementState";
pub const GEMINI_STATE_ENABLED: &str = "GEMINI_ENABLEMENT_STATE_ENABLED";
pub const GEMINI_STATE_DISABLED: &str = "GEMINI_ENABLEMENT_STATE_DISABLED";
pub const GEMINI_STATUS_FETCH_RESPONSE_TEMPLATE: &str = r#"{"geminiEnablementState": "$1"}"#;
pub const URL: &str = "url";
pub const TITLE: &str = "title";
pub const FAV_ICON: &str = "faviconUrl";
pub const URL_TYPE: &str = "urlType";
pub const CONTENT_CONFIGS: &str = "contentConfigs";
pub const ACTIVE_BUNDLE: &str = "activeBundle";
pub const LOCKED: &str = "locked";
pub const LOCK_TO_APP_HOME: &str = "lockToAppHome";
pub const LOCKED_NAVIGATION_OPTIONS: &str = "lockedNavigationOptions";
pub const NAVIGATION_TYPE: &str = "navigationType";
pub const SECONDS: &str = "seconds";
pub const NANOS: &str = "nanos";
pub const REQUEST_TIME: &str = "requestTime";
pub const ACTIVITIES: &str = "activities";
pub const ACTIVE_TAB: &str = "activeTab";
pub const DEVICE: &str = "device";
pub const DEVICES: &str = "devices";
pub const DEVICE_ID: &str = "deviceId";
pub const ACTIVITY: &str = "activity";
pub const USERS: &str = "users";
pub const USER: &str = "user";
pub const TACHYON_GROUP_ID: &str = "tachyonGroupId";
pub const JOIN_CODE: &str = "joinCode";
pub const JOIN_CODE_ENABLED: &str = "enabled";
pub const CODE: &str = "code";
pub const SESSION_JOIN_CODE: &str = "sessionJoinCode";
pub const DEVICE_INFO: &str = "deviceInfo";
pub const STUDENT: &str = "student";
pub const GROUP_SOURCE: &str = "groupSource";
pub const TEACHER_CLIENT_DEVICE: &str = "teacherClientDevice";
pub const HOST_DEVICE: &str = "hostDevice";
pub const SPOTLIGHT_CONNECTION_CODE: &str = "connectionCode";
pub const SPOTLIGHT_CONNECTION_PARAM: &str = "connectionParam";
pub const VIEW_SCREEN_REQUESTER: &str = "viewScreenRequester";
pub const SERVICE_ACCOUNT: &str = "serviceAccount";
pub const STUDENT_GROUP_ID: &str = "studentGroupId";
pub const VIEW_SCREEN_CONFIG: &str = "viewScreenConfig";
pub const VIEW_SCREEN_STATE: &str = "viewScreenState";
pub const ROBOT_EMAIL: &str = "robotEmail";
pub const CONNECTION: &str = "connection";
pub const CONNECTION_ID: &str = "connectionId";
pub const CONNECTION_CODE: &str = "connectionCode";
pub const INITIATOR: &str = "initiator";
pub const PRESENTER: &str = "presenter";

/// `kTrafficAnnotation`, the annotation of the requests to the Boca server.
pub const TRAFFIC_ANNOTATION: NetworkTrafficAnnotationTag = define_network_traffic_annotation(
    StringLiteralToHash::new("boca_server_integration"),
    r#"
          semantics: {
            sender: "Boca"
            description: "Provide ChromeOS access to school tools server"
            internal {
              contacts {
                  email: "cros-edu-eng@google.com"
              }
            }
            user_data {
              type: ACCESS_TOKEN
              type: EMAIL
              type: NAME
            }
            trigger: "User opens Boca app and goes through session start flow."
            data: "The request is authenticated with an OAuth2 access token "
                  "identifying the Google account."
            destination: GOOGLE_OWNED_SERVICE
            last_reviewed: "2024-06-26"
          }
          policy: {
            cookies_allowed: NO
            setting: "This feature cannot be disabled by settings yet."
            policy_exception_justification: "Not implemented yet."
          }"#,
);
