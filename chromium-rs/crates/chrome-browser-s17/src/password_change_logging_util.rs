// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Logs the steps of the automated password change to the password manager
//! internals page (`password_change::Log*`).
//!
//! The logger of the browser and the client are traits here: the log manager
//! and the progress logger are in other crates that take them as parameters.

use std::collections::BTreeMap;

use chromium_base::value::{Dict, Value};
use chromium_proto::components::optimization_guide::proto::features::password_change_submission::{
    OpenFormResponseData_PageType, PasswordChangeResponse,
    PasswordChangeSubmissionData_PasswordChangeOutcome,
};
use components_password_manager_s8::browser_save_password_progress_logger::StringId;

/// The logger that writes the entries. Same as the `SavePasswordProgressLogger`
/// methods that the functions below use.
pub trait PasswordChangeProgressLogger {
    fn log_message(&self, message_id: StringId);
    fn log_boolean(&self, message_id: StringId, value: bool);
    fn log_number(&self, message_id: StringId, value: i32);
    fn log_string(&self, message_id: StringId, value: &str);
    fn log_value(&self, message_id: StringId, value: &Value);
}

/// `autofill::LogManager` as far as the password change logging needs it.
pub trait PasswordChangeLogManager {
    /// Returns whether the entries that are recorded will be displayed.
    fn is_logging_active(&self) -> bool;

    /// A logger that writes to this log manager.
    fn progress_logger(&self) -> Box<dyn PasswordChangeProgressLogger + '_>;
}

/// `password_manager::PasswordManagerClient` as far as the logging needs it.
pub trait PasswordChangeClient {
    /// `GetCurrentLogManager()`. `None` when there is no log manager.
    fn current_log_manager(&self) -> Option<&dyn PasswordChangeLogManager>;
}

/// `GetLoggerIfAvailable`: the logger, when there is a client, a log manager
/// and logging is active.
fn get_logger_if_available(
    client: Option<&dyn PasswordChangeClient>,
) -> Option<Box<dyn PasswordChangeProgressLogger + '_>> {
    let log_manager = client?.current_log_manager()?;
    if log_manager.is_logging_active() {
        Some(log_manager.progress_logger())
    } else {
        None
    }
}

/// `PageTypeToString`. Unknown values give `UNKNOWN(<number>)`.
fn page_type_to_string(page_type: OpenFormResponseData_PageType) -> String {
    match page_type.0 {
        0 => "UNSPECIFIED_PAGE".to_owned(),
        1 => "SETTINGS_PAGE".to_owned(),
        2 => "CHANGE_PASSWORD_FORM_PAGE".to_owned(),
        3 => "LOG_IN_PAGE".to_owned(),
        4 => "USER_INTERVENTION_NEEDED_PAGE".to_owned(),
        other => format!("UNKNOWN({other})"),
    }
}

/// `OutcomeToString`. Unknown values give `UNKNOWN(<number>)`.
fn outcome_to_string(outcome: PasswordChangeSubmissionData_PasswordChangeOutcome) -> String {
    match outcome.0 {
        0 => "UNKNOWN_OUTCOME".to_owned(),
        1 => "SUCCESSFUL_OUTCOME".to_owned(),
        2 => "UNSUCCESSFUL_OUTCOME".to_owned(),
        3 => "USER_INTERVENTION_NEEDED".to_owned(),
        other => format!("UNKNOWN({other})"),
    }
}

