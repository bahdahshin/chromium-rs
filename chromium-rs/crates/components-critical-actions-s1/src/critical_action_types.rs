// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/critical_actions/core/browser/critical_action_types.h`
//! and `.cc`.
//!
//! The localized labels, the ICU list formatter and the UMA histogram are not
//! in any crate. Labels come from [`CriticalActionStrings`], and histogram
//! samples go to a per-thread [`Histograms`] that tests can read.

use std::collections::BTreeSet;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::token::{Random, SystemRandom};
use chromium_base::value::{Dict, Value};

/// `kMaxConversationAnchorIdLength`.
pub const MAX_CONVERSATION_ANCHOR_ID_LENGTH: usize = 512;

/// `kMaxMetadataLength`.
pub const MAX_METADATA_LENGTH: usize = 4096;

/// The key of the form fill attributes in `metadata`.
const FORM_FILL_TYPES_KEY: &str = "form_fill_types";

/// `critical_actions::ActionType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ActionType {
    #[default]
    Unknown = 0,
    /// Legacy generic form fill, superseded by the form fill groups below.
    /// Existing rows keep this type. Don't use it in new code.
    FormFill = 1,
    Download = 2,
    SettingChange = 3,
    CredentialAccess = 4,
    GooglePasswordManager = 5,
    FederatedLogin = 6,
    CredentialsOtp = 7,
    WebMcpTool = 8,
    /// Address, name, email and phone number.
    FormFillContactInfo = 9,
    /// Card details.
    FormFillPayments = 10,
}

impl ActionType {
    /// `ActionType::kMaxValue`.
    pub const MAX_VALUE: ActionType = ActionType::FormFillPayments;
}

/// `critical_actions::ActionSource`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActionSource {
    #[default]
    Unknown = 0,
    PasswordManager = 1,
    Actor = 2,
    Autofill = 3,
}

impl ActionSource {
    /// `ActionSource::kMaxValue`.
    pub const MAX_VALUE: ActionSource = ActionSource::Autofill;
}

/// `critical_actions::OpenConversationResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenConversationResult {
    #[default]
    Success = 0,
    ErrorInvalidActionEntry = 1,
    ErrorInternal = 2,
}

impl OpenConversationResult {
    /// `OpenConversationResult::kMaxValue`.
    pub const MAX_VALUE: OpenConversationResult = OpenConversationResult::ErrorInternal;
}

/// `critical_actions::FormFillType`. Stored as strings in `metadata`, so the
/// order of the values is also the order of the stored lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FormFillType {
    #[default]
    Unknown = 0,
    // Contact info.
    Address = 1,
    Name = 2,
    Email = 3,
    Phone = 4,
    // Payments.
    CreditCard = 5,
}

impl FormFillType {
    /// `FormFillType::kMaxValue`.
    pub const MAX_VALUE: FormFillType = FormFillType::CreditCard;
}

/// `critical_actions::FormFillTypes`, the `base::EnumSet` of the form fill
/// attributes. Iterates in the order of [`FormFillType`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormFillTypes(BTreeSet<FormFillType>);

impl FormFillTypes {
    /// An empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// `FormFillTypes::All()`: every type except `kUnknown`.
    pub fn all() -> Self {
        [
            FormFillType::Address,
            FormFillType::Name,
            FormFillType::Email,
            FormFillType::Phone,
            FormFillType::CreditCard,
        ]
        .into_iter()
        .collect()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn contains(&self, value: FormFillType) -> bool {
        self.0.contains(&value)
    }

    /// `Put`. `kUnknown` is outside the range of the set, and is ignored.
    pub fn put(&mut self, value: FormFillType) {
        if value != FormFillType::Unknown {
            self.0.insert(value);
        }
    }

    /// `PutAll`.
    pub fn put_all(&mut self, other: &FormFillTypes) {
        for value in other.iter() {
            self.put(value);
        }
    }

    /// Iterates in the order of [`FormFillType`].
    pub fn iter(&self) -> impl Iterator<Item = FormFillType> + '_ {
        self.0.iter().copied()
    }
}

