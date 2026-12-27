// Copyright 2013 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/policy/core/browser/policy_error_map.{h,cc}`: the
//! errors and warnings of each policy, with their messages.
//!
//! The messages are UTF-16, as `std::u16string` is. The replacements are
//! bytes, as `std::string` is: a replacement that is not valid UTF-8 becomes
//! `<invalid Unicode string>`.
//!
//! The text of the messages comes from the resource bundle in C++. Here it
//! comes from the [`PolicyStrings`] trait, which the caller implements. The
//! trait also says whether the resource bundle is ready.

use std::collections::BTreeMap;

use chromium_base::strings::is_string_utf8;
use components_policy_s3::schema::{error_path_to_string, PolicyErrorPath};

/// `PolicyMap::MessageType` from `components/policy/core/common/policy_map.h`:
/// how serious an error is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MessageType {
    Info,
    Warning,
    Error,
}

/// The message ids that this file uses (`IDS_POLICY_*` in C++). The numbers of
/// the ids are given out at build time, so each id is a variant here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PolicyMessageId {
    /// `IDS_POLICY_ERROR_WITH_PATH`.
    ErrorWithPath,
    /// `IDS_POLICY_BLOCKED`.
    Blocked,
    /// `IDS_POLICY_LABEL_IGNORED`.
    LabelIgnored,
    /// `IDS_POLICY_LABEL_DEPRECATED`.
    LabelDeprecated,
    /// `IDS_POLICY_LABEL_SUPERSEDED_VALUE`.
    LabelSupersededValue,
    /// `IDS_POLICY_TYPE_ERROR`.
    TypeError,
    /// `IDS_POLICY_DEPENDENCY_ERROR`.
    DependencyError,
    /// `IDS_POLICY_IDLE_TIMEOUT_ACTIONS_DEPENDENCY_ERROR`.
    IdleTimeoutActionsDependencyError,
    /// `IDS_POLICY_PROTO_PARSING_ERROR`.
    ProtoParsingError,
}

/// The two things that the resource bundle gives this file.
pub trait PolicyStrings {
    /// `ui::ResourceBundle::HasSharedInstance()`: whether the messages can be
    /// looked up yet.
    fn is_ready(&self) -> bool;

    /// `l10n_util::GetStringFUTF16`: the message `id` with `replacements` put
    /// in place of its `$1`, `$2`, ... placeholders.
    fn get_string_f(&self, id: PolicyMessageId, replacements: &[Vec<u16>]) -> Vec<u16>;
}

/// `PolicyErrorMap::Data`: one message and its level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Data {
    pub message: Vec<u16>,
    pub level: MessageType,
}

/// `PolicyErrorMap::PendingError`: an error that is not converted to a
/// message yet.
#[derive(Clone, Debug)]
struct PendingError {
    policy_name: String,
    /// `None` is a message id below zero in C++: the message is then the first
    /// replacement.
    message_id: Option<PolicyMessageId>,
    replacements: Vec<Vec<u8>>,
    error_path_string: String,
    level: MessageType,
}

/// `ConvertReplacementToUTF16`.
fn convert_replacement_to_utf16(replacement: &[u8]) -> Vec<u16> {
    let invalid = || {
        "<invalid Unicode string>"
            .encode_utf16()
            .collect::<Vec<u16>>()
    };
    if !is_string_utf8(replacement) {
        return invalid();
    }
    match std::str::from_utf8(replacement) {
        Ok(text) => text.encode_utf16().collect(),
        Err(_) => invalid(),
    }
}

impl PendingError {
    fn new(
        policy_name: &str,
        message_id: Option<PolicyMessageId>,
        replacements: Vec<Vec<u8>>,
        error_path: &PolicyErrorPath,
        level: MessageType,
    ) -> Self {
        debug_assert!(!replacements.iter().any(|r| r.is_empty()));
        Self {
            policy_name: policy_name.to_string(),
            message_id,
            replacements,
            error_path_string: error_path_to_string(policy_name, error_path),
            level,
        }
    }

    /// `GetMessage`.
    fn get_message<S: PolicyStrings>(&self, strings: &S) -> Vec<u16> {
        if self.error_path_string.is_empty() {
            return self.get_message_content(strings);
        }
        let path: Vec<u16> = self.error_path_string.encode_utf16().collect();
        strings.get_string_f(
            PolicyMessageId::ErrorWithPath,
            &[path, self.get_message_content(strings)],
        )
    }