/// `GetResponseDict`: one dictionary entry for each part of the response
/// that is set.
fn get_response_dict(response: &PasswordChangeResponse) -> Dict {
    let mut dict: Dict = BTreeMap::new();
    if response.has_is_logged_in_data() {
        let data = response.is_logged_in_data();
        let mut sub_dict: Dict = BTreeMap::new();
        sub_dict.insert("is_logged_in".to_owned(), Value::Bool(data.is_logged_in()));
        sub_dict.insert("error_case".to_owned(), Value::Int(data.error_case().0));
        sub_dict.insert(
            "thought".to_owned(),
            Value::String(data.thought().to_owned()),
        );
        dict.insert("is_logged_in_data".to_owned(), Value::Dict(sub_dict));
    }
    if response.has_open_form_data() {
        let data = response.open_form_data();
        let mut sub_dict: Dict = BTreeMap::new();
        sub_dict.insert(
            "dom_node_id_to_click".to_owned(),
            Value::Int(data.dom_node_id_to_click()),
        );
        sub_dict.insert(
            "page_type".to_owned(),
            Value::String(page_type_to_string(data.page_type())),
        );
        sub_dict.insert(
            "thought".to_owned(),
            Value::String(data.thought().to_owned()),
        );
        dict.insert("open_form_data".to_owned(), Value::Dict(sub_dict));
    }
    if response.has_submit_form_data() {
        let data = response.submit_form_data();
        let mut sub_dict: Dict = BTreeMap::new();
        sub_dict.insert(
            "dom_node_id_to_click".to_owned(),
            Value::Int(data.dom_node_id_to_click()),
        );
        sub_dict.insert(
            "is_user_intervention_needed".to_owned(),
            Value::Bool(data.is_user_intervention_needed()),
        );
        sub_dict.insert(
            "thought".to_owned(),
            Value::String(data.thought().to_owned()),
        );
        dict.insert("submit_form_data".to_owned(), Value::Dict(sub_dict));
    }
    if response.has_outcome_data() {
        let data = response.outcome_data();
        let mut sub_dict: Dict = BTreeMap::new();
        sub_dict.insert(
            "submission_outcome".to_owned(),
            Value::String(outcome_to_string(data.submission_outcome())),
        );
        sub_dict.insert(
            "submission_outcome_message".to_owned(),
            Value::String(data.submission_outcome_message().to_owned()),
        );
        dict.insert("outcome_data".to_owned(), Value::Dict(sub_dict));
    }
    dict
}

/// `LogMessage`.
pub fn log_message(client: Option<&dyn PasswordChangeClient>, message_id: StringId) {
    if let Some(logger) = get_logger_if_available(client) {
        logger.log_message(message_id);
    }
}

/// `LogBoolean`.
pub fn log_boolean(client: Option<&dyn PasswordChangeClient>, message_id: StringId, value: bool) {
    if let Some(logger) = get_logger_if_available(client) {
        logger.log_boolean(message_id, value);
    }
}

/// `LogNumber`.
pub fn log_number(client: Option<&dyn PasswordChangeClient>, message_id: StringId, value: i32) {
    if let Some(logger) = get_logger_if_available(client) {
        logger.log_number(message_id, value);
    }
}

/// `LogString`.
pub fn log_string(client: Option<&dyn PasswordChangeClient>, message_id: StringId, value: &str) {
    if let Some(logger) = get_logger_if_available(client) {
        logger.log_string(message_id, value);
    }
}