impl FromIterator<FormFillType> for FormFillTypes {
    fn from_iter<I: IntoIterator<Item = FormFillType>>(iter: I) -> Self {
        let mut types = FormFillTypes::new();
        for value in iter {
            types.put(value);
        }
        types
    }
}

/// `critical_actions::OpenConversationSource`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OpenConversationSource {
    /// The visit-level linkout, which opens the conversation at its default
    /// position.
    #[default]
    EntryMenu = 0,
    /// The per-action linkout, which opens the conversation at the action's
    /// turn.
    CriticalActionRow = 1,
}

impl OpenConversationSource {
    /// `OpenConversationSource::kMaxValue`.
    pub const MAX_VALUE: OpenConversationSource = OpenConversationSource::CriticalActionRow;
}

/// `critical_actions::MetadataDropReason`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetadataDropReason {
    BuilderTooLong = 0,
    BuilderInvalidJson = 1,
    ServiceTooLong = 2,
    ServiceInvalidJson = 3,
    DatabaseWriteTooLong = 4,
    DatabaseWriteInvalidJson = 5,
    DatabaseReadTooLong = 6,
}

impl MetadataDropReason {
    /// `MetadataDropReason::kMaxValue`.
    pub const MAX_VALUE: MetadataDropReason = MetadataDropReason::DatabaseReadTooLong;
}

/// The messages that this code looks up, as `IDS_HISTORY_CRITICAL_ACTION_*`.
/// The numbers are given out at build time, so only the names are here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageId {
    FormFillTypeAddress,
    FormFillTypeName,
    FormFillTypeEmail,
    FormFillTypePhone,
    FormFilled,
    ContactInfoFilledWithTypes,
    PasswordFilled,
    FederatedLogin,
    CredentialsOtp,
    CardDetailsFilled,
    Download,
    SettingChange,
    WebMcpToolWithName,
    WebMcpTool,
    PasswordTooltip,
    FederatedLoginTooltip,
    CredentialsOtpTooltip,
    FormTooltip,
    PaymentsTooltip,
    DownloadTooltip,
    SettingTooltip,
    WebMcpToolTooltip,
}

/// The text of the critical action labels, and the ICU list formatter.
pub trait CriticalActionStrings {
    /// `l10n_util::GetStringUTF8`.
    fn get_string_utf8(&self, id: MessageId) -> String;

    /// `l10n_util::GetStringUTF16`.
    fn get_string_utf16(&self, id: MessageId) -> Vec<u16>;

    /// `l10n_util::GetStringFUTF8` with one replacement.
    fn get_string_f_utf8(&self, id: MessageId, replacement: &[u16]) -> String;

    /// `base::i18n::IcuBridge::list_formatter()->FormatNarrowList`.
    fn format_narrow_list(&self, items: &[Vec<u16>]) -> Vec<u16>;
}

/// `critical_actions::IsGranularFormFill`.
pub fn is_granular_form_fill(action_type: ActionType) -> bool {
    match action_type {
        ActionType::FormFillContactInfo | ActionType::FormFillPayments => true,
        ActionType::Unknown
        | ActionType::FormFill
        | ActionType::Download
        | ActionType::SettingChange
        | ActionType::CredentialAccess
        | ActionType::GooglePasswordManager
        | ActionType::FederatedLogin
        | ActionType::CredentialsOtp
        | ActionType::WebMcpTool => false,
    }
}

/// `critical_actions::GetFormFillGroup`. `kUnknown` is never parsed from
/// metadata or produced when logging, and gives `ActionType::Unknown` here
/// where the C++ has `NOTREACHED()`.
pub fn get_form_fill_group(form_fill_type: FormFillType) -> ActionType {
    match form_fill_type {
        FormFillType::Address | FormFillType::Name | FormFillType::Email | FormFillType::Phone => {
            ActionType::FormFillContactInfo
        }
        FormFillType::CreditCard => ActionType::FormFillPayments,
        FormFillType::Unknown => ActionType::Unknown,
    }
}