    /// `GetMessageContent`.
    fn get_message_content<S: PolicyStrings>(&self, strings: &S) -> Vec<u16> {
        if let Some(id) = self.message_id {
            let replacements: Vec<Vec<u16>> = self
                .replacements
                .iter()
                .map(|r| convert_replacement_to_utf16(r))
                .collect();
            return strings.get_string_f(id, &replacements);
        }
        match self.replacements.first() {
            Some(first) => convert_replacement_to_utf16(first),
            None => Vec::new(),
        }
    }
}

/// `PolicyErrorMap`: collects error messages and the policies they belong to.
///
/// Errors added before the resource bundle is ready wait in a list, and are
/// converted to messages on the first call that needs them after it is ready.
pub struct PolicyErrorMap<S: PolicyStrings> {
    strings: S,
    pending: Vec<PendingError>,
    /// `map_`: a multimap, so one policy can have several entries. The entries
    /// of one policy keep the order in which they were added.
    map: BTreeMap<String, Vec<Data>>,
}

impl<S: PolicyStrings> PolicyErrorMap<S> {
    /// Creates an empty map that gets its messages from `strings`.
    pub fn new(strings: S) -> Self {
        Self {
            strings,
            pending: Vec::new(),
            map: BTreeMap::new(),
        }
    }

    /// `IsReady`: whether the errors can be read. It is always safe to call
    /// `add_error`, but the other methods need this to be true.
    pub fn is_ready(&self) -> bool {
        self.strings.is_ready()
    }

    /// `AddError`: adds an error for `policy` with message `message_id`, and
    /// the path `error_path` in the policy.
    pub fn add_error(
        &mut self,
        policy: &str,
        message_id: Option<PolicyMessageId>,
        error_path: PolicyErrorPath,
        error_level: MessageType,
    ) {
        self.add_error_with_replacements(policy, message_id, Vec::new(), error_path, error_level);
    }

    /// `AddError` with one replacement string for the message.
    pub fn add_error_with_replacement(
        &mut self,
        policy: &str,
        message_id: Option<PolicyMessageId>,
        replacement: &[u8],
        error_path: PolicyErrorPath,
        error_level: MessageType,
    ) {
        self.add_error_with_replacements(
            policy,
            message_id,
            vec![replacement.to_vec()],
            error_path,
            error_level,
        );
    }

    /// `AddError` with two replacement strings for the message.
    pub fn add_error_with_two_replacements(
        &mut self,
        policy: &str,
        message_id: Option<PolicyMessageId>,
        replacement_a: &[u8],
        replacement_b: &[u8],
        error_path: PolicyErrorPath,
        error_level: MessageType,
    ) {
        self.add_error_with_replacements(
            policy,
            message_id,
            vec![replacement_a.to_vec(), replacement_b.to_vec()],
            error_path,
            error_level,
        );
    }

    /// `AddError` with any number of replacement strings for the message.
    pub fn add_error_with_replacements(
        &mut self,
        policy: &str,
        message_id: Option<PolicyMessageId>,
        replacements: Vec<Vec<u8>>,
        error_path: PolicyErrorPath,
        error_level: MessageType,
    ) {
        let error = PendingError::new(policy, message_id, replacements, &error_path, error_level);
        self.add_pending_error(error);
    }

    /// `HasError`: whether there is any error for `policy`.
    pub fn has_error(&mut self, policy: &str) -> bool {
        if self.is_ready() {
            self.check_ready_and_convert();
            return self.map.contains_key(policy);
        }
        self.pending.iter().any(|e| e.policy_name == policy)
    }

    /// `HasFatalError`: whether there is any error of level `Error` for
    /// `policy`.
    pub fn has_fatal_error(&mut self, policy: &str) -> bool {
        if self.is_ready() {
            self.check_ready_and_convert();
            return self
                .map
                .get(policy)
                .is_some_and(|entries| entries.iter().any(|d| d.level == MessageType::Error));
        }
        self.pending
            .iter()
            .any(|e| e.policy_name == policy && e.level == MessageType::Error)
    }

    /// `GetErrorMessages(policy)`: the messages of the errors of `policy`,
    /// separated by a newline. The level is `Error`.
    pub fn get_error_messages(&mut self, policy: &str) -> Vec<u16> {
        self.get_error_messages_of_type(policy, MessageType::Error)
    }

