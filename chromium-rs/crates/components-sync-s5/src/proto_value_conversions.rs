// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/protocol/proto_value_conversions.cc`.
//!
//! Each sync message becomes a dictionary with one key per field, named as in
//! the proto file. Fields are visited as `proto_visitors.h` lists them: a field
//! is reported only when it is present, and a repeated field only when it is
//! not empty. Secrets are reported by their length, `bytes` are base64, and
//! enums by their name.

use chromium_base::strings::base64_encode;
use chromium_base::value::{Dict, Value};
use chromium_proto::components::sync::protocol::autofill_specifics::AutofillWalletSpecifics;
use chromium_proto::components::sync::protocol::autofill_specifics::AutofillWalletSpecifics_WalletInfoType;
use chromium_proto::components::sync::protocol::data_type_progress_marker::GetUpdateTriggers;
use chromium_proto::components::sync::protocol::unique_position::UniquePosition;

/// Options for the conversions that take them. The default includes everything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProtoValueConversionOptions {
    /// Whether to include specifics.
    pub include_specifics: bool,
    /// Whether to include default values which are set in GetUpdateTriggers.
    pub include_full_get_update_triggers: bool,
}

impl Default for ProtoValueConversionOptions {
    fn default() -> Self {
        Self {
            include_specifics: true,
            include_full_get_update_triggers: true,
        }
    }
}

/// Formats a `UniquePosition` as `UniquePosition::FromProto(proto).ToDebugString()`.
/// The unique-position code is not ported, so the caller supplies it.
pub trait UniquePositionDebugString {
    /// Returns the debug string of the position in `proto`.
    fn to_debug_string(&self, proto: &UniquePosition) -> String;
}

/// `ToValueVisitor`: converts messages with the options of one call.
struct ToValueVisitor<'a> {
    options: ProtoValueConversionOptions,
    positions: &'a dyn UniquePositionDebugString,
}

impl<'a> ToValueVisitor<'a> {
    fn new(
        options: ProtoValueConversionOptions,
        positions: &'a dyn UniquePositionDebugString,
    ) -> Self {
        Self { options, positions }
    }
}

/// `ToValue(float)`: a double.
pub fn to_value_float(value: f32) -> Value {
    Value::Double(f64::from(value))
}

/// `ToValue(double)`.
pub fn to_value_double(value: f64) -> Value {
    Value::Double(value)
}

/// A message that `ToValueVisitor` converts: the C++ `VisitProtoFields` and the `ToValue` of its type.
trait ProtoMessage {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict;
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value;
}

impl ToValueVisitor<'_> {
    /// `ToValue(const std::string&)`.
    fn to_value_string(value: &str) -> Value {
        Value::String(value.to_string())
    }

    /// `ToValue(int64_t)`: the decimal number.
    fn to_value_int64(value: i64) -> Value {
        Value::String(value.to_string())
    }

    /// `ToValue(uint64_t)`: the decimal number.
    fn to_value_uint64(value: u64) -> Value {
        Value::String(value.to_string())
    }

    /// `ToValue(uint32_t)`: the decimal number.
    fn to_value_uint32(value: u32) -> Value {
        Value::String(value.to_string())
    }

    /// `ToValue(int32_t)`: the decimal number.
    fn to_value_int32(value: i32) -> Value {
        Value::String(value.to_string())
    }

    /// `ToValue(bool)`.
    fn to_value_bool(value: bool) -> Value {
        Value::Bool(value)
    }

    /// `ToValue(const P& proto)`: the value of any message, with its customizations.
    fn to_value<P: ProtoMessage>(&self, proto: &P) -> Value {
        proto.to_value_with(self)
    }

    /// `ToValueDictImpl(proto)`: the dictionary of the fields of a message.
    fn to_value_dict_impl<P: ProtoMessage>(&self, proto: &P) -> Dict {
        proto.visit_fields(self)
    }

    /// `Visit` of a repeated field: the list of the converted items, or nothing when
    /// the field is empty.
    fn visit_repeated<T>(items: &[T], convert: impl Fn(&T) -> Value) -> Option<Value> {
        if items.is_empty() {
            None
        } else {
            Some(Value::List(items.iter().map(convert).collect()))
        }
    }

    /// `VisitBytes`: the base64 of the bytes.
    fn visit_bytes(bytes: &[u8]) -> Value {
        Value::String(base64_encode(bytes))
    }

    /// `VisitSecret`: only the length of the secret.
    fn visit_secret(len: usize) -> Value {
        Value::String(format!("<{len}-byte secret>"))
    }

    /// `VisitEnum`: the name of the enum value.
    fn visit_enum(name: &str) -> Value {
        Value::String(name.to_string())
    }

    /// `Visit` of an `EntitySpecifics` field: it is left out unless `include_specifics` is set.
    fn visit_entity_specifics(&self, dict: &mut Dict, key: &str, value: impl FnOnce() -> Value) {
        if self.options.include_specifics {
            self.visit(dict, key, value());
        }
    }

    /// `Visit` of any field: it stores the value under the field name.
    fn visit(&self, dict: &mut Dict, key: &str, value: Value) {
        Self::visit_impl(dict, key, value);
    }

    /// `VisitImpl`: stores the value under the field name.
    fn visit_impl(dict: &mut Dict, key: &str, value: Value) {
        dict.insert(key.to_string(), value);
    }
}