/// The string stored in `metadata` for each type. Never change an existing
/// string. `None` for `kUnknown`.
fn form_fill_type_string(form_fill_type: FormFillType) -> Option<&'static str> {
    match form_fill_type {
        FormFillType::Address => Some("ADDRESS"),
        FormFillType::Name => Some("NAME"),
        FormFillType::Email => Some("EMAIL"),
        FormFillType::Phone => Some("PHONE"),
        FormFillType::CreditCard => Some("CREDIT_CARD"),
        FormFillType::Unknown => None,
    }
}

const ALL_FORM_FILL_TYPES: [FormFillType; 5] = [
    FormFillType::Address,
    FormFillType::Name,
    FormFillType::Email,
    FormFillType::Phone,
    FormFillType::CreditCard,
];

/// `ParseMetadataDict`: parses `metadata` as an RFC-8259 JSON object if it is
/// non-empty and at most `MAX_METADATA_LENGTH` bytes. Bytes that are not UTF-8
/// are not JSON.
fn parse_metadata_dict(metadata: &[u8]) -> Option<Dict> {
    if metadata.is_empty() || metadata.len() > MAX_METADATA_LENGTH {
        return None;
    }
    let text = std::str::from_utf8(metadata).ok()?;
    match Value::from_json(text)? {
        Value::Dict(dict) => Some(dict),
        _ => None,
    }
}

/// `FormFillTypeFromString`: the type of a value read from `metadata`, or
/// `None` if it is not a string or not a known type string.
fn form_fill_type_from_string(value: &Value) -> Option<FormFillType> {
    let type_string = value.as_str()?;
    ALL_FORM_FILL_TYPES
        .into_iter()
        .find(|&candidate| form_fill_type_string(candidate) == Some(type_string))
}

/// `ParseFormFillTypes`: the types in the "form_fill_types" list. Empty if the
/// list is missing, and unknown values are skipped.
fn parse_form_fill_types(metadata_dict: &Dict) -> FormFillTypes {
    let Some(form_fill_types) = metadata_dict
        .get(FORM_FILL_TYPES_KEY)
        .and_then(Value::as_list)
    else {
        return FormFillTypes::new();
    };
    let mut types = FormFillTypes::new();
    for value in form_fill_types {
        if let Some(form_fill_type) = form_fill_type_from_string(value) {
            types.put(form_fill_type);
        }
    }
    types
}

/// `GetContactInfoTypeName`: the message of one contact info attribute. `None`
/// for the other types, which are never listed under a contact info label.
fn contact_info_type_name(form_fill_type: FormFillType) -> Option<MessageId> {
    match form_fill_type {
        FormFillType::Address => Some(MessageId::FormFillTypeAddress),
        FormFillType::Name => Some(MessageId::FormFillTypeName),
        FormFillType::Email => Some(MessageId::FormFillTypeEmail),
        FormFillType::Phone => Some(MessageId::FormFillTypePhone),
        FormFillType::CreditCard | FormFillType::Unknown => None,
    }
}

/// `GetContactInfoLabel`: "Contact info filled: Address, Name", or the plain
/// form fill label if no contact info attribute is set.
fn get_contact_info_label(strings: &dyn CriticalActionStrings, types: &FormFillTypes) -> String {
    let names: Vec<Vec<u16>> = types
        .iter()
        .filter(|&form_fill_type| {
            get_form_fill_group(form_fill_type) == ActionType::FormFillContactInfo
        })
        .filter_map(contact_info_type_name)
        .map(|id| strings.get_string_utf16(id))
        .collect();
    if names.is_empty() {
        return strings.get_string_utf8(MessageId::FormFilled);
    }
    let joined = strings.format_narrow_list(&names);
    strings.get_string_f_utf8(MessageId::ContactInfoFilledWithTypes, &joined)
}