    /// `GetErrorMessages(policy, message_type)`: the messages of `policy` with
    /// `message_type`, separated by a newline. Empty if there are none.
    pub fn get_error_messages_of_type(
        &mut self,
        policy: &str,
        message_type: MessageType,
    ) -> Vec<u16> {
        self.check_ready_and_convert();
        let newline = u16::from(b'\n');
        let mut out: Vec<u16> = Vec::new();
        let mut first = true;
        if let Some(entries) = self.map.get(policy) {
            for entry in entries.iter().filter(|d| d.level == message_type) {
                if !first {
                    out.push(newline);
                }
                first = false;
                out.extend_from_slice(&entry.message);
            }
        }
        out
    }

    /// `GetErrors`: the error metadata of `policy`. Empty if there are none.
    pub fn get_errors(&mut self, policy: &str) -> Vec<Data> {
        self.check_ready_and_convert();
        self.map.get(policy).cloned().unwrap_or_default()
    }

    /// `empty()`: true when there are no errors, converted or not. It does not
    /// need the resource bundle.
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty() && self.map.is_empty()
    }

    /// `size()`: the number of entries, over all policies.
    pub fn size(&mut self) -> usize {
        self.check_ready_and_convert();
        self.map.values().map(Vec::len).sum()
    }

    /// `begin()` and `end()`: the entries in order of policy name, then in the
    /// order in which they were added.
    pub fn entries(&mut self) -> impl Iterator<Item = (&String, &Data)> {
        self.check_ready_and_convert();
        self.map
            .iter()
            .flat_map(|(policy, entries)| entries.iter().map(move |d| (policy, d)))
    }

    /// `Clear`: removes every entry.
    pub fn clear(&mut self) {
        self.check_ready_and_convert();
        self.map.clear();
    }

    /// The private `AddError(std::unique_ptr<PendingError>)`: converts the error
    /// when the bundle is ready, and keeps it otherwise.
    fn add_pending_error(&mut self, error: PendingError) {
        if self.is_ready() {
            self.convert(&error);
        } else {
            self.pending.push(error);
        }
    }

    /// `Convert`: adds the message of `error` to the map.
    fn convert(&mut self, error: &PendingError) {
        let data = Data {
            message: error.get_message(&self.strings),
            level: error.level,
        };
        self.map
            .entry(error.policy_name.clone())
            .or_default()
            .push(data);
    }

    /// `CheckReadyAndConvert`: converts every pending error, in order.
    fn check_ready_and_convert(&mut self) {
        debug_assert!(self.is_ready());
        let pending = std::mem::take(&mut self.pending);
        for error in &pending {
            self.convert(error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use components_policy_s3::schema::ErrorPathItem;
    use std::cell::Cell;

    const POLICY_WITH_ERROR: &str = "policy-error";
    const POLICY_WITHOUT_ERROR: &str = "policy";

    /// The English text of each message, as `components_strings_en-US` has it
    /// (`components/policy_strings.grdp`), with `$N` for the N-th
    /// replacement.
    fn english_template(id: PolicyMessageId) -> &'static str {
        match id {
            PolicyMessageId::ErrorWithPath => "Error at $1: $2",
            PolicyMessageId::Blocked => "This policy is blocked, its value will be ignored.",
            PolicyMessageId::LabelIgnored => "Ignored",
            PolicyMessageId::LabelDeprecated => "Deprecated",
            PolicyMessageId::LabelSupersededValue => "Value (superseded)",
            PolicyMessageId::TypeError => "Expected $1 value.",
            PolicyMessageId::DependencyError => "Ignored because $1 is not set to $2.",
            PolicyMessageId::IdleTimeoutActionsDependencyError => {
                "These actions require the $1 policy to be set to $2: $3."
            }
            PolicyMessageId::ProtoParsingError => "Policy parsing error: $1",
        }
    }

    /// Fills in `$N` placeholders the way GRIT does.
    fn substitute(template: &str, replacements: &[Vec<u16>]) -> Vec<u16> {
        let mut out = Vec::new();
        let mut chars = template.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '$' {
                if let Some(digit) = chars.peek().and_then(|d| d.to_digit(10)) {
                    chars.next();
                    if let Some(value) = (digit as usize)
                        .checked_sub(1)
                        .and_then(|index| replacements.get(index))
                    {
                        out.extend_from_slice(value);
                    }
                    continue;
                }
            }
            let mut buffer = [0u16; 2];
            out.extend_from_slice(c.encode_utf16(&mut buffer));
        }
        out
    }

    struct FakeStrings {
        ready: bool,
        lookups: Cell<usize>,
    }

    impl FakeStrings {
        fn new(ready: bool) -> Self {
            Self {
                ready,
                lookups: Cell::new(0),
            }
        }
    }

    impl PolicyStrings for FakeStrings {
        fn is_ready(&self) -> bool {
            self.ready
        }

        fn get_string_f(&self, id: PolicyMessageId, replacements: &[Vec<u16>]) -> Vec<u16> {
            self.lookups.set(self.lookups.get() + 1);
            substitute(english_template(id), replacements)
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    fn no_path() -> PolicyErrorPath {
        Vec::new()
    }

    #[test]
    fn check_for_errors_without_fatal_errors() {
        for ready in [true, false] {
            let mut errors = PolicyErrorMap::new(FakeStrings::new(ready));
            assert_eq!(errors.is_ready(), ready);
            errors.add_error(
                POLICY_WITH_ERROR,
                Some(PolicyMessageId::Blocked),
                no_path(),
                MessageType::Warning,
            );
            errors.add_error(
                POLICY_WITH_ERROR,
                Some(PolicyMessageId::Blocked),
                no_path(),
                MessageType::Info,
            );

            assert!(errors.has_error(POLICY_WITH_ERROR));
            assert!(!errors.has_fatal_error(POLICY_WITH_ERROR));

            assert!(!errors.has_error(POLICY_WITHOUT_ERROR));
            assert!(!errors.has_fatal_error(POLICY_WITHOUT_ERROR));
        }
    }

    #[test]
    fn check_for_errors_with_fatal_errors() {
        for ready in [true, false] {
            let mut errors = PolicyErrorMap::new(FakeStrings::new(ready));
            assert_eq!(errors.is_ready(), ready);
            errors.add_error(
                POLICY_WITH_ERROR,
                Some(PolicyMessageId::Blocked),
                no_path(),
                MessageType::Error,
            );
            errors.add_error(
                POLICY_WITH_ERROR,
                Some(PolicyMessageId::Blocked),
                no_path(),
                MessageType::Warning,
            );
            errors.add_error(
                POLICY_WITH_ERROR,
                Some(PolicyMessageId::Blocked),
                no_path(),
                MessageType::Info,
            );

            assert!(errors.has_error(POLICY_WITH_ERROR));
            assert!(errors.has_fatal_error(POLICY_WITH_ERROR));

            assert!(!errors.has_error(POLICY_WITHOUT_ERROR));
            assert!(!errors.has_fatal_error(POLICY_WITHOUT_ERROR));
        }
    }

    #[test]
    fn pending_errors_are_empty_but_not_converted_before_ready() {
        let mut errors = PolicyErrorMap::new(FakeStrings::new(false));
        errors.add_error(
            POLICY_WITH_ERROR,
            Some(PolicyMessageId::Blocked),
            no_path(),
            MessageType::Error,
        );
        assert!(!errors.is_empty());
        assert_eq!(errors.strings.lookups.get(), 0);
    }

    #[test]
    fn get_error_messages() {
        let mut errors = PolicyErrorMap::new(FakeStrings::new(true));
        errors.add_error(
            POLICY_WITH_ERROR,
            Some(PolicyMessageId::Blocked),
            no_path(),
            MessageType::Error,
        );
        errors.add_error(
            POLICY_WITH_ERROR,
            Some(PolicyMessageId::LabelIgnored),
            no_path(),
            MessageType::Error,
        );
        errors.add_error(
            POLICY_WITH_ERROR,
            Some(PolicyMessageId::LabelDeprecated),
            no_path(),
            MessageType::Warning,
        );
        errors.add_error(
            POLICY_WITH_ERROR,
            Some(PolicyMessageId::LabelSupersededValue),
            no_path(),
            MessageType::Info,
        );

        assert_eq!(
            errors.get_error_messages(POLICY_WITH_ERROR),
            utf16("This policy is blocked, its value will be ignored.\nIgnored")
        );
        assert_eq!(
            errors.get_error_messages_of_type(POLICY_WITH_ERROR, MessageType::Error),
            utf16("This policy is blocked, its value will be ignored.\nIgnored")
        );
        assert_eq!(
            errors.get_error_messages_of_type(POLICY_WITH_ERROR, MessageType::Warning),
            utf16("Deprecated")
        );
        assert_eq!(
            errors.get_error_messages_of_type(POLICY_WITH_ERROR, MessageType::Info),
            utf16("Value (superseded)")
        );
    }

    #[test]
    fn get_error_messages_with_replacement() {
        let mut errors = PolicyErrorMap::new(FakeStrings::new(true));
        errors.add_error_with_replacement(
            POLICY_WITH_ERROR,
            Some(PolicyMessageId::TypeError),
            b"string",
            no_path(),
            MessageType::Error,
        );
        assert_eq!(
            errors.get_error_messages(POLICY_WITH_ERROR),
            utf16("Expected string value.")
        );
    }

    #[test]
    fn get_error_messages_with_two_replacements() {
        let mut errors = PolicyErrorMap::new(FakeStrings::new(true));
        errors.add_error_with_two_replacements(
            POLICY_WITH_ERROR,
            Some(PolicyMessageId::DependencyError),
            b"foo",
            b"Enabled",
            no_path(),
            MessageType::Error,
        );
        assert_eq!(
            errors.get_error_messages(POLICY_WITH_ERROR),
            utf16("Ignored because foo is not set to Enabled.")
        );
    }

    #[test]
    fn get_error_messages_with_three_replacements() {
        let mut errors = PolicyErrorMap::new(FakeStrings::new(true));
        errors.add_error_with_replacements(
            POLICY_WITH_ERROR,
            Some(PolicyMessageId::IdleTimeoutActionsDependencyError),
            vec![
                b"SyncDisabled".to_vec(),
                b"Enabled".to_vec(),
                b"clear_browsing_history, clear_bookmarks".to_vec(),
            ],
            no_path(),
            MessageType::Error,
        );
        assert_eq!(
            errors.get_error_messages(POLICY_WITH_ERROR),
            utf16(
                "These actions require the SyncDisabled policy to be set to \
                 Enabled: clear_browsing_history, clear_bookmarks."
            )
        );
    }

    #[test]
    fn get_error_messages_with_non_ascii_replacement() {
        let mut errors = PolicyErrorMap::new(FakeStrings::new(true));
        errors.add_error_with_replacement(
            POLICY_WITH_ERROR,
            Some(PolicyMessageId::ProtoParsingError),
            "\u{1D11E}".as_bytes(),
            no_path(),
            MessageType::Error,
        );
        assert_eq!(
            errors.get_error_messages(POLICY_WITH_ERROR),
            utf16("Policy parsing error: \u{1D11E}")
        );
    }

    #[test]
    fn get_error_messages_with_bad_unicode_replacement() {
        let mut errors = PolicyErrorMap::new(FakeStrings::new(true));
        errors.add_error_with_replacement(
            POLICY_WITH_ERROR,
            Some(PolicyMessageId::ProtoParsingError),
            b"\xff",
            no_path(),
            MessageType::Error,
        );
        assert_eq!(
            errors.get_error_messages(POLICY_WITH_ERROR),
            utf16("Policy parsing error: <invalid Unicode string>")
        );
    }

    #[test]
    fn get_errors_with_nonfatal_error() {
        let mut errors = PolicyErrorMap::new(FakeStrings::new(true));
        errors.add_error(
            POLICY_WITH_ERROR,
            Some(PolicyMessageId::Blocked),
            no_path(),
            MessageType::Warning,
        );
        let expected = vec![Data {
            message: utf16("This policy is blocked, its value will be ignored."),
            level: MessageType::Warning,
        }];
        assert_eq!(errors.get_errors(POLICY_WITH_ERROR), expected);
    }

    #[test]
    fn get_errors_with_fatal_error() {
        let mut errors = PolicyErrorMap::new(FakeStrings::new(true));
        errors.add_error(
            POLICY_WITH_ERROR,
            Some(PolicyMessageId::Blocked),
            no_path(),
            MessageType::Error,
        );
        let expected = vec![Data {
            message: utf16("This policy is blocked, its value will be ignored."),
            level: MessageType::Error,
        }];
        assert_eq!(errors.get_errors(POLICY_WITH_ERROR), expected);
    }

    #[test]
    fn error_path_prefixes_the_message() {
        let mut errors = PolicyErrorMap::new(FakeStrings::new(true));
        errors.add_error_with_replacement(
            POLICY_WITH_ERROR,
            Some(PolicyMessageId::TypeError),
            b"string",
            vec![
                ErrorPathItem::Key("AC".to_string()),
                ErrorPathItem::Index(4),
            ],
            MessageType::Error,
        );
        assert_eq!(
            errors.get_error_messages(POLICY_WITH_ERROR),
            utf16("Error at policy-error.AC[4]: Expected string value.")
        );
    }
}