impl ToValueVisitor<'_> {
    fn dict_account_setting_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::account_setting_specifics::AccountSettingSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.name {
            self.visit(&mut d, "name", Self::to_value_string(v));
        }
        if let Some(chromium_proto::components::sync::protocol::account_setting_specifics::AccountSettingSpecifics_ValueOneof::BoolValue(v)) = &proto.Value { self.visit(&mut d, "bool_value", Self::to_value_bool(*v)); }
        if let Some(chromium_proto::components::sync::protocol::account_setting_specifics::AccountSettingSpecifics_ValueOneof::StringValue(v)) = &proto.Value { self.visit(&mut d, "string_value", Self::to_value_string(v)); }
        if let Some(chromium_proto::components::sync::protocol::account_setting_specifics::AccountSettingSpecifics_ValueOneof::IntValue(v)) = &proto.Value { self.visit(&mut d, "int_value", Self::to_value_int64(*v)); }
        d
    }
    fn value_account_setting_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::account_setting_specifics::AccountSettingSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_agile_symmetric_key(
        &self,
        proto: &chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey_KeyTypeOneof::LegacyNigori(v)) = &proto.key_type { self.visit(&mut d, "legacy_nigori", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey_KeyTypeOneof::Aes256Gcm(v)) = &proto.key_type { self.visit(&mut d, "aes_256_gcm", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey_KeyTypeOneof::Chacha20Poly1305(v)) = &proto.key_type { self.visit(&mut d, "chacha20_poly1305", self.to_value(v)); }
        d
    }
    fn value_agile_symmetric_key(
        &self,
        proto: &chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_agile_symmetric_key_set(
        &self,
        proto: &chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKeySet,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.primary_key_id {
            self.visit(&mut d, "primary_key_id", Self::to_value_uint32(*v));
        }
        if let Some(list) = Self::visit_repeated(&proto.key, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "key", list);
        }
        d
    }
    fn value_agile_symmetric_key_set(
        &self,
        proto: &chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKeySet,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_agile_symmetric_key_set_key(
        &self,
        proto: &chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKeySet_Key,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.key_data {
            self.visit(&mut d, "key_data", self.to_value(v));
        }
        if let Some(v) = &proto.key_id {
            self.visit(&mut d, "key_id", Self::to_value_uint32(*v));
        }
        d
    }
    fn value_agile_symmetric_key_set_key(
        &self,
        proto: &chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKeySet_Key,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_agile_symmetric_key_aes256_gcm_key(
        &self,
        proto: &chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey_Aes256GcmKey,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.key {
            self.visit(&mut d, "key", Self::visit_secret(v.len()));
        }
        d
    }
    fn value_agile_symmetric_key_aes256_gcm_key(
        &self,
        proto: &chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey_Aes256GcmKey,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_agile_symmetric_key_chacha20_poly1305_key(
        &self,
        proto: &chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey_Chacha20Poly1305Key,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.key {
            self.visit(&mut d, "key", Self::visit_secret(v.len()));
        }
        d
    }
    fn value_agile_symmetric_key_chacha20_poly1305_key(
        &self,
        proto: &chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey_Chacha20Poly1305Key,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_ai_thread_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::ai_thread_specifics::AiThreadSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.r#type {
            self.visit(&mut d, "type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.server_id {
            self.visit(&mut d, "server_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.conversation_turn_id {
            self.visit(&mut d, "conversation_turn_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.last_turn_time_unix_epoch_millis {
            self.visit(
                &mut d,
                "last_turn_time_unix_epoch_millis",
                Self::to_value_int64(*v),
            );
        }
        d
    }
    fn value_ai_thread_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::ai_thread_specifics::AiThreadSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_any(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::Any,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.type_url {
            self.visit(&mut d, "type_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.value {
            self.visit(&mut d, "value", Self::visit_bytes(v));
        }
        d
    }
    fn value_any(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::Any,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_app_list_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::app_list_specifics::AppListSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.item_id {
            self.visit(&mut d, "item_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.item_type {
            self.visit(&mut d, "item_type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.item_name {
            self.visit(&mut d, "item_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.parent_id {
            self.visit(&mut d, "parent_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.item_ordinal {
            self.visit(&mut d, "item_ordinal", Self::to_value_string(v));
        }
        if let Some(v) = &proto.item_pin_ordinal {
            self.visit(&mut d, "item_pin_ordinal", Self::to_value_string(v));
        }
        if let Some(v) = &proto.promise_package_id {
            self.visit(&mut d, "promise_package_id", Self::to_value_string(v));
        }
        d
    }
    fn value_app_list_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::app_list_specifics::AppListSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_app_notification_settings(
        &self,
        proto: &chromium_proto::components::sync::protocol::app_specifics::AppNotificationSettings,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.initial_setup_done {
            self.visit(&mut d, "initial_setup_done", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.disabled {
            self.visit(&mut d, "disabled", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.oauth_client_id {
            self.visit(&mut d, "oauth_client_id", Self::to_value_string(v));
        }
        d
    }
    fn value_app_notification_settings(
        &self,
        proto: &chromium_proto::components::sync::protocol::app_specifics::AppNotificationSettings,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_app_setting_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::app_setting_specifics::AppSettingSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.extension_setting {
            self.visit(&mut d, "extension_setting", self.to_value(v));
        }
        d
    }
    fn value_app_setting_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::app_setting_specifics::AppSettingSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_app_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::app_specifics::AppSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.extension {
            self.visit(&mut d, "extension", self.to_value(v));
        }
        if let Some(v) = &proto.notification_settings {
            self.visit(&mut d, "notification_settings", self.to_value(v));
        }
        if let Some(v) = &proto.app_launch_ordinal {
            self.visit(&mut d, "app_launch_ordinal", Self::to_value_string(v));
        }
        if let Some(v) = &proto.page_ordinal {
            self.visit(&mut d, "page_ordinal", Self::to_value_string(v));
        }
        if let Some(v) = &proto.launch_type {
            self.visit(&mut d, "launch_type", Self::visit_enum(v.name()));
        }
        if let Some(list) = Self::visit_repeated(&proto.linked_app_icons, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "linked_app_icons", list);
        }
        if let Some(v) = &proto.bookmark_app_url {
            self.visit(&mut d, "bookmark_app_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.bookmark_app_description {
            self.visit(&mut d, "bookmark_app_description", Self::to_value_string(v));
        }
        if let Some(v) = &proto.bookmark_app_icon_color {
            self.visit(&mut d, "bookmark_app_icon_color", Self::to_value_string(v));
        }
        if let Some(v) = &proto.bookmark_app_scope {
            self.visit(&mut d, "bookmark_app_scope", Self::to_value_string(v));
        }
        if let Some(v) = &proto.bookmark_app_theme_color {
            self.visit(
                &mut d,
                "bookmark_app_theme_color",
                Self::to_value_uint32(*v),
            );
        }
        d
    }
    fn value_app_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::app_specifics::AppSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_arc_package_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::arc_package_specifics::ArcPackageSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.package_name {
            self.visit(&mut d, "package_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.package_version {
            self.visit(&mut d, "package_version", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.last_backup_android_id {
            self.visit(&mut d, "last_backup_android_id", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.last_backup_time {
            self.visit(&mut d, "last_backup_time", Self::to_value_int64(*v));
        }
        d
    }
    fn value_arc_package_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::arc_package_specifics::ArcPackageSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_attachment(
        &self,
        proto: &chromium_proto::components::sync::protocol::attachment::Attachment,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(chromium_proto::components::sync::protocol::attachment::Attachment_BlobRefOneof::TemporaryBlobId(v)) = &proto.blob_ref { self.visit(&mut d, "temporary_blob_id", Self::to_value_string(v)); }
        if let Some(chromium_proto::components::sync::protocol::attachment::Attachment_BlobRefOneof::AttachmentId(v)) = &proto.blob_ref { self.visit(&mut d, "attachment_id", Self::to_value_string(v)); }
        d
    }
    fn value_attachment(
        &self,
        proto: &chromium_proto::components::sync::protocol::attachment::Attachment,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_attribution_metadata(
        &self,
        proto: &chromium_proto::components::sync::protocol::tab_group_attribution_metadata::AttributionMetadata,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.created {
            self.visit(&mut d, "created", self.to_value(v));
        }
        if let Some(v) = &proto.updated {
            self.visit(&mut d, "updated", self.to_value(v));
        }
        d
    }
    fn value_attribution_metadata(
        &self,
        proto: &chromium_proto::components::sync::protocol::tab_group_attribution_metadata::AttributionMetadata,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_attribution_metadata_attribution(
        &self,
        proto: &chromium_proto::components::sync::protocol::tab_group_attribution_metadata::AttributionMetadata_Attribution,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.device_info {
            self.visit(&mut d, "device_info", self.to_value(v));
        }
        d
    }
    fn value_attribution_metadata_attribution(
        &self,
        proto: &chromium_proto::components::sync::protocol::tab_group_attribution_metadata::AttributionMetadata_Attribution,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_attribution_metadata_attribution_attribution_device_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::tab_group_attribution_metadata::AttributionMetadata_Attribution_AttributionDeviceInfo,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.cache_guid {
            self.visit(&mut d, "cache_guid", Self::to_value_string(v));
        }
        d
    }
    fn value_attribution_metadata_attribution_attribution_device_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::tab_group_attribution_metadata::AttributionMetadata_Attribution_AttributionDeviceInfo,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_autofill_entity_suppression_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::AutofillEntitySuppressionSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.guid {
            self.visit(&mut d, "guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.entity_suppression_key {
            self.visit(&mut d, "entity_suppression_key", self.to_value(v));
        }
        if let Some(v) = &proto.creation_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "creation_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.entity_suppression_hash {
            self.visit(&mut d, "entity_suppression_hash", Self::to_value_uint32(*v));
        }
        if let Some(chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::AutofillEntitySuppressionSpecifics_MetadataEntryOneof::Suppression(v)) = &proto.metadata_entry { self.visit(&mut d, "suppression", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::AutofillEntitySuppressionSpecifics_MetadataEntryOneof::Confirmation(v)) = &proto.metadata_entry { self.visit(&mut d, "confirmation", self.to_value(v)); }
        d
    }
    fn value_autofill_entity_suppression_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::AutofillEntitySuppressionSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_autofill_entity_suppression_specifics_confirmation(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::AutofillEntitySuppressionSpecifics_Confirmation,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.hash {
            self.visit(&mut d, "hash", Self::to_value_uint32(*v));
        }
        d
    }
    fn value_autofill_entity_suppression_specifics_confirmation(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::AutofillEntitySuppressionSpecifics_Confirmation,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_autofill_entity_suppression_specifics_suppression(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::AutofillEntitySuppressionSpecifics_Suppression,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.hash {
            self.visit(&mut d, "hash", Self::to_value_uint32(*v));
        }
        d
    }
    fn value_autofill_entity_suppression_specifics_suppression(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::AutofillEntitySuppressionSpecifics_Suppression,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_autofill_profile_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::AutofillProfileSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.guid {
            self.visit(&mut d, "guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.deprecated_origin {
            self.visit(&mut d, "deprecated_origin", Self::to_value_string(v));
        }
        if let Some(v) = &proto.use_count {
            self.visit(&mut d, "use_count", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.use_date {
            self.visit(&mut d, "use_date", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.profile_label {
            self.visit(&mut d, "profile_label", Self::to_value_string(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.name_first, |e| Self::to_value_string(e)) {
            Self::visit_impl(&mut d, "name_first", list);
        }
        if let Some(list) = Self::visit_repeated(&proto.name_middle, |e| Self::to_value_string(e)) {
            Self::visit_impl(&mut d, "name_middle", list);
        }
        if let Some(list) =
            Self::visit_repeated(&proto.name_last_first, |e| Self::to_value_string(e))
        {
            Self::visit_impl(&mut d, "name_last_first", list);
        }
        if let Some(list) =
            Self::visit_repeated(&proto.name_last_conjunction, |e| Self::to_value_string(e))
        {
            Self::visit_impl(&mut d, "name_last_conjunction", list);
        }
        if let Some(list) =
            Self::visit_repeated(&proto.name_last_second, |e| Self::to_value_string(e))
        {
            Self::visit_impl(&mut d, "name_last_second", list);
        }
        if let Some(list) = Self::visit_repeated(&proto.name_last, |e| Self::to_value_string(e)) {
            Self::visit_impl(&mut d, "name_last", list);
        }
        if let Some(list) = Self::visit_repeated(&proto.name_full, |e| Self::to_value_string(e)) {
            Self::visit_impl(&mut d, "name_full", list);
        }
        if let Some(list) =
            Self::visit_repeated(&proto.name_first_status, |e| Self::to_value_int32(e.0))
        {
            Self::visit_impl(&mut d, "name_first_status", list);
        }
        if let Some(list) =
            Self::visit_repeated(&proto.name_middle_status, |e| Self::to_value_int32(e.0))
        {
            Self::visit_impl(&mut d, "name_middle_status", list);
        }
        if let Some(list) =
            Self::visit_repeated(&proto.name_last_first_status, |e| Self::to_value_int32(e.0))
        {
            Self::visit_impl(&mut d, "name_last_first_status", list);
        }
        if let Some(list) = Self::visit_repeated(&proto.name_last_conjunction_status, |e| {
            Self::to_value_int32(e.0)
        }) {
            Self::visit_impl(&mut d, "name_last_conjunction_status", list);
        }
        if let Some(list) = Self::visit_repeated(&proto.name_last_second_status, |e| {
            Self::to_value_int32(e.0)
        }) {
            Self::visit_impl(&mut d, "name_last_second_status", list);
        }
        if let Some(list) =
            Self::visit_repeated(&proto.name_last_status, |e| Self::to_value_int32(e.0))
        {
            Self::visit_impl(&mut d, "name_last_status", list);
        }
        if let Some(list) =
            Self::visit_repeated(&proto.name_full_status, |e| Self::to_value_int32(e.0))
        {
            Self::visit_impl(&mut d, "name_full_status", list);
        }
        if let Some(v) = &proto.alternative_full_name {
            self.visit(&mut d, "alternative_full_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.alternative_given_name {
            self.visit(&mut d, "alternative_given_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.alternative_family_name {
            self.visit(&mut d, "alternative_family_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.alternative_full_name_status {
            self.visit(
                &mut d,
                "alternative_full_name_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.alternative_given_name_status {
            self.visit(
                &mut d,
                "alternative_given_name_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.alternative_family_name_status {
            self.visit(
                &mut d,
                "alternative_family_name_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(list) = Self::visit_repeated(&proto.email_address, |e| Self::to_value_string(e))
        {
            Self::visit_impl(&mut d, "email_address", list);
        }
        if let Some(v) = &proto.company_name {
            self.visit(&mut d, "company_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.address_home_line1 {
            self.visit(&mut d, "address_home_line1", Self::to_value_string(v));
        }
        if let Some(v) = &proto.address_home_line2 {
            self.visit(&mut d, "address_home_line2", Self::to_value_string(v));
        }
        if let Some(v) = &proto.address_home_city {
            self.visit(&mut d, "address_home_city", Self::to_value_string(v));
        }
        if let Some(v) = &proto.address_home_state {
            self.visit(&mut d, "address_home_state", Self::to_value_string(v));
        }
        if let Some(v) = &proto.address_home_zip {
            self.visit(&mut d, "address_home_zip", Self::to_value_string(v));
        }
        if let Some(v) = &proto.address_home_zip_prefix {
            self.visit(&mut d, "address_home_zip_prefix", Self::to_value_string(v));
        }
        if let Some(v) = &proto.address_home_zip_suffix {
            self.visit(&mut d, "address_home_zip_suffix", Self::to_value_string(v));
        }
        if let Some(v) = &proto.address_home_country {
            self.visit(&mut d, "address_home_country", Self::to_value_string(v));
        }
        if let Some(v) = &proto.address_home_landmark {
            self.visit(&mut d, "address_home_landmark", Self::to_value_string(v));
        }
        if let Some(v) = &proto.address_home_overflow {
            self.visit(&mut d, "address_home_overflow", Self::to_value_string(v));
        }
        if let Some(v) = &proto.address_home_between_streets {
            self.visit(
                &mut d,
                "address_home_between_streets",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.address_home_between_streets_1 {
            self.visit(
                &mut d,
                "address_home_between_streets_1",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.address_home_between_streets_2 {
            self.visit(
                &mut d,
                "address_home_between_streets_2",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.address_home_between_streets_or_landmark {
            self.visit(
                &mut d,
                "address_home_between_streets_or_landmark",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.address_home_overflow_and_landmark {
            self.visit(
                &mut d,
                "address_home_overflow_and_landmark",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.address_home_admin_level_2 {
            self.visit(
                &mut d,
                "address_home_admin_level_2",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.address_home_street_address {
            self.visit(
                &mut d,
                "address_home_street_address",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.address_home_sorting_code {
            self.visit(
                &mut d,
                "address_home_sorting_code",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.address_home_dependent_locality {
            self.visit(
                &mut d,
                "address_home_dependent_locality",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.address_home_dependent_sub_locality {
            self.visit(
                &mut d,
                "address_home_dependent_sub_locality",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.address_home_thoroughfare_name {
            self.visit(
                &mut d,
                "address_home_thoroughfare_name",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.address_home_thoroughfare_number {
            self.visit(
                &mut d,
                "address_home_thoroughfare_number",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.address_home_subpremise_name {
            self.visit(
                &mut d,
                "address_home_subpremise_name",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.address_home_apt {
            self.visit(&mut d, "address_home_apt", Self::to_value_string(v));
        }
        if let Some(v) = &proto.address_home_apt_num {
            self.visit(&mut d, "address_home_apt_num", Self::to_value_string(v));
        }
        if let Some(v) = &proto.address_home_apt_type {
            self.visit(&mut d, "address_home_apt_type", Self::to_value_string(v));
        }
        if let Some(v) = &proto.address_home_street_location_and_locality {
            self.visit(
                &mut d,
                "address_home_street_location_and_locality",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.address_home_thoroughfare_number_and_apt {
            self.visit(
                &mut d,
                "address_home_thoroughfare_number_and_apt",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.address_home_city_status {
            self.visit(
                &mut d,
                "address_home_city_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_state_status {
            self.visit(
                &mut d,
                "address_home_state_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_zip_status {
            self.visit(
                &mut d,
                "address_home_zip_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_zip_prefix_status {
            self.visit(
                &mut d,
                "address_home_zip_prefix_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_zip_suffix_status {
            self.visit(
                &mut d,
                "address_home_zip_suffix_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_country_status {
            self.visit(
                &mut d,
                "address_home_country_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_landmark_status {
            self.visit(
                &mut d,
                "address_home_landmark_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_overflow_status {
            self.visit(
                &mut d,
                "address_home_overflow_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_between_streets_status {
            self.visit(
                &mut d,
                "address_home_between_streets_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_between_streets_1_status {
            self.visit(
                &mut d,
                "address_home_between_streets_1_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_between_streets_2_status {
            self.visit(
                &mut d,
                "address_home_between_streets_2_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_between_streets_or_landmark_status {
            self.visit(
                &mut d,
                "address_home_between_streets_or_landmark_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_overflow_and_landmark_status {
            self.visit(
                &mut d,
                "address_home_overflow_and_landmark_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_admin_level_2_status {
            self.visit(
                &mut d,
                "address_home_admin_level_2_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_street_address_status {
            self.visit(
                &mut d,
                "address_home_street_address_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_sorting_code_status {
            self.visit(
                &mut d,
                "address_home_sorting_code_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_dependent_locality_status {
            self.visit(
                &mut d,
                "address_home_dependent_locality_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_dependent_sub_locality_status {
            self.visit(
                &mut d,
                "address_home_dependent_sub_locality_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_thoroughfare_name_status {
            self.visit(
                &mut d,
                "address_home_thoroughfare_name_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_thoroughfare_number_status {
            self.visit(
                &mut d,
                "address_home_thoroughfare_number_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_subpremise_name_status {
            self.visit(
                &mut d,
                "address_home_subpremise_name_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_apt_status {
            self.visit(
                &mut d,
                "address_home_apt_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_apt_num_status {
            self.visit(
                &mut d,
                "address_home_apt_num_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_apt_type_status {
            self.visit(
                &mut d,
                "address_home_apt_type_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_street_location_and_locality_status {
            self.visit(
                &mut d,
                "address_home_street_location_and_locality_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_thoroughfare_number_and_apt_status {
            self.visit(
                &mut d,
                "address_home_thoroughfare_number_and_apt_status",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.address_home_language_code {
            self.visit(
                &mut d,
                "address_home_language_code",
                Self::to_value_string(v),
            );
        }
        if let Some(list) =
            Self::visit_repeated(&proto.phone_home_whole_number, |e| Self::to_value_string(e))
        {
            Self::visit_impl(&mut d, "phone_home_whole_number", list);
        }
        if let Some(v) = &proto.validity_state_bitfield {
            self.visit(&mut d, "validity_state_bitfield", Self::to_value_int64(*v));
        }
        d
    }
    fn value_autofill_profile_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::AutofillProfileSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_autofill_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::AutofillSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.name {
            self.visit(&mut d, "name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.value {
            self.visit(&mut d, "value", Self::to_value_string(v));
        }
        if let Some(list) =
            Self::visit_repeated(&proto.usage_timestamp, |e| Self::to_value_int64(*e))
        {
            Self::visit_impl(&mut d, "usage_timestamp", list);
        }
        if let Some(v) = &proto.profile {
            self.visit(&mut d, "profile", self.to_value(v));
        }
        d
    }
    fn value_autofill_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::AutofillSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_autofill_valuable_metadata_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_metadata_specifics::AutofillValuableMetadataSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.valuable_id {
            self.visit(&mut d, "valuable_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.use_count {
            self.visit(&mut d, "use_count", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.last_used_date_unix_epoch_micros {
            self.visit(
                &mut d,
                "last_used_date_unix_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.last_modified_date_unix_epoch_micros {
            self.visit(
                &mut d,
                "last_modified_date_unix_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.pass_type {
            self.visit(&mut d, "pass_type", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_autofill_valuable_metadata_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_metadata_specifics::AutofillValuableMetadataSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_autofill_valuable_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.id {
            self.visit(&mut d, "id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.is_editable {
            self.visit(&mut d, "is_editable", Self::to_value_bool(*v));
        }
        if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::LoyaltyCard(v)) = &proto.valuable_data { self.visit(&mut d, "loyalty_card", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::VehicleRegistration(v)) = &proto.valuable_data { self.visit(&mut d, "vehicle_registration", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::FlightReservation(v)) = &proto.valuable_data { self.visit(&mut d, "flight_reservation", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::Passport(v)) = &proto.valuable_data { self.visit(&mut d, "passport", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::DriverLicense(v)) = &proto.valuable_data { self.visit(&mut d, "driver_license", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::NationalIdCard(v)) = &proto.valuable_data { self.visit(&mut d, "national_id_card", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::RedressNumber(v)) = &proto.valuable_data { self.visit(&mut d, "redress_number", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::KnownTravelerNumber(v)) = &proto.valuable_data { self.visit(&mut d, "known_traveler_number", self.to_value(v)); }
        if let Some(v) = &proto.serialized_chrome_valuables_metadata {
            self.visit(
                &mut d,
                "serialized_chrome_valuables_metadata",
                self.to_value(v),
            );
        }
        if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::EventTicket(v)) = &proto.valuable_data { self.visit(&mut d, "event_ticket", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::TransitPass(v)) = &proto.valuable_data { self.visit(&mut d, "transit_pass", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::Offer(v)) = &proto.valuable_data { self.visit(&mut d, "offer", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::Order(v)) = &proto.valuable_data { self.visit(&mut d, "order", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::Shipment(v)) = &proto.valuable_data { self.visit(&mut d, "shipment", self.to_value(v)); }
        if let Some(v) = &proto.pass_view_url {
            self.visit(&mut d, "pass_view_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.legal_message_token {
            self.visit(&mut d, "legal_message_token", Self::visit_bytes(v));
        }
        d
    }
    fn value_autofill_valuable_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_autofill_wallet_credential_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_wallet_credential_specifics::AutofillWalletCredentialSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.instrument_id {
            self.visit(&mut d, "instrument_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.cvc {
            self.visit(&mut d, "cvc", Self::visit_secret(v.len()));
        }
        if let Some(v) = &proto.last_updated_time_unix_epoch_millis {
            self.visit(
                &mut d,
                "last_updated_time_unix_epoch_millis",
                Self::to_value_int64(*v),
            );
        }
        d
    }
    fn value_autofill_wallet_credential_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_wallet_credential_specifics::AutofillWalletCredentialSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_autofill_wallet_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::AutofillWalletSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.r#type {
            self.visit(&mut d, "type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.masked_card {
            self.visit(&mut d, "masked_card", self.to_value(v));
        }
        if let Some(v) = &proto.address {
            self.visit(&mut d, "address", self.to_value(v));
        }
        if let Some(v) = &proto.customer_data {
            self.visit(&mut d, "customer_data", self.to_value(v));
        }
        if let Some(v) = &proto.cloud_token_data {
            self.visit(&mut d, "cloud_token_data", self.to_value(v));
        }
        if let Some(v) = &proto.payment_instrument {
            self.visit(&mut d, "payment_instrument", self.to_value(v));
        }
        if let Some(v) = &proto.payment_instrument_creation_option {
            self.visit(
                &mut d,
                "payment_instrument_creation_option",
                self.to_value(v),
            );
        }
        d
    }
    fn value_autofill_wallet_specifics(&self, proto: &AutofillWalletSpecifics) -> Value {
        let mut dict = self.to_value_dict_impl(proto);
        let t = proto.r#type.unwrap_or_default();
        if t != AutofillWalletSpecifics_WalletInfoType::POSTAL_ADDRESS {
            dict.remove("address");
        }
        if t != AutofillWalletSpecifics_WalletInfoType::MASKED_CREDIT_CARD {
            dict.remove("masked_card");
        }
        if t != AutofillWalletSpecifics_WalletInfoType::CUSTOMER_DATA {
            dict.remove("customer_data");
        }
        if t != AutofillWalletSpecifics_WalletInfoType::CREDIT_CARD_CLOUD_TOKEN_DATA {
            dict.remove("cloud_token_data");
        }
        if t != AutofillWalletSpecifics_WalletInfoType::PAYMENT_INSTRUMENT {
            dict.remove("payment_instrument");
        }
        if t != AutofillWalletSpecifics_WalletInfoType::PAYMENT_INSTRUMENT_CREATION_OPTION {
            dict.remove("payment_instrument_creation_option");
        }
        Value::Dict(dict)
    }
    fn dict_autofill_wallet_usage_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_wallet_usage_specifics::AutofillWalletUsageSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.guid {
            self.visit(&mut d, "guid", Self::to_value_string(v));
        }
        if let Some(chromium_proto::components::sync::protocol::autofill_wallet_usage_specifics::AutofillWalletUsageSpecifics_UsageDataTypeOneof::VirtualCardUsageData(v)) = &proto.usage_data_type { self.visit(&mut d, "virtual_card_usage_data", self.to_value(v)); }
        d
    }
    fn value_autofill_wallet_usage_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_wallet_usage_specifics::AutofillWalletUsageSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_autofill_wallet_usage_specifics_virtual_card_usage_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_wallet_usage_specifics::AutofillWalletUsageSpecifics_VirtualCardUsageData,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.instrument_id {
            self.visit(&mut d, "instrument_id", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.virtual_card_last_four {
            self.visit(&mut d, "virtual_card_last_four", Self::to_value_string(v));
        }
        if let Some(v) = &proto.merchant_url {
            self.visit(&mut d, "merchant_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.merchant_app_package {
            self.visit(&mut d, "merchant_app_package", Self::to_value_string(v));
        }
        d
    }
    fn value_autofill_wallet_usage_specifics_virtual_card_usage_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_wallet_usage_specifics::AutofillWalletUsageSpecifics_VirtualCardUsageData,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_bank_account_details(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::BankAccountDetails,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.bank_name {
            self.visit(&mut d, "bank_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.account_number_suffix {
            self.visit(&mut d, "account_number_suffix", Self::to_value_string(v));
        }
        if let Some(v) = &proto.account_type {
            self.visit(&mut d, "account_type", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_bank_account_details(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::BankAccountDetails,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_bnpl_creation_option(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::BnplCreationOption,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.issuer_id {
            self.visit(&mut d, "issuer_id", Self::to_value_string(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.eligible_price_range, |e| self.to_value(e))
        {
            Self::visit_impl(&mut d, "eligible_price_range", list);
        }
        d
    }
    fn value_bnpl_creation_option(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::BnplCreationOption,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_bnpl_issuer_details(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::BnplIssuerDetails,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.issuer_id {
            self.visit(&mut d, "issuer_id", Self::to_value_string(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.eligible_price_range, |e| self.to_value(e))
        {
            Self::visit_impl(&mut d, "eligible_price_range", list);
        }
        d
    }
    fn value_bnpl_issuer_details(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::BnplIssuerDetails,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_bookmark_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::bookmark_specifics::BookmarkSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.favicon {
            self.visit(&mut d, "favicon", Self::visit_bytes(v));
        }
        if let Some(v) = &proto.guid {
            self.visit(&mut d, "guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.legacy_canonicalized_title {
            self.visit(
                &mut d,
                "legacy_canonicalized_title",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.creation_time_us {
            self.visit(&mut d, "creation_time_us", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.icon_url {
            self.visit(&mut d, "icon_url", Self::to_value_string(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.meta_info, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "meta_info", list);
        }
        if let Some(v) = &proto.full_title {
            self.visit(&mut d, "full_title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.parent_guid {
            self.visit(&mut d, "parent_guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.r#type {
            self.visit(&mut d, "type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.unique_position {
            self.visit(&mut d, "unique_position", self.to_value(v));
        }
        if let Some(v) = &proto.last_used_time_us {
            self.visit(&mut d, "last_used_time_us", Self::to_value_int64(*v));
        }
        d
    }
    fn value_bookmark_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::bookmark_specifics::BookmarkSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_browser_actuator_specific_fields(
        &self,
        proto: &chromium_proto::components::sync::protocol::device_info_specifics::BrowserActuatorSpecificFields,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.colocation_serialized_tink_keyset {
            self.visit(
                &mut d,
                "colocation_serialized_tink_keyset",
                Self::visit_bytes(v),
            );
        }
        d
    }
    fn value_browser_actuator_specific_fields(
        &self,
        proto: &chromium_proto::components::sync::protocol::device_info_specifics::BrowserActuatorSpecificFields,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_card_benefit(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.benefit_id {
            self.visit(&mut d, "benefit_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.benefit_description {
            self.visit(&mut d, "benefit_description", Self::to_value_string(v));
        }
        if let Some(v) = &proto.start_time_unix_epoch_milliseconds {
            self.visit(
                &mut d,
                "start_time_unix_epoch_milliseconds",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.end_time_unix_epoch_milliseconds {
            self.visit(
                &mut d,
                "end_time_unix_epoch_milliseconds",
                Self::to_value_int64(*v),
            );
        }
        if let Some(chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_DomainSpecificBenefitOneof::FlatRateBenefit(v)) = &proto.DomainSpecificBenefit { self.visit(&mut d, "flat_rate_benefit", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_DomainSpecificBenefitOneof::CategoryBenefit(v)) = &proto.DomainSpecificBenefit { self.visit(&mut d, "category_benefit", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_DomainSpecificBenefitOneof::MerchantBenefit(v)) = &proto.DomainSpecificBenefit { self.visit(&mut d, "merchant_benefit", self.to_value(v)); }
        d
    }
    fn value_card_benefit(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_card_benefit_category_benefit(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_CategoryBenefit,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.category_benefit_type {
            self.visit(&mut d, "category_benefit_type", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_card_benefit_category_benefit(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_CategoryBenefit,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_card_benefit_flat_rate_benefit(
        &self,
        _proto: &chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_FlatRateBenefit,
    ) -> Dict {
        Dict::new()
    }
    fn value_card_benefit_flat_rate_benefit(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_FlatRateBenefit,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_card_benefit_merchant_benefit(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_MerchantBenefit,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) =
            Self::visit_repeated(&proto.merchant_domain, |e| Self::to_value_string(e))
        {
            Self::visit_impl(&mut d, "merchant_domain", list);
        }
        d
    }
    fn value_card_benefit_merchant_benefit(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_MerchantBenefit,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_card_issuer(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::CardIssuer,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.issuer {
            self.visit(&mut d, "issuer", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.issuer_id {
            self.visit(&mut d, "issuer_id", Self::to_value_string(v));
        }
        d
    }
    fn value_card_issuer(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::CardIssuer,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_chrome_color_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::theme_android_specifics::ChromeColorInfo,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.theme_color_id {
            self.visit(&mut d, "theme_color_id", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.last_daily_update_timestamp_unix_epoch_millis {
            self.visit(
                &mut d,
                "last_daily_update_timestamp_unix_epoch_millis",
                Self::to_value_int64(*v),
            );
        }
        d
    }
    fn value_chrome_color_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::theme_android_specifics::ChromeColorInfo,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_chrome_version_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::device_info_specifics::ChromeVersionInfo,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.version_number {
            self.visit(&mut d, "version_number", Self::to_value_string(v));
        }
        d
    }
    fn value_chrome_version_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::device_info_specifics::ChromeVersionInfo,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_chromium_extensions_activity(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::ChromiumExtensionsActivity,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.extension_id {
            self.visit(&mut d, "extension_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.bookmark_writes_since_last_commit {
            self.visit(
                &mut d,
                "bookmark_writes_since_last_commit",
                Self::to_value_uint32(*v),
            );
        }
        d
    }
    fn value_chromium_extensions_activity(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::ChromiumExtensionsActivity,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_client_command(
        &self,
        proto: &chromium_proto::components::sync::protocol::client_commands::ClientCommand,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.set_sync_poll_interval {
            self.visit(&mut d, "set_sync_poll_interval", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.max_commit_batch_size {
            self.visit(&mut d, "max_commit_batch_size", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.max_target_commit_batch_specifics_bytes {
            self.visit(
                &mut d,
                "max_target_commit_batch_specifics_bytes",
                Self::to_value_int32(*v),
            );
        }
        if let Some(v) = &proto.throttle_delay_seconds {
            self.visit(&mut d, "throttle_delay_seconds", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.client_invalidation_hint_buffer_size {
            self.visit(
                &mut d,
                "client_invalidation_hint_buffer_size",
                Self::to_value_int32(*v),
            );
        }
        if let Some(list) = Self::visit_repeated(&proto.custom_nudge_delays, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "custom_nudge_delays", list);
        }
        if let Some(v) = &proto.extension_types_max_tokens {
            self.visit(
                &mut d,
                "extension_types_max_tokens",
                Self::to_value_int32(*v),
            );
        }
        if let Some(v) = &proto.extension_types_refill_interval_seconds {
            self.visit(
                &mut d,
                "extension_types_refill_interval_seconds",
                Self::to_value_int32(*v),
            );
        }
        if let Some(v) = &proto.extension_types_depleted_quota_nudge_delay_seconds {
            self.visit(
                &mut d,
                "extension_types_depleted_quota_nudge_delay_seconds",
                Self::to_value_int32(*v),
            );
        }
        d
    }
    fn value_client_command(
        &self,
        proto: &chromium_proto::components::sync::protocol::client_commands::ClientCommand,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_client_config_params(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::ClientConfigParams,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) =
            Self::visit_repeated(&proto.enabled_type_ids, |e| Self::to_value_int32(*e))
        {
            Self::visit_impl(&mut d, "enabled_type_ids", list);
        }
        if let Some(v) = &proto.tabs_datatype_enabled {
            self.visit(&mut d, "tabs_datatype_enabled", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.cookie_jar_mismatch {
            self.visit(&mut d, "cookie_jar_mismatch", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.single_client {
            self.visit(&mut d, "single_client", Self::to_value_bool(*v));
        }
        if let Some(list) = Self::visit_repeated(&proto.devices_fcm_registration_tokens, |e| {
            Self::to_value_string(e)
        }) {
            Self::visit_impl(&mut d, "devices_fcm_registration_tokens", list);
        }
        if let Some(v) = &proto.single_client_with_standalone_invalidations {
            self.visit(
                &mut d,
                "single_client_with_standalone_invalidations",
                Self::to_value_bool(*v),
            );
        }
        if let Some(list) =
            Self::visit_repeated(&proto.fcm_registration_tokens_for_interested_clients, |e| {
                Self::to_value_string(e)
            })
        {
            Self::visit_impl(
                &mut d,
                "fcm_registration_tokens_for_interested_clients",
                list,
            );
        }
        if let Some(v) = &proto.single_client_with_old_invalidations {
            self.visit(
                &mut d,
                "single_client_with_old_invalidations",
                Self::to_value_bool(*v),
            );
        }
        d
    }
    fn value_client_config_params(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::ClientConfigParams,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_client_status(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::ClientStatus,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.is_sync_feature_enabled {
            self.visit(&mut d, "is_sync_feature_enabled", Self::to_value_bool(*v));
        }
        d
    }
    fn value_client_status(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::ClientStatus,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_client_to_server_message(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::ClientToServerMessage,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.share {
            self.visit(&mut d, "share", Self::to_value_string(v));
        }
        if let Some(v) = &proto.protocol_version {
            self.visit(&mut d, "protocol_version", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.commit {
            self.visit(&mut d, "commit", self.to_value(v));
        }
        if let Some(v) = &proto.get_updates {
            self.visit(&mut d, "get_updates", self.to_value(v));
        }
        if let Some(v) = &proto.store_birthday {
            self.visit(&mut d, "store_birthday", Self::to_value_string(v));
        }
        if let Some(v) = &proto.debug_info {
            self.visit(&mut d, "debug_info", self.to_value(v));
        }
        if let Some(v) = &proto.client_status {
            self.visit(&mut d, "client_status", self.to_value(v));
        }
        if let Some(v) = &proto.invalidator_client_id {
            self.visit(&mut d, "invalidator_client_id", Self::to_value_string(v));
        }
        d
    }
    fn value_client_to_server_message(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::ClientToServerMessage,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_client_to_server_response(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::ClientToServerResponse,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.commit {
            self.visit(&mut d, "commit", self.to_value(v));
        }
        if let Some(v) = &proto.get_updates {
            self.visit(&mut d, "get_updates", self.to_value(v));
        }
        if let Some(v) = &proto.error {
            self.visit(&mut d, "error", self.to_value(v));
        }
        if let Some(v) = &proto.error_code {
            self.visit(&mut d, "error_code", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.error_message {
            self.visit(&mut d, "error_message", Self::to_value_string(v));
        }
        if let Some(v) = &proto.store_birthday {
            self.visit(&mut d, "store_birthday", Self::to_value_string(v));
        }
        if let Some(v) = &proto.client_command {
            self.visit(&mut d, "client_command", self.to_value(v));
        }
        if let Some(list) =
            Self::visit_repeated(&proto.migrated_data_type_id, |e| Self::to_value_int32(*e))
        {
            Self::visit_impl(&mut d, "migrated_data_type_id", list);
        }
        d
    }
    fn value_client_to_server_response(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::ClientToServerResponse,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_client_to_server_response_error(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::ClientToServerResponse_Error,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.error_type {
            self.visit(&mut d, "error_type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.error_description {
            self.visit(&mut d, "error_description", Self::to_value_string(v));
        }
        if let Some(v) = &proto.action {
            self.visit(&mut d, "action", Self::visit_enum(v.name()));
        }
        if let Some(list) =
            Self::visit_repeated(&proto.error_data_type_ids, |e| Self::to_value_int32(*e))
        {
            Self::visit_impl(&mut d, "error_data_type_ids", list);
        }
        d
    }
    fn value_client_to_server_response_error(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::ClientToServerResponse_Error,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_collaboration_group_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::collaboration_group_specifics::CollaborationGroupSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.collaboration_id {
            self.visit(&mut d, "collaboration_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.changed_at_timestamp_millis_since_unix_epoch {
            self.visit(
                &mut d,
                "changed_at_timestamp_millis_since_unix_epoch",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.consistency_token {
            self.visit(&mut d, "consistency_token", Self::to_value_string(v));
        }
        d
    }
    fn value_collaboration_group_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::collaboration_group_specifics::CollaborationGroupSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_comment_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.text {
            self.visit(&mut d, "text", Self::to_value_string(v));
        }
        if let Some(v) = &proto.attribution {
            self.visit(&mut d, "attribution", self.to_value(v));
        }
        if let Some(v) = &proto.order_key {
            self.visit(&mut d, "order_key", self.to_value(v));
        }
        d
    }
    fn value_comment_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_comment_data_attribution(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution_KindOneof::TopLevel(v)) = &proto.kind { self.visit(&mut d, "top_level", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution_KindOneof::Parent(v)) = &proto.kind { self.visit(&mut d, "parent", self.to_value(v)); }
        d
    }
    fn value_comment_data_attribution(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_comment_data_attribution_comment_target(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution_CommentTarget,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.shared_url_context_uuid {
            self.visit(&mut d, "shared_url_context_uuid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.link_fragment {
            self.visit(&mut d, "link_fragment", self.to_value(v));
        }
        d
    }
    fn value_comment_data_attribution_comment_target(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution_CommentTarget,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_comment_data_attribution_comment_target_fragment_link(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution_CommentTarget_FragmentLink,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.fragment {
            self.visit(&mut d, "fragment", Self::to_value_string(v));
        }
        if let Some(v) = &proto.text_preview {
            self.visit(&mut d, "text_preview", Self::to_value_string(v));
        }
        d
    }
    fn value_comment_data_attribution_comment_target_fragment_link(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution_CommentTarget_FragmentLink,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_comment_data_attribution_in_reply_to(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution_InReplyTo,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.parent_id {
            self.visit(&mut d, "parent_id", Self::to_value_string(v));
        }
        d
    }
    fn value_comment_data_attribution_in_reply_to(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution_InReplyTo,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_comment_data_order_key(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_OrderKey,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.device_guid {
            self.visit(&mut d, "device_guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.local_sequence {
            self.visit(&mut d, "local_sequence", Self::to_value_int64(*v));
        }
        d
    }
    fn value_comment_data_order_key(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_OrderKey,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_commit_message(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::CommitMessage,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) = Self::visit_repeated(&proto.entries, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "entries", list);
        }
        if let Some(v) = &proto.cache_guid {
            self.visit(&mut d, "cache_guid", Self::to_value_string(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.extensions_activity, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "extensions_activity", list);
        }
        if let Some(v) = &proto.config_params {
            self.visit(&mut d, "config_params", self.to_value(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.client_contexts, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "client_contexts", list);
        }
        d
    }
    fn value_commit_message(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::CommitMessage,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_commit_response(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::CommitResponse,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) = Self::visit_repeated(&proto.entryresponse, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "entryresponse", list);
        }
        d
    }
    fn value_commit_response(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::CommitResponse,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_commit_response_entry_response(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::CommitResponse_EntryResponse,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.response_type {
            self.visit(&mut d, "response_type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.id_string {
            self.visit(&mut d, "id_string", Self::to_value_string(v));
        }
        if let Some(v) = &proto.version {
            self.visit(&mut d, "version", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.error_message {
            self.visit(&mut d, "error_message", Self::to_value_string(v));
        }
        if let Some(v) = &proto.attachment_id {
            self.visit(&mut d, "attachment_id", Self::to_value_string(v));
        }
        d
    }
    fn value_commit_response_entry_response(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::CommitResponse_EntryResponse,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_comparison_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::product_comparison_specifics::ComparisonData,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        d
    }
    fn value_comparison_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::product_comparison_specifics::ComparisonData,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_contact_info_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.guid {
            self.visit(&mut d, "guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.address_type {
            self.visit(&mut d, "address_type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.use_count {
            self.visit(&mut d, "use_count", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.use_date_unix_epoch_seconds {
            self.visit(
                &mut d,
                "use_date_unix_epoch_seconds",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.date_modified_unix_epoch_seconds {
            self.visit(
                &mut d,
                "date_modified_unix_epoch_seconds",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.language_code {
            self.visit(&mut d, "language_code", Self::to_value_string(v));
        }
        if let Some(v) = &proto.profile_label {
            self.visit(&mut d, "profile_label", Self::to_value_string(v));
        }
        if let Some(v) = &proto.initial_creator_id {
            self.visit(&mut d, "initial_creator_id", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.last_modifier_id {
            self.visit(&mut d, "last_modifier_id", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.name_first {
            self.visit(&mut d, "name_first", self.to_value(v));
        }
        if let Some(v) = &proto.name_middle {
            self.visit(&mut d, "name_middle", self.to_value(v));
        }
        if let Some(v) = &proto.name_last {
            self.visit(&mut d, "name_last", self.to_value(v));
        }
        if let Some(v) = &proto.name_last_first {
            self.visit(&mut d, "name_last_first", self.to_value(v));
        }
        if let Some(v) = &proto.name_last_conjunction {
            self.visit(&mut d, "name_last_conjunction", self.to_value(v));
        }
        if let Some(v) = &proto.name_last_second {
            self.visit(&mut d, "name_last_second", self.to_value(v));
        }
        if let Some(v) = &proto.name_full {
            self.visit(&mut d, "name_full", self.to_value(v));
        }
        if let Some(v) = &proto.alternative_full_name {
            self.visit(&mut d, "alternative_full_name", self.to_value(v));
        }
        if let Some(v) = &proto.alternative_given_name {
            self.visit(&mut d, "alternative_given_name", self.to_value(v));
        }
        if let Some(v) = &proto.alternative_family_name {
            self.visit(&mut d, "alternative_family_name", self.to_value(v));
        }
        if let Some(v) = &proto.email_address {
            self.visit(&mut d, "email_address", self.to_value(v));
        }
        if let Some(v) = &proto.company_name {
            self.visit(&mut d, "company_name", self.to_value(v));
        }
        if let Some(v) = &proto.address_city {
            self.visit(&mut d, "address_city", self.to_value(v));
        }
        if let Some(v) = &proto.address_state {
            self.visit(&mut d, "address_state", self.to_value(v));
        }
        if let Some(v) = &proto.address_zip {
            self.visit(&mut d, "address_zip", self.to_value(v));
        }
        if let Some(v) = &proto.address_zip_prefix {
            self.visit(&mut d, "address_zip_prefix", self.to_value(v));
        }
        if let Some(v) = &proto.address_zip_suffix {
            self.visit(&mut d, "address_zip_suffix", self.to_value(v));
        }
        if let Some(v) = &proto.address_country {
            self.visit(&mut d, "address_country", self.to_value(v));
        }
        if let Some(v) = &proto.address_street_address {
            self.visit(&mut d, "address_street_address", self.to_value(v));
        }
        if let Some(v) = &proto.address_sorting_code {
            self.visit(&mut d, "address_sorting_code", self.to_value(v));
        }
        if let Some(v) = &proto.address_dependent_locality {
            self.visit(&mut d, "address_dependent_locality", self.to_value(v));
        }
        if let Some(v) = &proto.address_dependent_sub_locality {
            self.visit(&mut d, "address_dependent_sub_locality", self.to_value(v));
        }
        if let Some(v) = &proto.address_thoroughfare_name {
            self.visit(&mut d, "address_thoroughfare_name", self.to_value(v));
        }
        if let Some(v) = &proto.address_thoroughfare_number {
            self.visit(&mut d, "address_thoroughfare_number", self.to_value(v));
        }
        if let Some(v) = &proto.address_subpremise_name {
            self.visit(&mut d, "address_subpremise_name", self.to_value(v));
        }
        if let Some(v) = &proto.address_apt {
            self.visit(&mut d, "address_apt", self.to_value(v));
        }
        if let Some(v) = &proto.address_apt_num {
            self.visit(&mut d, "address_apt_num", self.to_value(v));
        }
        if let Some(v) = &proto.address_apt_type {
            self.visit(&mut d, "address_apt_type", self.to_value(v));
        }
        if let Some(v) = &proto.address_floor {
            self.visit(&mut d, "address_floor", self.to_value(v));
        }
        if let Some(v) = &proto.address_landmark {
            self.visit(&mut d, "address_landmark", self.to_value(v));
        }
        if let Some(v) = &proto.address_between_streets {
            self.visit(&mut d, "address_between_streets", self.to_value(v));
        }
        if let Some(v) = &proto.address_admin_level_2 {
            self.visit(&mut d, "address_admin_level_2", self.to_value(v));
        }
        if let Some(v) = &proto.phone_home_whole_number {
            self.visit(&mut d, "phone_home_whole_number", self.to_value(v));
        }
        if let Some(v) = &proto.address_street_location {
            self.visit(&mut d, "address_street_location", self.to_value(v));
        }
        if let Some(v) = &proto.address_overflow {
            self.visit(&mut d, "address_overflow", self.to_value(v));
        }
        if let Some(v) = &proto.address_between_streets_1 {
            self.visit(&mut d, "address_between_streets_1", self.to_value(v));
        }
        if let Some(v) = &proto.address_between_streets_2 {
            self.visit(&mut d, "address_between_streets_2", self.to_value(v));
        }
        if let Some(v) = &proto.address_between_streets_or_landmark {
            self.visit(
                &mut d,
                "address_between_streets_or_landmark",
                self.to_value(v),
            );
        }
        if let Some(v) = &proto.address_overflow_and_landmark {
            self.visit(&mut d, "address_overflow_and_landmark", self.to_value(v));
        }
        if let Some(v) = &proto.address_street_location_and_locality {
            self.visit(
                &mut d,
                "address_street_location_and_locality",
                self.to_value(v),
            );
        }
        if let Some(v) = &proto.address_thoroughfare_number_and_apt {
            self.visit(
                &mut d,
                "address_thoroughfare_number_and_apt",
                self.to_value(v),
            );
        }
        if let Some(v) = &proto.invisible_in_autofill {
            self.visit(&mut d, "invisible_in_autofill", Self::to_value_bool(*v));
        }
        d
    }
    fn value_contact_info_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_contact_info_specifics_observation(
        &self,
        proto: &chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_Observation,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.r#type {
            self.visit(&mut d, "type", Self::to_value_uint32(*v));
        }
        if let Some(v) = &proto.form_hash {
            self.visit(&mut d, "form_hash", Self::to_value_uint32(*v));
        }
        d
    }
    fn value_contact_info_specifics_observation(
        &self,
        proto: &chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_Observation,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_contact_info_specifics_string_token(
        &self,
        proto: &chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.value {
            self.visit(&mut d, "value", Self::to_value_string(v));
        }
        if let Some(v) = &proto.metadata {
            self.visit(&mut d, "metadata", self.to_value(v));
        }
        d
    }
    fn value_contact_info_specifics_string_token(
        &self,
        proto: &chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_contact_info_specifics_token_metadata(
        &self,
        proto: &chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_TokenMetadata,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.status {
            self.visit(&mut d, "status", Self::visit_enum(v.name()));
        }
        if let Some(list) = Self::visit_repeated(&proto.observations, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "observations", list);
        }
        if let Some(v) = &proto.value_hash {
            self.visit(&mut d, "value_hash", Self::to_value_uint32(*v));
        }
        d
    }
    fn value_contact_info_specifics_token_metadata(
        &self,
        proto: &chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_TokenMetadata,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_contextual_task(
        &self,
        proto: &chromium_proto::components::sync::protocol::contextual_task_specifics::ContextualTask,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.thread_id {
            self.visit(&mut d, "thread_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.thread_type {
            self.visit(&mut d, "thread_type", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_contextual_task(
        &self,
        proto: &chromium_proto::components::sync::protocol::contextual_task_specifics::ContextualTask,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_contextual_task_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::contextual_task_specifics::ContextualTaskSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.guid {
            self.visit(&mut d, "guid", Self::to_value_string(v));
        }
        if let Some(chromium_proto::components::sync::protocol::contextual_task_specifics::ContextualTaskSpecifics_EntityOneof::ContextualTask(v)) = &proto.entity { self.visit(&mut d, "contextual_task", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::contextual_task_specifics::ContextualTaskSpecifics_EntityOneof::UrlResource(v)) = &proto.entity { self.visit(&mut d, "url_resource", self.to_value(v)); }
        if let Some(v) = &proto.version {
            self.visit(&mut d, "version", Self::to_value_int32(*v));
        }
        d
    }
    fn value_contextual_task_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::contextual_task_specifics::ContextualTaskSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_cookie_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::cookie_specifics::CookieSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.unique_key {
            self.visit(&mut d, "unique_key", Self::to_value_string(v));
        }
        if let Some(v) = &proto.name {
            self.visit(&mut d, "name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.value {
            self.visit(&mut d, "value", Self::visit_secret(v.len()));
        }
        if let Some(v) = &proto.domain {
            self.visit(&mut d, "domain", Self::to_value_string(v));
        }
        if let Some(v) = &proto.path {
            self.visit(&mut d, "path", Self::to_value_string(v));
        }
        if let Some(v) = &proto.creation_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "creation_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.expiry_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "expiry_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.last_access_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "last_access_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.last_update_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "last_update_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.secure {
            self.visit(&mut d, "secure", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.httponly {
            self.visit(&mut d, "httponly", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.site_restrictions {
            self.visit(&mut d, "site_restrictions", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.priority {
            self.visit(&mut d, "priority", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.source_scheme {
            self.visit(&mut d, "source_scheme", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.partition_key {
            self.visit(&mut d, "partition_key", self.to_value(v));
        }
        if let Some(v) = &proto.source_port {
            self.visit(&mut d, "source_port", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.source_type {
            self.visit(&mut d, "source_type", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_cookie_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::cookie_specifics::CookieSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_cookie_specifics_serialized_cookie_partition_key(
        &self,
        proto: &chromium_proto::components::sync::protocol::cookie_specifics::CookieSpecifics_SerializedCookiePartitionKey,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.top_level_site {
            self.visit(&mut d, "top_level_site", Self::to_value_string(v));
        }
        if let Some(v) = &proto.has_cross_site_ancestor {
            self.visit(&mut d, "has_cross_site_ancestor", Self::to_value_bool(*v));
        }
        d
    }
    fn value_cookie_specifics_serialized_cookie_partition_key(
        &self,
        proto: &chromium_proto::components::sync::protocol::cookie_specifics::CookieSpecifics_SerializedCookiePartitionKey,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_cross_user_sharing_public_key(
        &self,
        proto: &chromium_proto::components::sync::protocol::nigori_specifics::CrossUserSharingPublicKey,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.version {
            self.visit(&mut d, "version", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.x25519_public_key {
            self.visit(&mut d, "x25519_public_key", Self::visit_bytes(v));
        }
        d
    }
    fn value_cross_user_sharing_public_key(
        &self,
        proto: &chromium_proto::components::sync::protocol::nigori_specifics::CrossUserSharingPublicKey,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_custom_nudge_delay(
        &self,
        proto: &chromium_proto::components::sync::protocol::client_commands::CustomNudgeDelay,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.datatype_id {
            self.visit(&mut d, "datatype_id", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.delay_ms {
            self.visit(&mut d, "delay_ms", Self::to_value_int32(*v));
        }
        d
    }
    fn value_custom_nudge_delay(
        &self,
        proto: &chromium_proto::components::sync::protocol::client_commands::CustomNudgeDelay,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_data_type_context(
        &self,
        proto: &chromium_proto::components::sync::protocol::data_type_progress_marker::DataTypeContext,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.data_type_id {
            self.visit(&mut d, "data_type_id", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.context {
            self.visit(
                &mut d,
                "context",
                Self::to_value_string(&String::from_utf8_lossy(v)),
            );
        }
        if let Some(v) = &proto.version {
            self.visit(&mut d, "version", Self::to_value_int64(*v));
        }
        d
    }
    fn value_data_type_context(
        &self,
        proto: &chromium_proto::components::sync::protocol::data_type_progress_marker::DataTypeContext,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_data_type_progress_marker(
        &self,
        proto: &chromium_proto::components::sync::protocol::data_type_progress_marker::DataTypeProgressMarker,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.data_type_id {
            self.visit(&mut d, "data_type_id", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.token {
            self.visit(&mut d, "token", Self::visit_bytes(v));
        }
        if let Some(v) = &proto.get_update_triggers {
            self.visit(&mut d, "get_update_triggers", self.to_value(v));
        }
        if let Some(v) = &proto.gc_directive {
            self.visit(&mut d, "gc_directive", self.to_value(v));
        }
        d
    }
    fn value_data_type_progress_marker(
        &self,
        proto: &chromium_proto::components::sync::protocol::data_type_progress_marker::DataTypeProgressMarker,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_debug_event_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::client_debug_info::DebugEventInfo,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.singleton_event {
            self.visit(&mut d, "singleton_event", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.sync_cycle_completed_event_info {
            self.visit(&mut d, "sync_cycle_completed_event_info", self.to_value(v));
        }
        if let Some(v) = &proto.nudging_datatype {
            self.visit(&mut d, "nudging_datatype", Self::to_value_int32(*v));
        }
        if let Some(list) = Self::visit_repeated(&proto.datatypes_notified_from_server, |e| {
            Self::to_value_int32(*e)
        }) {
            Self::visit_impl(&mut d, "datatypes_notified_from_server", list);
        }
        d
    }
    fn value_debug_event_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::client_debug_info::DebugEventInfo,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_debug_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::client_debug_info::DebugInfo,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) = Self::visit_repeated(&proto.events, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "events", list);
        }
        if let Some(v) = &proto.cryptographer_ready {
            self.visit(&mut d, "cryptographer_ready", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.cryptographer_has_pending_keys {
            self.visit(
                &mut d,
                "cryptographer_has_pending_keys",
                Self::to_value_bool(*v),
            );
        }
        if let Some(v) = &proto.events_dropped {
            self.visit(&mut d, "events_dropped", Self::to_value_bool(*v));
        }
        d
    }
    fn value_debug_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::client_debug_info::DebugInfo,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_deletion_origin(
        &self,
        proto: &chromium_proto::components::sync::protocol::deletion_origin::DeletionOrigin,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.chromium_version {
            self.visit(&mut d, "chromium_version", Self::to_value_string(v));
        }
        if let Some(v) = &proto.google_play_services_apk_version_name {
            self.visit(
                &mut d,
                "google_play_services_apk_version_name",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.file_name_hash {
            self.visit(&mut d, "file_name_hash", Self::to_value_uint32(*v));
        }
        if let Some(v) = &proto.file_line_number {
            self.visit(&mut d, "file_line_number", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.file_name_possibly_truncated {
            self.visit(
                &mut d,
                "file_name_possibly_truncated",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.unique_source_tag_no_pii_possibly_truncated {
            self.visit(
                &mut d,
                "unique_source_tag_no_pii_possibly_truncated",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.google_play_services_deletion_origin_type {
            self.visit(
                &mut d,
                "google_play_services_deletion_origin_type",
                Self::to_value_int32(*v),
            );
        }
        if let Some(v) = &proto.google_play_services_sdk_version {
            self.visit(
                &mut d,
                "google_play_services_sdk_version",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.google_play_services_device_form_factor {
            self.visit(
                &mut d,
                "google_play_services_device_form_factor",
                Self::visit_enum(v.name()),
            );
        }
        d
    }
    fn value_deletion_origin(
        &self,
        proto: &chromium_proto::components::sync::protocol::deletion_origin::DeletionOrigin,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_desktop_to_mobile_promo_message(
        &self,
        proto: &chromium_proto::components::sync::protocol::unencrypted_sharing_message::DesktopToMobilePromoMessage,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.push_notification {
            self.visit(&mut d, "push_notification", self.to_value(v));
        }
        if let Some(v) = &proto.promo_type {
            self.visit(&mut d, "promo_type", Self::to_value_int32(*v));
        }
        d
    }
    fn value_desktop_to_mobile_promo_message(
        &self,
        proto: &chromium_proto::components::sync::protocol::unencrypted_sharing_message::DesktopToMobilePromoMessage,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_device_details(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::DeviceDetails,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.is_fido_enrolled {
            self.visit(&mut d, "is_fido_enrolled", Self::to_value_bool(*v));
        }
        d
    }
    fn value_device_details(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::DeviceDetails,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_device_info_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::device_info_specifics::DeviceInfoSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.cache_guid {
            self.visit(&mut d, "cache_guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.client_name {
            self.visit(&mut d, "client_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.device_type {
            self.visit(&mut d, "device_type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.sync_user_agent {
            self.visit(&mut d, "sync_user_agent", Self::to_value_string(v));
        }
        if let Some(v) = &proto.chrome_version {
            self.visit(&mut d, "chrome_version", Self::to_value_string(v));
        }
        if let Some(v) = &proto.signin_scoped_device_id {
            self.visit(&mut d, "signin_scoped_device_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.last_updated_timestamp {
            self.visit(&mut d, "last_updated_timestamp", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.feature_fields {
            self.visit(&mut d, "feature_fields", self.to_value(v));
        }
        if let Some(v) = &proto.sharing_fields {
            self.visit(&mut d, "sharing_fields", self.to_value(v));
        }
        if let Some(v) = &proto.model {
            self.visit(&mut d, "model", Self::to_value_string(v));
        }
        if let Some(v) = &proto.manufacturer {
            self.visit(&mut d, "manufacturer", Self::to_value_string(v));
        }
        if let Some(v) = &proto.pulse_interval_in_minutes {
            self.visit(
                &mut d,
                "pulse_interval_in_minutes",
                Self::to_value_int32(*v),
            );
        }
        if let Some(v) = &proto.invalidation_fields {
            self.visit(&mut d, "invalidation_fields", self.to_value(v));
        }
        if let Some(v) = &proto.paask_fields {
            self.visit(&mut d, "paask_fields", self.to_value(v));
        }
        if let Some(v) = &proto.full_hardware_class {
            self.visit(&mut d, "full_hardware_class", Self::to_value_string(v));
        }
        if let Some(chromium_proto::components::sync::protocol::device_info_specifics::DeviceInfoSpecifics_ClientVersionInfoOneof::ChromeVersionInfo(v)) = &proto.client_version_info { self.visit(&mut d, "chrome_version_info", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::device_info_specifics::DeviceInfoSpecifics_ClientVersionInfoOneof::GooglePlayServicesVersionInfo(v)) = &proto.client_version_info { self.visit(&mut d, "google_play_services_version_info", self.to_value(v)); }
        if let Some(v) = &proto.os_type {
            self.visit(&mut d, "os_type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.device_form_factor {
            self.visit(&mut d, "device_form_factor", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.android_os_build_fingerprint_prefix {
            self.visit(
                &mut d,
                "android_os_build_fingerprint_prefix",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.server_determined_model_name {
            self.visit(
                &mut d,
                "server_determined_model_name",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.personal_context_fields {
            self.visit(&mut d, "personal_context_fields", self.to_value(v));
        }
        if let Some(v) = &proto.browser_actuator_fields {
            self.visit(&mut d, "browser_actuator_fields", self.to_value(v));
        }
        d
    }
    fn value_device_info_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::device_info_specifics::DeviceInfoSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_dictionary_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::dictionary_specifics::DictionarySpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.word {
            self.visit(&mut d, "word", Self::to_value_string(v));
        }
        d
    }
    fn value_dictionary_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::dictionary_specifics::DictionarySpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_driver_license(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::DriverLicense,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.masked_number {
            self.visit(&mut d, "masked_number", Self::to_value_string(v));
        }
        if let Some(v) = &proto.owner_name {
            self.visit(&mut d, "owner_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.country_code {
            self.visit(&mut d, "country_code", Self::to_value_string(v));
        }
        if let Some(v) = &proto.region {
            self.visit(&mut d, "region", Self::to_value_string(v));
        }
        if let Some(v) = &proto.issue_date {
            self.visit(&mut d, "issue_date", self.to_value(v));
        }
        if let Some(v) = &proto.expiration_date {
            self.visit(&mut d, "expiration_date", self.to_value(v));
        }
        d
    }
    fn value_driver_license(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::DriverLicense,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_eligible_price_range(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::EligiblePriceRange,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.currency {
            self.visit(&mut d, "currency", Self::to_value_string(v));
        }
        if let Some(v) = &proto.min_price_in_micros {
            self.visit(&mut d, "min_price_in_micros", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.max_price_in_micros {
            self.visit(&mut d, "max_price_in_micros", Self::to_value_int64(*v));
        }
        d
    }
    fn value_eligible_price_range(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::EligiblePriceRange,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_encrypted_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::encryption::EncryptedData,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.key_name {
            self.visit(&mut d, "key_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.blob {
            self.visit(&mut d, "blob", Self::visit_bytes(v.as_bytes()));
        }
        if let Some(v) = &proto.blob_v2 {
            self.visit(&mut d, "blob_v2", Self::visit_bytes(v));
        }
        if let Some(v) = &proto.key_id_v2 {
            self.visit(&mut d, "key_id_v2", Self::to_value_uint32(*v));
        }
        d
    }
    fn value_encrypted_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::encryption::EncryptedData,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_encrypted_tab_context_container_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::encrypted_tab_context_container_specifics::EncryptedTabContextContainerSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.uuid {
            self.visit(&mut d, "uuid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.deprecated_encryption_key {
            self.visit(&mut d, "deprecated_encryption_key", self.to_value(v));
        }
        if let Some(v) = &proto.container_access_token {
            self.visit(&mut d, "container_access_token", Self::visit_bytes(v));
        }
        if let Some(v) = &proto.encryption_key {
            self.visit(&mut d, "encryption_key", Self::visit_secret(v.len()));
        }
        d
    }
    fn value_encrypted_tab_context_container_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::encrypted_tab_context_container_specifics::EncryptedTabContextContainerSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_encrypted_tab_context_item_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::encrypted_tab_context_item_specifics::EncryptedTabContextItemSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.container_id {
            self.visit(&mut d, "container_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.item_id {
            self.visit(&mut d, "item_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.deprecated_encrypted_content {
            self.visit(&mut d, "deprecated_encrypted_content", self.to_value(v));
        }
        if let Some(v) = &proto.encrypted_content {
            self.visit(&mut d, "encrypted_content", Self::visit_bytes(v));
        }
        d
    }
    fn value_encrypted_tab_context_item_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::encrypted_tab_context_item_specifics::EncryptedTabContextItemSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_entity_metadata(
        &self,
        proto: &chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.client_tag_hash {
            self.visit(&mut d, "client_tag_hash", Self::to_value_string(v));
        }
        if let Some(v) = &proto.server_id {
            self.visit(&mut d, "server_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.is_deleted {
            self.visit(&mut d, "is_deleted", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.sequence_number {
            self.visit(&mut d, "sequence_number", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.acked_sequence_number {
            self.visit(&mut d, "acked_sequence_number", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.server_version {
            self.visit(&mut d, "server_version", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.creation_time {
            self.visit(&mut d, "creation_time", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.modification_time {
            self.visit(&mut d, "modification_time", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.specifics_hash {
            self.visit(&mut d, "specifics_hash", Self::to_value_string(v));
        }
        if let Some(v) = &proto.base_specifics_hash {
            self.visit(&mut d, "base_specifics_hash", Self::to_value_string(v));
        }
        if let Some(v) = &proto.possibly_trimmed_base_specifics {
            self.visit_entity_specifics(&mut d, "possibly_trimmed_base_specifics", || {
                self.to_value(v)
            });
        }
        if let Some(v) = &proto.deleted_by_version {
            self.visit(&mut d, "deleted_by_version", Self::to_value_string(v));
        }
        if let Some(v) = &proto.collaboration {
            self.visit(&mut d, "collaboration", self.to_value(v));
        }
        if let Some(v) = &proto.deletion_origin {
            self.visit(&mut d, "deletion_origin", self.to_value(v));
        }
        if let Some(v) = &proto.attachment_metadata {
            self.visit(&mut d, "attachment_metadata", self.to_value(v));
        }
        d
    }
    fn value_entity_metadata(
        &self,
        proto: &chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_entity_metadata_attachment_metadata(
        &self,
        proto: &chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_AttachmentMetadata,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.attachment {
            self.visit(&mut d, "attachment", self.to_value(v));
        }
        if let Some(v) = &proto.pending_upload {
            self.visit(&mut d, "pending_upload", self.to_value(v));
        }
        d
    }
    fn value_entity_metadata_attachment_metadata(
        &self,
        proto: &chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_AttachmentMetadata,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_entity_metadata_attachment_metadata_pending_upload(
        &self,
        proto: &chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_AttachmentMetadata_PendingUpload,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.file_path {
            self.visit(&mut d, "file_path", Self::to_value_string(v));
        }
        if let Some(v) = &proto.upload_url {
            self.visit(&mut d, "upload_url", Self::to_value_string(v));
        }
        d
    }
    fn value_entity_metadata_attachment_metadata_pending_upload(
        &self,
        proto: &chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_AttachmentMetadata_PendingUpload,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_entity_metadata_collaboration_metadata(
        &self,
        proto: &chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_CollaborationMetadata,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.collaboration_id {
            self.visit(&mut d, "collaboration_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.creation_attribution {
            self.visit(&mut d, "creation_attribution", self.to_value(v));
        }
        if let Some(v) = &proto.last_update_attribution {
            self.visit(&mut d, "last_update_attribution", self.to_value(v));
        }
        d
    }
    fn value_entity_metadata_collaboration_metadata(
        &self,
        proto: &chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_CollaborationMetadata,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_entity_metadata_collaboration_metadata_attribution(
        &self,
        proto: &chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_CollaborationMetadata_Attribution,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.obfuscated_gaia_id {
            self.visit(&mut d, "obfuscated_gaia_id", Self::to_value_string(v));
        }
        d
    }
    fn value_entity_metadata_collaboration_metadata_attribution(
        &self,
        proto: &chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_CollaborationMetadata_Attribution,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_entity_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.encrypted {
            self.visit(&mut d, "encrypted", self.to_value(v));
        }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AccountSetting(v)) = &proto.specifics_variant { self.visit(&mut d, "account_setting", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::App(v)) = &proto.specifics_variant { self.visit(&mut d, "app", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AppList(v)) = &proto.specifics_variant { self.visit(&mut d, "app_list", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AppSetting(v)) = &proto.specifics_variant { self.visit(&mut d, "app_setting", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::ArcPackage(v)) = &proto.specifics_variant { self.visit(&mut d, "arc_package", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Autofill(v)) = &proto.specifics_variant { self.visit(&mut d, "autofill", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AutofillEntitySuppression(v)) = &proto.specifics_variant { self.visit(&mut d, "autofill_entity_suppression", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AutofillProfile(v)) = &proto.specifics_variant { self.visit(&mut d, "autofill_profile", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AutofillValuable(v)) = &proto.specifics_variant { self.visit(&mut d, "autofill_valuable", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AutofillValuableMetadata(v)) = &proto.specifics_variant { self.visit(&mut d, "autofill_valuable_metadata", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AutofillWallet(v)) = &proto.specifics_variant { self.visit(&mut d, "autofill_wallet", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AutofillWalletCredential(v)) = &proto.specifics_variant { self.visit(&mut d, "autofill_wallet_credential", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AutofillWalletUsage(v)) = &proto.specifics_variant { self.visit(&mut d, "autofill_wallet_usage", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Bookmark(v)) = &proto.specifics_variant { self.visit(&mut d, "bookmark", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::CollaborationGroup(v)) = &proto.specifics_variant { self.visit(&mut d, "collaboration_group", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::ContactInfo(v)) = &proto.specifics_variant { self.visit(&mut d, "contact_info", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Cookie(v)) = &proto.specifics_variant { self.visit(&mut d, "cookie", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::DeviceInfo(v)) = &proto.specifics_variant { self.visit(&mut d, "device_info", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Dictionary(v)) = &proto.specifics_variant { self.visit(&mut d, "dictionary", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::EncryptedTabContextContainer(v)) = &proto.specifics_variant { self.visit(&mut d, "encrypted_tab_context_container", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::EncryptedTabContextItem(v)) = &proto.specifics_variant { self.visit(&mut d, "encrypted_tab_context_item", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Extension(v)) = &proto.specifics_variant { self.visit(&mut d, "extension", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::ExtensionSetting(v)) = &proto.specifics_variant { self.visit(&mut d, "extension_setting", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::History(v)) = &proto.specifics_variant { self.visit(&mut d, "history", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::HistoryDeleteDirective(v)) = &proto.specifics_variant { self.visit(&mut d, "history_delete_directive", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::IncomingPasswordSharingInvitation(v)) = &proto.specifics_variant { self.visit(&mut d, "incoming_password_sharing_invitation", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::ManagedUserSetting(v)) = &proto.specifics_variant { self.visit(&mut d, "managed_user_setting", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Nigori(v)) = &proto.specifics_variant { self.visit(&mut d, "nigori", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::OsPreference(v)) = &proto.specifics_variant { self.visit(&mut d, "os_preference", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::OsPriorityPreference(v)) = &proto.specifics_variant { self.visit(&mut d, "os_priority_preference", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::OutgoingPasswordSharingInvitation(v)) = &proto.specifics_variant { self.visit(&mut d, "outgoing_password_sharing_invitation", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Password(v)) = &proto.specifics_variant { self.visit(&mut d, "password", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Preference(v)) = &proto.specifics_variant { self.visit(&mut d, "preference", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Printer(v)) = &proto.specifics_variant { self.visit(&mut d, "printer", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::PrintersAuthorizationServer(v)) = &proto.specifics_variant { self.visit(&mut d, "printers_authorization_server", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::PriorityPreference(v)) = &proto.specifics_variant { self.visit(&mut d, "priority_preference", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::ProductComparison(v)) = &proto.specifics_variant { self.visit(&mut d, "product_comparison", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::ReadingList(v)) = &proto.specifics_variant { self.visit(&mut d, "reading_list", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::SavedTabGroup(v)) = &proto.specifics_variant { self.visit(&mut d, "saved_tab_group", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::SearchEngine(v)) = &proto.specifics_variant { self.visit(&mut d, "search_engine", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::SecurityEvent(v)) = &proto.specifics_variant { self.visit(&mut d, "security_event", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::SendTabToSelf(v)) = &proto.specifics_variant { self.visit(&mut d, "send_tab_to_self", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Session(v)) = &proto.specifics_variant { self.visit(&mut d, "session", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::SharedComment(v)) = &proto.specifics_variant { self.visit(&mut d, "shared_comment", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::SharedTabGroupAccountData(v)) = &proto.specifics_variant { self.visit(&mut d, "shared_tab_group_account_data", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::SharedTabGroupData(v)) = &proto.specifics_variant { self.visit(&mut d, "shared_tab_group_data", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::SharingMessage(v)) = &proto.specifics_variant { self.visit(&mut d, "sharing_message", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Theme(v)) = &proto.specifics_variant { self.visit(&mut d, "theme", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::ThemeAndroid(v)) = &proto.specifics_variant { self.visit(&mut d, "theme_android", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::ThemeIos(v)) = &proto.specifics_variant { self.visit(&mut d, "theme_ios", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::TypedUrl(v)) = &proto.specifics_variant { self.visit(&mut d, "typed_url", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::UserConsent(v)) = &proto.specifics_variant { self.visit(&mut d, "user_consent", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::UserEvent(v)) = &proto.specifics_variant { self.visit(&mut d, "user_event", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::WalletMetadata(v)) = &proto.specifics_variant { self.visit(&mut d, "wallet_metadata", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::WebApp(v)) = &proto.specifics_variant { self.visit(&mut d, "web_app", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::WebauthnCredential(v)) = &proto.specifics_variant { self.visit(&mut d, "webauthn_credential", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::WifiConfiguration(v)) = &proto.specifics_variant { self.visit(&mut d, "wifi_configuration", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::WorkspaceDesk(v)) = &proto.specifics_variant { self.visit(&mut d, "workspace_desk", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::WebauthnCredential(v)) = &proto.specifics_variant { self.visit(&mut d, "webauthn_credential", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AiThread(v)) = &proto.specifics_variant { self.visit(&mut d, "ai_thread", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::ContextualTask(v)) = &proto.specifics_variant { self.visit(&mut d, "contextual_task", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Skill(v)) = &proto.specifics_variant { self.visit(&mut d, "skill", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::GeminiThread(v)) = &proto.specifics_variant { self.visit(&mut d, "gemini_thread", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Notebook(v)) = &proto.specifics_variant { self.visit(&mut d, "notebook", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Journey(v)) = &proto.specifics_variant { self.visit(&mut d, "journey", self.to_value(v)); }
        d
    }
    fn value_entity_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_entity_suppression_key(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::EntitySuppressionKey,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.entity_type_name {
            self.visit(&mut d, "entity_type_name", Self::to_value_string(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.attributes, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "attributes", list);
        }
        d
    }
    fn value_entity_suppression_key(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::EntitySuppressionKey,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_entity_suppression_key_attribute(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::EntitySuppressionKey_Attribute,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.name {
            self.visit(&mut d, "name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.value_hash {
            self.visit(&mut d, "value_hash", Self::visit_bytes(v));
        }
        d
    }
    fn value_entity_suppression_key_attribute(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::EntitySuppressionKey_Attribute,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_event_ticket(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::EventTicket,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.ticket_holder_name {
            self.visit(&mut d, "ticket_holder_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.event_name {
            self.visit(&mut d, "event_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.event_venue_name {
            self.visit(&mut d, "event_venue_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.event_venue_address {
            self.visit(&mut d, "event_venue_address", Self::to_value_string(v));
        }
        if let Some(v) = &proto.ticket_number {
            self.visit(&mut d, "ticket_number", Self::to_value_string(v));
        }
        if let Some(v) = &proto.issuer_name {
            self.visit(&mut d, "issuer_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.event_start_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "event_start_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.event_end_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "event_end_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.logo_url {
            self.visit(&mut d, "logo_url", Self::to_value_string(v));
        }
        if let Some(list) =
            Self::visit_repeated(&proto.issuer_domains, |e| Self::to_value_string(e))
        {
            Self::visit_impl(&mut d, "issuer_domains", list);
        }
        d
    }
    fn value_event_ticket(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::EventTicket,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_ewallet_creation_option(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::EwalletCreationOption,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.issuer_id {
            self.visit(&mut d, "issuer_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.issuer_display_name {
            self.visit(&mut d, "issuer_display_name", Self::to_value_string(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.supported_payment_link_uris, |e| {
            Self::to_value_string(e)
        }) {
            Self::visit_impl(&mut d, "supported_payment_link_uris", list);
        }
        d
    }
    fn value_ewallet_creation_option(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::EwalletCreationOption,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_ewallet_details(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::EwalletDetails,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.ewallet_name {
            self.visit(&mut d, "ewallet_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.account_display_name {
            self.visit(&mut d, "account_display_name", Self::to_value_string(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.supported_payment_link_uris, |e| {
            Self::to_value_string(e)
        }) {
            Self::visit_impl(&mut d, "supported_payment_link_uris", list);
        }
        d
    }
    fn value_ewallet_details(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::EwalletDetails,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_extension_setting_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::extension_setting_specifics::ExtensionSettingSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.extension_id {
            self.visit(&mut d, "extension_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.key {
            self.visit(&mut d, "key", Self::to_value_string(v));
        }
        if let Some(v) = &proto.value {
            self.visit(&mut d, "value", Self::to_value_string(v));
        }
        d
    }
    fn value_extension_setting_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::extension_setting_specifics::ExtensionSettingSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_extension_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::extension_specifics::ExtensionSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.id {
            self.visit(&mut d, "id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.version {
            self.visit(&mut d, "version", Self::to_value_string(v));
        }
        if let Some(v) = &proto.update_url {
            self.visit(&mut d, "update_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.enabled {
            self.visit(&mut d, "enabled", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.incognito_enabled {
            self.visit(&mut d, "incognito_enabled", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.remote_install {
            self.visit(&mut d, "remote_install", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.all_urls_enabled {
            self.visit(&mut d, "all_urls_enabled", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.disable_reasons {
            self.visit(&mut d, "disable_reasons", Self::to_value_int32(*v));
        }
        if let Some(list) =
            Self::visit_repeated(&proto.disable_reasons_list, |e| Self::to_value_int32(*e))
        {
            Self::visit_impl(&mut d, "disable_reasons_list", list);
        }
        if let Some(v) = &proto.withhold_permissions {
            self.visit(&mut d, "withhold_permissions", Self::to_value_bool(*v));
        }
        d
    }
    fn value_extension_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::extension_specifics::ExtensionSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_feature_specific_fields(
        &self,
        proto: &chromium_proto::components::sync::protocol::device_info_specifics::FeatureSpecificFields,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.send_tab_to_self_receiving_enabled {
            self.visit(
                &mut d,
                "send_tab_to_self_receiving_enabled",
                Self::to_value_bool(*v),
            );
        }
        if let Some(v) = &proto.send_tab_to_self_receiving_type {
            self.visit(
                &mut d,
                "send_tab_to_self_receiving_type",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.auto_sign_out_last_signin_timestamp_windows_epoch_micros {
            self.visit(
                &mut d,
                "auto_sign_out_last_signin_timestamp_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.desktop_to_ios_promo_receiving_enabled {
            self.visit(
                &mut d,
                "desktop_to_ios_promo_receiving_enabled",
                Self::to_value_bool(*v),
            );
        }
        if let Some(list) = Self::visit_repeated(&proto.desktop_to_ios_promo_receiving_types, |e| {
            Self::to_value_int32(e.0)
        }) {
            Self::visit_impl(&mut d, "desktop_to_ios_promo_receiving_types", list);
        }
        if let Some(v) = &proto.glic_experimental_triggering_state {
            self.visit(
                &mut d,
                "glic_experimental_triggering_state",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.glic_experimental_triggering_version {
            self.visit(
                &mut d,
                "glic_experimental_triggering_version",
                Self::to_value_int32(*v),
            );
        }
        if let Some(list) =
            Self::visit_repeated(&proto.glic_experimental_triggering_capabilities, |e| {
                Self::to_value_string(e)
            })
        {
            Self::visit_impl(&mut d, "glic_experimental_triggering_capabilities", list);
        }
        d
    }
    fn value_feature_specific_fields(
        &self,
        proto: &chromium_proto::components::sync::protocol::device_info_specifics::FeatureSpecificFields,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_flight_reservation(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::FlightReservation,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.flight_number {
            self.visit(&mut d, "flight_number", Self::to_value_string(v));
        }
        if let Some(v) = &proto.flight_ticket_number {
            self.visit(&mut d, "flight_ticket_number", Self::to_value_string(v));
        }
        if let Some(v) = &proto.flight_confirmation_code {
            self.visit(&mut d, "flight_confirmation_code", Self::to_value_string(v));
        }
        if let Some(v) = &proto.passenger_name {
            self.visit(&mut d, "passenger_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.departure_airport {
            self.visit(&mut d, "departure_airport", Self::to_value_string(v));
        }
        if let Some(v) = &proto.arrival_airport {
            self.visit(&mut d, "arrival_airport", Self::to_value_string(v));
        }
        if let Some(v) = &proto.departure_date_unix_epoch_micros {
            self.visit(
                &mut d,
                "departure_date_unix_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.arrival_date_unix_epoch_micros {
            self.visit(
                &mut d,
                "arrival_date_unix_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.airline_logo {
            self.visit(&mut d, "airline_logo", Self::to_value_string(v));
        }
        if let Some(v) = &proto.carrier_code {
            self.visit(&mut d, "carrier_code", Self::to_value_string(v));
        }
        if let Some(v) = &proto.departure_airport_utc_offset_seconds {
            self.visit(
                &mut d,
                "departure_airport_utc_offset_seconds",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.arrival_airport_utc_offset_seconds {
            self.visit(
                &mut d,
                "arrival_airport_utc_offset_seconds",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.issuer_name {
            self.visit(&mut d, "issuer_name", Self::to_value_string(v));
        }
        if let Some(list) =
            Self::visit_repeated(&proto.issuer_domains, |e| Self::to_value_string(e))
        {
            Self::visit_impl(&mut d, "issuer_domains", list);
        }
        d
    }
    fn value_flight_reservation(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::FlightReservation,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_form_field(
        &self,
        proto: &chromium_proto::components::sync::protocol::send_tab_to_self_specifics::FormField,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.id_attribute {
            self.visit(&mut d, "id_attribute", Self::to_value_string(v));
        }
        if let Some(v) = &proto.name_attribute {
            self.visit(&mut d, "name_attribute", Self::to_value_string(v));
        }
        if let Some(v) = &proto.form_control_type {
            self.visit(&mut d, "form_control_type", Self::to_value_string(v));
        }
        if let Some(v) = &proto.value {
            self.visit(&mut d, "value", Self::to_value_string(v));
        }
        if let Some(v) = &proto.form_signature {
            self.visit(&mut d, "form_signature", Self::to_value_uint64(*v));
        }
        if let Some(v) = &proto.field_signature {
            self.visit(&mut d, "field_signature", Self::to_value_uint32(*v));
        }
        if let Some(list) =
            Self::visit_repeated(&proto.autofill_types, |e| Self::to_value_int32(e.0))
        {
            Self::visit_impl(&mut d, "autofill_types", list);
        }
        d
    }
    fn value_form_field(
        &self,
        proto: &chromium_proto::components::sync::protocol::send_tab_to_self_specifics::FormField,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_form_field_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::send_tab_to_self_specifics::FormFieldInfo,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) = Self::visit_repeated(&proto.fields, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "fields", list);
        }
        d
    }
    fn value_form_field_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::send_tab_to_self_specifics::FormFieldInfo,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_gaia_password_reuse(
        &self,
        proto: &chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.reuse_detected {
            self.visit(&mut d, "reuse_detected", self.to_value(v));
        }
        if let Some(v) = &proto.reuse_lookup {
            self.visit(&mut d, "reuse_lookup", self.to_value(v));
        }
        if let Some(v) = &proto.dialog_interaction {
            self.visit(&mut d, "dialog_interaction", self.to_value(v));
        }
        d
    }
    fn value_gaia_password_reuse(
        &self,
        proto: &chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_gaia_password_reuse_password_reuse_detected(
        &self,
        proto: &chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseDetected,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.status {
            self.visit(&mut d, "status", self.to_value(v));
        }
        d
    }
    fn value_gaia_password_reuse_password_reuse_detected(
        &self,
        proto: &chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseDetected,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_gaia_password_reuse_password_reuse_detected_safe_browsing_status(
        &self,
        proto: &chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseDetected_SafeBrowsingStatus,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.enabled {
            self.visit(&mut d, "enabled", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.safe_browsing_reporting_population {
            self.visit(
                &mut d,
                "safe_browsing_reporting_population",
                Self::visit_enum(v.name()),
            );
        }
        d
    }
    fn value_gaia_password_reuse_password_reuse_detected_safe_browsing_status(
        &self,
        proto: &chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseDetected_SafeBrowsingStatus,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_gaia_password_reuse_password_reuse_dialog_interaction(
        &self,
        proto: &chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseDialogInteraction,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.interaction_result {
            self.visit(&mut d, "interaction_result", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_gaia_password_reuse_password_reuse_dialog_interaction(
        &self,
        proto: &chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseDialogInteraction,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_gaia_password_reuse_password_reuse_lookup(
        &self,
        proto: &chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseLookup,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.lookup_result {
            self.visit(&mut d, "lookup_result", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.verdict {
            self.visit(&mut d, "verdict", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.verdict_token {
            self.visit(
                &mut d,
                "verdict_token",
                Self::to_value_string(&String::from_utf8_lossy(v)),
            );
        }
        d
    }
    fn value_gaia_password_reuse_password_reuse_lookup(
        &self,
        proto: &chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseLookup,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_garbage_collection_directive(
        &self,
        proto: &chromium_proto::components::sync::protocol::data_type_progress_marker::GarbageCollectionDirective,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.version_watermark {
            self.visit(&mut d, "version_watermark", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.collaboration_gc {
            self.visit(&mut d, "collaboration_gc", self.to_value(v));
        }
        if let Some(v) = &proto.clear_metadata {
            self.visit(&mut d, "clear_metadata", Self::to_value_bool(*v));
        }
        d
    }
    fn value_garbage_collection_directive(
        &self,
        proto: &chromium_proto::components::sync::protocol::data_type_progress_marker::GarbageCollectionDirective,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_garbage_collection_directive_collaboration_garbage_collection(
        &self,
        proto: &chromium_proto::components::sync::protocol::data_type_progress_marker::GarbageCollectionDirective_CollaborationGarbageCollection,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) = Self::visit_repeated(&proto.active_collaboration_ids, |e| {
            Self::to_value_string(e)
        }) {
            Self::visit_impl(&mut d, "active_collaboration_ids", list);
        }
        d
    }
    fn value_garbage_collection_directive_collaboration_garbage_collection(
        &self,
        proto: &chromium_proto::components::sync::protocol::data_type_progress_marker::GarbageCollectionDirective_CollaborationGarbageCollection,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_gemini_thread_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::gemini_thread_specifics::GeminiThreadSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.conversation_id {
            self.visit(&mut d, "conversation_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.last_turn_time_unix_epoch_millis {
            self.visit(
                &mut d,
                "last_turn_time_unix_epoch_millis",
                Self::to_value_int64(*v),
            );
        }
        d
    }
    fn value_gemini_thread_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::gemini_thread_specifics::GeminiThreadSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_get_update_triggers(
        &self,
        proto: &chromium_proto::components::sync::protocol::data_type_progress_marker::GetUpdateTriggers,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) =
            Self::visit_repeated(&proto.notification_hint, |e| Self::to_value_string(e))
        {
            Self::visit_impl(&mut d, "notification_hint", list);
        }
        if let Some(v) = &proto.client_dropped_hints {
            self.visit(&mut d, "client_dropped_hints", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.invalidations_out_of_sync {
            self.visit(&mut d, "invalidations_out_of_sync", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.local_modification_nudges {
            self.visit(
                &mut d,
                "local_modification_nudges",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.datatype_refresh_nudges {
            self.visit(&mut d, "datatype_refresh_nudges", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.server_dropped_hints {
            self.visit(&mut d, "server_dropped_hints", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.initial_sync_in_progress {
            self.visit(&mut d, "initial_sync_in_progress", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.sync_for_resolve_conflict_in_progress {
            self.visit(
                &mut d,
                "sync_for_resolve_conflict_in_progress",
                Self::to_value_bool(*v),
            );
        }
        d
    }
    fn value_get_update_triggers(&self, proto: &GetUpdateTriggers) -> Value {
        let mut dict = self.to_value_dict_impl(proto);
        if !self.options.include_full_get_update_triggers {
            if !proto.client_dropped_hints.unwrap_or_default() {
                dict.remove("client_dropped_hints");
            }
            if !proto.invalidations_out_of_sync.unwrap_or_default() {
                dict.remove("invalidations_out_of_sync");
            }
            if proto.local_modification_nudges.unwrap_or_default() == 0 {
                dict.remove("local_modification_nudges");
            }
            if proto.datatype_refresh_nudges.unwrap_or_default() == 0 {
                dict.remove("datatype_refresh_nudges");
            }
            if !proto.server_dropped_hints.unwrap_or_default() {
                dict.remove("server_dropped_hints");
            }
            if !proto.initial_sync_in_progress.unwrap_or_default() {
                dict.remove("initial_sync_in_progress");
            }
            if !proto
                .sync_for_resolve_conflict_in_progress
                .unwrap_or_default()
            {
                dict.remove("sync_for_resolve_conflict_in_progress");
            }
        }
        Value::Dict(dict)
    }
    fn dict_get_updates_caller_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::get_updates_caller_info::GetUpdatesCallerInfo,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.notifications_enabled {
            self.visit(&mut d, "notifications_enabled", Self::to_value_bool(*v));
        }
        d
    }
    fn value_get_updates_caller_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::get_updates_caller_info::GetUpdatesCallerInfo,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_get_updates_message(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::GetUpdatesMessage,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.caller_info {
            self.visit(&mut d, "caller_info", self.to_value(v));
        }
        if let Some(v) = &proto.fetch_folders {
            self.visit(&mut d, "fetch_folders", Self::to_value_bool(*v));
        }
        if let Some(list) = Self::visit_repeated(&proto.from_progress_marker, |e| self.to_value(e))
        {
            Self::visit_impl(&mut d, "from_progress_marker", list);
        }
        if let Some(v) = &proto.streaming {
            self.visit(&mut d, "streaming", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.need_encryption_key {
            self.visit(&mut d, "need_encryption_key", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.get_updates_origin {
            self.visit(&mut d, "get_updates_origin", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.is_retry {
            self.visit(&mut d, "is_retry", Self::to_value_bool(*v));
        }
        if let Some(list) = Self::visit_repeated(&proto.client_contexts, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "client_contexts", list);
        }
        d
    }
    fn value_get_updates_message(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::GetUpdatesMessage,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_get_updates_response(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::GetUpdatesResponse,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) = Self::visit_repeated(&proto.entries, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "entries", list);
        }
        if let Some(v) = &proto.changes_remaining {
            self.visit(&mut d, "changes_remaining", Self::to_value_int64(*v));
        }
        if let Some(list) = Self::visit_repeated(&proto.new_progress_marker, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "new_progress_marker", list);
        }
        if let Some(list) = Self::visit_repeated(&proto.context_mutations, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "context_mutations", list);
        }
        d
    }
    fn value_get_updates_response(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync::GetUpdatesResponse,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_global_id_directive(
        &self,
        proto: &chromium_proto::components::sync::protocol::history_delete_directive_specifics::GlobalIdDirective,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) = Self::visit_repeated(&proto.global_id, |e| Self::to_value_int64(*e)) {
            Self::visit_impl(&mut d, "global_id", list);
        }
        if let Some(v) = &proto.start_time_usec {
            self.visit(&mut d, "start_time_usec", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.end_time_usec {
            self.visit(&mut d, "end_time_usec", Self::to_value_int64(*v));
        }
        d
    }
    fn value_global_id_directive(
        &self,
        proto: &chromium_proto::components::sync::protocol::history_delete_directive_specifics::GlobalIdDirective,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_google_play_services_version_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::device_info_specifics::GooglePlayServicesVersionInfo,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.apk_version_name {
            self.visit(&mut d, "apk_version_name", Self::to_value_string(v));
        }
        d
    }
    fn value_google_play_services_version_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::device_info_specifics::GooglePlayServicesVersionInfo,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_history_delete_directive_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::history_delete_directive_specifics::HistoryDeleteDirectiveSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(chromium_proto::components::sync::protocol::history_delete_directive_specifics::HistoryDeleteDirectiveSpecifics_DirectiveTypeOneof::GlobalIdDirective(v)) = &proto.directive_type { self.visit(&mut d, "global_id_directive", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::history_delete_directive_specifics::HistoryDeleteDirectiveSpecifics_DirectiveTypeOneof::TimeRangeDirective(v)) = &proto.directive_type { self.visit(&mut d, "time_range_directive", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::history_delete_directive_specifics::HistoryDeleteDirectiveSpecifics_DirectiveTypeOneof::UrlDirective(v)) = &proto.directive_type { self.visit(&mut d, "url_directive", self.to_value(v)); }
        d
    }
    fn value_history_delete_directive_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::history_delete_directive_specifics::HistoryDeleteDirectiveSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_history_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.visit_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "visit_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.originator_cache_guid {
            self.visit(&mut d, "originator_cache_guid", Self::to_value_string(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.redirect_entries, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "redirect_entries", list);
        }
        if let Some(v) = &proto.redirect_chain_start_incomplete {
            self.visit(
                &mut d,
                "redirect_chain_start_incomplete",
                Self::to_value_bool(*v),
            );
        }
        if let Some(v) = &proto.redirect_chain_end_incomplete {
            self.visit(
                &mut d,
                "redirect_chain_end_incomplete",
                Self::to_value_bool(*v),
            );
        }
        if let Some(v) = &proto.redirect_chain_middle_trimmed {
            self.visit(
                &mut d,
                "redirect_chain_middle_trimmed",
                Self::to_value_bool(*v),
            );
        }
        if let Some(v) = &proto.page_transition {
            self.visit(&mut d, "page_transition", self.to_value(v));
        }
        if let Some(v) = &proto.originator_referring_visit_id {
            self.visit(
                &mut d,
                "originator_referring_visit_id",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.originator_opener_visit_id {
            self.visit(
                &mut d,
                "originator_opener_visit_id",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.originator_cluster_id {
            self.visit(&mut d, "originator_cluster_id", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.visit_duration_micros {
            self.visit(&mut d, "visit_duration_micros", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.browser_type {
            self.visit(&mut d, "browser_type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.window_id {
            self.visit(&mut d, "window_id", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.tab_id {
            self.visit(&mut d, "tab_id", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.task_id {
            self.visit(&mut d, "task_id", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.root_task_id {
            self.visit(&mut d, "root_task_id", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.parent_task_id {
            self.visit(&mut d, "parent_task_id", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.http_response_code {
            self.visit(&mut d, "http_response_code", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.page_language {
            self.visit(&mut d, "page_language", Self::to_value_string(v));
        }
        if let Some(v) = &proto.password_state {
            self.visit(&mut d, "password_state", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.favicon_url {
            self.visit(&mut d, "favicon_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.referrer_url {
            self.visit(&mut d, "referrer_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.has_url_keyed_image {
            self.visit(&mut d, "has_url_keyed_image", Self::to_value_bool(*v));
        }
        if let Some(list) = Self::visit_repeated(&proto.categories, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "categories", list);
        }
        if let Some(list) =
            Self::visit_repeated(&proto.related_searches, |e| Self::to_value_string(e))
        {
            Self::visit_impl(&mut d, "related_searches", list);
        }
        if let Some(v) = &proto.app_id {
            self.visit(&mut d, "app_id", Self::to_value_string(v));
        }
        d
    }
    fn value_history_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_history_specifics_category(
        &self,
        proto: &chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics_Category,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.id {
            self.visit(&mut d, "id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.weight {
            self.visit(&mut d, "weight", Self::to_value_int32(*v));
        }
        d
    }
    fn value_history_specifics_category(
        &self,
        proto: &chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics_Category,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_history_specifics_page_transition(
        &self,
        proto: &chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics_PageTransition,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.core_transition {
            self.visit(&mut d, "core_transition", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.blocked {
            self.visit(&mut d, "blocked", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.forward_back {
            self.visit(&mut d, "forward_back", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.from_address_bar {
            self.visit(&mut d, "from_address_bar", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.home_page {
            self.visit(&mut d, "home_page", Self::to_value_bool(*v));
        }
        d
    }
    fn value_history_specifics_page_transition(
        &self,
        proto: &chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics_PageTransition,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_history_specifics_redirect_entry(
        &self,
        proto: &chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics_RedirectEntry,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.originator_visit_id {
            self.visit(&mut d, "originator_visit_id", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.hidden {
            self.visit(&mut d, "hidden", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.redirect_type {
            self.visit(&mut d, "redirect_type", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_history_specifics_redirect_entry(
        &self,
        proto: &chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics_RedirectEntry,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_incoming_password_sharing_invitation_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::IncomingPasswordSharingInvitationSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.guid {
            self.visit(&mut d, "guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.sender_info {
            self.visit(&mut d, "sender_info", self.to_value(v));
        }
        if let Some(v) = &proto.encrypted_password_sharing_invitation_data {
            self.visit(
                &mut d,
                "encrypted_password_sharing_invitation_data",
                Self::visit_bytes(v),
            );
        }
        if let Some(v) = &proto.client_only_unencrypted_data {
            self.visit(&mut d, "client_only_unencrypted_data", self.to_value(v));
        }
        if let Some(v) = &proto.recipient_key_version {
            self.visit(&mut d, "recipient_key_version", Self::to_value_uint32(*v));
        }
        d
    }
    fn value_incoming_password_sharing_invitation_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::IncomingPasswordSharingInvitationSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_invalidation_specific_fields(
        &self,
        proto: &chromium_proto::components::sync::protocol::device_info_specifics::InvalidationSpecificFields,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.instance_id_token {
            self.visit(&mut d, "instance_id_token", Self::to_value_string(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.interested_data_type_ids, |e| {
            Self::to_value_int32(*e)
        }) {
            Self::visit_impl(&mut d, "interested_data_type_ids", list);
        }
        d
    }
    fn value_invalidation_specific_fields(
        &self,
        proto: &chromium_proto::components::sync::protocol::device_info_specifics::InvalidationSpecificFields,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_journey_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.journey_id {
            self.visit(&mut d, "journey_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.emoji {
            self.visit(&mut d, "emoji", Self::to_value_string(v));
        }
        if let Some(v) = &proto.overview {
            self.visit(&mut d, "overview", Self::to_value_string(v));
        }
        if let Some(v) = &proto.short_overview {
            self.visit(&mut d, "short_overview", Self::to_value_string(v));
        }
        if let Some(v) = &proto.creation_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "creation_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(list) = Self::visit_repeated(&proto.history_entries, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "history_entries", list);
        }
        if let Some(list) = Self::visit_repeated(&proto.continuation_queries, |e| self.to_value(e))
        {
            Self::visit_impl(&mut d, "continuation_queries", list);
        }
        if let Some(list) = Self::visit_repeated(&proto.collections, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "collections", list);
        }
        d
    }
    fn value_journey_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_journey_specifics_collection(
        &self,
        proto: &chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_Collection,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.items, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "items", list);
        }
        d
    }
    fn value_journey_specifics_collection(
        &self,
        proto: &chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_Collection,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_journey_specifics_collection_item(
        &self,
        proto: &chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_CollectionItem,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.history_entry {
            self.visit(&mut d, "history_entry", self.to_value(v));
        }
        d
    }
    fn value_journey_specifics_collection_item(
        &self,
        proto: &chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_CollectionItem,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_journey_specifics_continuation_query(
        &self,
        proto: &chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_ContinuationQuery,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.prompt {
            self.visit(&mut d, "prompt", Self::to_value_string(v));
        }
        d
    }
    fn value_journey_specifics_continuation_query(
        &self,
        proto: &chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_ContinuationQuery,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_journey_specifics_history_entry(
        &self,
        proto: &chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_HistoryEntry,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.visit_timestamp_windows_epoch_micros {
            self.visit(
                &mut d,
                "visit_timestamp_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        d
    }
    fn value_journey_specifics_history_entry(
        &self,
        proto: &chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_HistoryEntry,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_known_traveler_number(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::KnownTravelerNumber,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.masked_number {
            self.visit(&mut d, "masked_number", Self::to_value_string(v));
        }
        if let Some(v) = &proto.owner_name {
            self.visit(&mut d, "owner_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.expiration_date {
            self.visit(&mut d, "expiration_date", self.to_value(v));
        }
        d
    }
    fn value_known_traveler_number(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::KnownTravelerNumber,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_linked_app_icon_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::app_specifics::LinkedAppIconInfo,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.size {
            self.visit(&mut d, "size", Self::to_value_uint32(*v));
        }
        d
    }
    fn value_linked_app_icon_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::app_specifics::LinkedAppIconInfo,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_loyalty_card(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::LoyaltyCard,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.merchant_name {
            self.visit(&mut d, "merchant_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.program_name {
            self.visit(&mut d, "program_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.program_logo {
            self.visit(&mut d, "program_logo", Self::to_value_string(v));
        }
        if let Some(v) = &proto.loyalty_card_number {
            self.visit(&mut d, "loyalty_card_number", Self::to_value_string(v));
        }
        if let Some(list) =
            Self::visit_repeated(&proto.merchant_domains, |e| Self::to_value_string(e))
        {
            Self::visit_impl(&mut d, "merchant_domains", list);
        }
        d
    }
    fn value_loyalty_card(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::LoyaltyCard,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_managed_user_setting_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::managed_user_setting_specifics::ManagedUserSettingSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.name {
            self.visit(&mut d, "name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.value {
            self.visit(&mut d, "value", Self::to_value_string(v));
        }
        d
    }
    fn value_managed_user_setting_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::managed_user_setting_specifics::ManagedUserSettingSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_meta_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::bookmark_specifics::MetaInfo,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.key {
            self.visit(&mut d, "key", Self::to_value_string(v));
        }
        if let Some(v) = &proto.value {
            self.visit(&mut d, "value", Self::to_value_string(v));
        }
        d
    }
    fn value_meta_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::bookmark_specifics::MetaInfo,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_naive_date(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::NaiveDate,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.day {
            self.visit(&mut d, "day", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.month {
            self.visit(&mut d, "month", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.year {
            self.visit(&mut d, "year", Self::to_value_int32(*v));
        }
        d
    }
    fn value_naive_date(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::NaiveDate,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_national_id_card(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::NationalIdCard,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.masked_number {
            self.visit(&mut d, "masked_number", Self::to_value_string(v));
        }
        if let Some(v) = &proto.owner_name {
            self.visit(&mut d, "owner_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.country_code {
            self.visit(&mut d, "country_code", Self::to_value_string(v));
        }
        if let Some(v) = &proto.issue_date {
            self.visit(&mut d, "issue_date", self.to_value(v));
        }
        if let Some(v) = &proto.expiration_date {
            self.visit(&mut d, "expiration_date", self.to_value(v));
        }
        d
    }
    fn value_national_id_card(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::NationalIdCard,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_navigation_redirect(
        &self,
        proto: &chromium_proto::components::sync::protocol::tab_navigation::NavigationRedirect,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        d
    }
    fn value_navigation_redirect(
        &self,
        proto: &chromium_proto::components::sync::protocol::tab_navigation::NavigationRedirect,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_nigori_key(
        &self,
        proto: &chromium_proto::components::sync::protocol::nigori_specifics::NigoriKey,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.encryption_key {
            self.visit(&mut d, "encryption_key", Self::visit_secret(v.len()));
        }
        if let Some(v) = &proto.mac_key {
            self.visit(&mut d, "mac_key", Self::visit_secret(v.len()));
        }
        d
    }
    fn value_nigori_key(
        &self,
        proto: &chromium_proto::components::sync::protocol::nigori_specifics::NigoriKey,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_nigori_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.encryption_keybag {
            self.visit(&mut d, "encryption_keybag", self.to_value(v));
        }
        if let Some(v) = &proto.keybag_is_frozen {
            self.visit(&mut d, "keybag_is_frozen", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.encrypt_everything {
            self.visit(&mut d, "encrypt_everything", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.server_only_was_missing_keystore_migration_time {
            self.visit(
                &mut d,
                "server_only_was_missing_keystore_migration_time",
                Self::to_value_bool(*v),
            );
        }
        if let Some(v) = &proto.sync_tab_favicons {
            self.visit(&mut d, "sync_tab_favicons", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.passphrase_type {
            self.visit(&mut d, "passphrase_type", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.keystore_decryptor_token {
            self.visit(&mut d, "keystore_decryptor_token", self.to_value(v));
        }
        if let Some(v) = &proto.keystore_migration_time {
            self.visit(&mut d, "keystore_migration_time", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.custom_passphrase_time {
            self.visit(&mut d, "custom_passphrase_time", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.custom_passphrase_key_derivation_method {
            self.visit(
                &mut d,
                "custom_passphrase_key_derivation_method",
                Self::to_value_int32(*v),
            );
        }
        if let Some(v) = &proto.custom_passphrase_key_derivation_salt {
            self.visit(
                &mut d,
                "custom_passphrase_key_derivation_salt",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.trusted_vault_debug_info {
            self.visit(&mut d, "trusted_vault_debug_info", self.to_value(v));
        }
        if let Some(v) = &proto.cross_user_sharing_public_key {
            self.visit(&mut d, "cross_user_sharing_public_key", self.to_value(v));
        }
        d
    }
    fn value_nigori_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_nigori_specifics_trusted_vault_debug_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics_TrustedVaultDebugInfo,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.migration_time {
            self.visit(&mut d, "migration_time", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.key_version {
            self.visit(&mut d, "key_version", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.auto_upgrade_experiment_group {
            self.visit(&mut d, "auto_upgrade_experiment_group", self.to_value(v));
        }
        if let Some(v) = &proto.auto_upgrade_experiment_group_modification_time_unix_epoch_millis {
            self.visit(
                &mut d,
                "auto_upgrade_experiment_group_modification_time_unix_epoch_millis",
                Self::to_value_int64(*v),
            );
        }
        d
    }
    fn value_nigori_specifics_trusted_vault_debug_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics_TrustedVaultDebugInfo,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_note_entity(
        &self,
        proto: &chromium_proto::components::sync::protocol::note_entity::NoteEntity,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.plain_text {
            self.visit(&mut d, "plain_text", Self::to_value_string(v));
        }
        if let Some(v) = &proto.rich_text {
            self.visit(&mut d, "rich_text", Self::to_value_string(v));
        }
        if let Some(v) = &proto.target_type {
            self.visit(&mut d, "target_type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.current_note_version {
            self.visit(&mut d, "current_note_version", Self::to_value_int32(*v));
        }
        d
    }
    fn value_note_entity(
        &self,
        proto: &chromium_proto::components::sync::protocol::note_entity::NoteEntity,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_notebook(
        &self,
        _proto: &chromium_proto::components::sync::protocol::notebook_specifics::Notebook,
    ) -> Dict {
        Dict::new()
    }
    fn value_notebook(
        &self,
        proto: &chromium_proto::components::sync::protocol::notebook_specifics::Notebook,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_notebook_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::notebook_specifics::NotebookSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.uuid {
            self.visit(&mut d, "uuid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.creation_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "creation_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.update_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "update_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(chromium_proto::components::sync::protocol::notebook_specifics::NotebookSpecifics_EntityOneof::Notebook(v)) = &proto.entity { self.visit(&mut d, "notebook", self.to_value(v)); }
        if let Some(v) = &proto.schema_version {
            self.visit(&mut d, "schema_version", Self::to_value_int32(*v));
        }
        d
    }
    fn value_notebook_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::notebook_specifics::NotebookSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_ntp_custom_background(
        &self,
        proto: &chromium_proto::components::sync::protocol::theme_types::NtpCustomBackground,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.attribution_line_1 {
            self.visit(&mut d, "attribution_line_1", Self::to_value_string(v));
        }
        if let Some(v) = &proto.attribution_line_2 {
            self.visit(&mut d, "attribution_line_2", Self::to_value_string(v));
        }
        if let Some(v) = &proto.attribution_action_url {
            self.visit(&mut d, "attribution_action_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.collection_id {
            self.visit(&mut d, "collection_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.resume_token {
            self.visit(&mut d, "resume_token", Self::to_value_string(v));
        }
        if let Some(v) = &proto.refresh_timestamp_unix_epoch_seconds {
            self.visit(
                &mut d,
                "refresh_timestamp_unix_epoch_seconds",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.main_color {
            self.visit(&mut d, "main_color", Self::to_value_uint32(*v));
        }
        d
    }
    fn value_ntp_custom_background(
        &self,
        proto: &chromium_proto::components::sync::protocol::theme_types::NtpCustomBackground,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_offer(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::Offer,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.issuer_name {
            self.visit(&mut d, "issuer_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.provider_name {
            self.visit(&mut d, "provider_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.offer_short_title {
            self.visit(&mut d, "offer_short_title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.expiration_time_unix_epoch_micros {
            self.visit(
                &mut d,
                "expiration_time_unix_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.offer_code {
            self.visit(&mut d, "offer_code", Self::to_value_string(v));
        }
        if let Some(v) = &proto.offer_title_image_url {
            self.visit(&mut d, "offer_title_image_url", Self::to_value_string(v));
        }
        if let Some(list) =
            Self::visit_repeated(&proto.issuer_domains, |e| Self::to_value_string(e))
        {
            Self::visit_impl(&mut d, "issuer_domains", list);
        }
        if let Some(v) = &proto.description {
            self.visit(&mut d, "description", Self::to_value_string(v));
        }
        if let Some(v) = &proto.issue_time_unix_epoch_micros {
            self.visit(
                &mut d,
                "issue_time_unix_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        d
    }
    fn value_offer(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::Offer,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_order(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::Order,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.id {
            self.visit(&mut d, "id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.account {
            self.visit(&mut d, "account", Self::to_value_string(v));
        }
        if let Some(v) = &proto.order_date {
            self.visit(&mut d, "order_date", self.to_value(v));
        }
        if let Some(v) = &proto.merchant_name {
            self.visit(&mut d, "merchant_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.merchant_domain {
            self.visit(&mut d, "merchant_domain", Self::to_value_string(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.product_names, |e| Self::to_value_string(e))
        {
            Self::visit_impl(&mut d, "product_names", list);
        }
        d
    }
    fn value_order(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::Order,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_os_preference_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::os_preference_specifics::OsPreferenceSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.preference {
            self.visit(&mut d, "preference", self.to_value(v));
        }
        d
    }
    fn value_os_preference_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::os_preference_specifics::OsPreferenceSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_os_priority_preference_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::os_priority_preference_specifics::OsPriorityPreferenceSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.preference {
            self.visit(&mut d, "preference", self.to_value(v));
        }
        d
    }
    fn value_os_priority_preference_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::os_priority_preference_specifics::OsPriorityPreferenceSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_outgoing_password_sharing_invitation_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::OutgoingPasswordSharingInvitationSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.guid {
            self.visit(&mut d, "guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.recipient_user_id {
            self.visit(&mut d, "recipient_user_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.encrypted_password_sharing_invitation_data {
            self.visit(
                &mut d,
                "encrypted_password_sharing_invitation_data",
                Self::visit_bytes(v),
            );
        }
        if let Some(v) = &proto.client_only_unencrypted_data {
            self.visit(&mut d, "client_only_unencrypted_data", self.to_value(v));
        }
        if let Some(v) = &proto.recipient_key_version {
            self.visit(&mut d, "recipient_key_version", Self::to_value_uint32(*v));
        }
        if let Some(v) = &proto.sender_key_version {
            self.visit(&mut d, "sender_key_version", Self::to_value_uint32(*v));
        }
        d
    }
    fn value_outgoing_password_sharing_invitation_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::OutgoingPasswordSharingInvitationSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_page_context(
        &self,
        proto: &chromium_proto::components::sync::protocol::send_tab_to_self_specifics::PageContext,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.form_field_info {
            self.visit(&mut d, "form_field_info", self.to_value(v));
        }
        if let Some(v) = &proto.scroll_position {
            self.visit(&mut d, "scroll_position", self.to_value(v));
        }
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        d
    }
    fn value_page_context(
        &self,
        proto: &chromium_proto::components::sync::protocol::send_tab_to_self_specifics::PageContext,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_passport(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::Passport,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.masked_number {
            self.visit(&mut d, "masked_number", Self::to_value_string(v));
        }
        if let Some(v) = &proto.owner_name {
            self.visit(&mut d, "owner_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.country_code {
            self.visit(&mut d, "country_code", Self::to_value_string(v));
        }
        if let Some(v) = &proto.issue_date {
            self.visit(&mut d, "issue_date", self.to_value(v));
        }
        if let Some(v) = &proto.expiration_date {
            self.visit(&mut d, "expiration_date", self.to_value(v));
        }
        d
    }
    fn value_passport(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::Passport,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_password_issues(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordIssues,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.leaked_password_issue {
            self.visit(&mut d, "leaked_password_issue", self.to_value(v));
        }
        if let Some(v) = &proto.reused_password_issue {
            self.visit(&mut d, "reused_password_issue", self.to_value(v));
        }
        if let Some(v) = &proto.weak_password_issue {
            self.visit(&mut d, "weak_password_issue", self.to_value(v));
        }
        if let Some(v) = &proto.phished_password_issue {
            self.visit(&mut d, "phished_password_issue", self.to_value(v));
        }
        d
    }
    fn value_password_issues(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordIssues,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_password_issues_password_issue(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordIssues_PasswordIssue,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.date_first_detection_windows_epoch_micros {
            self.visit(
                &mut d,
                "date_first_detection_windows_epoch_micros",
                Self::to_value_uint64(*v),
            );
        }
        if let Some(v) = &proto.is_muted {
            self.visit(&mut d, "is_muted", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.trigger_notification_from_backend_on_detection {
            self.visit(
                &mut d,
                "trigger_notification_from_backend_on_detection",
                Self::to_value_bool(*v),
            );
        }
        d
    }
    fn value_password_issues_password_issue(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordIssues_PasswordIssue,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_password_sharing_invitation_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::PasswordSharingInvitationData,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.password_group_data {
            self.visit(&mut d, "password_group_data", self.to_value(v));
        }
        d
    }
    fn value_password_sharing_invitation_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::PasswordSharingInvitationData,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_password_sharing_invitation_data_password_group_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::PasswordSharingInvitationData_PasswordGroupData,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.username_value {
            self.visit(&mut d, "username_value", Self::to_value_string(v));
        }
        if let Some(v) = &proto.password_value {
            self.visit(&mut d, "password_value", Self::visit_secret(v.len()));
        }
        if let Some(list) = Self::visit_repeated(&proto.element_data, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "element_data", list);
        }
        d
    }
    fn value_password_sharing_invitation_data_password_group_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::PasswordSharingInvitationData_PasswordGroupData,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_password_sharing_invitation_data_password_group_element_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::PasswordSharingInvitationData_PasswordGroupElementData,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.scheme {
            self.visit(&mut d, "scheme", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.signon_realm {
            self.visit(&mut d, "signon_realm", Self::to_value_string(v));
        }
        if let Some(v) = &proto.origin {
            self.visit(&mut d, "origin", Self::to_value_string(v));
        }
        if let Some(v) = &proto.username_element {
            self.visit(&mut d, "username_element", Self::to_value_string(v));
        }
        if let Some(v) = &proto.password_element {
            self.visit(&mut d, "password_element", Self::to_value_string(v));
        }
        if let Some(v) = &proto.display_name {
            self.visit(&mut d, "display_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.avatar_url {
            self.visit(&mut d, "avatar_url", Self::to_value_string(v));
        }
        d
    }
    fn value_password_sharing_invitation_data_password_group_element_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::PasswordSharingInvitationData_PasswordGroupElementData,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_password_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.encrypted {
            self.visit(&mut d, "encrypted", self.to_value(v));
        }
        if let Some(v) = &proto.unencrypted_metadata {
            self.visit(&mut d, "unencrypted_metadata", self.to_value(v));
        }
        if let Some(v) = &proto.client_only_encrypted_data {
            self.visit(&mut d, "client_only_encrypted_data", self.to_value(v));
        }
        if let Some(v) = &proto.encrypted_notes_backup {
            self.visit(&mut d, "encrypted_notes_backup", self.to_value(v));
        }
        d
    }
    fn value_password_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_password_specifics_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.scheme {
            self.visit(&mut d, "scheme", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.signon_realm {
            self.visit(&mut d, "signon_realm", Self::to_value_string(v));
        }
        if let Some(v) = &proto.origin {
            self.visit(&mut d, "origin", Self::to_value_string(v));
        }
        if let Some(v) = &proto.action {
            self.visit(&mut d, "action", Self::to_value_string(v));
        }
        if let Some(v) = &proto.username_element {
            self.visit(&mut d, "username_element", Self::to_value_string(v));
        }
        if let Some(v) = &proto.username_value {
            self.visit(&mut d, "username_value", Self::to_value_string(v));
        }
        if let Some(v) = &proto.password_element {
            self.visit(&mut d, "password_element", Self::to_value_string(v));
        }
        if let Some(v) = &proto.password_value {
            self.visit(&mut d, "password_value", Self::visit_secret(v.len()));
        }
        if let Some(v) = &proto.preferred {
            self.visit(&mut d, "preferred", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.date_created {
            self.visit(&mut d, "date_created", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.blacklisted {
            self.visit(&mut d, "blacklisted", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.r#type {
            self.visit(&mut d, "type", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.times_used {
            self.visit(&mut d, "times_used", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.display_name {
            self.visit(&mut d, "display_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.avatar_url {
            self.visit(&mut d, "avatar_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.federation_url {
            self.visit(&mut d, "federation_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.date_last_used {
            self.visit(&mut d, "date_last_used", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.password_issues {
            self.visit(&mut d, "password_issues", self.to_value(v));
        }
        if let Some(v) = &proto.date_password_modified_windows_epoch_micros {
            self.visit(
                &mut d,
                "date_password_modified_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.notes {
            self.visit(&mut d, "notes", self.to_value(v));
        }
        if let Some(v) = &proto.sender_email {
            self.visit(&mut d, "sender_email", Self::to_value_string(v));
        }
        if let Some(v) = &proto.sender_name {
            self.visit(&mut d, "sender_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.date_received_windows_epoch_micros {
            self.visit(
                &mut d,
                "date_received_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.sharing_notification_displayed {
            self.visit(
                &mut d,
                "sharing_notification_displayed",
                Self::to_value_bool(*v),
            );
        }
        if let Some(v) = &proto.sender_profile_image_url {
            self.visit(&mut d, "sender_profile_image_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.date_last_filled_windows_epoch_micros {
            self.visit(
                &mut d,
                "date_last_filled_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.actor_login_approved {
            self.visit(&mut d, "actor_login_approved", Self::to_value_bool(*v));
        }
        d
    }
    fn value_password_specifics_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_password_specifics_data_notes(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData_Notes,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) = Self::visit_repeated(&proto.note, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "note", list);
        }
        d
    }
    fn value_password_specifics_data_notes(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData_Notes,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_password_specifics_data_notes_note(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData_Notes_Note,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.unique_display_name {
            self.visit(&mut d, "unique_display_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.value {
            self.visit(&mut d, "value", Self::visit_secret(v.len()));
        }
        if let Some(v) = &proto.date_created_windows_epoch_micros {
            self.visit(
                &mut d,
                "date_created_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.hide_by_default {
            self.visit(&mut d, "hide_by_default", Self::to_value_bool(*v));
        }
        d
    }
    fn value_password_specifics_data_notes_note(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData_Notes_Note,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_password_specifics_metadata(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsMetadata,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.blacklisted {
            self.visit(&mut d, "blacklisted", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.date_last_used_windows_epoch_micros {
            self.visit(
                &mut d,
                "date_last_used_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.password_issues {
            self.visit(&mut d, "password_issues", self.to_value(v));
        }
        if let Some(v) = &proto.r#type {
            self.visit(&mut d, "type", Self::to_value_int32(*v));
        }
        d
    }
    fn value_password_specifics_metadata(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsMetadata,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_payment_instrument(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrument,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) =
            Self::visit_repeated(&proto.supported_rails, |e| Self::to_value_int32(e.0))
        {
            Self::visit_impl(&mut d, "supported_rails", list);
        }
        if let Some(v) = &proto.display_icon_url {
            self.visit(&mut d, "display_icon_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.instrument_id {
            self.visit(&mut d, "instrument_id", Self::to_value_int64(*v));
        }
        if let Some(chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrument_InstrumentDetailsOneof::BankAccount(v)) = &proto.instrument_details { self.visit(&mut d, "bank_account", self.to_value(v)); }
        if let Some(v) = &proto.nickname {
            self.visit(&mut d, "nickname", Self::to_value_string(v));
        }
        if let Some(chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrument_InstrumentDetailsOneof::Iban(v)) = &proto.instrument_details { self.visit(&mut d, "iban", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrument_InstrumentDetailsOneof::EwalletDetails(v)) = &proto.instrument_details { self.visit(&mut d, "ewallet_details", self.to_value(v)); }
        if let Some(v) = &proto.device_details {
            self.visit(&mut d, "device_details", self.to_value(v));
        }
        if let Some(chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrument_InstrumentDetailsOneof::BnplIssuerDetails(v)) = &proto.instrument_details { self.visit(&mut d, "bnpl_issuer_details", self.to_value(v)); }
        if let Some(list) =
            Self::visit_repeated(&proto.action_required, |e| Self::to_value_int32(e.0))
        {
            Self::visit_impl(&mut d, "action_required", list);
        }
        d
    }
    fn value_payment_instrument(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrument,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_payment_instrument_creation_option(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrumentCreationOption,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.id {
            self.visit(&mut d, "id", Self::to_value_string(v));
        }
        if let Some(chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrumentCreationOption_CreationOptionOneof::BuyNowPayLaterOption(v)) = &proto.creation_option { self.visit(&mut d, "buy_now_pay_later_option", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrumentCreationOption_CreationOptionOneof::EwalletCreationOption(v)) = &proto.creation_option { self.visit(&mut d, "ewallet_creation_option", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrumentCreationOption_CreationOptionOneof::PixCreationOption(v)) = &proto.creation_option { self.visit(&mut d, "pix_creation_option", self.to_value(v)); }
        d
    }
    fn value_payment_instrument_creation_option(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrumentCreationOption,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_payments_customer_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::PaymentsCustomerData,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.id {
            self.visit(&mut d, "id", Self::to_value_string(v));
        }
        d
    }
    fn value_payments_customer_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::PaymentsCustomerData,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_personal_context_specific_fields(
        &self,
        proto: &chromium_proto::components::sync::protocol::device_info_specifics::PersonalContextSpecificFields,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.p256dh_v2 {
            self.visit(&mut d, "p256dh_v2", Self::visit_bytes(v));
        }
        if let Some(v) = &proto.serialized_tink_keyset {
            self.visit(&mut d, "serialized_tink_keyset", Self::visit_bytes(v));
        }
        if let Some(v) = &proto.eligible_for_spii {
            self.visit(&mut d, "eligible_for_spii", Self::to_value_bool(*v));
        }
        d
    }
    fn value_personal_context_specific_fields(
        &self,
        proto: &chromium_proto::components::sync::protocol::device_info_specifics::PersonalContextSpecificFields,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_phone_as_a_security_key_specific_fields(
        &self,
        proto: &chromium_proto::components::sync::protocol::device_info_specifics::PhoneAsASecurityKeySpecificFields,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.tunnel_server_domain {
            self.visit(&mut d, "tunnel_server_domain", Self::to_value_uint32(*v));
        }
        if let Some(v) = &proto.contact_id {
            self.visit(&mut d, "contact_id", Self::visit_bytes(v));
        }
        if let Some(v) = &proto.id {
            self.visit(&mut d, "id", Self::to_value_uint32(*v));
        }
        if let Some(v) = &proto.peer_public_key_x962 {
            self.visit(&mut d, "peer_public_key_x962", Self::visit_bytes(v));
        }
        if let Some(v) = &proto.google_credential_id {
            self.visit(&mut d, "google_credential_id", Self::visit_bytes(v));
        }
        if let Some(v) = &proto.secret {
            self.visit(&mut d, "secret", Self::visit_secret(v.len()));
        }
        d
    }
    fn value_phone_as_a_security_key_specific_fields(
        &self,
        proto: &chromium_proto::components::sync::protocol::device_info_specifics::PhoneAsASecurityKeySpecificFields,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_pix_creation_option(
        &self,
        _proto: &chromium_proto::components::sync::protocol::autofill_specifics::PixCreationOption,
    ) -> Dict {
        Dict::new()
    }
    fn value_pix_creation_option(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::PixCreationOption,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_power_bookmark_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::power_bookmark_specifics::PowerBookmarkSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.guid {
            self.visit(&mut d, "guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.power_type {
            self.visit(&mut d, "power_type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.creation_time_usec {
            self.visit(&mut d, "creation_time_usec", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.update_time_usec {
            self.visit(&mut d, "update_time_usec", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.power_entity {
            self.visit(&mut d, "power_entity", self.to_value(v));
        }
        d
    }
    fn value_power_bookmark_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::power_bookmark_specifics::PowerBookmarkSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_power_entity(
        &self,
        proto: &chromium_proto::components::sync::protocol::power_bookmark_specifics::PowerEntity,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(chromium_proto::components::sync::protocol::power_bookmark_specifics::PowerEntity_EntityOneof::NoteEntity(v)) = &proto.entity { self.visit(&mut d, "note_entity", self.to_value(v)); }
        d
    }
    fn value_power_entity(
        &self,
        proto: &chromium_proto::components::sync::protocol::power_bookmark_specifics::PowerEntity,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_preference_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::preference_specifics::PreferenceSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.name {
            self.visit(&mut d, "name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.value {
            self.visit(&mut d, "value", Self::to_value_string(v));
        }
        d
    }
    fn value_preference_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::preference_specifics::PreferenceSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_printer_ppd_reference(
        &self,
        proto: &chromium_proto::components::sync::protocol::printer_specifics::PrinterPPDReference,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.user_supplied_ppd_url {
            self.visit(&mut d, "user_supplied_ppd_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.effective_make_and_model {
            self.visit(&mut d, "effective_make_and_model", Self::to_value_string(v));
        }
        if let Some(v) = &proto.autoconf {
            self.visit(&mut d, "autoconf", Self::to_value_bool(*v));
        }
        d
    }
    fn value_printer_ppd_reference(
        &self,
        proto: &chromium_proto::components::sync::protocol::printer_specifics::PrinterPPDReference,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_printer_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::printer_specifics::PrinterSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.id {
            self.visit(&mut d, "id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.display_name {
            self.visit(&mut d, "display_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.description {
            self.visit(&mut d, "description", Self::to_value_string(v));
        }
        if let Some(v) = &proto.manufacturer {
            self.visit(&mut d, "manufacturer", Self::to_value_string(v));
        }
        if let Some(v) = &proto.model {
            self.visit(&mut d, "model", Self::to_value_string(v));
        }
        if let Some(v) = &proto.uri {
            self.visit(&mut d, "uri", Self::to_value_string(v));
        }
        if let Some(v) = &proto.uuid {
            self.visit(&mut d, "uuid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.ppd_reference {
            self.visit(&mut d, "ppd_reference", self.to_value(v));
        }
        if let Some(v) = &proto.make_and_model {
            self.visit(&mut d, "make_and_model", Self::to_value_string(v));
        }
        d
    }
    fn value_printer_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::printer_specifics::PrinterSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_printers_authorization_server_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::printers_authorization_server_specifics::PrintersAuthorizationServerSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.uri {
            self.visit(&mut d, "uri", Self::to_value_string(v));
        }
        d
    }
    fn value_printers_authorization_server_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::printers_authorization_server_specifics::PrintersAuthorizationServerSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_priority_preference_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::priority_preference_specifics::PriorityPreferenceSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.preference {
            self.visit(&mut d, "preference", self.to_value(v));
        }
        d
    }
    fn value_priority_preference_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::priority_preference_specifics::PriorityPreferenceSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_product_comparison(
        &self,
        proto: &chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparison,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.name {
            self.visit(&mut d, "name", Self::to_value_string(v));
        }
        d
    }
    fn value_product_comparison(
        &self,
        proto: &chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparison,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_product_comparison_item(
        &self,
        proto: &chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparisonItem,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.product_comparison_uuid {
            self.visit(&mut d, "product_comparison_uuid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.unique_position {
            self.visit(&mut d, "unique_position", self.to_value(v));
        }
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        d
    }
    fn value_product_comparison_item(
        &self,
        proto: &chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparisonItem,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_product_comparison_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparisonSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.uuid {
            self.visit(&mut d, "uuid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.creation_time_unix_epoch_millis {
            self.visit(
                &mut d,
                "creation_time_unix_epoch_millis",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.update_time_unix_epoch_millis {
            self.visit(
                &mut d,
                "update_time_unix_epoch_millis",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.name {
            self.visit(&mut d, "name", Self::to_value_string(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.data, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "data", list);
        }
        if let Some(chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparisonSpecifics_EntityOneof::ProductComparison(v)) = &proto.entity { self.visit(&mut d, "product_comparison", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparisonSpecifics_EntityOneof::ProductComparisonItem(v)) = &proto.entity { self.visit(&mut d, "product_comparison_item", self.to_value(v)); }
        d
    }
    fn value_product_comparison_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparisonSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_push_notification_message(
        &self,
        proto: &chromium_proto::components::sync::protocol::unencrypted_sharing_message::PushNotificationMessage,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.text {
            self.visit(&mut d, "text", Self::to_value_string(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.icon, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "icon", list);
        }
        if let Some(v) = &proto.favicon {
            self.visit(&mut d, "favicon", self.to_value(v));
        }
        if let Some(v) = &proto.destination_url {
            self.visit(&mut d, "destination_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.placeholder_title {
            self.visit(&mut d, "placeholder_title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.placeholder_body {
            self.visit(&mut d, "placeholder_body", Self::to_value_string(v));
        }
        if let Some(v) = &proto.push_notification_client_id {
            self.visit(
                &mut d,
                "push_notification_client_id",
                Self::to_value_string(v),
            );
        }
        d
    }
    fn value_push_notification_message(
        &self,
        proto: &chromium_proto::components::sync::protocol::unencrypted_sharing_message::PushNotificationMessage,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_push_notification_message_image(
        &self,
        proto: &chromium_proto::components::sync::protocol::unencrypted_sharing_message::PushNotificationMessage_Image,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.alt_text {
            self.visit(&mut d, "alt_text", Self::to_value_string(v));
        }
        d
    }
    fn value_push_notification_message_image(
        &self,
        proto: &chromium_proto::components::sync::protocol::unencrypted_sharing_message::PushNotificationMessage_Image,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_reading_list_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::reading_list_specifics::ReadingListSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.entry_id {
            self.visit(&mut d, "entry_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.creation_time_us {
            self.visit(&mut d, "creation_time_us", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.update_time_us {
            self.visit(&mut d, "update_time_us", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.status {
            self.visit(&mut d, "status", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.first_read_time_us {
            self.visit(&mut d, "first_read_time_us", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.update_title_time_us {
            self.visit(&mut d, "update_title_time_us", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.estimated_read_time_seconds {
            self.visit(
                &mut d,
                "estimated_read_time_seconds",
                Self::to_value_int32(*v),
            );
        }
        d
    }
    fn value_reading_list_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::reading_list_specifics::ReadingListSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_redress_number(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::RedressNumber,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.masked_number {
            self.visit(&mut d, "masked_number", Self::to_value_string(v));
        }
        if let Some(v) = &proto.owner_name {
            self.visit(&mut d, "owner_name", Self::to_value_string(v));
        }
        d
    }
    fn value_redress_number(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::RedressNumber,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_replaced_navigation(
        &self,
        proto: &chromium_proto::components::sync::protocol::tab_navigation::ReplacedNavigation,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.first_committed_url {
            self.visit(&mut d, "first_committed_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.first_timestamp_msec {
            self.visit(&mut d, "first_timestamp_msec", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.first_page_transition {
            self.visit(&mut d, "first_page_transition", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_replaced_navigation(
        &self,
        proto: &chromium_proto::components::sync::protocol::tab_navigation::ReplacedNavigation,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_saved_tab_group(
        &self,
        proto: &chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroup,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.position {
            self.visit(&mut d, "position", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.color {
            self.visit(&mut d, "color", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.pinned_position {
            self.visit(&mut d, "pinned_position", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.bookmark_node_id {
            self.visit(&mut d, "bookmark_node_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.projects_position {
            self.visit(&mut d, "projects_position", Self::to_value_int64(*v));
        }
        d
    }
    fn value_saved_tab_group(
        &self,
        proto: &chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroup,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_saved_tab_group_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroupSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.guid {
            self.visit(&mut d, "guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.creation_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "creation_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.update_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "update_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroupSpecifics_EntityOneof::Group(v)) = &proto.entity { self.visit(&mut d, "group", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroupSpecifics_EntityOneof::Tab(v)) = &proto.entity { self.visit(&mut d, "tab", self.to_value(v)); }
        if let Some(v) = &proto.attribution_metadata {
            self.visit(&mut d, "attribution_metadata", self.to_value(v));
        }
        d
    }
    fn value_saved_tab_group_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroupSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_saved_tab_group_tab(
        &self,
        proto: &chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroupTab,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.position {
            self.visit(&mut d, "position", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.group_guid {
            self.visit(&mut d, "group_guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        d
    }
    fn value_saved_tab_group_tab(
        &self,
        proto: &chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroupTab,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_scroll_position(
        &self,
        proto: &chromium_proto::components::sync::protocol::send_tab_to_self_specifics::ScrollPosition,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.text_fragment {
            self.visit(&mut d, "text_fragment", self.to_value(v));
        }
        d
    }
    fn value_scroll_position(
        &self,
        proto: &chromium_proto::components::sync::protocol::send_tab_to_self_specifics::ScrollPosition,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_search_engine_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::search_engine_specifics::SearchEngineSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.short_name {
            self.visit(&mut d, "short_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.keyword {
            self.visit(&mut d, "keyword", Self::to_value_string(v));
        }
        if let Some(v) = &proto.favicon_url {
            self.visit(&mut d, "favicon_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.safe_for_autoreplace {
            self.visit(&mut d, "safe_for_autoreplace", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.originating_url {
            self.visit(&mut d, "originating_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.date_created {
            self.visit(&mut d, "date_created", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.input_encodings {
            self.visit(&mut d, "input_encodings", Self::to_value_string(v));
        }
        if let Some(v) = &proto.suggestions_url {
            self.visit(&mut d, "suggestions_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.prepopulate_id {
            self.visit(&mut d, "prepopulate_id", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.autogenerate_keyword {
            self.visit(&mut d, "autogenerate_keyword", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.last_modified {
            self.visit(&mut d, "last_modified", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.sync_guid {
            self.visit(&mut d, "sync_guid", Self::to_value_string(v));
        }
        if let Some(list) =
            Self::visit_repeated(&proto.alternate_urls, |e| Self::to_value_string(e))
        {
            Self::visit_impl(&mut d, "alternate_urls", list);
        }
        if let Some(v) = &proto.image_url {
            self.visit(&mut d, "image_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.search_url_post_params {
            self.visit(&mut d, "search_url_post_params", Self::to_value_string(v));
        }
        if let Some(v) = &proto.suggestions_url_post_params {
            self.visit(
                &mut d,
                "suggestions_url_post_params",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.image_url_post_params {
            self.visit(&mut d, "image_url_post_params", Self::to_value_string(v));
        }
        if let Some(v) = &proto.new_tab_url {
            self.visit(&mut d, "new_tab_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.is_active {
            self.visit(&mut d, "is_active", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.starter_pack_id {
            self.visit(&mut d, "starter_pack_id", Self::to_value_int32(*v));
        }
        d
    }
    fn value_search_engine_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::search_engine_specifics::SearchEngineSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_security_event_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::security_event_specifics::SecurityEventSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(chromium_proto::components::sync::protocol::security_event_specifics::SecurityEventSpecifics_EventOneof::GaiaPasswordReuseEvent(v)) = &proto.event { self.visit(&mut d, "gaia_password_reuse_event", self.to_value(v)); }
        if let Some(v) = &proto.event_time_usec {
            self.visit(&mut d, "event_time_usec", Self::to_value_int64(*v));
        }
        d
    }
    fn value_security_event_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::security_event_specifics::SecurityEventSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_send_tab_to_self_push(
        &self,
        proto: &chromium_proto::components::sync::protocol::unencrypted_sharing_message::SendTabToSelfPush,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.text {
            self.visit(&mut d, "text", Self::to_value_string(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.icon, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "icon", list);
        }
        if let Some(v) = &proto.favicon {
            self.visit(&mut d, "favicon", self.to_value(v));
        }
        if let Some(v) = &proto.destination_url {
            self.visit(&mut d, "destination_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.placeholder_title {
            self.visit(&mut d, "placeholder_title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.placeholder_body {
            self.visit(&mut d, "placeholder_body", Self::to_value_string(v));
        }
        if let Some(v) = &proto.entry_unique_guid {
            self.visit(&mut d, "entry_unique_guid", Self::to_value_string(v));
        }
        d
    }
    fn value_send_tab_to_self_push(
        &self,
        proto: &chromium_proto::components::sync::protocol::unencrypted_sharing_message::SendTabToSelfPush,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_send_tab_to_self_push_image(
        &self,
        proto: &chromium_proto::components::sync::protocol::unencrypted_sharing_message::SendTabToSelfPush_Image,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.alt_text {
            self.visit(&mut d, "alt_text", Self::to_value_string(v));
        }
        d
    }
    fn value_send_tab_to_self_push_image(
        &self,
        proto: &chromium_proto::components::sync::protocol::unencrypted_sharing_message::SendTabToSelfPush_Image,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_send_tab_to_self_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::send_tab_to_self_specifics::SendTabToSelfSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.guid {
            self.visit(&mut d, "guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.shared_time_usec {
            self.visit(&mut d, "shared_time_usec", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.device_name {
            self.visit(&mut d, "device_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.target_device_sync_cache_guid {
            self.visit(
                &mut d,
                "target_device_sync_cache_guid",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.opened {
            self.visit(&mut d, "opened", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.notification_dismissed {
            self.visit(&mut d, "notification_dismissed", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.page_context {
            self.visit(&mut d, "page_context", self.to_value(v));
        }
        if let Some(v) = &proto.encrypted_page_context {
            self.visit(&mut d, "encrypted_page_context", self.to_value(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.navigation, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "navigation", list);
        }
        if let Some(v) = &proto.current_navigation_index {
            self.visit(&mut d, "current_navigation_index", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.received_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "received_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.opened_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "opened_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.activated_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "activated_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        d
    }
    fn value_send_tab_to_self_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::send_tab_to_self_specifics::SendTabToSelfSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_session_header(
        &self,
        proto: &chromium_proto::components::sync::protocol::session_specifics::SessionHeader,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.session_start_time_unix_epoch_millis {
            self.visit(
                &mut d,
                "session_start_time_unix_epoch_millis",
                Self::to_value_int64(*v),
            );
        }
        if let Some(list) = Self::visit_repeated(&proto.window, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "window", list);
        }
        if let Some(v) = &proto.client_name {
            self.visit(&mut d, "client_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.device_type {
            self.visit(&mut d, "device_type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.device_form_factor {
            self.visit(&mut d, "device_form_factor", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_session_header(
        &self,
        proto: &chromium_proto::components::sync::protocol::session_specifics::SessionHeader,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_session_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::session_specifics::SessionSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.session_tag {
            self.visit(&mut d, "session_tag", Self::to_value_string(v));
        }
        if let Some(chromium_proto::components::sync::protocol::session_specifics::SessionSpecifics_ContentOneof::Header(v)) = &proto.content { self.visit(&mut d, "header", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::session_specifics::SessionSpecifics_ContentOneof::Tab(v)) = &proto.content { self.visit(&mut d, "tab", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::session_specifics::SessionSpecifics_ContentOneof::TabScreenshot(v)) = &proto.content { self.visit(&mut d, "tab_screenshot", self.to_value(v)); }
        if let Some(v) = &proto.tab_node_id {
            self.visit(&mut d, "tab_node_id", Self::to_value_int32(*v));
        }
        d
    }
    fn value_session_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::session_specifics::SessionSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_session_tab(
        &self,
        proto: &chromium_proto::components::sync::protocol::session_specifics::SessionTab,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.tab_id {
            self.visit(&mut d, "tab_id", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.window_id {
            self.visit(&mut d, "window_id", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.tab_visual_index {
            self.visit(&mut d, "tab_visual_index", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.current_navigation_index {
            self.visit(&mut d, "current_navigation_index", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.pinned {
            self.visit(&mut d, "pinned", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.extension_app_id {
            self.visit(&mut d, "extension_app_id", Self::to_value_string(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.navigation, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "navigation", list);
        }
        if let Some(v) = &proto.favicon {
            self.visit(&mut d, "favicon", Self::visit_bytes(v));
        }
        if let Some(v) = &proto.favicon_type {
            self.visit(&mut d, "favicon_type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.favicon_source {
            self.visit(&mut d, "favicon_source", Self::to_value_string(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.variation_id, |e| Self::to_value_uint64(*e))
        {
            Self::visit_impl(&mut d, "variation_id", list);
        }
        if let Some(v) = &proto.browser_type {
            self.visit(&mut d, "browser_type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.last_active_time_unix_epoch_millis {
            self.visit(
                &mut d,
                "last_active_time_unix_epoch_millis",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.saved_tab_guid {
            self.visit(&mut d, "saved_tab_guid", Self::to_value_string(v));
        }
        d
    }
    fn value_session_tab(
        &self,
        proto: &chromium_proto::components::sync::protocol::session_specifics::SessionTab,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_session_tab_screenshot(
        &self,
        proto: &chromium_proto::components::sync::protocol::session_specifics::SessionTabScreenshot,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.screenshot_data {
            self.visit(&mut d, "screenshot_data", Self::visit_bytes(v));
        }
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.timestamp_unix_epoch_millis {
            self.visit(
                &mut d,
                "timestamp_unix_epoch_millis",
                Self::to_value_int64(*v),
            );
        }
        d
    }
    fn value_session_tab_screenshot(
        &self,
        proto: &chromium_proto::components::sync::protocol::session_specifics::SessionTabScreenshot,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_session_window(
        &self,
        proto: &chromium_proto::components::sync::protocol::session_specifics::SessionWindow,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.window_id {
            self.visit(&mut d, "window_id", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.selected_tab_index {
            self.visit(&mut d, "selected_tab_index", Self::to_value_int32(*v));
        }
        if let Some(list) = Self::visit_repeated(&proto.tab, |e| Self::to_value_int32(*e)) {
            Self::visit_impl(&mut d, "tab", list);
        }
        if let Some(v) = &proto.browser_type {
            self.visit(&mut d, "browser_type", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_session_window(
        &self,
        proto: &chromium_proto::components::sync::protocol::session_specifics::SessionWindow,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_shared_comment_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::SharedCommentSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.uuid {
            self.visit(&mut d, "uuid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.context_id {
            self.visit(&mut d, "context_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.proto_version {
            self.visit(&mut d, "proto_version", Self::to_value_int64(*v));
        }
        if let Some(chromium_proto::components::sync::protocol::shared_comment_specifics::SharedCommentSpecifics_EntityOneof::Comment(v)) = &proto.entity { self.visit(&mut d, "comment", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::shared_comment_specifics::SharedCommentSpecifics_EntityOneof::SharedUrlContext(v)) = &proto.entity { self.visit(&mut d, "shared_url_context", self.to_value(v)); }
        d
    }
    fn value_shared_comment_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::SharedCommentSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_shared_tab(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTab,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.shared_tab_group_guid {
            self.visit(&mut d, "shared_tab_group_guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.unique_position {
            self.visit(&mut d, "unique_position", self.to_value(v));
        }
        d
    }
    fn value_shared_tab(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTab,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_shared_tab_details(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabDetails,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.shared_tab_group_guid {
            self.visit(&mut d, "shared_tab_group_guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.last_seen_timestamp_windows_epoch {
            self.visit(
                &mut d,
                "last_seen_timestamp_windows_epoch",
                Self::to_value_int64(*v),
            );
        }
        d
    }
    fn value_shared_tab_details(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabDetails,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_shared_tab_group(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTabGroup,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.color {
            self.visit(&mut d, "color", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.originating_tab_group_guid {
            self.visit(
                &mut d,
                "originating_tab_group_guid",
                Self::to_value_string(v),
            );
        }
        d
    }
    fn value_shared_tab_group(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTabGroup,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_shared_tab_group_account_data_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabGroupAccountDataSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.guid {
            self.visit(&mut d, "guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.collaboration_id {
            self.visit(&mut d, "collaboration_id", Self::to_value_string(v));
        }
        if let Some(chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabGroupAccountDataSpecifics_EntityOneof::SharedTabDetails(v)) = &proto.entity { self.visit(&mut d, "shared_tab_details", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabGroupAccountDataSpecifics_EntityOneof::SharedTabGroupDetails(v)) = &proto.entity { self.visit(&mut d, "shared_tab_group_details", self.to_value(v)); }
        if let Some(v) = &proto.update_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "update_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        d
    }
    fn value_shared_tab_group_account_data_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabGroupAccountDataSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_shared_tab_group_data_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTabGroupDataSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.guid {
            self.visit(&mut d, "guid", Self::to_value_string(v));
        }
        if let Some(chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTabGroupDataSpecifics_EntityOneof::TabGroup(v)) = &proto.entity { self.visit(&mut d, "tab_group", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTabGroupDataSpecifics_EntityOneof::Tab(v)) = &proto.entity { self.visit(&mut d, "tab", self.to_value(v)); }
        if let Some(v) = &proto.update_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "update_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        d
    }
    fn value_shared_tab_group_data_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTabGroupDataSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_shared_tab_group_details(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabGroupDetails,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.pinned_position {
            self.visit(&mut d, "pinned_position", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.projects_position {
            self.visit(&mut d, "projects_position", Self::to_value_int64(*v));
        }
        d
    }
    fn value_shared_tab_group_details(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabGroupDetails,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_shared_url_context(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::SharedUrlContext,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) = Self::visit_repeated(&proto.representations, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "representations", list);
        }
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        d
    }
    fn value_shared_url_context(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::SharedUrlContext,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_shared_url_context_url_representation(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::SharedUrlContext_UrlRepresentation,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.source {
            self.visit(&mut d, "source", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.value {
            self.visit(&mut d, "value", Self::to_value_string(v));
        }
        if let Some(v) = &proto.version {
            self.visit(&mut d, "version", Self::to_value_string(v));
        }
        d
    }
    fn value_shared_url_context_url_representation(
        &self,
        proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::SharedUrlContext_UrlRepresentation,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_sharing_message_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.message_id {
            self.visit(&mut d, "message_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.channel_configuration {
            self.visit(&mut d, "channel_configuration", self.to_value(v));
        }
        if let Some(v) = &proto.payload {
            self.visit(&mut d, "payload", Self::visit_bytes(v));
        }
        if let Some(v) = &proto.unencrypted_payload {
            self.visit(&mut d, "unencrypted_payload", self.to_value(v));
        }
        d
    }
    fn value_sharing_message_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_sharing_message_specifics_channel_configuration(
        &self,
        proto: &chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration_ChannelConfigurationOneof::Fcm(v)) = &proto.channel_configuration { self.visit(&mut d, "fcm", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration_ChannelConfigurationOneof::Server(v)) = &proto.channel_configuration { self.visit(&mut d, "server", Self::visit_bytes(v)); }
        if let Some(chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration_ChannelConfigurationOneof::Chime(v)) = &proto.channel_configuration { self.visit(&mut d, "chime", self.to_value(v)); }
        d
    }
    fn value_sharing_message_specifics_channel_configuration(
        &self,
        proto: &chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_sharing_message_specifics_channel_configuration_chime_channel_configuration(
        &self,
        proto: &chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration_ChimeChannelConfiguration,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.device_token {
            self.visit(&mut d, "device_token", Self::visit_bytes(v));
        }
        if let Some(v) = &proto.channel_type {
            self.visit(&mut d, "channel_type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.type_id {
            self.visit(&mut d, "type_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.representative_target_id {
            self.visit(&mut d, "representative_target_id", Self::to_value_string(v));
        }
        d
    }
    fn value_sharing_message_specifics_channel_configuration_chime_channel_configuration(
        &self,
        proto: &chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration_ChimeChannelConfiguration,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_sharing_message_specifics_channel_configuration_fcm_channel_configuration(
        &self,
        proto: &chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration_FCMChannelConfiguration,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.token {
            self.visit(&mut d, "token", Self::to_value_string(v));
        }
        if let Some(v) = &proto.ttl {
            self.visit(&mut d, "ttl", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.priority {
            self.visit(&mut d, "priority", Self::to_value_int32(*v));
        }
        d
    }
    fn value_sharing_message_specifics_channel_configuration_fcm_channel_configuration(
        &self,
        proto: &chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration_FCMChannelConfiguration,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_sharing_specific_fields(
        &self,
        proto: &chromium_proto::components::sync::protocol::device_info_specifics::SharingSpecificFields,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) =
            Self::visit_repeated(&proto.enabled_features, |e| Self::to_value_int32(e.0))
        {
            Self::visit_impl(&mut d, "enabled_features", list);
        }
        if let Some(v) = &proto.sender_id_fcm_token_v2 {
            self.visit(&mut d, "sender_id_fcm_token_v2", Self::to_value_string(v));
        }
        if let Some(v) = &proto.sender_id_p256dh_v2 {
            self.visit(&mut d, "sender_id_p256dh_v2", Self::visit_bytes(v));
        }
        if let Some(v) = &proto.sender_id_auth_secret_v2 {
            self.visit(
                &mut d,
                "sender_id_auth_secret_v2",
                Self::visit_secret(v.len()),
            );
        }
        if let Some(v) = &proto.chime_representative_target_id {
            self.visit(
                &mut d,
                "chime_representative_target_id",
                Self::to_value_string(v),
            );
        }
        d
    }
    fn value_sharing_specific_fields(
        &self,
        proto: &chromium_proto::components::sync::protocol::device_info_specifics::SharingSpecificFields,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_shipment(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::Shipment,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.tracking_number {
            self.visit(&mut d, "tracking_number", Self::to_value_string(v));
        }
        if let Some(v) = &proto.delivery_zip_code {
            self.visit(&mut d, "delivery_zip_code", Self::to_value_string(v));
        }
        if let Some(v) = &proto.shipping_date {
            self.visit(&mut d, "shipping_date", self.to_value(v));
        }
        if let Some(v) = &proto.carrier_name {
            self.visit(&mut d, "carrier_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.carrier_domain {
            self.visit(&mut d, "carrier_domain", Self::to_value_string(v));
        }
        if let Some(v) = &proto.merchant_name {
            self.visit(&mut d, "merchant_name", Self::to_value_string(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.product_names, |e| Self::to_value_string(e))
        {
            Self::visit_impl(&mut d, "product_names", list);
        }
        d
    }
    fn value_shipment(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::Shipment,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_simple_skill(
        &self,
        proto: &chromium_proto::components::sync::protocol::skill_specifics::SimpleSkill,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.prompt {
            self.visit(&mut d, "prompt", Self::to_value_string(v));
        }
        if let Some(v) = &proto.description {
            self.visit(&mut d, "description", Self::to_value_string(v));
        }
        d
    }
    fn value_simple_skill(
        &self,
        proto: &chromium_proto::components::sync::protocol::skill_specifics::SimpleSkill,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_skill_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::skill_specifics::SkillSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.guid {
            self.visit(&mut d, "guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.name {
            self.visit(&mut d, "name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.icon {
            self.visit(&mut d, "icon", Self::to_value_string(v));
        }
        if let Some(v) = &proto.simple_skill {
            self.visit(&mut d, "simple_skill", self.to_value(v));
        }
        if let Some(v) = &proto.creation_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "creation_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.last_update_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "last_update_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.schema_version {
            self.visit(&mut d, "schema_version", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.skill_source {
            self.visit(&mut d, "skill_source", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.source_skill_id {
            self.visit(&mut d, "source_skill_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.enabled {
            self.visit(&mut d, "enabled", Self::to_value_bool(*v));
        }
        d
    }
    fn value_skill_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::skill_specifics::SkillSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_sync_cycle_completed_event_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::client_debug_info::SyncCycleCompletedEventInfo,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.num_server_conflicts {
            self.visit(&mut d, "num_server_conflicts", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.num_updates_downloaded {
            self.visit(&mut d, "num_updates_downloaded", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.caller_info {
            self.visit(&mut d, "caller_info", self.to_value(v));
        }
        if let Some(v) = &proto.get_updates_origin {
            self.visit(&mut d, "get_updates_origin", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_sync_cycle_completed_event_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::client_debug_info::SyncCycleCompletedEventInfo,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_sync_entity(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync_entity::SyncEntity,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.id_string {
            self.visit(&mut d, "id_string", Self::to_value_string(v));
        }
        if let Some(v) = &proto.parent_id_string {
            self.visit(&mut d, "parent_id_string", Self::to_value_string(v));
        }
        if let Some(v) = &proto.version {
            self.visit(&mut d, "version", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.mtime {
            self.visit(&mut d, "mtime", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.ctime {
            self.visit(&mut d, "ctime", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.name {
            self.visit(&mut d, "name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.non_unique_name {
            self.visit(&mut d, "non_unique_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.server_defined_unique_tag {
            self.visit(
                &mut d,
                "server_defined_unique_tag",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.unique_position {
            self.visit(&mut d, "unique_position", self.to_value(v));
        }
        if let Some(v) = &proto.deleted {
            self.visit(&mut d, "deleted", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.originator_cache_guid {
            self.visit(&mut d, "originator_cache_guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.originator_client_item_id {
            self.visit(
                &mut d,
                "originator_client_item_id",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.specifics {
            self.visit_entity_specifics(&mut d, "specifics", || self.to_value(v));
        }
        if let Some(v) = &proto.folder {
            self.visit(&mut d, "folder", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.client_tag_hash {
            self.visit(&mut d, "client_tag_hash", Self::to_value_string(v));
        }
        if let Some(v) = &proto.collaboration {
            self.visit(&mut d, "collaboration", self.to_value(v));
        }
        if let Some(v) = &proto.deletion_origin {
            self.visit(&mut d, "deletion_origin", self.to_value(v));
        }
        if let Some(v) = &proto.attachment {
            self.visit(&mut d, "attachment", self.to_value(v));
        }
        d
    }
    fn value_sync_entity(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync_entity::SyncEntity,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_sync_entity_collaboration_metadata(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync_entity::SyncEntity_CollaborationMetadata,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.collaboration_id {
            self.visit(&mut d, "collaboration_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.creation_attribution {
            self.visit(&mut d, "creation_attribution", self.to_value(v));
        }
        if let Some(v) = &proto.last_update_attribution {
            self.visit(&mut d, "last_update_attribution", self.to_value(v));
        }
        if let Some(list) =
            Self::visit_repeated(&proto.per_field_attributions, |e| self.to_value(e))
        {
            Self::visit_impl(&mut d, "per_field_attributions", list);
        }
        d
    }
    fn value_sync_entity_collaboration_metadata(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync_entity::SyncEntity_CollaborationMetadata,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_sync_entity_collaboration_metadata_attribution(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync_entity::SyncEntity_CollaborationMetadata_Attribution,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.obfuscated_gaia_id {
            self.visit(&mut d, "obfuscated_gaia_id", Self::to_value_string(v));
        }
        d
    }
    fn value_sync_entity_collaboration_metadata_attribution(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync_entity::SyncEntity_CollaborationMetadata_Attribution,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_sync_entity_collaboration_metadata_per_field_attribution(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync_entity::SyncEntity_CollaborationMetadata_PerFieldAttribution,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.attribution_name {
            self.visit(&mut d, "attribution_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.last_update_obfuscated_gaia_id {
            self.visit(
                &mut d,
                "last_update_obfuscated_gaia_id",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.mtime {
            self.visit(&mut d, "mtime", Self::to_value_int64(*v));
        }
        d
    }
    fn value_sync_entity_collaboration_metadata_per_field_attribution(
        &self,
        proto: &chromium_proto::components::sync::protocol::sync_entity::SyncEntity_CollaborationMetadata_PerFieldAttribution,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_tab_navigation(
        &self,
        proto: &chromium_proto::components::sync::protocol::tab_navigation::TabNavigation,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.virtual_url {
            self.visit(&mut d, "virtual_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.referrer {
            self.visit(&mut d, "referrer", Self::to_value_string(v));
        }
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.page_transition {
            self.visit(&mut d, "page_transition", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.redirect_type {
            self.visit(&mut d, "redirect_type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.unique_id {
            self.visit(&mut d, "unique_id", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.timestamp_msec {
            self.visit(&mut d, "timestamp_msec", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.navigation_forward_back {
            self.visit(&mut d, "navigation_forward_back", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.navigation_from_address_bar {
            self.visit(
                &mut d,
                "navigation_from_address_bar",
                Self::to_value_bool(*v),
            );
        }
        if let Some(v) = &proto.navigation_home_page {
            self.visit(&mut d, "navigation_home_page", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.global_id {
            self.visit(&mut d, "global_id", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.favicon_url {
            self.visit(&mut d, "favicon_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.blocked_state {
            self.visit(&mut d, "blocked_state", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.http_status_code {
            self.visit(&mut d, "http_status_code", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.obsolete_referrer_policy {
            self.visit(&mut d, "obsolete_referrer_policy", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.is_restored {
            self.visit(&mut d, "is_restored", Self::to_value_bool(*v));
        }
        if let Some(list) = Self::visit_repeated(&proto.navigation_redirect, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "navigation_redirect", list);
        }
        if let Some(v) = &proto.last_navigation_redirect_url {
            self.visit(
                &mut d,
                "last_navigation_redirect_url",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.correct_referrer_policy {
            self.visit(&mut d, "correct_referrer_policy", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.page_language {
            self.visit(&mut d, "page_language", Self::to_value_string(v));
        }
        if let Some(v) = &proto.password_state {
            self.visit(&mut d, "password_state", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.task_id {
            self.visit(&mut d, "task_id", Self::to_value_int64(*v));
        }
        if let Some(list) =
            Self::visit_repeated(&proto.ancestor_task_id, |e| Self::to_value_int64(*e))
        {
            Self::visit_impl(&mut d, "ancestor_task_id", list);
        }
        if let Some(v) = &proto.replaced_navigation {
            self.visit(&mut d, "replaced_navigation", self.to_value(v));
        }
        d
    }
    fn value_tab_navigation(
        &self,
        proto: &chromium_proto::components::sync::protocol::tab_navigation::TabNavigation,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_text_fragment_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::send_tab_to_self_specifics::TextFragmentData,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.text_start {
            self.visit(&mut d, "text_start", Self::to_value_string(v));
        }
        if let Some(v) = &proto.text_end {
            self.visit(&mut d, "text_end", Self::to_value_string(v));
        }
        if let Some(v) = &proto.prefix {
            self.visit(&mut d, "prefix", Self::to_value_string(v));
        }
        if let Some(v) = &proto.suffix {
            self.visit(&mut d, "suffix", Self::to_value_string(v));
        }
        d
    }
    fn value_text_fragment_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::send_tab_to_self_specifics::TextFragmentData,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_theme_android_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::theme_android_specifics::ThemeAndroidSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.use_custom_theme {
            self.visit(&mut d, "use_custom_theme", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.ntp_background {
            self.visit(&mut d, "ntp_background", self.to_value(v));
        }
        if let Some(v) = &proto.user_color_theme {
            self.visit(&mut d, "user_color_theme", self.to_value(v));
        }
        if let Some(v) = &proto.chrome_color_info {
            self.visit(&mut d, "chrome_color_info", self.to_value(v));
        }
        d
    }
    fn value_theme_android_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::theme_android_specifics::ThemeAndroidSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_theme_ios_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::theme_ios_specifics::ThemeIosSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.user_color_theme {
            self.visit(&mut d, "user_color_theme", self.to_value(v));
        }
        if let Some(v) = &proto.ntp_background {
            self.visit(&mut d, "ntp_background", self.to_value(v));
        }
        d
    }
    fn value_theme_ios_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::theme_ios_specifics::ThemeIosSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_theme_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.use_custom_theme {
            self.visit(&mut d, "use_custom_theme", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.use_system_theme_by_default {
            self.visit(
                &mut d,
                "use_system_theme_by_default",
                Self::to_value_bool(*v),
            );
        }
        if let Some(v) = &proto.custom_theme_name {
            self.visit(&mut d, "custom_theme_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.custom_theme_id {
            self.visit(&mut d, "custom_theme_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.custom_theme_update_url {
            self.visit(&mut d, "custom_theme_update_url", Self::to_value_string(v));
        }
        if let Some(chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics_ColorOneof::AutogeneratedColorTheme(v)) = &proto.color { self.visit(&mut d, "autogenerated_color_theme", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics_ColorOneof::UserColorTheme(v)) = &proto.color { self.visit(&mut d, "user_color_theme", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics_ColorOneof::GrayscaleThemeEnabled(v)) = &proto.color { self.visit(&mut d, "grayscale_theme_enabled", self.to_value(v)); }
        if let Some(v) = &proto.browser_color_scheme {
            self.visit(&mut d, "browser_color_scheme", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.ntp_background {
            self.visit(&mut d, "ntp_background", self.to_value(v));
        }
        d
    }
    fn value_theme_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_theme_specifics_autogenerated_color_theme(
        &self,
        proto: &chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics_AutogeneratedColorTheme,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.color {
            self.visit(&mut d, "color", Self::to_value_uint32(*v));
        }
        d
    }
    fn value_theme_specifics_autogenerated_color_theme(
        &self,
        proto: &chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics_AutogeneratedColorTheme,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_theme_specifics_empty(
        &self,
        _proto: &chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics_Empty,
    ) -> Dict {
        Dict::new()
    }
    fn value_theme_specifics_empty(
        &self,
        proto: &chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics_Empty,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_time_range_directive(
        &self,
        proto: &chromium_proto::components::sync::protocol::history_delete_directive_specifics::TimeRangeDirective,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.start_time_usec {
            self.visit(&mut d, "start_time_usec", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.end_time_usec {
            self.visit(&mut d, "end_time_usec", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.app_id {
            self.visit(&mut d, "app_id", Self::to_value_string(v));
        }
        d
    }
    fn value_time_range_directive(
        &self,
        proto: &chromium_proto::components::sync::protocol::history_delete_directive_specifics::TimeRangeDirective,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_transit_pass(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::TransitPass,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.agency_name {
            self.visit(&mut d, "agency_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.passenger_name {
            self.visit(&mut d, "passenger_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.transit_pass_number {
            self.visit(&mut d, "transit_pass_number", Self::to_value_string(v));
        }
        if let Some(v) = &proto.agency_logo_url {
            self.visit(&mut d, "agency_logo_url", Self::to_value_string(v));
        }
        if let Some(list) =
            Self::visit_repeated(&proto.agency_domains, |e| Self::to_value_string(e))
        {
            Self::visit_impl(&mut d, "agency_domains", list);
        }
        d
    }
    fn value_transit_pass(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::TransitPass,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_trusted_vault_auto_upgrade_experiment_group(
        &self,
        proto: &chromium_proto::components::sync::protocol::nigori_specifics::TrustedVaultAutoUpgradeExperimentGroup,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.cohort {
            self.visit(&mut d, "cohort", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.r#type {
            self.visit(&mut d, "type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.type_index {
            self.visit(&mut d, "type_index", Self::to_value_int32(*v));
        }
        d
    }
    fn value_trusted_vault_auto_upgrade_experiment_group(
        &self,
        proto: &chromium_proto::components::sync::protocol::nigori_specifics::TrustedVaultAutoUpgradeExperimentGroup,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_typed_url_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::typed_url_specifics::TypedUrlSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.hidden {
            self.visit(&mut d, "hidden", Self::to_value_bool(*v));
        }
        if let Some(list) = Self::visit_repeated(&proto.visits, |e| Self::to_value_int64(*e)) {
            Self::visit_impl(&mut d, "visits", list);
        }
        if let Some(list) =
            Self::visit_repeated(&proto.visit_transitions, |e| Self::to_value_int32(*e))
        {
            Self::visit_impl(&mut d, "visit_transitions", list);
        }
        d
    }
    fn value_typed_url_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::typed_url_specifics::TypedUrlSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_unencrypted_sharing_message(
        &self,
        proto: &chromium_proto::components::sync::protocol::unencrypted_sharing_message::UnencryptedSharingMessage,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.sender_guid {
            self.visit(&mut d, "sender_guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.sender_device_name {
            self.visit(&mut d, "sender_device_name", Self::to_value_string(v));
        }
        d
    }
    fn value_unencrypted_sharing_message(
        &self,
        proto: &chromium_proto::components::sync::protocol::unencrypted_sharing_message::UnencryptedSharingMessage,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_unique_position(
        &self,
        proto: &chromium_proto::components::sync::protocol::unique_position::UniquePosition,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.value {
            self.visit(&mut d, "value", Self::visit_bytes(v));
        }
        if let Some(v) = &proto.compressed_value {
            self.visit(&mut d, "compressed_value", Self::visit_bytes(v));
        }
        if let Some(v) = &proto.uncompressed_length {
            self.visit(&mut d, "uncompressed_length", Self::to_value_uint64(*v));
        }
        if let Some(v) = &proto.custom_compressed_v1 {
            self.visit(&mut d, "custom_compressed_v1", Self::visit_bytes(v));
        }
        d
    }
    fn value_unique_position(&self, proto: &UniquePosition) -> Value {
        Value::String(self.positions.to_debug_string(proto))
    }
    fn dict_url_directive(
        &self,
        proto: &chromium_proto::components::sync::protocol::history_delete_directive_specifics::UrlDirective,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.end_time_usec {
            self.visit(&mut d, "end_time_usec", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.app_id {
            self.visit(&mut d, "app_id", Self::to_value_string(v));
        }
        d
    }
    fn value_url_directive(
        &self,
        proto: &chromium_proto::components::sync::protocol::history_delete_directive_specifics::UrlDirective,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_url_resource(
        &self,
        proto: &chromium_proto::components::sync::protocol::contextual_task_specifics::UrlResource,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.task_guid {
            self.visit(&mut d, "task_guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        d
    }
    fn value_url_resource(
        &self,
        proto: &chromium_proto::components::sync::protocol::contextual_task_specifics::UrlResource,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_user_color_theme(
        &self,
        proto: &chromium_proto::components::sync::protocol::theme_types::UserColorTheme,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.color {
            self.visit(&mut d, "color", Self::to_value_uint32(*v));
        }
        if let Some(v) = &proto.browser_color_variant {
            self.visit(&mut d, "browser_color_variant", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_user_color_theme(
        &self,
        proto: &chromium_proto::components::sync::protocol::theme_types::UserColorTheme,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_user_consent_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.locale {
            self.visit(&mut d, "locale", Self::to_value_string(v));
        }
        if let Some(v) = &proto.client_consent_time_usec {
            self.visit(&mut d, "client_consent_time_usec", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.session_id {
            self.visit(&mut d, "session_id", self.to_value(v));
        }
        if let Some(v) = &proto.obfuscated_gaia_id {
            self.visit(&mut d, "obfuscated_gaia_id", Self::to_value_string(v));
        }
        if let Some(chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_ConsentOneof::SyncConsent(v)) = &proto.consent { self.visit(&mut d, "sync_consent", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_ConsentOneof::ArcBackupAndRestoreConsent(v)) = &proto.consent { self.visit(&mut d, "arc_backup_and_restore_consent", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_ConsentOneof::ArcLocationServiceConsent(v)) = &proto.consent { self.visit(&mut d, "arc_location_service_consent", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_ConsentOneof::ArcPlayTermsOfServiceConsent(v)) = &proto.consent { self.visit(&mut d, "arc_play_terms_of_service_consent", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_ConsentOneof::AssistantActivityControlConsent(v)) = &proto.consent { self.visit(&mut d, "assistant_activity_control_consent", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_ConsentOneof::AccountPasswordsConsent(v)) = &proto.consent { self.visit(&mut d, "account_passwords_consent", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_ConsentOneof::RecorderSpeakerLabelConsent(v)) = &proto.consent { self.visit(&mut d, "recorder_speaker_label_consent", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_ConsentOneof::WalletPrivatePassConsent(v)) = &proto.consent { self.visit(&mut d, "wallet_private_pass_consent", self.to_value(v)); }
        d
    }
    fn value_user_consent_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_user_consent_specifics_session_id(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_SessionId,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.most_significant_uuid_bits {
            self.visit(
                &mut d,
                "most_significant_uuid_bits",
                Self::to_value_uint64(*v),
            );
        }
        if let Some(v) = &proto.least_significant_uuid_bits {
            self.visit(
                &mut d,
                "least_significant_uuid_bits",
                Self::to_value_uint64(*v),
            );
        }
        d
    }
    fn value_user_consent_specifics_session_id(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_SessionId,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_user_consent_types_account_passwords_consent(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_AccountPasswordsConsent,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) =
            Self::visit_repeated(&proto.description_grd_ids, |e| Self::to_value_int32(*e))
        {
            Self::visit_impl(&mut d, "description_grd_ids", list);
        }
        if let Some(v) = &proto.confirmation_grd_id {
            self.visit(&mut d, "confirmation_grd_id", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.status {
            self.visit(&mut d, "status", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_user_consent_types_account_passwords_consent(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_AccountPasswordsConsent,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_user_consent_types_arc_backup_and_restore_consent(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_ArcBackupAndRestoreConsent,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) =
            Self::visit_repeated(&proto.description_grd_ids, |e| Self::to_value_int32(*e))
        {
            Self::visit_impl(&mut d, "description_grd_ids", list);
        }
        if let Some(v) = &proto.status {
            self.visit(&mut d, "status", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_user_consent_types_arc_backup_and_restore_consent(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_ArcBackupAndRestoreConsent,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_user_consent_types_arc_google_location_service_consent(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_ArcGoogleLocationServiceConsent,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) =
            Self::visit_repeated(&proto.description_grd_ids, |e| Self::to_value_int32(*e))
        {
            Self::visit_impl(&mut d, "description_grd_ids", list);
        }
        if let Some(v) = &proto.status {
            self.visit(&mut d, "status", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_user_consent_types_arc_google_location_service_consent(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_ArcGoogleLocationServiceConsent,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_user_consent_types_arc_play_terms_of_service_consent(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_ArcPlayTermsOfServiceConsent,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.play_terms_of_service_text_length {
            self.visit(
                &mut d,
                "play_terms_of_service_text_length",
                Self::to_value_int32(*v),
            );
        }
        if let Some(v) = &proto.play_terms_of_service_hash {
            self.visit(
                &mut d,
                "play_terms_of_service_hash",
                Self::to_value_string(&String::from_utf8_lossy(v)),
            );
        }
        if let Some(v) = &proto.confirmation_grd_id {
            self.visit(&mut d, "confirmation_grd_id", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.status {
            self.visit(&mut d, "status", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_user_consent_types_arc_play_terms_of_service_consent(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_ArcPlayTermsOfServiceConsent,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_user_consent_types_assistant_activity_control_consent(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_AssistantActivityControlConsent,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.ui_audit_key {
            self.visit(
                &mut d,
                "ui_audit_key",
                Self::to_value_string(&String::from_utf8_lossy(v)),
            );
        }
        if let Some(v) = &proto.status {
            self.visit(&mut d, "status", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.setting_type {
            self.visit(&mut d, "setting_type", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_user_consent_types_assistant_activity_control_consent(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_AssistantActivityControlConsent,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_user_consent_types_recorder_speaker_label_consent(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_RecorderSpeakerLabelConsent,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) =
            Self::visit_repeated(&proto.description_grd_ids, |e| Self::to_value_int32(*e))
        {
            Self::visit_impl(&mut d, "description_grd_ids", list);
        }
        if let Some(v) = &proto.confirmation_grd_id {
            self.visit(&mut d, "confirmation_grd_id", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.status {
            self.visit(&mut d, "status", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_user_consent_types_recorder_speaker_label_consent(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_RecorderSpeakerLabelConsent,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_user_consent_types_sync_consent(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_SyncConsent,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) =
            Self::visit_repeated(&proto.description_grd_ids, |e| Self::to_value_int32(*e))
        {
            Self::visit_impl(&mut d, "description_grd_ids", list);
        }
        if let Some(v) = &proto.confirmation_grd_id {
            self.visit(&mut d, "confirmation_grd_id", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.status {
            self.visit(&mut d, "status", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_user_consent_types_sync_consent(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_SyncConsent,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_user_consent_types_wallet_private_pass_consent(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_WalletPrivatePassConsent,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) =
            Self::visit_repeated(&proto.description_grd_ids, |e| Self::to_value_int32(*e))
        {
            Self::visit_impl(&mut d, "description_grd_ids", list);
        }
        if let Some(v) = &proto.confirmation_grd_id {
            self.visit(&mut d, "confirmation_grd_id", Self::to_value_int32(*v));
        }
        d
    }
    fn value_user_consent_types_wallet_private_pass_consent(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_WalletPrivatePassConsent,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_user_display_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::UserDisplayInfo,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.email {
            self.visit(&mut d, "email", Self::to_value_string(v));
        }
        if let Some(v) = &proto.display_name {
            self.visit(&mut d, "display_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.profile_image_url {
            self.visit(&mut d, "profile_image_url", Self::to_value_string(v));
        }
        d
    }
    fn value_user_display_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::UserDisplayInfo,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_user_event_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.event_time_usec {
            self.visit(&mut d, "event_time_usec", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.navigation_id {
            self.visit(&mut d, "navigation_id", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.session_id {
            self.visit(&mut d, "session_id", Self::to_value_uint64(*v));
        }
        if let Some(chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_EventOneof::TestEvent(v)) = &proto.event { self.visit(&mut d, "test_event", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_EventOneof::GaiaPasswordReuseEvent(v)) = &proto.event { self.visit(&mut d, "gaia_password_reuse_event", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_EventOneof::GaiaPasswordCapturedEvent(v)) = &proto.event { self.visit(&mut d, "gaia_password_captured_event", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_EventOneof::FlocIdComputedEvent(v)) = &proto.event { self.visit(&mut d, "floc_id_computed_event", self.to_value(v)); }
        d
    }
    fn value_user_event_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_user_event_specifics_floc_id_computed(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_FlocIdComputed,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.floc_id {
            self.visit(&mut d, "floc_id", Self::to_value_uint64(*v));
        }
        d
    }
    fn value_user_event_specifics_floc_id_computed(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_FlocIdComputed,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_user_event_specifics_gaia_password_captured(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_GaiaPasswordCaptured,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.event_trigger {
            self.visit(&mut d, "event_trigger", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_user_event_specifics_gaia_password_captured(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_GaiaPasswordCaptured,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_user_event_specifics_test(
        &self,
        _proto: &chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_Test,
    ) -> Dict {
        Dict::new()
    }
    fn value_user_event_specifics_test(
        &self,
        proto: &chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_Test,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_user_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::UserInfo,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.user_id {
            self.visit(&mut d, "user_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.user_display_info {
            self.visit(&mut d, "user_display_info", self.to_value(v));
        }
        if let Some(v) = &proto.cross_user_sharing_public_key {
            self.visit(&mut d, "cross_user_sharing_public_key", self.to_value(v));
        }
        d
    }
    fn value_user_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::UserInfo,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_vehicle_registration(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::VehicleRegistration,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.vehicle_make {
            self.visit(&mut d, "vehicle_make", Self::to_value_string(v));
        }
        if let Some(v) = &proto.vehicle_model {
            self.visit(&mut d, "vehicle_model", Self::to_value_string(v));
        }
        if let Some(v) = &proto.vehicle_year {
            self.visit(&mut d, "vehicle_year", Self::to_value_string(v));
        }
        if let Some(v) = &proto.vehicle_identification_number {
            self.visit(
                &mut d,
                "vehicle_identification_number",
                Self::to_value_string(v),
            );
        }
        if let Some(v) = &proto.vehicle_license_plate {
            self.visit(&mut d, "vehicle_license_plate", Self::to_value_string(v));
        }
        if let Some(v) = &proto.license_plate_region {
            self.visit(&mut d, "license_plate_region", Self::to_value_string(v));
        }
        if let Some(v) = &proto.license_plate_country {
            self.visit(&mut d, "license_plate_country", Self::to_value_string(v));
        }
        if let Some(v) = &proto.owner_name {
            self.visit(&mut d, "owner_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.issuer_name {
            self.visit(&mut d, "issuer_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.issue_date_unix_epoch_micros {
            self.visit(
                &mut d,
                "issue_date_unix_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.expiration_date_unix_epoch_micros {
            self.visit(
                &mut d,
                "expiration_date_unix_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.logo_url {
            self.visit(&mut d, "logo_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.owner_address {
            self.visit(&mut d, "owner_address", Self::to_value_string(v));
        }
        d
    }
    fn value_vehicle_registration(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::VehicleRegistration,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_wallet_credit_card_cloud_token_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::WalletCreditCardCloudTokenData,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.masked_card_id {
            self.visit(&mut d, "masked_card_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.suffix {
            self.visit(&mut d, "suffix", Self::to_value_string(v));
        }
        if let Some(v) = &proto.exp_month {
            self.visit(&mut d, "exp_month", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.exp_year {
            self.visit(&mut d, "exp_year", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.art_fife_url {
            self.visit(&mut d, "art_fife_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.instrument_token {
            self.visit(&mut d, "instrument_token", Self::to_value_string(v));
        }
        d
    }
    fn value_wallet_credit_card_cloud_token_data(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::WalletCreditCardCloudTokenData,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_wallet_masked_credit_card(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::WalletMaskedCreditCard,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.id {
            self.visit(&mut d, "id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.status {
            self.visit(&mut d, "status", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.name_on_card {
            self.visit(&mut d, "name_on_card", Self::to_value_string(v));
        }
        if let Some(v) = &proto.r#type {
            self.visit(&mut d, "type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.last_four {
            self.visit(&mut d, "last_four", Self::to_value_string(v));
        }
        if let Some(v) = &proto.exp_month {
            self.visit(&mut d, "exp_month", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.exp_year {
            self.visit(&mut d, "exp_year", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.billing_address_id {
            self.visit(&mut d, "billing_address_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.bank_name {
            self.visit(&mut d, "bank_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.nickname {
            self.visit(&mut d, "nickname", Self::to_value_string(v));
        }
        if let Some(v) = &proto.card_issuer {
            self.visit(&mut d, "card_issuer", self.to_value(v));
        }
        if let Some(v) = &proto.instrument_id {
            self.visit(&mut d, "instrument_id", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.virtual_card_enrollment_state {
            self.visit(
                &mut d,
                "virtual_card_enrollment_state",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.card_art_url {
            self.visit(&mut d, "card_art_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.product_description {
            self.visit(&mut d, "product_description", Self::to_value_string(v));
        }
        if let Some(v) = &proto.virtual_card_enrollment_type {
            self.visit(
                &mut d,
                "virtual_card_enrollment_type",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(list) = Self::visit_repeated(&proto.card_benefit, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "card_benefit", list);
        }
        if let Some(v) = &proto.product_terms_url {
            self.visit(&mut d, "product_terms_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.card_info_retrieval_enrollment_state {
            self.visit(
                &mut d,
                "card_info_retrieval_enrollment_state",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.card_benefit_source {
            self.visit(&mut d, "card_benefit_source", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.card_creation_source {
            self.visit(&mut d, "card_creation_source", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_wallet_masked_credit_card(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::WalletMaskedCreditCard,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_wallet_masked_iban(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::WalletMaskedIban,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.instrument_id {
            self.visit(&mut d, "instrument_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.prefix {
            self.visit(&mut d, "prefix", Self::to_value_string(v));
        }
        if let Some(v) = &proto.suffix {
            self.visit(&mut d, "suffix", Self::to_value_string(v));
        }
        if let Some(v) = &proto.length {
            self.visit(&mut d, "length", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.nickname {
            self.visit(&mut d, "nickname", Self::to_value_string(v));
        }
        d
    }
    fn value_wallet_masked_iban(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::WalletMaskedIban,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_wallet_metadata_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::WalletMetadataSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.r#type {
            self.visit(&mut d, "type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.id {
            self.visit(&mut d, "id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.use_count {
            self.visit(&mut d, "use_count", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.use_date {
            self.visit(&mut d, "use_date", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.card_billing_address_id {
            self.visit(&mut d, "card_billing_address_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.address_has_converted {
            self.visit(&mut d, "address_has_converted", Self::to_value_bool(*v));
        }
        d
    }
    fn value_wallet_metadata_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::WalletMetadataSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_wallet_postal_address(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::WalletPostalAddress,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.id {
            self.visit(&mut d, "id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.recipient_name {
            self.visit(&mut d, "recipient_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.company_name {
            self.visit(&mut d, "company_name", Self::to_value_string(v));
        }
        if let Some(list) =
            Self::visit_repeated(&proto.street_address, |e| Self::to_value_string(e))
        {
            Self::visit_impl(&mut d, "street_address", list);
        }
        if let Some(v) = &proto.address_1 {
            self.visit(&mut d, "address_1", Self::to_value_string(v));
        }
        if let Some(v) = &proto.address_2 {
            self.visit(&mut d, "address_2", Self::to_value_string(v));
        }
        if let Some(v) = &proto.address_3 {
            self.visit(&mut d, "address_3", Self::to_value_string(v));
        }
        if let Some(v) = &proto.address_4 {
            self.visit(&mut d, "address_4", Self::to_value_string(v));
        }
        if let Some(v) = &proto.postal_code {
            self.visit(&mut d, "postal_code", Self::to_value_string(v));
        }
        if let Some(v) = &proto.sorting_code {
            self.visit(&mut d, "sorting_code", Self::to_value_string(v));
        }
        if let Some(v) = &proto.country_code {
            self.visit(&mut d, "country_code", Self::to_value_string(v));
        }
        if let Some(v) = &proto.phone_number {
            self.visit(&mut d, "phone_number", Self::to_value_string(v));
        }
        if let Some(v) = &proto.language_code {
            self.visit(&mut d, "language_code", Self::to_value_string(v));
        }
        d
    }
    fn value_wallet_postal_address(
        &self,
        proto: &chromium_proto::components::sync::protocol::autofill_specifics::WalletPostalAddress,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_web_app_icon_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::web_app_specifics::WebAppIconInfo,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.size_in_px {
            self.visit(&mut d, "size_in_px", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.purpose {
            self.visit(&mut d, "purpose", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_web_app_icon_info(
        &self,
        proto: &chromium_proto::components::sync::protocol::web_app_specifics::WebAppIconInfo,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_web_app_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::web_app_specifics::WebAppSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.start_url {
            self.visit(&mut d, "start_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.name {
            self.visit(&mut d, "name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.user_display_mode_default {
            self.visit(
                &mut d,
                "user_display_mode_default",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.theme_color {
            self.visit(&mut d, "theme_color", Self::to_value_uint32(*v));
        }
        if let Some(v) = &proto.scope {
            self.visit(&mut d, "scope", Self::to_value_string(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.icon_infos, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "icon_infos", list);
        }
        if let Some(v) = &proto.user_page_ordinal {
            self.visit(&mut d, "user_page_ordinal", Self::to_value_string(v));
        }
        if let Some(v) = &proto.user_launch_ordinal {
            self.visit(&mut d, "user_launch_ordinal", Self::to_value_string(v));
        }
        if let Some(v) = &proto.relative_manifest_id {
            self.visit(&mut d, "relative_manifest_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.user_display_mode_cros {
            self.visit(&mut d, "user_display_mode_cros", Self::visit_enum(v.name()));
        }
        if let Some(list) = Self::visit_repeated(&proto.trusted_icons, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "trusted_icons", list);
        }
        if let Some(v) = &proto.migrated_from_manifest_id {
            self.visit(
                &mut d,
                "migrated_from_manifest_id",
                Self::to_value_string(v),
            );
        }
        d
    }
    fn value_web_app_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::web_app_specifics::WebAppSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_webauthn_credential_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::webauthn_credential_specifics::WebauthnCredentialSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.sync_id {
            self.visit(&mut d, "sync_id", Self::visit_bytes(v));
        }
        if let Some(v) = &proto.credential_id {
            self.visit(&mut d, "credential_id", Self::visit_bytes(v));
        }
        if let Some(v) = &proto.rp_id {
            self.visit(&mut d, "rp_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.user_id {
            self.visit(&mut d, "user_id", Self::visit_bytes(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.newly_shadowed_credential_ids, |e| {
            Self::visit_bytes(e)
        }) {
            Self::visit_impl(&mut d, "newly_shadowed_credential_ids", list);
        }
        if let Some(v) = &proto.creation_time {
            self.visit(&mut d, "creation_time", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.user_name {
            self.visit(&mut d, "user_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.user_display_name {
            self.visit(&mut d, "user_display_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.third_party_payments_support {
            self.visit(
                &mut d,
                "third_party_payments_support",
                Self::to_value_bool(*v),
            );
        }
        if let Some(v) = &proto.last_used_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "last_used_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.key_version {
            self.visit(&mut d, "key_version", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.device_authorization_key_version {
            self.visit(
                &mut d,
                "device_authorization_key_version",
                Self::to_value_int32(*v),
            );
        }
        if let Some(chromium_proto::components::sync::protocol::webauthn_credential_specifics::WebauthnCredentialSpecifics_EncryptedDataOneof::PrivateKey(v)) = &proto.encrypted_data { self.visit(&mut d, "private_key", Self::visit_secret(v.len())); }
        if let Some(chromium_proto::components::sync::protocol::webauthn_credential_specifics::WebauthnCredentialSpecifics_EncryptedDataOneof::Encrypted(v)) = &proto.encrypted_data { self.visit(&mut d, "encrypted", Self::visit_secret(v.len())); }
        if let Some(chromium_proto::components::sync::protocol::webauthn_credential_specifics::WebauthnCredentialSpecifics_EncryptedDataOneof::SecurityDomainEncrypted(v)) = &proto.encrypted_data { self.visit(&mut d, "security_domain_encrypted", Self::visit_secret(v.len())); }
        if let Some(v) = &proto.edited_by_user {
            self.visit(&mut d, "edited_by_user", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.hidden {
            self.visit(&mut d, "hidden", Self::to_value_bool(*v));
        }
        if let Some(v) = &proto.hidden_time {
            self.visit(&mut d, "hidden_time", Self::to_value_int64(*v));
        }
        d
    }
    fn value_webauthn_credential_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::webauthn_credential_specifics::WebauthnCredentialSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_wifi_configuration_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::wifi_configuration_specifics::WifiConfigurationSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.hex_ssid {
            self.visit(&mut d, "hex_ssid", Self::visit_bytes(v));
        }
        if let Some(v) = &proto.security_type {
            self.visit(&mut d, "security_type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.passphrase {
            self.visit(&mut d, "passphrase", Self::visit_secret(v.len()));
        }
        if let Some(v) = &proto.automatically_connect {
            self.visit(&mut d, "automatically_connect", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.is_preferred {
            self.visit(&mut d, "is_preferred", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.proxy_configuration {
            self.visit(&mut d, "proxy_configuration", self.to_value(v));
        }
        if let Some(list) = Self::visit_repeated(&proto.custom_dns, |e| Self::to_value_string(e)) {
            Self::visit_impl(&mut d, "custom_dns", list);
        }
        if let Some(v) = &proto.last_connected_timestamp {
            self.visit(&mut d, "last_connected_timestamp", Self::to_value_int64(*v));
        }
        d
    }
    fn value_wifi_configuration_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::wifi_configuration_specifics::WifiConfigurationSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_wifi_configuration_specifics_proxy_configuration(
        &self,
        proto: &chromium_proto::components::sync::protocol::wifi_configuration_specifics::WifiConfigurationSpecifics_ProxyConfiguration,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.proxy_option {
            self.visit(&mut d, "proxy_option", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.autoconfiguration_url {
            self.visit(&mut d, "autoconfiguration_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.manual_proxy_configuration {
            self.visit(&mut d, "manual_proxy_configuration", self.to_value(v));
        }
        d
    }
    fn value_wifi_configuration_specifics_proxy_configuration(
        &self,
        proto: &chromium_proto::components::sync::protocol::wifi_configuration_specifics::WifiConfigurationSpecifics_ProxyConfiguration,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_wifi_configuration_specifics_proxy_configuration_manual_proxy_configuration(
        &self,
        proto: &chromium_proto::components::sync::protocol::wifi_configuration_specifics::WifiConfigurationSpecifics_ProxyConfiguration_ManualProxyConfiguration,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.http_proxy_url {
            self.visit(&mut d, "http_proxy_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.http_proxy_port {
            self.visit(&mut d, "http_proxy_port", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.secure_http_proxy_url {
            self.visit(&mut d, "secure_http_proxy_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.secure_http_proxy_port {
            self.visit(&mut d, "secure_http_proxy_port", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.socks_host_url {
            self.visit(&mut d, "socks_host_url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.socks_host_port {
            self.visit(&mut d, "socks_host_port", Self::to_value_int32(*v));
        }
        if let Some(list) =
            Self::visit_repeated(&proto.excluded_domains, |e| Self::to_value_string(e))
        {
            Self::visit_impl(&mut d, "excluded_domains", list);
        }
        d
    }
    fn value_wifi_configuration_specifics_proxy_configuration_manual_proxy_configuration(
        &self,
        proto: &chromium_proto::components::sync::protocol::wifi_configuration_specifics::WifiConfigurationSpecifics_ProxyConfiguration_ManualProxyConfiguration,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_workspace_desk_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.uuid {
            self.visit(&mut d, "uuid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.name {
            self.visit(&mut d, "name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.created_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "created_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.updated_time_windows_epoch_micros {
            self.visit(
                &mut d,
                "updated_time_windows_epoch_micros",
                Self::to_value_int64(*v),
            );
        }
        if let Some(v) = &proto.desk {
            self.visit(&mut d, "desk", self.to_value(v));
        }
        if let Some(v) = &proto.desk_type {
            self.visit(&mut d, "desk_type", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.client_cache_guid {
            self.visit(&mut d, "client_cache_guid", Self::to_value_string(v));
        }
        if let Some(v) = &proto.device_form_factor {
            self.visit(&mut d, "device_form_factor", Self::visit_enum(v.name()));
        }
        d
    }
    fn value_workspace_desk_specifics(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_workspace_desk_specifics_app(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_App,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.window_bound {
            self.visit(&mut d, "window_bound", self.to_value(v));
        }
        if let Some(v) = &proto.window_state {
            self.visit(&mut d, "window_state", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.z_index {
            self.visit(&mut d, "z_index", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.app {
            self.visit(&mut d, "app", self.to_value(v));
        }
        if let Some(v) = &proto.window_id {
            self.visit(&mut d, "window_id", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.display_id {
            self.visit(&mut d, "display_id", Self::to_value_int64(*v));
        }
        if let Some(v) = &proto.pre_minimized_window_state {
            self.visit(
                &mut d,
                "pre_minimized_window_state",
                Self::visit_enum(v.name()),
            );
        }
        if let Some(v) = &proto.snap_percentage {
            self.visit(&mut d, "snap_percentage", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.container {
            self.visit(&mut d, "container", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.disposition {
            self.visit(&mut d, "disposition", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.app_name {
            self.visit(&mut d, "app_name", Self::to_value_string(v));
        }
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.override_url {
            self.visit(&mut d, "override_url", Self::to_value_string(v));
        }
        d
    }
    fn value_workspace_desk_specifics_app(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_App,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_workspace_desk_specifics_app_one_of(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_AppOneOf,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_AppOneOf_AppOneof::BrowserAppWindow(v)) = &proto.app { self.visit(&mut d, "browser_app_window", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_AppOneOf_AppOneof::ChromeApp(v)) = &proto.app { self.visit(&mut d, "chrome_app", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_AppOneOf_AppOneof::ProgressWebApp(v)) = &proto.app { self.visit(&mut d, "progress_web_app", self.to_value(v)); }
        if let Some(chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_AppOneOf_AppOneof::ArcApp(v)) = &proto.app { self.visit(&mut d, "arc_app", self.to_value(v)); }
        d
    }
    fn value_workspace_desk_specifics_app_one_of(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_AppOneOf,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_workspace_desk_specifics_arc_app(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ArcApp,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.app_id {
            self.visit(&mut d, "app_id", Self::to_value_string(v));
        }
        if let Some(v) = &proto.minimum_size {
            self.visit(&mut d, "minimum_size", self.to_value(v));
        }
        if let Some(v) = &proto.maximum_size {
            self.visit(&mut d, "maximum_size", self.to_value(v));
        }
        if let Some(v) = &proto.bounds_in_root {
            self.visit(&mut d, "bounds_in_root", self.to_value(v));
        }
        d
    }
    fn value_workspace_desk_specifics_arc_app(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ArcApp,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_workspace_desk_specifics_arc_app_window_size(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ArcApp_WindowSize,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.width {
            self.visit(&mut d, "width", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.height {
            self.visit(&mut d, "height", Self::to_value_int32(*v));
        }
        d
    }
    fn value_workspace_desk_specifics_arc_app_window_size(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ArcApp_WindowSize,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_workspace_desk_specifics_browser_app_window(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_BrowserAppWindow,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) = Self::visit_repeated(&proto.tabs, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "tabs", list);
        }
        if let Some(v) = &proto.active_tab_index {
            self.visit(&mut d, "active_tab_index", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.show_as_app {
            self.visit(&mut d, "show_as_app", Self::to_value_bool(*v));
        }
        if let Some(list) = Self::visit_repeated(&proto.tab_groups, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "tab_groups", list);
        }
        if let Some(v) = &proto.first_non_pinned_tab_index {
            self.visit(
                &mut d,
                "first_non_pinned_tab_index",
                Self::to_value_int32(*v),
            );
        }
        d
    }
    fn value_workspace_desk_specifics_browser_app_window(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_BrowserAppWindow,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_workspace_desk_specifics_browser_app_window_browser_app_tab(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_BrowserAppWindow_BrowserAppTab,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.url {
            self.visit(&mut d, "url", Self::to_value_string(v));
        }
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        d
    }
    fn value_workspace_desk_specifics_browser_app_window_browser_app_tab(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_BrowserAppWindow_BrowserAppTab,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_workspace_desk_specifics_browser_app_window_tab_group(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_BrowserAppWindow_TabGroup,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.first_index {
            self.visit(&mut d, "first_index", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.last_index {
            self.visit(&mut d, "last_index", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.title {
            self.visit(&mut d, "title", Self::to_value_string(v));
        }
        if let Some(v) = &proto.color {
            self.visit(&mut d, "color", Self::visit_enum(v.name()));
        }
        if let Some(v) = &proto.is_collapsed {
            self.visit(&mut d, "is_collapsed", Self::to_value_bool(*v));
        }
        d
    }
    fn value_workspace_desk_specifics_browser_app_window_tab_group(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_BrowserAppWindow_TabGroup,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_workspace_desk_specifics_chrome_app(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ChromeApp,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.app_id {
            self.visit(&mut d, "app_id", Self::to_value_string(v));
        }
        d
    }
    fn value_workspace_desk_specifics_chrome_app(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ChromeApp,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_workspace_desk_specifics_desk(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_Desk,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(list) = Self::visit_repeated(&proto.apps, |e| self.to_value(e)) {
            Self::visit_impl(&mut d, "apps", list);
        }
        d
    }
    fn value_workspace_desk_specifics_desk(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_Desk,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_workspace_desk_specifics_progressive_web_app(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ProgressiveWebApp,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.app_id {
            self.visit(&mut d, "app_id", Self::to_value_string(v));
        }
        d
    }
    fn value_workspace_desk_specifics_progressive_web_app(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ProgressiveWebApp,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
    fn dict_workspace_desk_specifics_window_bound(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_WindowBound,
    ) -> Dict {
        let mut d = Dict::new();
        if let Some(v) = &proto.top {
            self.visit(&mut d, "top", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.left {
            self.visit(&mut d, "left", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.width {
            self.visit(&mut d, "width", Self::to_value_int32(*v));
        }
        if let Some(v) = &proto.height {
            self.visit(&mut d, "height", Self::to_value_int32(*v));
        }
        d
    }
    fn value_workspace_desk_specifics_window_bound(
        &self,
        proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_WindowBound,
    ) -> Value {
        Value::Dict(self.to_value_dict_impl(proto))
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::account_setting_specifics::AccountSettingSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_account_setting_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_account_setting_specifics(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_agile_symmetric_key(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_agile_symmetric_key(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKeySet
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_agile_symmetric_key_set(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_agile_symmetric_key_set(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKeySet_Key
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_agile_symmetric_key_set_key(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_agile_symmetric_key_set_key(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey_Aes256GcmKey {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_agile_symmetric_key_aes256_gcm_key(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_agile_symmetric_key_aes256_gcm_key(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey_Chacha20Poly1305Key {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_agile_symmetric_key_chacha20_poly1305_key(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_agile_symmetric_key_chacha20_poly1305_key(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::ai_thread_specifics::AiThreadSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_ai_thread_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_ai_thread_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::autofill_valuable_specifics::Any {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_any(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_any(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::app_list_specifics::AppListSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_app_list_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_app_list_specifics(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::app_specifics::AppNotificationSettings
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_app_notification_settings(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_app_notification_settings(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::app_setting_specifics::AppSettingSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_app_setting_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_app_setting_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::app_specifics::AppSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_app_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_app_specifics(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::arc_package_specifics::ArcPackageSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_arc_package_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_arc_package_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::attachment::Attachment {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_attachment(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_attachment(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::tab_group_attribution_metadata::AttributionMetadata {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_attribution_metadata(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_attribution_metadata(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::tab_group_attribution_metadata::AttributionMetadata_Attribution {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_attribution_metadata_attribution(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_attribution_metadata_attribution(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::tab_group_attribution_metadata::AttributionMetadata_Attribution_AttributionDeviceInfo {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_attribution_metadata_attribution_attribution_device_info(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_attribution_metadata_attribution_attribution_device_info(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::AutofillEntitySuppressionSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_autofill_entity_suppression_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_autofill_entity_suppression_specifics(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::AutofillEntitySuppressionSpecifics_Confirmation {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_autofill_entity_suppression_specifics_confirmation(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_autofill_entity_suppression_specifics_confirmation(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::AutofillEntitySuppressionSpecifics_Suppression {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_autofill_entity_suppression_specifics_suppression(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_autofill_entity_suppression_specifics_suppression(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::AutofillProfileSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_autofill_profile_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_autofill_profile_specifics(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::AutofillSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_autofill_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_autofill_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::autofill_valuable_metadata_specifics::AutofillValuableMetadataSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_autofill_valuable_metadata_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_autofill_valuable_metadata_specifics(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_autofill_valuable_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_autofill_valuable_specifics(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::autofill_wallet_credential_specifics::AutofillWalletCredentialSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_autofill_wallet_credential_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_autofill_wallet_credential_specifics(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::AutofillWalletSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_autofill_wallet_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_autofill_wallet_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::autofill_wallet_usage_specifics::AutofillWalletUsageSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_autofill_wallet_usage_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_autofill_wallet_usage_specifics(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::autofill_wallet_usage_specifics::AutofillWalletUsageSpecifics_VirtualCardUsageData {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_autofill_wallet_usage_specifics_virtual_card_usage_data(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_autofill_wallet_usage_specifics_virtual_card_usage_data(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::BankAccountDetails
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_bank_account_details(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_bank_account_details(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::BnplCreationOption
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_bnpl_creation_option(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_bnpl_creation_option(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::BnplIssuerDetails
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_bnpl_issuer_details(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_bnpl_issuer_details(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::bookmark_specifics::BookmarkSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_bookmark_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_bookmark_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::device_info_specifics::BrowserActuatorSpecificFields {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_browser_actuator_specific_fields(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_browser_actuator_specific_fields(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_card_benefit(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_card_benefit(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_CategoryBenefit
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_card_benefit_category_benefit(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_card_benefit_category_benefit(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_FlatRateBenefit
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_card_benefit_flat_rate_benefit(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_card_benefit_flat_rate_benefit(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_MerchantBenefit
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_card_benefit_merchant_benefit(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_card_benefit_merchant_benefit(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::autofill_specifics::CardIssuer {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_card_issuer(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_card_issuer(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::theme_android_specifics::ChromeColorInfo
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_chrome_color_info(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_chrome_color_info(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::device_info_specifics::ChromeVersionInfo
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_chrome_version_info(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_chrome_version_info(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::sync::ChromiumExtensionsActivity {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_chromium_extensions_activity(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_chromium_extensions_activity(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::client_commands::ClientCommand {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_client_command(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_client_command(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::sync::ClientConfigParams {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_client_config_params(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_client_config_params(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::sync::ClientStatus {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_client_status(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_client_status(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::sync::ClientToServerMessage {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_client_to_server_message(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_client_to_server_message(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::sync::ClientToServerResponse {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_client_to_server_response(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_client_to_server_response(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::sync::ClientToServerResponse_Error
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_client_to_server_response_error(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_client_to_server_response_error(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::collaboration_group_specifics::CollaborationGroupSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_collaboration_group_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_collaboration_group_specifics(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_comment_data(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_comment_data(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_comment_data_attribution(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_comment_data_attribution(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution_CommentTarget {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_comment_data_attribution_comment_target(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_comment_data_attribution_comment_target(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution_CommentTarget_FragmentLink {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_comment_data_attribution_comment_target_fragment_link(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_comment_data_attribution_comment_target_fragment_link(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution_InReplyTo {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_comment_data_attribution_in_reply_to(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_comment_data_attribution_in_reply_to(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_OrderKey
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_comment_data_order_key(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_comment_data_order_key(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::sync::CommitMessage {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_commit_message(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_commit_message(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::sync::CommitResponse {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_commit_response(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_commit_response(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::sync::CommitResponse_EntryResponse
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_commit_response_entry_response(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_commit_response_entry_response(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::product_comparison_specifics::ComparisonData
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_comparison_data(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_comparison_data(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_contact_info_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_contact_info_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_Observation {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_contact_info_specifics_observation(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_contact_info_specifics_observation(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_contact_info_specifics_string_token(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_contact_info_specifics_string_token(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_TokenMetadata {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_contact_info_specifics_token_metadata(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_contact_info_specifics_token_metadata(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::contextual_task_specifics::ContextualTask
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_contextual_task(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_contextual_task(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::contextual_task_specifics::ContextualTaskSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_contextual_task_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_contextual_task_specifics(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::cookie_specifics::CookieSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_cookie_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_cookie_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::cookie_specifics::CookieSpecifics_SerializedCookiePartitionKey {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_cookie_specifics_serialized_cookie_partition_key(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_cookie_specifics_serialized_cookie_partition_key(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::nigori_specifics::CrossUserSharingPublicKey
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_cross_user_sharing_public_key(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_cross_user_sharing_public_key(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::client_commands::CustomNudgeDelay
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_custom_nudge_delay(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_custom_nudge_delay(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::data_type_progress_marker::DataTypeContext
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_data_type_context(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_data_type_context(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::data_type_progress_marker::DataTypeProgressMarker {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_data_type_progress_marker(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_data_type_progress_marker(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::client_debug_info::DebugEventInfo
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_debug_event_info(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_debug_event_info(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::client_debug_info::DebugInfo {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_debug_info(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_debug_info(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::deletion_origin::DeletionOrigin {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_deletion_origin(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_deletion_origin(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::unencrypted_sharing_message::DesktopToMobilePromoMessage {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_desktop_to_mobile_promo_message(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_desktop_to_mobile_promo_message(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::DeviceDetails
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_device_details(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_device_details(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::device_info_specifics::DeviceInfoSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_device_info_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_device_info_specifics(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::dictionary_specifics::DictionarySpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_dictionary_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_dictionary_specifics(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_valuable_specifics::DriverLicense
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_driver_license(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_driver_license(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::EligiblePriceRange
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_eligible_price_range(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_eligible_price_range(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::encryption::EncryptedData {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_encrypted_data(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_encrypted_data(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::encrypted_tab_context_container_specifics::EncryptedTabContextContainerSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_encrypted_tab_context_container_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_encrypted_tab_context_container_specifics(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::encrypted_tab_context_item_specifics::EncryptedTabContextItemSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_encrypted_tab_context_item_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_encrypted_tab_context_item_specifics(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_entity_metadata(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_entity_metadata(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_AttachmentMetadata {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_entity_metadata_attachment_metadata(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_entity_metadata_attachment_metadata(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_AttachmentMetadata_PendingUpload {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_entity_metadata_attachment_metadata_pending_upload(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_entity_metadata_attachment_metadata_pending_upload(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_CollaborationMetadata {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_entity_metadata_collaboration_metadata(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_entity_metadata_collaboration_metadata(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_CollaborationMetadata_Attribution {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_entity_metadata_collaboration_metadata_attribution(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_entity_metadata_collaboration_metadata_attribution(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_entity_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_entity_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::EntitySuppressionKey {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_entity_suppression_key(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_entity_suppression_key(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::EntitySuppressionKey_Attribute {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_entity_suppression_key_attribute(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_entity_suppression_key_attribute(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_valuable_specifics::EventTicket
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_event_ticket(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_event_ticket(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::EwalletCreationOption
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_ewallet_creation_option(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_ewallet_creation_option(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::EwalletDetails
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_ewallet_details(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_ewallet_details(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::extension_setting_specifics::ExtensionSettingSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_extension_setting_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_extension_setting_specifics(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::extension_specifics::ExtensionSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_extension_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_extension_specifics(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::device_info_specifics::FeatureSpecificFields
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_feature_specific_fields(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_feature_specific_fields(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_valuable_specifics::FlightReservation
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_flight_reservation(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_flight_reservation(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::send_tab_to_self_specifics::FormField
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_form_field(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_form_field(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::send_tab_to_self_specifics::FormFieldInfo
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_form_field_info(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_form_field_info(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_gaia_password_reuse(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_gaia_password_reuse(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseDetected {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_gaia_password_reuse_password_reuse_detected(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_gaia_password_reuse_password_reuse_detected(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseDetected_SafeBrowsingStatus {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_gaia_password_reuse_password_reuse_detected_safe_browsing_status(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_gaia_password_reuse_password_reuse_detected_safe_browsing_status(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseDialogInteraction {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_gaia_password_reuse_password_reuse_dialog_interaction(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_gaia_password_reuse_password_reuse_dialog_interaction(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseLookup {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_gaia_password_reuse_password_reuse_lookup(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_gaia_password_reuse_password_reuse_lookup(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::data_type_progress_marker::GarbageCollectionDirective {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_garbage_collection_directive(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_garbage_collection_directive(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::data_type_progress_marker::GarbageCollectionDirective_CollaborationGarbageCollection {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_garbage_collection_directive_collaboration_garbage_collection(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_garbage_collection_directive_collaboration_garbage_collection(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::gemini_thread_specifics::GeminiThreadSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_gemini_thread_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_gemini_thread_specifics(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::data_type_progress_marker::GetUpdateTriggers
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_get_update_triggers(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_get_update_triggers(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::get_updates_caller_info::GetUpdatesCallerInfo
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_get_updates_caller_info(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_get_updates_caller_info(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::sync::GetUpdatesMessage {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_get_updates_message(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_get_updates_message(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::sync::GetUpdatesResponse {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_get_updates_response(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_get_updates_response(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::history_delete_directive_specifics::GlobalIdDirective {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_global_id_directive(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_global_id_directive(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::device_info_specifics::GooglePlayServicesVersionInfo {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_google_play_services_version_info(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_google_play_services_version_info(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::history_delete_directive_specifics::HistoryDeleteDirectiveSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_history_delete_directive_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_history_delete_directive_specifics(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_history_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_history_specifics(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics_Category
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_history_specifics_category(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_history_specifics_category(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics_PageTransition {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_history_specifics_page_transition(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_history_specifics_page_transition(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics_RedirectEntry {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_history_specifics_redirect_entry(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_history_specifics_redirect_entry(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::IncomingPasswordSharingInvitationSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_incoming_password_sharing_invitation_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_incoming_password_sharing_invitation_specifics(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::device_info_specifics::InvalidationSpecificFields {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_invalidation_specific_fields(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_invalidation_specific_fields(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_journey_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_journey_specifics(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_Collection
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_journey_specifics_collection(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_journey_specifics_collection(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_CollectionItem {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_journey_specifics_collection_item(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_journey_specifics_collection_item(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_ContinuationQuery {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_journey_specifics_continuation_query(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_journey_specifics_continuation_query(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_HistoryEntry
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_journey_specifics_history_entry(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_journey_specifics_history_entry(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_valuable_specifics::KnownTravelerNumber
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_known_traveler_number(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_known_traveler_number(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::app_specifics::LinkedAppIconInfo {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_linked_app_icon_info(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_linked_app_icon_info(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_valuable_specifics::LoyaltyCard
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_loyalty_card(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_loyalty_card(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::managed_user_setting_specifics::ManagedUserSettingSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_managed_user_setting_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_managed_user_setting_specifics(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::bookmark_specifics::MetaInfo {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_meta_info(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_meta_info(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_valuable_specifics::NaiveDate
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_naive_date(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_naive_date(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_valuable_specifics::NationalIdCard
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_national_id_card(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_national_id_card(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::tab_navigation::NavigationRedirect
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_navigation_redirect(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_navigation_redirect(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::nigori_specifics::NigoriKey {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_nigori_key(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_nigori_key(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_nigori_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_nigori_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics_TrustedVaultDebugInfo {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_nigori_specifics_trusted_vault_debug_info(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_nigori_specifics_trusted_vault_debug_info(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::note_entity::NoteEntity {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_note_entity(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_note_entity(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::notebook_specifics::Notebook {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_notebook(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_notebook(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::notebook_specifics::NotebookSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_notebook_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_notebook_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::theme_types::NtpCustomBackground {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_ntp_custom_background(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_ntp_custom_background(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_valuable_specifics::Offer
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_offer(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_offer(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_valuable_specifics::Order
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_order(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_order(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::os_preference_specifics::OsPreferenceSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_os_preference_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_os_preference_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::os_priority_preference_specifics::OsPriorityPreferenceSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_os_priority_preference_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_os_priority_preference_specifics(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::OutgoingPasswordSharingInvitationSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_outgoing_password_sharing_invitation_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_outgoing_password_sharing_invitation_specifics(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::send_tab_to_self_specifics::PageContext
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_page_context(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_page_context(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_valuable_specifics::Passport
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_passport(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_passport(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::password_specifics::PasswordIssues
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_password_issues(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_password_issues(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::password_specifics::PasswordIssues_PasswordIssue
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_password_issues_password_issue(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_password_issues_password_issue(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::PasswordSharingInvitationData {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_password_sharing_invitation_data(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_password_sharing_invitation_data(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::PasswordSharingInvitationData_PasswordGroupData {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_password_sharing_invitation_data_password_group_data(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_password_sharing_invitation_data_password_group_data(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::PasswordSharingInvitationData_PasswordGroupElementData {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_password_sharing_invitation_data_password_group_element_data(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_password_sharing_invitation_data_password_group_element_data(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::password_specifics::PasswordSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_password_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_password_specifics(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_password_specifics_data(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_password_specifics_data(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData_Notes
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_password_specifics_data_notes(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_password_specifics_data_notes(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData_Notes_Note {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_password_specifics_data_notes_note(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_password_specifics_data_notes_note(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsMetadata
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_password_specifics_metadata(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_password_specifics_metadata(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrument
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_payment_instrument(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_payment_instrument(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrumentCreationOption {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_payment_instrument_creation_option(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_payment_instrument_creation_option(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::PaymentsCustomerData
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_payments_customer_data(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_payments_customer_data(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::device_info_specifics::PersonalContextSpecificFields {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_personal_context_specific_fields(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_personal_context_specific_fields(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::device_info_specifics::PhoneAsASecurityKeySpecificFields {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_phone_as_a_security_key_specific_fields(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_phone_as_a_security_key_specific_fields(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::PixCreationOption
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_pix_creation_option(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_pix_creation_option(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::power_bookmark_specifics::PowerBookmarkSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_power_bookmark_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_power_bookmark_specifics(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::power_bookmark_specifics::PowerEntity
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_power_entity(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_power_entity(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::preference_specifics::PreferenceSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_preference_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_preference_specifics(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::printer_specifics::PrinterPPDReference
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_printer_ppd_reference(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_printer_ppd_reference(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::printer_specifics::PrinterSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_printer_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_printer_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::printers_authorization_server_specifics::PrintersAuthorizationServerSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_printers_authorization_server_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_printers_authorization_server_specifics(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::priority_preference_specifics::PriorityPreferenceSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_priority_preference_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_priority_preference_specifics(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparison
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_product_comparison(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_product_comparison(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparisonItem {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_product_comparison_item(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_product_comparison_item(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparisonSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_product_comparison_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_product_comparison_specifics(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::unencrypted_sharing_message::PushNotificationMessage {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_push_notification_message(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_push_notification_message(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::unencrypted_sharing_message::PushNotificationMessage_Image {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_push_notification_message_image(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_push_notification_message_image(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::reading_list_specifics::ReadingListSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_reading_list_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_reading_list_specifics(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_valuable_specifics::RedressNumber
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_redress_number(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_redress_number(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::tab_navigation::ReplacedNavigation
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_replaced_navigation(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_replaced_navigation(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroup
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_saved_tab_group(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_saved_tab_group(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroupSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_saved_tab_group_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_saved_tab_group_specifics(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroupTab
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_saved_tab_group_tab(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_saved_tab_group_tab(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::send_tab_to_self_specifics::ScrollPosition
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_scroll_position(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_scroll_position(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::search_engine_specifics::SearchEngineSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_search_engine_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_search_engine_specifics(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::security_event_specifics::SecurityEventSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_security_event_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_security_event_specifics(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::unencrypted_sharing_message::SendTabToSelfPush
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_send_tab_to_self_push(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_send_tab_to_self_push(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::unencrypted_sharing_message::SendTabToSelfPush_Image {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_send_tab_to_self_push_image(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_send_tab_to_self_push_image(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::send_tab_to_self_specifics::SendTabToSelfSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_send_tab_to_self_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_send_tab_to_self_specifics(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::session_specifics::SessionHeader {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_session_header(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_session_header(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::session_specifics::SessionSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_session_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_session_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::session_specifics::SessionTab {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_session_tab(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_session_tab(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::session_specifics::SessionTabScreenshot
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_session_tab_screenshot(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_session_tab_screenshot(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::session_specifics::SessionWindow {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_session_window(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_session_window(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::shared_comment_specifics::SharedCommentSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_shared_comment_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_shared_comment_specifics(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTab
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_shared_tab(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_shared_tab(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabDetails {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_shared_tab_details(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_shared_tab_details(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTabGroup
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_shared_tab_group(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_shared_tab_group(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabGroupAccountDataSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_shared_tab_group_account_data_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_shared_tab_group_account_data_specifics(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTabGroupDataSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_shared_tab_group_data_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_shared_tab_group_data_specifics(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabGroupDetails {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_shared_tab_group_details(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_shared_tab_group_details(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::shared_comment_specifics::SharedUrlContext
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_shared_url_context(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_shared_url_context(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::shared_comment_specifics::SharedUrlContext_UrlRepresentation {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_shared_url_context_url_representation(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_shared_url_context_url_representation(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_sharing_message_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_sharing_message_specifics(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_sharing_message_specifics_channel_configuration(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_sharing_message_specifics_channel_configuration(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration_ChimeChannelConfiguration {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_sharing_message_specifics_channel_configuration_chime_channel_configuration(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_sharing_message_specifics_channel_configuration_chime_channel_configuration(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration_FCMChannelConfiguration {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_sharing_message_specifics_channel_configuration_fcm_channel_configuration(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_sharing_message_specifics_channel_configuration_fcm_channel_configuration(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::device_info_specifics::SharingSpecificFields
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_sharing_specific_fields(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_sharing_specific_fields(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_valuable_specifics::Shipment
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_shipment(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_shipment(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::skill_specifics::SimpleSkill {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_simple_skill(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_simple_skill(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::skill_specifics::SkillSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_skill_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_skill_specifics(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::client_debug_info::SyncCycleCompletedEventInfo
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_sync_cycle_completed_event_info(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_sync_cycle_completed_event_info(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::sync_entity::SyncEntity {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_sync_entity(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_sync_entity(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::sync_entity::SyncEntity_CollaborationMetadata
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_sync_entity_collaboration_metadata(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_sync_entity_collaboration_metadata(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::sync_entity::SyncEntity_CollaborationMetadata_Attribution {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_sync_entity_collaboration_metadata_attribution(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_sync_entity_collaboration_metadata_attribution(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::sync_entity::SyncEntity_CollaborationMetadata_PerFieldAttribution {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_sync_entity_collaboration_metadata_per_field_attribution(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_sync_entity_collaboration_metadata_per_field_attribution(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::tab_navigation::TabNavigation {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_tab_navigation(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_tab_navigation(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::send_tab_to_self_specifics::TextFragmentData
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_text_fragment_data(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_text_fragment_data(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::theme_android_specifics::ThemeAndroidSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_theme_android_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_theme_android_specifics(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::theme_ios_specifics::ThemeIosSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_theme_ios_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_theme_ios_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_theme_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_theme_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics_AutogeneratedColorTheme {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_theme_specifics_autogenerated_color_theme(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_theme_specifics_autogenerated_color_theme(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics_Empty
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_theme_specifics_empty(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_theme_specifics_empty(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::history_delete_directive_specifics::TimeRangeDirective {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_time_range_directive(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_time_range_directive(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_valuable_specifics::TransitPass
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_transit_pass(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_transit_pass(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::nigori_specifics::TrustedVaultAutoUpgradeExperimentGroup {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_trusted_vault_auto_upgrade_experiment_group(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_trusted_vault_auto_upgrade_experiment_group(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::typed_url_specifics::TypedUrlSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_typed_url_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_typed_url_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::unencrypted_sharing_message::UnencryptedSharingMessage {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_unencrypted_sharing_message(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_unencrypted_sharing_message(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::unique_position::UniquePosition {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_unique_position(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_unique_position(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::history_delete_directive_specifics::UrlDirective
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_url_directive(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_url_directive(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::contextual_task_specifics::UrlResource
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_url_resource(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_url_resource(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::theme_types::UserColorTheme {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_user_color_theme(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_user_color_theme(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_user_consent_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_user_consent_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_SessionId {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_user_consent_specifics_session_id(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_user_consent_specifics_session_id(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_AccountPasswordsConsent {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_user_consent_types_account_passwords_consent(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_user_consent_types_account_passwords_consent(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_ArcBackupAndRestoreConsent {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_user_consent_types_arc_backup_and_restore_consent(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_user_consent_types_arc_backup_and_restore_consent(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_ArcGoogleLocationServiceConsent {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_user_consent_types_arc_google_location_service_consent(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_user_consent_types_arc_google_location_service_consent(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_ArcPlayTermsOfServiceConsent {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_user_consent_types_arc_play_terms_of_service_consent(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_user_consent_types_arc_play_terms_of_service_consent(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_AssistantActivityControlConsent {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_user_consent_types_assistant_activity_control_consent(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_user_consent_types_assistant_activity_control_consent(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_RecorderSpeakerLabelConsent {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_user_consent_types_recorder_speaker_label_consent(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_user_consent_types_recorder_speaker_label_consent(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_SyncConsent
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_user_consent_types_sync_consent(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_user_consent_types_sync_consent(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_WalletPrivatePassConsent {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_user_consent_types_wallet_private_pass_consent(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_user_consent_types_wallet_private_pass_consent(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::UserDisplayInfo {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_user_display_info(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_user_display_info(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_user_event_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_user_event_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_FlocIdComputed {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_user_event_specifics_floc_id_computed(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_user_event_specifics_floc_id_computed(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_GaiaPasswordCaptured {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_user_event_specifics_gaia_password_captured(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_user_event_specifics_gaia_password_captured(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_Test
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_user_event_specifics_test(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_user_event_specifics_test(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::UserInfo
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_user_info(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_user_info(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_valuable_specifics::VehicleRegistration
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_vehicle_registration(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_vehicle_registration(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::autofill_specifics::WalletCreditCardCloudTokenData {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_wallet_credit_card_cloud_token_data(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_wallet_credit_card_cloud_token_data(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::WalletMaskedCreditCard
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_wallet_masked_credit_card(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_wallet_masked_credit_card(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::WalletMaskedIban
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_wallet_masked_iban(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_wallet_masked_iban(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::WalletMetadataSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_wallet_metadata_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_wallet_metadata_specifics(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::autofill_specifics::WalletPostalAddress
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_wallet_postal_address(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_wallet_postal_address(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::web_app_specifics::WebAppIconInfo
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_web_app_icon_info(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_web_app_icon_info(self)
    }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::web_app_specifics::WebAppSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_web_app_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_web_app_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::webauthn_credential_specifics::WebauthnCredentialSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_webauthn_credential_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_webauthn_credential_specifics(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::wifi_configuration_specifics::WifiConfigurationSpecifics {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_wifi_configuration_specifics(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_wifi_configuration_specifics(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::wifi_configuration_specifics::WifiConfigurationSpecifics_ProxyConfiguration {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_wifi_configuration_specifics_proxy_configuration(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_wifi_configuration_specifics_proxy_configuration(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::wifi_configuration_specifics::WifiConfigurationSpecifics_ProxyConfiguration_ManualProxyConfiguration {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_wifi_configuration_specifics_proxy_configuration_manual_proxy_configuration(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_wifi_configuration_specifics_proxy_configuration_manual_proxy_configuration(self) }
}

impl ProtoMessage
    for chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics
{
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict {
        visitor.dict_workspace_desk_specifics(self)
    }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value {
        visitor.value_workspace_desk_specifics(self)
    }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_App {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_workspace_desk_specifics_app(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_workspace_desk_specifics_app(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_AppOneOf {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_workspace_desk_specifics_app_one_of(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_workspace_desk_specifics_app_one_of(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ArcApp {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_workspace_desk_specifics_arc_app(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_workspace_desk_specifics_arc_app(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ArcApp_WindowSize {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_workspace_desk_specifics_arc_app_window_size(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_workspace_desk_specifics_arc_app_window_size(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_BrowserAppWindow {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_workspace_desk_specifics_browser_app_window(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_workspace_desk_specifics_browser_app_window(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_BrowserAppWindow_BrowserAppTab {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_workspace_desk_specifics_browser_app_window_browser_app_tab(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_workspace_desk_specifics_browser_app_window_browser_app_tab(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_BrowserAppWindow_TabGroup {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_workspace_desk_specifics_browser_app_window_tab_group(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_workspace_desk_specifics_browser_app_window_tab_group(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ChromeApp {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_workspace_desk_specifics_chrome_app(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_workspace_desk_specifics_chrome_app(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_Desk {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_workspace_desk_specifics_desk(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_workspace_desk_specifics_desk(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ProgressiveWebApp {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_workspace_desk_specifics_progressive_web_app(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_workspace_desk_specifics_progressive_web_app(self) }
}

impl ProtoMessage for chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_WindowBound {
    fn visit_fields(&self, visitor: &ToValueVisitor<'_>) -> Dict { visitor.dict_workspace_desk_specifics_window_bound(self) }
    fn to_value_with(&self, visitor: &ToValueVisitor<'_>) -> Value { visitor.value_workspace_desk_specifics_window_bound(self) }
}

pub fn account_setting_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::account_setting_specifics::AccountSettingSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_account_setting_specifics(proto)
}

pub fn app_list_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::app_list_specifics::AppListSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_app_list_specifics(proto)
}

pub fn app_setting_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::app_setting_specifics::AppSettingSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_app_setting_specifics(proto)
}

pub fn app_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::app_specifics::AppSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_app_specifics(proto)
}

pub fn arc_package_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::arc_package_specifics::ArcPackageSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_arc_package_specifics(proto)
}

pub fn autofill_profile_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::AutofillProfileSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_autofill_profile_specifics(proto)
}

pub fn autofill_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::AutofillSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_autofill_specifics(proto)
}

pub fn autofill_valuable_metadata_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::autofill_valuable_metadata_specifics::AutofillValuableMetadataSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_autofill_valuable_metadata_specifics(proto)
}

pub fn autofill_wallet_credential_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::autofill_wallet_credential_specifics::AutofillWalletCredentialSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_autofill_wallet_credential_specifics(proto)
}

pub fn autofill_wallet_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::AutofillWalletSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_autofill_wallet_specifics(proto)
}

pub fn autofill_wallet_usage_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::autofill_wallet_usage_specifics::AutofillWalletUsageSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_autofill_wallet_usage_specifics(proto)
}

pub fn bank_account_details_to_value(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::BankAccountDetails,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_bank_account_details(proto)
}

pub fn bookmark_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::bookmark_specifics::BookmarkSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_bookmark_specifics(proto)
}

pub fn client_config_params_to_value(
    proto: &chromium_proto::components::sync::protocol::sync::ClientConfigParams,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_client_config_params(proto)
}

pub fn collaboration_group_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::collaboration_group_specifics::CollaborationGroupSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_collaboration_group_specifics(proto)
}

pub fn contact_info_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_contact_info_specifics(proto)
}

pub fn cookie_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::cookie_specifics::CookieSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_cookie_specifics(proto)
}

pub fn cross_user_sharing_public_key_to_value(
    proto: &chromium_proto::components::sync::protocol::nigori_specifics::CrossUserSharingPublicKey,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_cross_user_sharing_public_key(proto)
}

pub fn debug_event_info_to_value(
    proto: &chromium_proto::components::sync::protocol::client_debug_info::DebugEventInfo,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_debug_event_info(proto)
}

pub fn debug_info_to_value(
    proto: &chromium_proto::components::sync::protocol::client_debug_info::DebugInfo,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions).value_debug_info(proto)
}

pub fn desktop_to_mobile_promo_message_to_value(
    proto: &chromium_proto::components::sync::protocol::unencrypted_sharing_message::DesktopToMobilePromoMessage,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_desktop_to_mobile_promo_message(proto)
}

pub fn device_details_to_value(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::DeviceDetails,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_device_details(proto)
}

pub fn device_info_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::device_info_specifics::DeviceInfoSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_device_info_specifics(proto)
}

pub fn dictionary_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::dictionary_specifics::DictionarySpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_dictionary_specifics(proto)
}

pub fn encrypted_data_to_value(
    proto: &chromium_proto::components::sync::protocol::encryption::EncryptedData,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_encrypted_data(proto)
}

pub fn entity_metadata_to_value(
    proto: &chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_entity_metadata(proto)
}

pub fn entity_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_entity_specifics(proto)
}

pub fn ewallet_details_to_value(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::EwalletDetails,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_ewallet_details(proto)
}

pub fn extension_setting_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::extension_setting_specifics::ExtensionSettingSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_extension_setting_specifics(proto)
}

pub fn extension_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::extension_specifics::ExtensionSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_extension_specifics(proto)
}

pub fn global_id_directive_to_value(
    proto: &chromium_proto::components::sync::protocol::history_delete_directive_specifics::GlobalIdDirective,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_global_id_directive(proto)
}

pub fn gemini_thread_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::gemini_thread_specifics::GeminiThreadSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_gemini_thread_specifics(proto)
}

pub fn history_delete_directive_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::history_delete_directive_specifics::HistoryDeleteDirectiveSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_history_delete_directive_specifics(proto)
}

pub fn history_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_history_specifics(proto)
}

pub fn incoming_password_sharing_invitation_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::IncomingPasswordSharingInvitationSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_incoming_password_sharing_invitation_specifics(proto)
}

pub fn linked_app_icon_info_to_value(
    proto: &chromium_proto::components::sync::protocol::app_specifics::LinkedAppIconInfo,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_linked_app_icon_info(proto)
}

pub fn managed_user_setting_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::managed_user_setting_specifics::ManagedUserSettingSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_managed_user_setting_specifics(proto)
}

pub fn navigation_redirect_to_value(
    proto: &chromium_proto::components::sync::protocol::tab_navigation::NavigationRedirect,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_navigation_redirect(proto)
}

pub fn nigori_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_nigori_specifics(proto)
}

pub fn os_preference_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::os_preference_specifics::OsPreferenceSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_os_preference_specifics(proto)
}

pub fn os_priority_preference_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::os_priority_preference_specifics::OsPriorityPreferenceSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_os_priority_preference_specifics(proto)
}

pub fn outgoing_password_sharing_invitation_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::OutgoingPasswordSharingInvitationSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_outgoing_password_sharing_invitation_specifics(proto)
}

pub fn password_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_password_specifics(proto)
}

pub fn password_specifics_data_to_value(
    proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_password_specifics_data(proto)
}

pub fn password_specifics_data_notes_to_value(
    proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData_Notes,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_password_specifics_data_notes(proto)
}

pub fn password_specifics_data_notes_note_to_value(
    proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData_Notes_Note,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_password_specifics_data_notes_note(proto)
}

pub fn payment_instrument_to_value(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrument,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_payment_instrument(proto)
}

pub fn payments_customer_data_to_value(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::PaymentsCustomerData,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_payments_customer_data(proto)
}

pub fn power_bookmark_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::power_bookmark_specifics::PowerBookmarkSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_power_bookmark_specifics(proto)
}

pub fn preference_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::preference_specifics::PreferenceSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_preference_specifics(proto)
}

pub fn printer_ppd_reference_to_value(
    proto: &chromium_proto::components::sync::protocol::printer_specifics::PrinterPPDReference,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_printer_ppd_reference(proto)
}

pub fn printer_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::printer_specifics::PrinterSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_printer_specifics(proto)
}

pub fn printers_authorization_server_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::printers_authorization_server_specifics::PrintersAuthorizationServerSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_printers_authorization_server_specifics(proto)
}

pub fn priority_preference_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::priority_preference_specifics::PriorityPreferenceSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_priority_preference_specifics(proto)
}

pub fn product_comparison_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparisonSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_product_comparison_specifics(proto)
}

pub fn push_notification_message_to_value(
    proto: &chromium_proto::components::sync::protocol::unencrypted_sharing_message::PushNotificationMessage,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_push_notification_message(proto)
}

pub fn reading_list_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::reading_list_specifics::ReadingListSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_reading_list_specifics(proto)
}

pub fn saved_tab_group_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroupSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_saved_tab_group_specifics(proto)
}

pub fn search_engine_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::search_engine_specifics::SearchEngineSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_search_engine_specifics(proto)
}

pub fn security_event_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::security_event_specifics::SecurityEventSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_security_event_specifics(proto)
}

pub fn send_tab_to_self_push_to_value(
    proto: &chromium_proto::components::sync::protocol::unencrypted_sharing_message::SendTabToSelfPush,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_send_tab_to_self_push(proto)
}

pub fn send_tab_to_self_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::send_tab_to_self_specifics::SendTabToSelfSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_send_tab_to_self_specifics(proto)
}

pub fn session_header_to_value(
    proto: &chromium_proto::components::sync::protocol::session_specifics::SessionHeader,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_session_header(proto)
}

pub fn session_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::session_specifics::SessionSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_session_specifics(proto)
}

pub fn session_tab_to_value(
    proto: &chromium_proto::components::sync::protocol::session_specifics::SessionTab,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions).value_session_tab(proto)
}

pub fn session_window_to_value(
    proto: &chromium_proto::components::sync::protocol::session_specifics::SessionWindow,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_session_window(proto)
}

pub fn shared_comment_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::SharedCommentSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_shared_comment_specifics(proto)
}

pub fn sharing_message_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_sharing_message_specifics(proto)
}

pub fn sync_cycle_completed_event_info_to_value(
    proto: &chromium_proto::components::sync::protocol::client_debug_info::SyncCycleCompletedEventInfo,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_sync_cycle_completed_event_info(proto)
}

pub fn tab_navigation_to_value(
    proto: &chromium_proto::components::sync::protocol::tab_navigation::TabNavigation,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_tab_navigation(proto)
}

pub fn theme_android_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::theme_android_specifics::ThemeAndroidSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_theme_android_specifics(proto)
}

pub fn theme_ios_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::theme_ios_specifics::ThemeIosSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_theme_ios_specifics(proto)
}

pub fn theme_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_theme_specifics(proto)
}

pub fn time_range_directive_to_value(
    proto: &chromium_proto::components::sync::protocol::history_delete_directive_specifics::TimeRangeDirective,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_time_range_directive(proto)
}

pub fn typed_url_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::typed_url_specifics::TypedUrlSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_typed_url_specifics(proto)
}

pub fn unencrypted_sharing_message_to_value(
    proto: &chromium_proto::components::sync::protocol::unencrypted_sharing_message::UnencryptedSharingMessage,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_unencrypted_sharing_message(proto)
}

pub fn url_directive_to_value(
    proto: &chromium_proto::components::sync::protocol::history_delete_directive_specifics::UrlDirective,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_url_directive(proto)
}

pub fn user_consent_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_user_consent_specifics(proto)
}

pub fn user_event_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_user_event_specifics(proto)
}

pub fn wallet_credit_card_cloud_token_data_to_value(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::WalletCreditCardCloudTokenData,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_wallet_credit_card_cloud_token_data(proto)
}

pub fn wallet_masked_credit_card_to_value(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::WalletMaskedCreditCard,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_wallet_masked_credit_card(proto)
}

pub fn wallet_metadata_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::WalletMetadataSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_wallet_metadata_specifics(proto)
}

pub fn wallet_postal_address_to_value(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::WalletPostalAddress,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_wallet_postal_address(proto)
}

pub fn web_app_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::web_app_specifics::WebAppSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_web_app_specifics(proto)
}

pub fn webauthn_credential_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::webauthn_credential_specifics::WebauthnCredentialSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_webauthn_credential_specifics(proto)
}

pub fn wifi_configuration_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::wifi_configuration_specifics::WifiConfigurationSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_wifi_configuration_specifics(proto)
}

pub fn workspace_desk_specifics_to_value(
    proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(ProtoValueConversionOptions::default(), positions)
        .value_workspace_desk_specifics(proto)
}

pub fn client_to_server_message_to_value(
    proto: &chromium_proto::components::sync::protocol::sync::ClientToServerMessage,
    options: ProtoValueConversionOptions,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(options, positions).value_client_to_server_message(proto)
}

pub fn client_to_server_response_to_value(
    proto: &chromium_proto::components::sync::protocol::sync::ClientToServerResponse,
    options: ProtoValueConversionOptions,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(options, positions).value_client_to_server_response(proto)
}

pub fn sync_entity_to_value(
    proto: &chromium_proto::components::sync::protocol::sync_entity::SyncEntity,
    options: ProtoValueConversionOptions,
    positions: &dyn UniquePositionDebugString,
) -> Value {
    ToValueVisitor::new(options, positions).value_sync_entity(proto)
}

#[cfg(test)]
mod tests;