/// `SetFormFillTypes`: writes `types` under "form_fill_types".
pub fn set_form_fill_types(metadata_dict: &mut Dict, types: FormFillTypes) {
    let list: Vec<Value> = types
        .iter()
        .filter_map(form_fill_type_string)
        .map(|text| Value::String(text.to_owned()))
        .collect();
    metadata_dict.insert(FORM_FILL_TYPES_KEY.to_owned(), Value::List(list));
}

/// `IsValidMetadata`: true if `metadata` is empty, or is a valid RFC-8259 JSON
/// object of at most `MAX_METADATA_LENGTH` bytes.
pub fn is_valid_metadata(metadata: &[u8]) -> bool {
    metadata.is_empty() || parse_metadata_dict(metadata).is_some()
}

thread_local! {
    static METADATA_DROP_HISTOGRAMS: Histograms = Histograms::default();
}

/// The histograms that [`record_metadata_dropped`] writes to on this thread.
pub fn metadata_drop_histograms() -> Histograms {
    METADATA_DROP_HISTOGRAMS.with(Histograms::clone)
}

/// `RecordMetadataDropped`: records `CriticalActions.MetadataDropped`.
pub fn record_metadata_dropped(reason: MetadataDropReason) {
    metadata_drop_histograms().record("CriticalActions.MetadataDropped", reason as i64);
}

/// `critical_actions::CriticalActionEntry`: a memory copy of one record in
/// the critical_actions database.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CriticalActionEntry {
    /// Client-generated UUID.
    pub critical_action_id: String,
    pub timestamp: Time,
    /// References a History visit.
    pub visit_id: i64,
    /// References a conversation context.
    pub conversation_id: String,
    /// Opaque, agent-defined identifier for the position in the conversation
    /// where the action occurred; empty if unknown. At most
    /// `MAX_CONVERSATION_ANCHOR_ID_LENGTH` bytes.
    pub conversation_anchor_id: String,
    /// References an agent task.
    pub actor_task_id: String,
    pub action_type: ActionType,
    pub action_source: ActionSource,
    /// Action-specific details in JSON format. When non-empty, a valid
    /// RFC-8259 JSON object of at most `MAX_METADATA_LENGTH` bytes. It must not
    /// contain page-identifying data.
    pub metadata: String,
}

impl CriticalActionEntry {
    /// `GetLabel`: the user-facing label of the action.
    pub fn get_label(&self, strings: &dyn CriticalActionStrings) -> String {
        match self.action_type {
            ActionType::CredentialAccess | ActionType::GooglePasswordManager => {
                strings.get_string_utf8(MessageId::PasswordFilled)
            }
            ActionType::FederatedLogin => strings.get_string_utf8(MessageId::FederatedLogin),
            ActionType::CredentialsOtp => strings.get_string_utf8(MessageId::CredentialsOtp),
            ActionType::FormFill => strings.get_string_utf8(MessageId::FormFilled),
            ActionType::FormFillContactInfo => {
                get_contact_info_label(strings, &self.get_form_fill_types())
            }
            ActionType::FormFillPayments => strings.get_string_utf8(MessageId::CardDetailsFilled),
            ActionType::Download => strings.get_string_utf8(MessageId::Download),
            ActionType::SettingChange => strings.get_string_utf8(MessageId::SettingChange),
            ActionType::WebMcpTool => {
                if let Some(parsed) = parse_metadata_dict(self.metadata.as_bytes()) {
                    if let Some(title) = parsed
                        .get("tool_title")
                        .and_then(Value::as_str)
                        .filter(|title| !title.is_empty())
                    {
                        return title.to_owned();
                    }
                    if let Some(name) = parsed
                        .get("tool_name")
                        .and_then(Value::as_str)
                        .filter(|name| !name.is_empty())
                    {
                        let name16: Vec<u16> = name.encode_utf16().collect();
                        return strings.get_string_f_utf8(MessageId::WebMcpToolWithName, &name16);
                    }
                }
                strings.get_string_utf8(MessageId::WebMcpTool)
            }
            ActionType::Unknown => String::new(),
        }
    }