/// `LogResponse`: logs the response as a dictionary value.
pub fn log_response(
    client: Option<&dyn PasswordChangeClient>,
    message_id: StringId,
    response: &PasswordChangeResponse,
) {
    if let Some(logger) = get_logger_if_available(client) {
        logger.log_value(message_id, &Value::Dict(get_response_dict(response)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakeLogger {
        entries: RefCell<Vec<String>>,
    }

    impl PasswordChangeProgressLogger for FakeLogger {
        fn log_message(&self, message_id: StringId) {
            self.entries
                .borrow_mut()
                .push(format!("message {message_id:?}"));
        }
        fn log_boolean(&self, message_id: StringId, value: bool) {
            self.entries
                .borrow_mut()
                .push(format!("bool {message_id:?} {value}"));
        }
        fn log_number(&self, message_id: StringId, value: i32) {
            self.entries
                .borrow_mut()
                .push(format!("number {message_id:?} {value}"));
        }
        fn log_string(&self, message_id: StringId, value: &str) {
            self.entries
                .borrow_mut()
                .push(format!("string {message_id:?} {value}"));
        }
        fn log_value(&self, message_id: StringId, value: &Value) {
            self.entries
                .borrow_mut()
                .push(format!("value {message_id:?} {}", value.to_json()));
        }
    }

    struct FakeLogManager<'a> {
        active: bool,
        logger: &'a FakeLogger,
    }

    impl PasswordChangeLogManager for FakeLogManager<'_> {
        fn is_logging_active(&self) -> bool {
            self.active
        }
        fn progress_logger(&self) -> Box<dyn PasswordChangeProgressLogger + '_> {
            Box::new(Forwarder(self.logger))
        }
    }

    struct Forwarder<'a>(&'a FakeLogger);

    impl PasswordChangeProgressLogger for Forwarder<'_> {
        fn log_message(&self, message_id: StringId) {
            self.0.log_message(message_id);
        }
        fn log_boolean(&self, message_id: StringId, value: bool) {
            self.0.log_boolean(message_id, value);
        }
        fn log_number(&self, message_id: StringId, value: i32) {
            self.0.log_number(message_id, value);
        }
        fn log_string(&self, message_id: StringId, value: &str) {
            self.0.log_string(message_id, value);
        }
        fn log_value(&self, message_id: StringId, value: &Value) {
            self.0.log_value(message_id, value);
        }
    }

    struct FakeClient<'a> {
        manager: Option<FakeLogManager<'a>>,
    }

    impl PasswordChangeClient for FakeClient<'_> {
        fn current_log_manager(&self) -> Option<&dyn PasswordChangeLogManager> {
            self.manager
                .as_ref()
                .map(|m| m as &dyn PasswordChangeLogManager)
        }
    }

    #[test]
    fn nothing_is_logged_without_client() {
        let logger = FakeLogger::default();
        log_message(None, StringId::Message);
        log_number(None, StringId::Message, 3);
        assert!(logger.entries.borrow().is_empty());
    }

    #[test]
    fn nothing_is_logged_when_logging_is_not_active() {
        let logger = FakeLogger::default();
        let client = FakeClient {
            manager: Some(FakeLogManager {
                active: false,
                logger: &logger,
            }),
        };
        log_boolean(Some(&client), StringId::Message, true);
        assert!(logger.entries.borrow().is_empty());
    }

    #[test]
    fn nothing_is_logged_without_log_manager() {
        let client = FakeClient { manager: None };
        log_string(Some(&client), StringId::Message, "text");
    }

    #[test]
    fn each_helper_forwards_to_the_logger() {
        let logger = FakeLogger::default();
        let client = FakeClient {
            manager: Some(FakeLogManager {
                active: true,
                logger: &logger,
            }),
        };
        log_message(Some(&client), StringId::Message);
        log_boolean(Some(&client), StringId::Message, true);
        log_number(Some(&client), StringId::Message, -4);
        log_string(Some(&client), StringId::Message, "abc");
        assert_eq!(
            *logger.entries.borrow(),
            vec![
                "message Message".to_owned(),
                "bool Message true".to_owned(),
                "number Message -4".to_owned(),
                "string Message abc".to_owned(),
            ]
        );
    }

    #[test]
    fn response_dict_has_only_the_parts_that_are_set() {
        let logger = FakeLogger::default();
        let client = FakeClient {
            manager: Some(FakeLogManager {
                active: true,
                logger: &logger,
            }),
        };
        let response = PasswordChangeResponse::default();
        log_response(Some(&client), StringId::Message, &response);
        assert_eq!(
            *logger.entries.borrow(),
            vec!["value Message {}".to_owned()]
        );
    }

    #[test]
    fn unknown_enum_values_are_numbered() {
        assert_eq!(
            page_type_to_string(OpenFormResponseData_PageType(3)),
            "LOG_IN_PAGE"
        );
        assert_eq!(
            page_type_to_string(OpenFormResponseData_PageType(42)),
            "UNKNOWN(42)"
        );
        assert_eq!(
            outcome_to_string(PasswordChangeSubmissionData_PasswordChangeOutcome(2)),
            "UNSUCCESSFUL_OUTCOME"
        );
        assert_eq!(
            outcome_to_string(PasswordChangeSubmissionData_PasswordChangeOutcome(-1)),
            "UNKNOWN(-1)"
        );
    }
}