    /// `GetTooltip`: the user-facing tooltip of the action.
    pub fn get_tooltip(&self, strings: &dyn CriticalActionStrings) -> String {
        match self.action_type {
            ActionType::CredentialAccess | ActionType::GooglePasswordManager => {
                strings.get_string_utf8(MessageId::PasswordTooltip)
            }
            ActionType::FederatedLogin => strings.get_string_utf8(MessageId::FederatedLoginTooltip),
            ActionType::CredentialsOtp => strings.get_string_utf8(MessageId::CredentialsOtpTooltip),
            ActionType::FormFill | ActionType::FormFillContactInfo => {
                strings.get_string_utf8(MessageId::FormTooltip)
            }
            ActionType::FormFillPayments => strings.get_string_utf8(MessageId::PaymentsTooltip),
            ActionType::Download => strings.get_string_utf8(MessageId::DownloadTooltip),
            ActionType::SettingChange => strings.get_string_utf8(MessageId::SettingTooltip),
            ActionType::WebMcpTool => strings.get_string_utf8(MessageId::WebMcpToolTooltip),
            ActionType::Unknown => String::new(),
        }
    }

    /// `GetFormFillTypes`: the attributes in `metadata`. Empty for legacy
    /// rows, malformed or oversized metadata, and entries without attributes.
    pub fn get_form_fill_types(&self) -> FormFillTypes {
        parse_metadata_dict(self.metadata.as_bytes())
            .map(|dict| parse_form_fill_types(&dict))
            .unwrap_or_default()
    }

    /// `AddFormFillTypes`: merges `types` into the "form_fill_types" list of
    /// this in-memory entry. Keeps the other keys when the merged JSON fits in
    /// `MAX_METADATA_LENGTH` bytes, otherwise keeps only "form_fill_types".
    pub fn add_form_fill_types(&mut self, types: FormFillTypes) {
        if types.is_empty() {
            return;
        }
        let mut metadata_dict = parse_metadata_dict(self.metadata.as_bytes()).unwrap_or_default();
        let mut merged = parse_form_fill_types(&metadata_dict);
        merged.put_all(&types);
        set_form_fill_types(&mut metadata_dict, merged.clone());
        let serialized = Value::Dict(metadata_dict).to_json();
        if serialized.len() <= MAX_METADATA_LENGTH {
            self.metadata = serialized;
        } else {
            let mut minimal_dict = Dict::new();
            set_form_fill_types(&mut minimal_dict, merged);
            self.metadata = Value::Dict(minimal_dict).to_json();
        }
    }
}

/// `CriticalActionEntry::Builder`. The critical action id is a random version 4
/// UUID and the timestamp is the time of the call to [`Self::new`].
#[derive(Clone, Debug, PartialEq)]
pub struct CriticalActionEntryBuilder {
    entry: CriticalActionEntry,
}

impl CriticalActionEntryBuilder {
    /// `Builder::Builder()`.
    pub fn new() -> Self {
        let entry = CriticalActionEntry {
            critical_action_id: random_uuid_v4_lowercase(&SystemRandom),
            timestamp: system_time_now(),
            ..CriticalActionEntry::default()
        };
        Self { entry }
    }

    pub fn set_critical_action_id(mut self, critical_action_id: impl Into<String>) -> Self {
        self.entry.critical_action_id = critical_action_id.into();
        self
    }

    pub fn set_timestamp(mut self, timestamp: Time) -> Self {
        self.entry.timestamp = timestamp;
        self
    }

    pub fn set_action_type(mut self, action_type: ActionType) -> Self {
        self.entry.action_type = action_type;
        self
    }

    pub fn set_action_source(mut self, action_source: ActionSource) -> Self {
        self.entry.action_source = action_source;
        self
    }

    pub fn set_conversation_id(mut self, conversation_id: impl Into<String>) -> Self {
        self.entry.conversation_id = conversation_id.into();
        self
    }

    pub fn set_conversation_anchor_id(mut self, conversation_anchor_id: impl Into<String>) -> Self {
        self.entry.conversation_anchor_id = conversation_anchor_id.into();
        self
    }

    pub fn set_actor_task_id(mut self, actor_task_id: impl Into<String>) -> Self {
        self.entry.actor_task_id = actor_task_id.into();
        self
    }

    /// Values failing [`is_valid_metadata`] are dropped (cleared to empty) and
    /// recorded in `CriticalActions.MetadataDropped`.
    pub fn set_metadata(mut self, metadata: impl Into<String>) -> Self {
        let metadata = metadata.into();
        if is_valid_metadata(metadata.as_bytes()) {
            self.entry.metadata = metadata;
        } else {
            let reason = if metadata.len() > MAX_METADATA_LENGTH {
                MetadataDropReason::BuilderTooLong
            } else {
                MetadataDropReason::BuilderInvalidJson
            };
            record_metadata_dropped(reason);
            self.entry.metadata = String::new();
        }
        self
    }

    pub fn set_visit_id(mut self, visit_id: i64) -> Self {
        self.entry.visit_id = visit_id;
        self
    }

    /// `Build`.
    ///
    /// # Panics
    ///
    /// Panics if the critical action id is empty, the timestamp is null, or the
    /// action type or source is unknown. These are the CHECKs of the C++.
    pub fn build(self) -> CriticalActionEntry {
        assert!(!self.entry.critical_action_id.is_empty());
        assert!(!self.entry.timestamp.is_null());
        assert!(self.entry.action_type != ActionType::Unknown);
        assert!(self.entry.action_source != ActionSource::Unknown);
        self.entry
    }
}

impl Default for CriticalActionEntryBuilder {
    fn default() -> Self {
        Self::new()
    }
}

/// Options for querying critical action history.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CriticalActionQueryOptions {
    /// If set, only records at or after this time are returned.
    pub begin_time: Option<Time>,
    /// If set, only records before this time are returned.
    pub end_time: Option<Time>,
    /// If non-empty, only records with these action types are returned.
    pub action_types: Vec<ActionType>,
    /// If non-empty, only records with these visit IDs are returned.
    pub visit_ids: Vec<i64>,
    /// If set, only records with this conversation_id are returned.
    pub conversation_id: Option<String>,
    /// If set, only records with this actor_task_id are returned.
    pub actor_task_id: Option<String>,
    /// Maximum number of entries to return.
    pub max_count: Option<usize>,
}

/// The current time, as `base::Time::Now()`.
fn system_time_now() -> Time {
    let since_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let micros = i64::try_from(since_epoch.as_micros()).unwrap_or(i64::MAX);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// `base::Uuid::GenerateRandomV4().AsLowercaseString()`.
fn random_uuid_v4_lowercase(random: &dyn Random) -> String {
    let high = random.next_u64().to_be_bytes();
    let low = random.next_u64().to_be_bytes();
    let mut bytes = [0u8; 16];
    for (slot, byte) in bytes.iter_mut().zip(high.into_iter().chain(low)) {
        *slot = byte;
    }
    if let Some(byte) = bytes.get_mut(6) {
        *byte = (*byte & 0x0f) | 0x40;
    }
    if let Some(byte) = bytes.get_mut(8) {
        *byte = (*byte & 0x3f) | 0x80;
    }
    let mut text = String::with_capacity(36);
    for (index, byte) in bytes.iter().enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        text.push_str(&format!("{byte:02x}"));
    }
    text
}
