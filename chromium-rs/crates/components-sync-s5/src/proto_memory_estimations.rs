// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/protocol/proto_memory_estimations.cc`.
//!
//! The estimate follows the C++ visitor field by field. The C++ adds `sizeof`
//! of each message class and of `std::string`, which this port takes from the
//! Rust types. Those sizes, and the capacity of protobuf's repeated fields,
//! differ from C++, so the numbers differ too. A string counts its capacity plus
//! one, or nothing when it has no capacity, as the other ports here do. The
//! small-string optimisation of the C++ is not modelled.

use std::mem::size_of;

/// The estimate of one string from its capacity.
pub(crate) fn string_usage(capacity: usize) -> usize {
    if capacity == 0 {
        0
    } else {
        capacity.saturating_add(1)
    }
}

/// The header and the pointer slots of a repeated field with `capacity` slots.
pub(crate) fn repeated_header_usage(capacity: usize) -> usize {
    let header = if capacity == 0 { 0 } else { size_of::<usize>() };
    header.saturating_add(capacity.saturating_mul(size_of::<usize>()))
}

/// `EstimateMemoryUsage(const P& proto)`, for the protos that the C++ instantiates.
pub trait EstimateMemoryUsage {
    /// Returns the estimate of the dynamically allocated memory of the proto.
    fn estimate_memory_usage(&self) -> usize;
}

fn mem_account_setting_specifics(
    proto: &chromium_proto::components::sync::protocol::account_setting_specifics::AccountSettingSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(chromium_proto::components::sync::protocol::account_setting_specifics::AccountSettingSpecifics_ValueOneof::StringValue(v)) = &proto.Value { m = m.saturating_add(size_of::<String>()).saturating_add(string_usage(v.capacity())); }
    m
}

fn mem_agile_symmetric_key(
    proto: &chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey,
) -> usize {
    let mut m: usize = 0;
    if let Some(chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey_KeyTypeOneof::LegacyNigori(v)) = &proto.key_type { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::nigori_specifics::NigoriKey>()).saturating_add(mem_nigori_key(v)); }
    if let Some(chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey_KeyTypeOneof::Aes256Gcm(v)) = &proto.key_type { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey_Aes256GcmKey>()).saturating_add(mem_agile_symmetric_key_aes256_gcm_key(v)); }
    if let Some(chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey_KeyTypeOneof::Chacha20Poly1305(v)) = &proto.key_type { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey_Chacha20Poly1305Key>()).saturating_add(mem_agile_symmetric_key_chacha20_poly1305_key(v)); }
    m
}

fn mem_agile_symmetric_key_set(
    proto: &chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKeySet,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(repeated_header_usage(proto.key.capacity()));
    for e in &proto.key {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKeySet_Key>() + mem_agile_symmetric_key_set_key(e));
    }
    m
}

fn mem_agile_symmetric_key_set_key(
    proto: &chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKeySet_Key,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.key_data {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey>()).saturating_add(mem_agile_symmetric_key(v));
    }
    m
}

fn mem_agile_symmetric_key_aes256_gcm_key(
    proto: &chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey_Aes256GcmKey,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.key {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_agile_symmetric_key_chacha20_poly1305_key(
    proto: &chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKey_Chacha20Poly1305Key,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.key {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_ai_thread_specifics(
    proto: &chromium_proto::components::sync::protocol::ai_thread_specifics::AiThreadSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.server_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.conversation_turn_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_any(
    proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::Any,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.type_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.value {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_app_list_specifics(
    proto: &chromium_proto::components::sync::protocol::app_list_specifics::AppListSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.item_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.item_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.parent_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.item_ordinal {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.item_pin_ordinal {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.promise_package_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_app_notification_settings(
    proto: &chromium_proto::components::sync::protocol::app_specifics::AppNotificationSettings,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.oauth_client_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_app_setting_specifics(
    proto: &chromium_proto::components::sync::protocol::app_setting_specifics::AppSettingSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.extension_setting {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::extension_setting_specifics::ExtensionSettingSpecifics>()).saturating_add(mem_extension_setting_specifics(v));
    }
    m
}

fn mem_app_specifics(
    proto: &chromium_proto::components::sync::protocol::app_specifics::AppSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.extension {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::extension_specifics::ExtensionSpecifics,
            >())
            .saturating_add(mem_extension_specifics(v));
    }
    if let Some(v) = &proto.notification_settings {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::app_specifics::AppNotificationSettings,
            >())
            .saturating_add(mem_app_notification_settings(v));
    }
    if let Some(v) = &proto.app_launch_ordinal {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.page_ordinal {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.linked_app_icons.capacity()));
    for e in &proto.linked_app_icons {
        m = m.saturating_add(
            size_of::<chromium_proto::components::sync::protocol::app_specifics::LinkedAppIconInfo>(
            ) + mem_linked_app_icon_info(e),
        );
    }
    if let Some(v) = &proto.bookmark_app_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.bookmark_app_description {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.bookmark_app_icon_color {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.bookmark_app_scope {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_arc_package_specifics(
    proto: &chromium_proto::components::sync::protocol::arc_package_specifics::ArcPackageSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.package_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_attachment(
    proto: &chromium_proto::components::sync::protocol::attachment::Attachment,
) -> usize {
    let mut m: usize = 0;
    if let Some(chromium_proto::components::sync::protocol::attachment::Attachment_BlobRefOneof::TemporaryBlobId(v)) = &proto.blob_ref { m = m.saturating_add(size_of::<String>()).saturating_add(string_usage(v.capacity())); }
    if let Some(chromium_proto::components::sync::protocol::attachment::Attachment_BlobRefOneof::AttachmentId(v)) = &proto.blob_ref { m = m.saturating_add(size_of::<String>()).saturating_add(string_usage(v.capacity())); }
    m
}

fn mem_attribution_metadata(
    proto: &chromium_proto::components::sync::protocol::tab_group_attribution_metadata::AttributionMetadata,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.created {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::tab_group_attribution_metadata::AttributionMetadata_Attribution>()).saturating_add(mem_attribution_metadata_attribution(v));
    }
    if let Some(v) = &proto.updated {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::tab_group_attribution_metadata::AttributionMetadata_Attribution>()).saturating_add(mem_attribution_metadata_attribution(v));
    }
    m
}

fn mem_attribution_metadata_attribution(
    proto: &chromium_proto::components::sync::protocol::tab_group_attribution_metadata::AttributionMetadata_Attribution,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.device_info {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::tab_group_attribution_metadata::AttributionMetadata_Attribution_AttributionDeviceInfo>()).saturating_add(mem_attribution_metadata_attribution_attribution_device_info(v));
    }
    m
}

fn mem_attribution_metadata_attribution_attribution_device_info(
    proto: &chromium_proto::components::sync::protocol::tab_group_attribution_metadata::AttributionMetadata_Attribution_AttributionDeviceInfo,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.cache_guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_autofill_entity_suppression_specifics(
    proto: &chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::AutofillEntitySuppressionSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.entity_suppression_key {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::EntitySuppressionKey>()).saturating_add(mem_entity_suppression_key(v));
    }
    if let Some(chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::AutofillEntitySuppressionSpecifics_MetadataEntryOneof::Suppression(v)) = &proto.metadata_entry { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::AutofillEntitySuppressionSpecifics_Suppression>()).saturating_add(mem_autofill_entity_suppression_specifics_suppression(v)); }
    if let Some(chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::AutofillEntitySuppressionSpecifics_MetadataEntryOneof::Confirmation(v)) = &proto.metadata_entry { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::AutofillEntitySuppressionSpecifics_Confirmation>()).saturating_add(mem_autofill_entity_suppression_specifics_confirmation(v)); }
    m
}

fn mem_autofill_entity_suppression_specifics_confirmation(
    _proto: &chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::AutofillEntitySuppressionSpecifics_Confirmation,
) -> usize {
    0
}

fn mem_autofill_entity_suppression_specifics_suppression(
    _proto: &chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::AutofillEntitySuppressionSpecifics_Suppression,
) -> usize {
    0
}

fn mem_autofill_profile_specifics(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::AutofillProfileSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.deprecated_origin {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.profile_label {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.name_first.capacity()));
    for e in &proto.name_first {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.name_middle.capacity()));
    for e in &proto.name_middle {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.name_last_first.capacity()));
    for e in &proto.name_last_first {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(
        proto.name_last_conjunction.capacity(),
    ));
    for e in &proto.name_last_conjunction {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.name_last_second.capacity()));
    for e in &proto.name_last_second {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.name_last.capacity()));
    for e in &proto.name_last {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.name_full.capacity()));
    for e in &proto.name_full {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m = m.saturating_add(
        proto
            .name_first_status
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    m = m.saturating_add(
        proto
            .name_middle_status
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    m = m.saturating_add(
        proto
            .name_last_first_status
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    m = m.saturating_add(
        proto
            .name_last_conjunction_status
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    m = m.saturating_add(
        proto
            .name_last_second_status
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    m = m.saturating_add(
        proto
            .name_last_status
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    m = m.saturating_add(
        proto
            .name_full_status
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    if let Some(v) = &proto.alternative_full_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.alternative_given_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.alternative_family_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.email_address.capacity()));
    for e in &proto.email_address {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    if let Some(v) = &proto.company_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_line1 {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_line2 {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_city {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_state {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_zip {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_zip_prefix {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_zip_suffix {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_country {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_landmark {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_overflow {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_between_streets {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_between_streets_1 {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_between_streets_2 {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_between_streets_or_landmark {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_overflow_and_landmark {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_admin_level_2 {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_street_address {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_sorting_code {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_dependent_locality {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_dependent_sub_locality {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_thoroughfare_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_thoroughfare_number {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_subpremise_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_apt {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_apt_num {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_apt_type {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_street_location_and_locality {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_thoroughfare_number_and_apt {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_home_language_code {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(
        proto.phone_home_whole_number.capacity(),
    ));
    for e in &proto.phone_home_whole_number {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m
}

fn mem_autofill_specifics(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::AutofillSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.value {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(
        proto
            .usage_timestamp
            .capacity()
            .saturating_mul(size_of::<i64>()),
    );
    if let Some(v) = &proto.profile {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_specifics::AutofillProfileSpecifics>()).saturating_add(mem_autofill_profile_specifics(v));
    }
    m
}

fn mem_autofill_valuable_metadata_specifics(
    proto: &chromium_proto::components::sync::protocol::autofill_valuable_metadata_specifics::AutofillValuableMetadataSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.valuable_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_autofill_valuable_specifics(
    proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::LoyaltyCard(v)) = &proto.valuable_data { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_valuable_specifics::LoyaltyCard>()).saturating_add(mem_loyalty_card(v)); }
    if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::VehicleRegistration(v)) = &proto.valuable_data { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_valuable_specifics::VehicleRegistration>()).saturating_add(mem_vehicle_registration(v)); }
    if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::FlightReservation(v)) = &proto.valuable_data { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_valuable_specifics::FlightReservation>()).saturating_add(mem_flight_reservation(v)); }
    if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::Passport(v)) = &proto.valuable_data { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_valuable_specifics::Passport>()).saturating_add(mem_passport(v)); }
    if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::DriverLicense(v)) = &proto.valuable_data { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_valuable_specifics::DriverLicense>()).saturating_add(mem_driver_license(v)); }
    if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::NationalIdCard(v)) = &proto.valuable_data { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_valuable_specifics::NationalIdCard>()).saturating_add(mem_national_id_card(v)); }
    if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::RedressNumber(v)) = &proto.valuable_data { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_valuable_specifics::RedressNumber>()).saturating_add(mem_redress_number(v)); }
    if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::KnownTravelerNumber(v)) = &proto.valuable_data { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_valuable_specifics::KnownTravelerNumber>()).saturating_add(mem_known_traveler_number(v)); }
    if let Some(v) = &proto.serialized_chrome_valuables_metadata {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::autofill_valuable_specifics::Any,
            >())
            .saturating_add(mem_any(v));
    }
    if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::EventTicket(v)) = &proto.valuable_data { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_valuable_specifics::EventTicket>()).saturating_add(mem_event_ticket(v)); }
    if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::TransitPass(v)) = &proto.valuable_data { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_valuable_specifics::TransitPass>()).saturating_add(mem_transit_pass(v)); }
    if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::Offer(v)) = &proto.valuable_data { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_valuable_specifics::Offer>()).saturating_add(mem_offer(v)); }
    if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::Order(v)) = &proto.valuable_data { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_valuable_specifics::Order>()).saturating_add(mem_order(v)); }
    if let Some(chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics_ValuableDataOneof::Shipment(v)) = &proto.valuable_data { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_valuable_specifics::Shipment>()).saturating_add(mem_shipment(v)); }
    if let Some(v) = &proto.pass_view_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.legal_message_token {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_autofill_wallet_credential_specifics(
    proto: &chromium_proto::components::sync::protocol::autofill_wallet_credential_specifics::AutofillWalletCredentialSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.instrument_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.cvc {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_autofill_wallet_specifics(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::AutofillWalletSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.masked_card {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_specifics::WalletMaskedCreditCard>()).saturating_add(mem_wallet_masked_credit_card(v));
    }
    if let Some(v) = &proto.address {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::autofill_specifics::WalletPostalAddress,
            >())
            .saturating_add(mem_wallet_postal_address(v));
    }
    if let Some(v) = &proto.customer_data {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_specifics::PaymentsCustomerData>()).saturating_add(mem_payments_customer_data(v));
    }
    if let Some(v) = &proto.cloud_token_data {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_specifics::WalletCreditCardCloudTokenData>()).saturating_add(mem_wallet_credit_card_cloud_token_data(v));
    }
    if let Some(v) = &proto.payment_instrument {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrument,
            >())
            .saturating_add(mem_payment_instrument(v));
    }
    if let Some(v) = &proto.payment_instrument_creation_option {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrumentCreationOption>()).saturating_add(mem_payment_instrument_creation_option(v));
    }
    m
}

fn mem_autofill_wallet_usage_specifics(
    proto: &chromium_proto::components::sync::protocol::autofill_wallet_usage_specifics::AutofillWalletUsageSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(chromium_proto::components::sync::protocol::autofill_wallet_usage_specifics::AutofillWalletUsageSpecifics_UsageDataTypeOneof::VirtualCardUsageData(v)) = &proto.usage_data_type { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_wallet_usage_specifics::AutofillWalletUsageSpecifics_VirtualCardUsageData>()).saturating_add(mem_autofill_wallet_usage_specifics_virtual_card_usage_data(v)); }
    m
}

fn mem_autofill_wallet_usage_specifics_virtual_card_usage_data(
    proto: &chromium_proto::components::sync::protocol::autofill_wallet_usage_specifics::AutofillWalletUsageSpecifics_VirtualCardUsageData,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.virtual_card_last_four {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.merchant_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.merchant_app_package {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_bank_account_details(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::BankAccountDetails,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.bank_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.account_number_suffix {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_bnpl_creation_option(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::BnplCreationOption,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.issuer_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.eligible_price_range.capacity()));
    for e in &proto.eligible_price_range {
        m = m.saturating_add(
            size_of::<
                chromium_proto::components::sync::protocol::autofill_specifics::EligiblePriceRange,
            >() + mem_eligible_price_range(e),
        );
    }
    m
}

fn mem_bnpl_issuer_details(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::BnplIssuerDetails,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.issuer_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.eligible_price_range.capacity()));
    for e in &proto.eligible_price_range {
        m = m.saturating_add(
            size_of::<
                chromium_proto::components::sync::protocol::autofill_specifics::EligiblePriceRange,
            >() + mem_eligible_price_range(e),
        );
    }
    m
}

fn mem_bookmark_specifics(
    proto: &chromium_proto::components::sync::protocol::bookmark_specifics::BookmarkSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.favicon {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.legacy_canonicalized_title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.icon_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.meta_info.capacity()));
    for e in &proto.meta_info {
        m = m.saturating_add(
            size_of::<chromium_proto::components::sync::protocol::bookmark_specifics::MetaInfo>()
                + mem_meta_info(e),
        );
    }
    if let Some(v) = &proto.full_title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.parent_guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.unique_position {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::unique_position::UniquePosition,
            >())
            .saturating_add(mem_unique_position(v));
    }
    m
}

fn mem_browser_actuator_specific_fields(
    proto: &chromium_proto::components::sync::protocol::device_info_specifics::BrowserActuatorSpecificFields,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.colocation_serialized_tink_keyset {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_card_benefit(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.benefit_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.benefit_description {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_DomainSpecificBenefitOneof::FlatRateBenefit(v)) = &proto.DomainSpecificBenefit { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_FlatRateBenefit>()).saturating_add(mem_card_benefit_flat_rate_benefit(v)); }
    if let Some(chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_DomainSpecificBenefitOneof::CategoryBenefit(v)) = &proto.DomainSpecificBenefit { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_CategoryBenefit>()).saturating_add(mem_card_benefit_category_benefit(v)); }
    if let Some(chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_DomainSpecificBenefitOneof::MerchantBenefit(v)) = &proto.DomainSpecificBenefit { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_MerchantBenefit>()).saturating_add(mem_card_benefit_merchant_benefit(v)); }
    m
}

fn mem_card_benefit_category_benefit(
    _proto: &chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_CategoryBenefit,
) -> usize {
    0
}

fn mem_card_benefit_flat_rate_benefit(
    _proto: &chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_FlatRateBenefit,
) -> usize {
    0
}

fn mem_card_benefit_merchant_benefit(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit_MerchantBenefit,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(repeated_header_usage(proto.merchant_domain.capacity()));
    for e in &proto.merchant_domain {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m
}

fn mem_card_issuer(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::CardIssuer,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.issuer_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_chrome_color_info(
    _proto: &chromium_proto::components::sync::protocol::theme_android_specifics::ChromeColorInfo,
) -> usize {
    0
}

fn mem_chrome_version_info(
    proto: &chromium_proto::components::sync::protocol::device_info_specifics::ChromeVersionInfo,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.version_number {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_collaboration_group_specifics(
    proto: &chromium_proto::components::sync::protocol::collaboration_group_specifics::CollaborationGroupSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.collaboration_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.consistency_token {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_comment_data(
    proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.text {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.attribution {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution>()).saturating_add(mem_comment_data_attribution(v));
    }
    if let Some(v) = &proto.order_key {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_OrderKey>()).saturating_add(mem_comment_data_order_key(v));
    }
    m
}

fn mem_comment_data_attribution(
    proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution,
) -> usize {
    let mut m: usize = 0;
    if let Some(chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution_KindOneof::TopLevel(v)) = &proto.kind { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution_CommentTarget>()).saturating_add(mem_comment_data_attribution_comment_target(v)); }
    if let Some(chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution_KindOneof::Parent(v)) = &proto.kind { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution_InReplyTo>()).saturating_add(mem_comment_data_attribution_in_reply_to(v)); }
    m
}

fn mem_comment_data_attribution_comment_target(
    proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution_CommentTarget,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.shared_url_context_uuid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.link_fragment {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution_CommentTarget_FragmentLink>()).saturating_add(mem_comment_data_attribution_comment_target_fragment_link(v));
    }
    m
}

fn mem_comment_data_attribution_comment_target_fragment_link(
    proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution_CommentTarget_FragmentLink,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.fragment {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.text_preview {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_comment_data_attribution_in_reply_to(
    proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_Attribution_InReplyTo,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.parent_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_comment_data_order_key(
    proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData_OrderKey,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.device_guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_comparison_data(
    proto: &chromium_proto::components::sync::protocol::product_comparison_specifics::ComparisonData,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_contact_info_specifics(
    proto: &chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.language_code {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.profile_label {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.name_first {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.name_middle {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.name_last {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.name_last_first {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.name_last_conjunction {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.name_last_second {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.name_full {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.alternative_full_name {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.alternative_given_name {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.alternative_family_name {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.email_address {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.company_name {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_city {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_state {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_zip {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_zip_prefix {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_zip_suffix {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_country {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_street_address {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_sorting_code {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_dependent_locality {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_dependent_sub_locality {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_thoroughfare_name {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_thoroughfare_number {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_subpremise_name {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_apt {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_apt_num {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_apt_type {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_floor {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_landmark {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_between_streets {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_admin_level_2 {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.phone_home_whole_number {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_street_location {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_overflow {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_between_streets_1 {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_between_streets_2 {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_between_streets_or_landmark {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_overflow_and_landmark {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_street_location_and_locality {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    if let Some(v) = &proto.address_thoroughfare_number_and_apt {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken>()).saturating_add(mem_contact_info_specifics_string_token(v));
    }
    m
}

fn mem_contact_info_specifics_observation(
    _proto: &chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_Observation,
) -> usize {
    0
}

fn mem_contact_info_specifics_string_token(
    proto: &chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_StringToken,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.value {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.metadata {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_TokenMetadata>()).saturating_add(mem_contact_info_specifics_token_metadata(v));
    }
    m
}

fn mem_contact_info_specifics_token_metadata(
    proto: &chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_TokenMetadata,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(repeated_header_usage(proto.observations.capacity()));
    for e in &proto.observations {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics_Observation>() + mem_contact_info_specifics_observation(e));
    }
    m
}

fn mem_contextual_task(
    proto: &chromium_proto::components::sync::protocol::contextual_task_specifics::ContextualTask,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.thread_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_contextual_task_specifics(
    proto: &chromium_proto::components::sync::protocol::contextual_task_specifics::ContextualTaskSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(chromium_proto::components::sync::protocol::contextual_task_specifics::ContextualTaskSpecifics_EntityOneof::ContextualTask(v)) = &proto.entity { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contextual_task_specifics::ContextualTask>()).saturating_add(mem_contextual_task(v)); }
    if let Some(chromium_proto::components::sync::protocol::contextual_task_specifics::ContextualTaskSpecifics_EntityOneof::UrlResource(v)) = &proto.entity { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contextual_task_specifics::UrlResource>()).saturating_add(mem_url_resource(v)); }
    m
}

fn mem_cookie_specifics(
    proto: &chromium_proto::components::sync::protocol::cookie_specifics::CookieSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.unique_key {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.value {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.domain {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.path {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.partition_key {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::cookie_specifics::CookieSpecifics_SerializedCookiePartitionKey>()).saturating_add(mem_cookie_specifics_serialized_cookie_partition_key(v));
    }
    m
}

fn mem_cookie_specifics_serialized_cookie_partition_key(
    proto: &chromium_proto::components::sync::protocol::cookie_specifics::CookieSpecifics_SerializedCookiePartitionKey,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.top_level_site {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_cross_user_sharing_public_key(
    proto: &chromium_proto::components::sync::protocol::nigori_specifics::CrossUserSharingPublicKey,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.x25519_public_key {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_data_type_context(
    proto: &chromium_proto::components::sync::protocol::data_type_progress_marker::DataTypeContext,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.context {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_data_type_progress_marker(
    proto: &chromium_proto::components::sync::protocol::data_type_progress_marker::DataTypeProgressMarker,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.token {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.get_update_triggers {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::data_type_progress_marker::GetUpdateTriggers>()).saturating_add(mem_get_update_triggers(v));
    }
    if let Some(v) = &proto.gc_directive {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::data_type_progress_marker::GarbageCollectionDirective>()).saturating_add(mem_garbage_collection_directive(v));
    }
    m
}

fn mem_data_type_state(
    proto: &chromium_proto::components::sync::protocol::data_type_state::DataTypeState,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.progress_marker {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::data_type_progress_marker::DataTypeProgressMarker>()).saturating_add(mem_data_type_progress_marker(v));
    }
    if let Some(v) = &proto.type_context {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::data_type_progress_marker::DataTypeContext>()).saturating_add(mem_data_type_context(v));
    }
    if let Some(v) = &proto.encryption_key_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.cache_guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.authenticated_obfuscated_gaia_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.invalidations.capacity()));
    for e in &proto.invalidations {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::data_type_state::DataTypeState_Invalidation>() + mem_data_type_state_invalidation(e));
    }
    m
}

fn mem_data_type_state_invalidation(
    proto: &chromium_proto::components::sync::protocol::data_type_state::DataTypeState_Invalidation,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.hint {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_deletion_origin(
    proto: &chromium_proto::components::sync::protocol::deletion_origin::DeletionOrigin,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.chromium_version {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.google_play_services_apk_version_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.file_name_possibly_truncated {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.unique_source_tag_no_pii_possibly_truncated {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.google_play_services_sdk_version {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_device_details(
    _proto: &chromium_proto::components::sync::protocol::autofill_specifics::DeviceDetails,
) -> usize {
    0
}

fn mem_device_info_specifics(
    proto: &chromium_proto::components::sync::protocol::device_info_specifics::DeviceInfoSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.cache_guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.client_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.sync_user_agent {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.chrome_version {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.signin_scoped_device_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.feature_fields {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::device_info_specifics::FeatureSpecificFields>()).saturating_add(mem_feature_specific_fields(v));
    }
    if let Some(v) = &proto.sharing_fields {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::device_info_specifics::SharingSpecificFields>()).saturating_add(mem_sharing_specific_fields(v));
    }
    if let Some(v) = &proto.model {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.manufacturer {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.invalidation_fields {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::device_info_specifics::InvalidationSpecificFields>()).saturating_add(mem_invalidation_specific_fields(v));
    }
    if let Some(v) = &proto.paask_fields {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::device_info_specifics::PhoneAsASecurityKeySpecificFields>()).saturating_add(mem_phone_as_a_security_key_specific_fields(v));
    }
    if let Some(v) = &proto.full_hardware_class {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(chromium_proto::components::sync::protocol::device_info_specifics::DeviceInfoSpecifics_ClientVersionInfoOneof::ChromeVersionInfo(v)) = &proto.client_version_info { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::device_info_specifics::ChromeVersionInfo>()).saturating_add(mem_chrome_version_info(v)); }
    if let Some(chromium_proto::components::sync::protocol::device_info_specifics::DeviceInfoSpecifics_ClientVersionInfoOneof::GooglePlayServicesVersionInfo(v)) = &proto.client_version_info { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::device_info_specifics::GooglePlayServicesVersionInfo>()).saturating_add(mem_google_play_services_version_info(v)); }
    if let Some(v) = &proto.android_os_build_fingerprint_prefix {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.server_determined_model_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.personal_context_fields {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::device_info_specifics::PersonalContextSpecificFields>()).saturating_add(mem_personal_context_specific_fields(v));
    }
    if let Some(v) = &proto.browser_actuator_fields {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::device_info_specifics::BrowserActuatorSpecificFields>()).saturating_add(mem_browser_actuator_specific_fields(v));
    }
    m
}

fn mem_dictionary_specifics(
    proto: &chromium_proto::components::sync::protocol::dictionary_specifics::DictionarySpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.word {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_driver_license(
    proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::DriverLicense,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.masked_number {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.owner_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.country_code {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.region {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.issue_date {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::autofill_valuable_specifics::NaiveDate,
            >())
            .saturating_add(mem_naive_date(v));
    }
    if let Some(v) = &proto.expiration_date {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::autofill_valuable_specifics::NaiveDate,
            >())
            .saturating_add(mem_naive_date(v));
    }
    m
}

fn mem_eligible_price_range(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::EligiblePriceRange,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.currency {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_encrypted_data(
    proto: &chromium_proto::components::sync::protocol::encryption::EncryptedData,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.key_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.blob {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.blob_v2 {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_encrypted_tab_context_container_specifics(
    proto: &chromium_proto::components::sync::protocol::encrypted_tab_context_container_specifics::EncryptedTabContextContainerSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.uuid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.deprecated_encryption_key {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::agile_encryption_keys::AgileSymmetricKeySet>()).saturating_add(mem_agile_symmetric_key_set(v));
    }
    if let Some(v) = &proto.container_access_token {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.encryption_key {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_encrypted_tab_context_item_specifics(
    proto: &chromium_proto::components::sync::protocol::encrypted_tab_context_item_specifics::EncryptedTabContextItemSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.container_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.item_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.deprecated_encrypted_content {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::encryption::EncryptedData,
            >())
            .saturating_add(mem_encrypted_data(v));
    }
    if let Some(v) = &proto.encrypted_content {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_entity_metadata(
    proto: &chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.client_tag_hash {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.server_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.specifics_hash {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.base_specifics_hash {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.possibly_trimmed_base_specifics {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics,
            >())
            .saturating_add(mem_entity_specifics(v));
    }
    if let Some(v) = &proto.deleted_by_version {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.collaboration {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_CollaborationMetadata>()).saturating_add(mem_entity_metadata_collaboration_metadata(v));
    }
    if let Some(v) = &proto.deletion_origin {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::deletion_origin::DeletionOrigin,
            >())
            .saturating_add(mem_deletion_origin(v));
    }
    if let Some(v) = &proto.attachment_metadata {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_AttachmentMetadata>()).saturating_add(mem_entity_metadata_attachment_metadata(v));
    }
    m
}

fn mem_entity_metadata_attachment_metadata(
    proto: &chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_AttachmentMetadata,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.attachment {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::attachment::Attachment,
            >())
            .saturating_add(mem_attachment(v));
    }
    if let Some(v) = &proto.pending_upload {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_AttachmentMetadata_PendingUpload>()).saturating_add(mem_entity_metadata_attachment_metadata_pending_upload(v));
    }
    m
}

fn mem_entity_metadata_attachment_metadata_pending_upload(
    proto: &chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_AttachmentMetadata_PendingUpload,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.file_path {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.upload_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_entity_metadata_collaboration_metadata(
    proto: &chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_CollaborationMetadata,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.collaboration_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.creation_attribution {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_CollaborationMetadata_Attribution>()).saturating_add(mem_entity_metadata_collaboration_metadata_attribution(v));
    }
    if let Some(v) = &proto.last_update_attribution {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_CollaborationMetadata_Attribution>()).saturating_add(mem_entity_metadata_collaboration_metadata_attribution(v));
    }
    m
}

fn mem_entity_metadata_collaboration_metadata_attribution(
    proto: &chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata_CollaborationMetadata_Attribution,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.obfuscated_gaia_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_entity_specifics(
    proto: &chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.encrypted {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::encryption::EncryptedData,
            >())
            .saturating_add(mem_encrypted_data(v));
    }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AccountSetting(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::account_setting_specifics::AccountSettingSpecifics>()).saturating_add(mem_account_setting_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::App(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::app_specifics::AppSpecifics>()).saturating_add(mem_app_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AppList(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::app_list_specifics::AppListSpecifics>()).saturating_add(mem_app_list_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AppSetting(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::app_setting_specifics::AppSettingSpecifics>()).saturating_add(mem_app_setting_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::ArcPackage(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::arc_package_specifics::ArcPackageSpecifics>()).saturating_add(mem_arc_package_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Autofill(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_specifics::AutofillSpecifics>()).saturating_add(mem_autofill_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AutofillEntitySuppression(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::AutofillEntitySuppressionSpecifics>()).saturating_add(mem_autofill_entity_suppression_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AutofillProfile(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_specifics::AutofillProfileSpecifics>()).saturating_add(mem_autofill_profile_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AutofillValuable(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_valuable_specifics::AutofillValuableSpecifics>()).saturating_add(mem_autofill_valuable_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AutofillValuableMetadata(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_valuable_metadata_specifics::AutofillValuableMetadataSpecifics>()).saturating_add(mem_autofill_valuable_metadata_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AutofillWallet(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_specifics::AutofillWalletSpecifics>()).saturating_add(mem_autofill_wallet_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AutofillWalletCredential(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_wallet_credential_specifics::AutofillWalletCredentialSpecifics>()).saturating_add(mem_autofill_wallet_credential_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AutofillWalletUsage(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_wallet_usage_specifics::AutofillWalletUsageSpecifics>()).saturating_add(mem_autofill_wallet_usage_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Bookmark(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::bookmark_specifics::BookmarkSpecifics>()).saturating_add(mem_bookmark_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::CollaborationGroup(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::collaboration_group_specifics::CollaborationGroupSpecifics>()).saturating_add(mem_collaboration_group_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::ContactInfo(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contact_info_specifics::ContactInfoSpecifics>()).saturating_add(mem_contact_info_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Cookie(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::cookie_specifics::CookieSpecifics>()).saturating_add(mem_cookie_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::DeviceInfo(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::device_info_specifics::DeviceInfoSpecifics>()).saturating_add(mem_device_info_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Dictionary(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::dictionary_specifics::DictionarySpecifics>()).saturating_add(mem_dictionary_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::EncryptedTabContextContainer(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::encrypted_tab_context_container_specifics::EncryptedTabContextContainerSpecifics>()).saturating_add(mem_encrypted_tab_context_container_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::EncryptedTabContextItem(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::encrypted_tab_context_item_specifics::EncryptedTabContextItemSpecifics>()).saturating_add(mem_encrypted_tab_context_item_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Extension(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::extension_specifics::ExtensionSpecifics>()).saturating_add(mem_extension_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::ExtensionSetting(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::extension_setting_specifics::ExtensionSettingSpecifics>()).saturating_add(mem_extension_setting_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::History(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics>()).saturating_add(mem_history_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::HistoryDeleteDirective(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::history_delete_directive_specifics::HistoryDeleteDirectiveSpecifics>()).saturating_add(mem_history_delete_directive_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::IncomingPasswordSharingInvitation(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::IncomingPasswordSharingInvitationSpecifics>()).saturating_add(mem_incoming_password_sharing_invitation_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::ManagedUserSetting(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::managed_user_setting_specifics::ManagedUserSettingSpecifics>()).saturating_add(mem_managed_user_setting_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Nigori(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics>()).saturating_add(mem_nigori_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::OsPreference(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::os_preference_specifics::OsPreferenceSpecifics>()).saturating_add(mem_os_preference_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::OsPriorityPreference(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::os_priority_preference_specifics::OsPriorityPreferenceSpecifics>()).saturating_add(mem_os_priority_preference_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::OutgoingPasswordSharingInvitation(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::OutgoingPasswordSharingInvitationSpecifics>()).saturating_add(mem_outgoing_password_sharing_invitation_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Password(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::password_specifics::PasswordSpecifics>()).saturating_add(mem_password_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Preference(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::preference_specifics::PreferenceSpecifics>()).saturating_add(mem_preference_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Printer(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::printer_specifics::PrinterSpecifics>()).saturating_add(mem_printer_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::PrintersAuthorizationServer(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::printers_authorization_server_specifics::PrintersAuthorizationServerSpecifics>()).saturating_add(mem_printers_authorization_server_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::PriorityPreference(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::priority_preference_specifics::PriorityPreferenceSpecifics>()).saturating_add(mem_priority_preference_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::ProductComparison(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparisonSpecifics>()).saturating_add(mem_product_comparison_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::ReadingList(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::reading_list_specifics::ReadingListSpecifics>()).saturating_add(mem_reading_list_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::SavedTabGroup(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroupSpecifics>()).saturating_add(mem_saved_tab_group_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::SearchEngine(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::search_engine_specifics::SearchEngineSpecifics>()).saturating_add(mem_search_engine_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::SecurityEvent(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::security_event_specifics::SecurityEventSpecifics>()).saturating_add(mem_security_event_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::SendTabToSelf(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::send_tab_to_self_specifics::SendTabToSelfSpecifics>()).saturating_add(mem_send_tab_to_self_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Session(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::session_specifics::SessionSpecifics>()).saturating_add(mem_session_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::SharedComment(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::shared_comment_specifics::SharedCommentSpecifics>()).saturating_add(mem_shared_comment_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::SharedTabGroupAccountData(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabGroupAccountDataSpecifics>()).saturating_add(mem_shared_tab_group_account_data_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::SharedTabGroupData(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTabGroupDataSpecifics>()).saturating_add(mem_shared_tab_group_data_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::SharingMessage(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics>()).saturating_add(mem_sharing_message_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Theme(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics>()).saturating_add(mem_theme_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::ThemeAndroid(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::theme_android_specifics::ThemeAndroidSpecifics>()).saturating_add(mem_theme_android_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::ThemeIos(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::theme_ios_specifics::ThemeIosSpecifics>()).saturating_add(mem_theme_ios_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::TypedUrl(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::typed_url_specifics::TypedUrlSpecifics>()).saturating_add(mem_typed_url_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::UserConsent(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics>()).saturating_add(mem_user_consent_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::UserEvent(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics>()).saturating_add(mem_user_event_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::WalletMetadata(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_specifics::WalletMetadataSpecifics>()).saturating_add(mem_wallet_metadata_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::WebApp(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::web_app_specifics::WebAppSpecifics>()).saturating_add(mem_web_app_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::WebauthnCredential(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::webauthn_credential_specifics::WebauthnCredentialSpecifics>()).saturating_add(mem_webauthn_credential_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::WifiConfiguration(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::wifi_configuration_specifics::WifiConfigurationSpecifics>()).saturating_add(mem_wifi_configuration_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::WorkspaceDesk(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics>()).saturating_add(mem_workspace_desk_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::WebauthnCredential(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::webauthn_credential_specifics::WebauthnCredentialSpecifics>()).saturating_add(mem_webauthn_credential_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::AiThread(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::ai_thread_specifics::AiThreadSpecifics>()).saturating_add(mem_ai_thread_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::ContextualTask(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::contextual_task_specifics::ContextualTaskSpecifics>()).saturating_add(mem_contextual_task_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Skill(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::skill_specifics::SkillSpecifics>()).saturating_add(mem_skill_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::GeminiThread(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::gemini_thread_specifics::GeminiThreadSpecifics>()).saturating_add(mem_gemini_thread_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Notebook(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::notebook_specifics::NotebookSpecifics>()).saturating_add(mem_notebook_specifics(v)); }
    if let Some(chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics_SpecificsVariantOneof::Journey(v)) = &proto.specifics_variant { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics>()).saturating_add(mem_journey_specifics(v)); }
    m
}

fn mem_entity_suppression_key(
    proto: &chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::EntitySuppressionKey,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.entity_type_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.attributes.capacity()));
    for e in &proto.attributes {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::EntitySuppressionKey_Attribute>() + mem_entity_suppression_key_attribute(e));
    }
    m
}

fn mem_entity_suppression_key_attribute(
    proto: &chromium_proto::components::sync::protocol::autofill_entity_suppression_specifics::EntitySuppressionKey_Attribute,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.value_hash {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_event_ticket(
    proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::EventTicket,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.ticket_holder_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.event_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.event_venue_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.event_venue_address {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.ticket_number {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.issuer_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.logo_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.issuer_domains.capacity()));
    for e in &proto.issuer_domains {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m
}

fn mem_ewallet_creation_option(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::EwalletCreationOption,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.issuer_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.issuer_display_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(
        proto.supported_payment_link_uris.capacity(),
    ));
    for e in &proto.supported_payment_link_uris {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m
}

fn mem_ewallet_details(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::EwalletDetails,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.ewallet_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.account_display_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(
        proto.supported_payment_link_uris.capacity(),
    ));
    for e in &proto.supported_payment_link_uris {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m
}

fn mem_extension_setting_specifics(
    proto: &chromium_proto::components::sync::protocol::extension_setting_specifics::ExtensionSettingSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.extension_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.key {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.value {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_extension_specifics(
    proto: &chromium_proto::components::sync::protocol::extension_specifics::ExtensionSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.version {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.update_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(
        proto
            .disable_reasons_list
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    m
}

fn mem_feature_specific_fields(
    proto: &chromium_proto::components::sync::protocol::device_info_specifics::FeatureSpecificFields,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(
        proto
            .desktop_to_ios_promo_receiving_types
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    m = m.saturating_add(repeated_header_usage(
        proto.glic_experimental_triggering_capabilities.capacity(),
    ));
    for e in &proto.glic_experimental_triggering_capabilities {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m
}

fn mem_flight_reservation(
    proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::FlightReservation,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.flight_number {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.flight_ticket_number {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.flight_confirmation_code {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.passenger_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.departure_airport {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.arrival_airport {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.airline_logo {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.carrier_code {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.issuer_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.issuer_domains.capacity()));
    for e in &proto.issuer_domains {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m
}

fn mem_form_field(
    proto: &chromium_proto::components::sync::protocol::send_tab_to_self_specifics::FormField,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.id_attribute {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.name_attribute {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.form_control_type {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.value {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(
        proto
            .autofill_types
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    m
}

fn mem_form_field_info(
    proto: &chromium_proto::components::sync::protocol::send_tab_to_self_specifics::FormFieldInfo,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(repeated_header_usage(proto.fields.capacity()));
    for e in &proto.fields {
        m = m.saturating_add(
            size_of::<
                chromium_proto::components::sync::protocol::send_tab_to_self_specifics::FormField,
            >() + mem_form_field(e),
        );
    }
    m
}

fn mem_gaia_password_reuse(
    proto: &chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.reuse_detected {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseDetected>()).saturating_add(mem_gaia_password_reuse_password_reuse_detected(v));
    }
    if let Some(v) = &proto.reuse_lookup {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseLookup>()).saturating_add(mem_gaia_password_reuse_password_reuse_lookup(v));
    }
    if let Some(v) = &proto.dialog_interaction {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseDialogInteraction>()).saturating_add(mem_gaia_password_reuse_password_reuse_dialog_interaction(v));
    }
    m
}

fn mem_gaia_password_reuse_password_reuse_detected(
    proto: &chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseDetected,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.status {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseDetected_SafeBrowsingStatus>()).saturating_add(mem_gaia_password_reuse_password_reuse_detected_safe_browsing_status(v));
    }
    m
}

fn mem_gaia_password_reuse_password_reuse_detected_safe_browsing_status(
    _proto: &chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseDetected_SafeBrowsingStatus,
) -> usize {
    0
}

fn mem_gaia_password_reuse_password_reuse_dialog_interaction(
    _proto: &chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseDialogInteraction,
) -> usize {
    0
}

fn mem_gaia_password_reuse_password_reuse_lookup(
    proto: &chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse_PasswordReuseLookup,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.verdict_token {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_garbage_collection_directive(
    proto: &chromium_proto::components::sync::protocol::data_type_progress_marker::GarbageCollectionDirective,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.collaboration_gc {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::data_type_progress_marker::GarbageCollectionDirective_CollaborationGarbageCollection>()).saturating_add(mem_garbage_collection_directive_collaboration_garbage_collection(v));
    }
    m
}

fn mem_garbage_collection_directive_collaboration_garbage_collection(
    proto: &chromium_proto::components::sync::protocol::data_type_progress_marker::GarbageCollectionDirective_CollaborationGarbageCollection,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(repeated_header_usage(
        proto.active_collaboration_ids.capacity(),
    ));
    for e in &proto.active_collaboration_ids {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m
}

fn mem_gemini_thread_specifics(
    proto: &chromium_proto::components::sync::protocol::gemini_thread_specifics::GeminiThreadSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.conversation_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_get_update_triggers(
    proto: &chromium_proto::components::sync::protocol::data_type_progress_marker::GetUpdateTriggers,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(repeated_header_usage(proto.notification_hint.capacity()));
    for e in &proto.notification_hint {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m
}

fn mem_global_id_directive(
    proto: &chromium_proto::components::sync::protocol::history_delete_directive_specifics::GlobalIdDirective,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(proto.global_id.capacity().saturating_mul(size_of::<i64>()));
    m
}

fn mem_google_play_services_version_info(
    proto: &chromium_proto::components::sync::protocol::device_info_specifics::GooglePlayServicesVersionInfo,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.apk_version_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_history_delete_directive_specifics(
    proto: &chromium_proto::components::sync::protocol::history_delete_directive_specifics::HistoryDeleteDirectiveSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(chromium_proto::components::sync::protocol::history_delete_directive_specifics::HistoryDeleteDirectiveSpecifics_DirectiveTypeOneof::GlobalIdDirective(v)) = &proto.directive_type { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::history_delete_directive_specifics::GlobalIdDirective>()).saturating_add(mem_global_id_directive(v)); }
    if let Some(chromium_proto::components::sync::protocol::history_delete_directive_specifics::HistoryDeleteDirectiveSpecifics_DirectiveTypeOneof::TimeRangeDirective(v)) = &proto.directive_type { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::history_delete_directive_specifics::TimeRangeDirective>()).saturating_add(mem_time_range_directive(v)); }
    if let Some(chromium_proto::components::sync::protocol::history_delete_directive_specifics::HistoryDeleteDirectiveSpecifics_DirectiveTypeOneof::UrlDirective(v)) = &proto.directive_type { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::history_delete_directive_specifics::UrlDirective>()).saturating_add(mem_url_directive(v)); }
    m
}

fn mem_history_specifics(
    proto: &chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.originator_cache_guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.redirect_entries.capacity()));
    for e in &proto.redirect_entries {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics_RedirectEntry>() + mem_history_specifics_redirect_entry(e));
    }
    if let Some(v) = &proto.page_transition {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics_PageTransition>()).saturating_add(mem_history_specifics_page_transition(v));
    }
    if let Some(v) = &proto.page_language {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.favicon_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.referrer_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.categories.capacity()));
    for e in &proto.categories {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics_Category>() + mem_history_specifics_category(e));
    }
    m = m.saturating_add(repeated_header_usage(proto.related_searches.capacity()));
    for e in &proto.related_searches {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    if let Some(v) = &proto.app_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_history_specifics_category(
    proto: &chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics_Category,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_history_specifics_page_transition(
    _proto: &chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics_PageTransition,
) -> usize {
    0
}

fn mem_history_specifics_redirect_entry(
    proto: &chromium_proto::components::sync::protocol::history_specifics::HistorySpecifics_RedirectEntry,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_incoming_password_sharing_invitation_specifics(
    proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::IncomingPasswordSharingInvitationSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.sender_info {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::UserInfo>()).saturating_add(mem_user_info(v));
    }
    if let Some(v) = &proto.encrypted_password_sharing_invitation_data {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.client_only_unencrypted_data {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::PasswordSharingInvitationData>()).saturating_add(mem_password_sharing_invitation_data(v));
    }
    m
}

fn mem_invalidation_specific_fields(
    proto: &chromium_proto::components::sync::protocol::device_info_specifics::InvalidationSpecificFields,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.instance_id_token {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(
        proto
            .interested_data_type_ids
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    m
}

fn mem_journey_specifics(
    proto: &chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.journey_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.emoji {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.overview {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.short_overview {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.history_entries.capacity()));
    for e in &proto.history_entries {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_HistoryEntry>() + mem_journey_specifics_history_entry(e));
    }
    m = m.saturating_add(repeated_header_usage(proto.continuation_queries.capacity()));
    for e in &proto.continuation_queries {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_ContinuationQuery>() + mem_journey_specifics_continuation_query(e));
    }
    m = m.saturating_add(repeated_header_usage(proto.collections.capacity()));
    for e in &proto.collections {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_Collection>() + mem_journey_specifics_collection(e));
    }
    m
}

fn mem_journey_specifics_collection(
    proto: &chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_Collection,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.items.capacity()));
    for e in &proto.items {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_CollectionItem>() + mem_journey_specifics_collection_item(e));
    }
    m
}

fn mem_journey_specifics_collection_item(
    proto: &chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_CollectionItem,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.history_entry {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_HistoryEntry>()).saturating_add(mem_journey_specifics_history_entry(v));
    }
    m
}

fn mem_journey_specifics_continuation_query(
    proto: &chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_ContinuationQuery,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.prompt {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_journey_specifics_history_entry(
    _proto: &chromium_proto::components::sync::protocol::journey_specifics::JourneySpecifics_HistoryEntry,
) -> usize {
    0
}

fn mem_known_traveler_number(
    proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::KnownTravelerNumber,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.masked_number {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.owner_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.expiration_date {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::autofill_valuable_specifics::NaiveDate,
            >())
            .saturating_add(mem_naive_date(v));
    }
    m
}

fn mem_linked_app_icon_info(
    proto: &chromium_proto::components::sync::protocol::app_specifics::LinkedAppIconInfo,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_loyalty_card(
    proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::LoyaltyCard,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.merchant_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.program_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.program_logo {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.loyalty_card_number {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.merchant_domains.capacity()));
    for e in &proto.merchant_domains {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m
}

fn mem_managed_user_setting_specifics(
    proto: &chromium_proto::components::sync::protocol::managed_user_setting_specifics::ManagedUserSettingSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.value {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_meta_info(
    proto: &chromium_proto::components::sync::protocol::bookmark_specifics::MetaInfo,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.key {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.value {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_naive_date(
    _proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::NaiveDate,
) -> usize {
    0
}

fn mem_national_id_card(
    proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::NationalIdCard,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.masked_number {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.owner_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.country_code {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.issue_date {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::autofill_valuable_specifics::NaiveDate,
            >())
            .saturating_add(mem_naive_date(v));
    }
    if let Some(v) = &proto.expiration_date {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::autofill_valuable_specifics::NaiveDate,
            >())
            .saturating_add(mem_naive_date(v));
    }
    m
}

fn mem_navigation_redirect(
    proto: &chromium_proto::components::sync::protocol::tab_navigation::NavigationRedirect,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_nigori_key(
    proto: &chromium_proto::components::sync::protocol::nigori_specifics::NigoriKey,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.encryption_key {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.mac_key {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_nigori_specifics(
    proto: &chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.encryption_keybag {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::encryption::EncryptedData,
            >())
            .saturating_add(mem_encrypted_data(v));
    }
    if let Some(v) = &proto.keystore_decryptor_token {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::encryption::EncryptedData,
            >())
            .saturating_add(mem_encrypted_data(v));
    }
    if let Some(v) = &proto.custom_passphrase_key_derivation_salt {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.trusted_vault_debug_info {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics_TrustedVaultDebugInfo>()).saturating_add(mem_nigori_specifics_trusted_vault_debug_info(v));
    }
    if let Some(v) = &proto.cross_user_sharing_public_key {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::nigori_specifics::CrossUserSharingPublicKey>()).saturating_add(mem_cross_user_sharing_public_key(v));
    }
    m
}

fn mem_nigori_specifics_trusted_vault_debug_info(
    proto: &chromium_proto::components::sync::protocol::nigori_specifics::NigoriSpecifics_TrustedVaultDebugInfo,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.auto_upgrade_experiment_group {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::nigori_specifics::TrustedVaultAutoUpgradeExperimentGroup>()).saturating_add(mem_trusted_vault_auto_upgrade_experiment_group(v));
    }
    m
}

fn mem_notebook(
    _proto: &chromium_proto::components::sync::protocol::notebook_specifics::Notebook,
) -> usize {
    0
}

fn mem_notebook_specifics(
    proto: &chromium_proto::components::sync::protocol::notebook_specifics::NotebookSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.uuid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(chromium_proto::components::sync::protocol::notebook_specifics::NotebookSpecifics_EntityOneof::Notebook(v)) = &proto.entity { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::notebook_specifics::Notebook>()).saturating_add(mem_notebook(v)); }
    m
}

fn mem_ntp_custom_background(
    proto: &chromium_proto::components::sync::protocol::theme_types::NtpCustomBackground,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.attribution_line_1 {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.attribution_line_2 {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.attribution_action_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.collection_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.resume_token {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_offer(
    proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::Offer,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.issuer_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.provider_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.offer_short_title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.offer_code {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.offer_title_image_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.issuer_domains.capacity()));
    for e in &proto.issuer_domains {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    if let Some(v) = &proto.description {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_order(
    proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::Order,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.account {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.order_date {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::autofill_valuable_specifics::NaiveDate,
            >())
            .saturating_add(mem_naive_date(v));
    }
    if let Some(v) = &proto.merchant_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.merchant_domain {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.product_names.capacity()));
    for e in &proto.product_names {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m
}

fn mem_os_preference_specifics(
    proto: &chromium_proto::components::sync::protocol::os_preference_specifics::OsPreferenceSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.preference {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::preference_specifics::PreferenceSpecifics>()).saturating_add(mem_preference_specifics(v));
    }
    m
}

fn mem_os_priority_preference_specifics(
    proto: &chromium_proto::components::sync::protocol::os_priority_preference_specifics::OsPriorityPreferenceSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.preference {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::preference_specifics::PreferenceSpecifics>()).saturating_add(mem_preference_specifics(v));
    }
    m
}

fn mem_outgoing_password_sharing_invitation_specifics(
    proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::OutgoingPasswordSharingInvitationSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.recipient_user_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.encrypted_password_sharing_invitation_data {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.client_only_unencrypted_data {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::PasswordSharingInvitationData>()).saturating_add(mem_password_sharing_invitation_data(v));
    }
    m
}

fn mem_page_context(
    proto: &chromium_proto::components::sync::protocol::send_tab_to_self_specifics::PageContext,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.form_field_info {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::send_tab_to_self_specifics::FormFieldInfo>()).saturating_add(mem_form_field_info(v));
    }
    if let Some(v) = &proto.scroll_position {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::send_tab_to_self_specifics::ScrollPosition>()).saturating_add(mem_scroll_position(v));
    }
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_passport(
    proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::Passport,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.masked_number {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.owner_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.country_code {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.issue_date {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::autofill_valuable_specifics::NaiveDate,
            >())
            .saturating_add(mem_naive_date(v));
    }
    if let Some(v) = &proto.expiration_date {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::autofill_valuable_specifics::NaiveDate,
            >())
            .saturating_add(mem_naive_date(v));
    }
    m
}

fn mem_password_issues(
    proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordIssues,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.leaked_password_issue {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::password_specifics::PasswordIssues_PasswordIssue>()).saturating_add(mem_password_issues_password_issue(v));
    }
    if let Some(v) = &proto.reused_password_issue {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::password_specifics::PasswordIssues_PasswordIssue>()).saturating_add(mem_password_issues_password_issue(v));
    }
    if let Some(v) = &proto.weak_password_issue {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::password_specifics::PasswordIssues_PasswordIssue>()).saturating_add(mem_password_issues_password_issue(v));
    }
    if let Some(v) = &proto.phished_password_issue {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::password_specifics::PasswordIssues_PasswordIssue>()).saturating_add(mem_password_issues_password_issue(v));
    }
    m
}

fn mem_password_issues_password_issue(
    _proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordIssues_PasswordIssue,
) -> usize {
    0
}

fn mem_password_sharing_invitation_data(
    proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::PasswordSharingInvitationData,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.password_group_data {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::PasswordSharingInvitationData_PasswordGroupData>()).saturating_add(mem_password_sharing_invitation_data_password_group_data(v));
    }
    m
}

fn mem_password_sharing_invitation_data_password_group_data(
    proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::PasswordSharingInvitationData_PasswordGroupData,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.username_value {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.password_value {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.element_data.capacity()));
    for e in &proto.element_data {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::PasswordSharingInvitationData_PasswordGroupElementData>() + mem_password_sharing_invitation_data_password_group_element_data(e));
    }
    m
}

fn mem_password_sharing_invitation_data_password_group_element_data(
    proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::PasswordSharingInvitationData_PasswordGroupElementData,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.signon_realm {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.origin {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.username_element {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.password_element {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.display_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.avatar_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_password_specifics(
    proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.encrypted {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::encryption::EncryptedData,
            >())
            .saturating_add(mem_encrypted_data(v));
    }
    if let Some(v) = &proto.unencrypted_metadata {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsMetadata>()).saturating_add(mem_password_specifics_metadata(v));
    }
    if let Some(v) = &proto.client_only_encrypted_data {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData>()).saturating_add(mem_password_specifics_data(v));
    }
    if let Some(v) = &proto.encrypted_notes_backup {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::encryption::EncryptedData,
            >())
            .saturating_add(mem_encrypted_data(v));
    }
    m
}

fn mem_password_specifics_data(
    proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.signon_realm {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.origin {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.action {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.username_element {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.username_value {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.password_element {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.password_value {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.display_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.avatar_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.federation_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.password_issues {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::password_specifics::PasswordIssues,
            >())
            .saturating_add(mem_password_issues(v));
    }
    if let Some(v) = &proto.notes {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData_Notes>()).saturating_add(mem_password_specifics_data_notes(v));
    }
    if let Some(v) = &proto.sender_email {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.sender_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.sender_profile_image_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_password_specifics_data_notes(
    proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData_Notes,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(repeated_header_usage(proto.note.capacity()));
    for e in &proto.note {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData_Notes_Note>() + mem_password_specifics_data_notes_note(e));
    }
    m
}

fn mem_password_specifics_data_notes_note(
    proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsData_Notes_Note,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.unique_display_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.value {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_password_specifics_metadata(
    proto: &chromium_proto::components::sync::protocol::password_specifics::PasswordSpecificsMetadata,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.password_issues {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::password_specifics::PasswordIssues,
            >())
            .saturating_add(mem_password_issues(v));
    }
    m
}

fn mem_payment_instrument(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrument,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(
        proto
            .supported_rails
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    if let Some(v) = &proto.display_icon_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrument_InstrumentDetailsOneof::BankAccount(v)) = &proto.instrument_details { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_specifics::BankAccountDetails>()).saturating_add(mem_bank_account_details(v)); }
    if let Some(v) = &proto.nickname {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrument_InstrumentDetailsOneof::Iban(v)) = &proto.instrument_details { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_specifics::WalletMaskedIban>()).saturating_add(mem_wallet_masked_iban(v)); }
    if let Some(chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrument_InstrumentDetailsOneof::EwalletDetails(v)) = &proto.instrument_details { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_specifics::EwalletDetails>()).saturating_add(mem_ewallet_details(v)); }
    if let Some(v) = &proto.device_details {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::autofill_specifics::DeviceDetails,
            >())
            .saturating_add(mem_device_details(v));
    }
    if let Some(chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrument_InstrumentDetailsOneof::BnplIssuerDetails(v)) = &proto.instrument_details { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_specifics::BnplIssuerDetails>()).saturating_add(mem_bnpl_issuer_details(v)); }
    m = m.saturating_add(
        proto
            .action_required
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    m
}

fn mem_payment_instrument_creation_option(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrumentCreationOption,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrumentCreationOption_CreationOptionOneof::BuyNowPayLaterOption(v)) = &proto.creation_option { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_specifics::BnplCreationOption>()).saturating_add(mem_bnpl_creation_option(v)); }
    if let Some(chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrumentCreationOption_CreationOptionOneof::EwalletCreationOption(v)) = &proto.creation_option { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_specifics::EwalletCreationOption>()).saturating_add(mem_ewallet_creation_option(v)); }
    if let Some(chromium_proto::components::sync::protocol::autofill_specifics::PaymentInstrumentCreationOption_CreationOptionOneof::PixCreationOption(v)) = &proto.creation_option { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::autofill_specifics::PixCreationOption>()).saturating_add(mem_pix_creation_option(v)); }
    m
}

fn mem_payments_customer_data(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::PaymentsCustomerData,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_persisted_entity_data(
    proto: &chromium_proto::components::sync::protocol::persisted_entity_data::PersistedEntityData,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.specifics {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics,
            >())
            .saturating_add(mem_entity_specifics(v));
    }
    m
}

fn mem_personal_context_specific_fields(
    proto: &chromium_proto::components::sync::protocol::device_info_specifics::PersonalContextSpecificFields,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.p256dh_v2 {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.serialized_tink_keyset {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_phone_as_a_security_key_specific_fields(
    proto: &chromium_proto::components::sync::protocol::device_info_specifics::PhoneAsASecurityKeySpecificFields,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.contact_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.peer_public_key_x962 {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.google_credential_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.secret {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_pix_creation_option(
    _proto: &chromium_proto::components::sync::protocol::autofill_specifics::PixCreationOption,
) -> usize {
    0
}

fn mem_preference_specifics(
    proto: &chromium_proto::components::sync::protocol::preference_specifics::PreferenceSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.value {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_printer_ppd_reference(
    proto: &chromium_proto::components::sync::protocol::printer_specifics::PrinterPPDReference,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.user_supplied_ppd_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.effective_make_and_model {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_printer_specifics(
    proto: &chromium_proto::components::sync::protocol::printer_specifics::PrinterSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.display_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.description {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.manufacturer {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.model {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.uri {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.uuid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.ppd_reference {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::printer_specifics::PrinterPPDReference,
            >())
            .saturating_add(mem_printer_ppd_reference(v));
    }
    if let Some(v) = &proto.make_and_model {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_printers_authorization_server_specifics(
    proto: &chromium_proto::components::sync::protocol::printers_authorization_server_specifics::PrintersAuthorizationServerSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.uri {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_priority_preference_specifics(
    proto: &chromium_proto::components::sync::protocol::priority_preference_specifics::PriorityPreferenceSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.preference {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::preference_specifics::PreferenceSpecifics>()).saturating_add(mem_preference_specifics(v));
    }
    m
}

fn mem_product_comparison(
    proto: &chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparison,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_product_comparison_item(
    proto: &chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparisonItem,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.product_comparison_uuid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.unique_position {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::unique_position::UniquePosition,
            >())
            .saturating_add(mem_unique_position(v));
    }
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_product_comparison_specifics(
    proto: &chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparisonSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.uuid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.data.capacity()));
    for e in &proto.data {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::product_comparison_specifics::ComparisonData>() + mem_comparison_data(e));
    }
    if let Some(chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparisonSpecifics_EntityOneof::ProductComparison(v)) = &proto.entity { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparison>()).saturating_add(mem_product_comparison(v)); }
    if let Some(chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparisonSpecifics_EntityOneof::ProductComparisonItem(v)) = &proto.entity { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::product_comparison_specifics::ProductComparisonItem>()).saturating_add(mem_product_comparison_item(v)); }
    m
}

fn mem_reading_list_specifics(
    proto: &chromium_proto::components::sync::protocol::reading_list_specifics::ReadingListSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.entry_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_redress_number(
    proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::RedressNumber,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.masked_number {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.owner_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_replaced_navigation(
    proto: &chromium_proto::components::sync::protocol::tab_navigation::ReplacedNavigation,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.first_committed_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_saved_tab_group(
    proto: &chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroup,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.bookmark_node_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_saved_tab_group_specifics(
    proto: &chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroupSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroupSpecifics_EntityOneof::Group(v)) = &proto.entity { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroup>()).saturating_add(mem_saved_tab_group(v)); }
    if let Some(chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroupSpecifics_EntityOneof::Tab(v)) = &proto.entity { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroupTab>()).saturating_add(mem_saved_tab_group_tab(v)); }
    if let Some(v) = &proto.attribution_metadata {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::tab_group_attribution_metadata::AttributionMetadata>()).saturating_add(mem_attribution_metadata(v));
    }
    m
}

fn mem_saved_tab_group_tab(
    proto: &chromium_proto::components::sync::protocol::saved_tab_group_specifics::SavedTabGroupTab,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.group_guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_scroll_position(
    proto: &chromium_proto::components::sync::protocol::send_tab_to_self_specifics::ScrollPosition,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.text_fragment {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::send_tab_to_self_specifics::TextFragmentData>()).saturating_add(mem_text_fragment_data(v));
    }
    m
}

fn mem_search_engine_specifics(
    proto: &chromium_proto::components::sync::protocol::search_engine_specifics::SearchEngineSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.short_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.keyword {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.favicon_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.originating_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.input_encodings {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.suggestions_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.sync_guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.alternate_urls.capacity()));
    for e in &proto.alternate_urls {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    if let Some(v) = &proto.image_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.search_url_post_params {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.suggestions_url_post_params {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.image_url_post_params {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.new_tab_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_security_event_specifics(
    proto: &chromium_proto::components::sync::protocol::security_event_specifics::SecurityEventSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(chromium_proto::components::sync::protocol::security_event_specifics::SecurityEventSpecifics_EventOneof::GaiaPasswordReuseEvent(v)) = &proto.event { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse>()).saturating_add(mem_gaia_password_reuse(v)); }
    m
}

fn mem_send_tab_to_self_specifics(
    proto: &chromium_proto::components::sync::protocol::send_tab_to_self_specifics::SendTabToSelfSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.device_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.target_device_sync_cache_guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.page_context {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::send_tab_to_self_specifics::PageContext,
            >())
            .saturating_add(mem_page_context(v));
    }
    if let Some(v) = &proto.encrypted_page_context {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::encryption::EncryptedData,
            >())
            .saturating_add(mem_encrypted_data(v));
    }
    m = m.saturating_add(repeated_header_usage(proto.navigation.capacity()));
    for e in &proto.navigation {
        m = m.saturating_add(
            size_of::<chromium_proto::components::sync::protocol::tab_navigation::TabNavigation>()
                + mem_tab_navigation(e),
        );
    }
    m
}

fn mem_session_header(
    proto: &chromium_proto::components::sync::protocol::session_specifics::SessionHeader,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(repeated_header_usage(proto.window.capacity()));
    for e in &proto.window {
        m = m.saturating_add(
            size_of::<chromium_proto::components::sync::protocol::session_specifics::SessionWindow>(
            ) + mem_session_window(e),
        );
    }
    if let Some(v) = &proto.client_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_session_specifics(
    proto: &chromium_proto::components::sync::protocol::session_specifics::SessionSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.session_tag {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(chromium_proto::components::sync::protocol::session_specifics::SessionSpecifics_ContentOneof::Header(v)) = &proto.content { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::session_specifics::SessionHeader>()).saturating_add(mem_session_header(v)); }
    if let Some(chromium_proto::components::sync::protocol::session_specifics::SessionSpecifics_ContentOneof::Tab(v)) = &proto.content { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::session_specifics::SessionTab>()).saturating_add(mem_session_tab(v)); }
    if let Some(chromium_proto::components::sync::protocol::session_specifics::SessionSpecifics_ContentOneof::TabScreenshot(v)) = &proto.content { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::session_specifics::SessionTabScreenshot>()).saturating_add(mem_session_tab_screenshot(v)); }
    m
}

fn mem_session_tab(
    proto: &chromium_proto::components::sync::protocol::session_specifics::SessionTab,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.extension_app_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.navigation.capacity()));
    for e in &proto.navigation {
        m = m.saturating_add(
            size_of::<chromium_proto::components::sync::protocol::tab_navigation::TabNavigation>()
                + mem_tab_navigation(e),
        );
    }
    if let Some(v) = &proto.favicon {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.favicon_source {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(
        proto
            .variation_id
            .capacity()
            .saturating_mul(size_of::<u64>()),
    );
    if let Some(v) = &proto.saved_tab_guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_session_tab_screenshot(
    proto: &chromium_proto::components::sync::protocol::session_specifics::SessionTabScreenshot,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.screenshot_data {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_session_window(
    proto: &chromium_proto::components::sync::protocol::session_specifics::SessionWindow,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(proto.tab.capacity().saturating_mul(size_of::<i32>()));
    m
}

fn mem_shared_comment_specifics(
    proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::SharedCommentSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.uuid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.context_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(chromium_proto::components::sync::protocol::shared_comment_specifics::SharedCommentSpecifics_EntityOneof::Comment(v)) = &proto.entity { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::shared_comment_specifics::CommentData>()).saturating_add(mem_comment_data(v)); }
    if let Some(chromium_proto::components::sync::protocol::shared_comment_specifics::SharedCommentSpecifics_EntityOneof::SharedUrlContext(v)) = &proto.entity { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::shared_comment_specifics::SharedUrlContext>()).saturating_add(mem_shared_url_context(v)); }
    m
}

fn mem_shared_tab(
    proto: &chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTab,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.shared_tab_group_guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.unique_position {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::unique_position::UniquePosition,
            >())
            .saturating_add(mem_unique_position(v));
    }
    m
}

fn mem_shared_tab_details(
    proto: &chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabDetails,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.shared_tab_group_guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_shared_tab_group(
    proto: &chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTabGroup,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.originating_tab_group_guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_shared_tab_group_account_data_specifics(
    proto: &chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabGroupAccountDataSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.collaboration_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabGroupAccountDataSpecifics_EntityOneof::SharedTabDetails(v)) = &proto.entity { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabDetails>()).saturating_add(mem_shared_tab_details(v)); }
    if let Some(chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabGroupAccountDataSpecifics_EntityOneof::SharedTabGroupDetails(v)) = &proto.entity { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabGroupDetails>()).saturating_add(mem_shared_tab_group_details(v)); }
    m
}

fn mem_shared_tab_group_data_specifics(
    proto: &chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTabGroupDataSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTabGroupDataSpecifics_EntityOneof::TabGroup(v)) = &proto.entity { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTabGroup>()).saturating_add(mem_shared_tab_group(v)); }
    if let Some(chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTabGroupDataSpecifics_EntityOneof::Tab(v)) = &proto.entity { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::shared_tab_group_data_specifics::SharedTab>()).saturating_add(mem_shared_tab(v)); }
    m
}

fn mem_shared_tab_group_details(
    _proto: &chromium_proto::components::sync::protocol::shared_tab_group_account_data_specifics::SharedTabGroupDetails,
) -> usize {
    0
}

fn mem_shared_url_context(
    proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::SharedUrlContext,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(repeated_header_usage(proto.representations.capacity()));
    for e in &proto.representations {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::shared_comment_specifics::SharedUrlContext_UrlRepresentation>() + mem_shared_url_context_url_representation(e));
    }
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_shared_url_context_url_representation(
    proto: &chromium_proto::components::sync::protocol::shared_comment_specifics::SharedUrlContext_UrlRepresentation,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.value {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.version {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_sharing_message_specifics(
    proto: &chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.message_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.channel_configuration {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration>()).saturating_add(mem_sharing_message_specifics_channel_configuration(v));
    }
    if let Some(v) = &proto.payload {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.unencrypted_payload {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::unencrypted_sharing_message::UnencryptedSharingMessage>()).saturating_add(mem_unencrypted_sharing_message(v));
    }
    m
}

fn mem_sharing_message_specifics_channel_configuration(
    proto: &chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration,
) -> usize {
    let mut m: usize = 0;
    if let Some(chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration_ChannelConfigurationOneof::Fcm(v)) = &proto.channel_configuration { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration_FCMChannelConfiguration>()).saturating_add(mem_sharing_message_specifics_channel_configuration_fcm_channel_configuration(v)); }
    if let Some(chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration_ChannelConfigurationOneof::Server(v)) = &proto.channel_configuration { m = m.saturating_add(size_of::<String>()).saturating_add(string_usage(v.capacity())); }
    if let Some(chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration_ChannelConfigurationOneof::Chime(v)) = &proto.channel_configuration { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration_ChimeChannelConfiguration>()).saturating_add(mem_sharing_message_specifics_channel_configuration_chime_channel_configuration(v)); }
    m
}

fn mem_sharing_message_specifics_channel_configuration_chime_channel_configuration(
    proto: &chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration_ChimeChannelConfiguration,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.device_token {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.type_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.representative_target_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_sharing_message_specifics_channel_configuration_fcm_channel_configuration(
    proto: &chromium_proto::components::sync::protocol::sharing_message_specifics::SharingMessageSpecifics_ChannelConfiguration_FCMChannelConfiguration,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.token {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_sharing_specific_fields(
    proto: &chromium_proto::components::sync::protocol::device_info_specifics::SharingSpecificFields,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(
        proto
            .enabled_features
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    if let Some(v) = &proto.sender_id_fcm_token_v2 {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.sender_id_p256dh_v2 {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.sender_id_auth_secret_v2 {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.chime_representative_target_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_shipment(
    proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::Shipment,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.tracking_number {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.delivery_zip_code {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.shipping_date {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::autofill_valuable_specifics::NaiveDate,
            >())
            .saturating_add(mem_naive_date(v));
    }
    if let Some(v) = &proto.carrier_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.carrier_domain {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.merchant_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.product_names.capacity()));
    for e in &proto.product_names {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m
}

fn mem_simple_skill(
    proto: &chromium_proto::components::sync::protocol::skill_specifics::SimpleSkill,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.prompt {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.description {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_skill_specifics(
    proto: &chromium_proto::components::sync::protocol::skill_specifics::SkillSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.icon {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.simple_skill {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::skill_specifics::SimpleSkill,
            >())
            .saturating_add(mem_simple_skill(v));
    }
    if let Some(v) = &proto.source_skill_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_sync_entity(
    proto: &chromium_proto::components::sync::protocol::sync_entity::SyncEntity,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.id_string {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.parent_id_string {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.non_unique_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.server_defined_unique_tag {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.unique_position {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::unique_position::UniquePosition,
            >())
            .saturating_add(mem_unique_position(v));
    }
    if let Some(v) = &proto.originator_cache_guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.originator_client_item_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.specifics {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics,
            >())
            .saturating_add(mem_entity_specifics(v));
    }
    if let Some(v) = &proto.client_tag_hash {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.collaboration {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::sync_entity::SyncEntity_CollaborationMetadata>()).saturating_add(mem_sync_entity_collaboration_metadata(v));
    }
    if let Some(v) = &proto.deletion_origin {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::deletion_origin::DeletionOrigin,
            >())
            .saturating_add(mem_deletion_origin(v));
    }
    if let Some(v) = &proto.attachment {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::attachment::Attachment,
            >())
            .saturating_add(mem_attachment(v));
    }
    m
}

fn mem_sync_entity_collaboration_metadata(
    proto: &chromium_proto::components::sync::protocol::sync_entity::SyncEntity_CollaborationMetadata,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.collaboration_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.creation_attribution {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::sync_entity::SyncEntity_CollaborationMetadata_Attribution>()).saturating_add(mem_sync_entity_collaboration_metadata_attribution(v));
    }
    if let Some(v) = &proto.last_update_attribution {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::sync_entity::SyncEntity_CollaborationMetadata_Attribution>()).saturating_add(mem_sync_entity_collaboration_metadata_attribution(v));
    }
    m = m.saturating_add(repeated_header_usage(
        proto.per_field_attributions.capacity(),
    ));
    for e in &proto.per_field_attributions {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::sync_entity::SyncEntity_CollaborationMetadata_PerFieldAttribution>() + mem_sync_entity_collaboration_metadata_per_field_attribution(e));
    }
    m
}

fn mem_sync_entity_collaboration_metadata_attribution(
    proto: &chromium_proto::components::sync::protocol::sync_entity::SyncEntity_CollaborationMetadata_Attribution,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.obfuscated_gaia_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_sync_entity_collaboration_metadata_per_field_attribution(
    proto: &chromium_proto::components::sync::protocol::sync_entity::SyncEntity_CollaborationMetadata_PerFieldAttribution,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.attribution_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.last_update_obfuscated_gaia_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_tab_navigation(
    proto: &chromium_proto::components::sync::protocol::tab_navigation::TabNavigation,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.virtual_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.referrer {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.favicon_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.navigation_redirect.capacity()));
    for e in &proto.navigation_redirect {
        m =
            m.saturating_add(
                size_of::<
                    chromium_proto::components::sync::protocol::tab_navigation::NavigationRedirect,
                >() + mem_navigation_redirect(e),
            );
    }
    if let Some(v) = &proto.last_navigation_redirect_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.page_language {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(
        proto
            .ancestor_task_id
            .capacity()
            .saturating_mul(size_of::<i64>()),
    );
    if let Some(v) = &proto.replaced_navigation {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::tab_navigation::ReplacedNavigation,
            >())
            .saturating_add(mem_replaced_navigation(v));
    }
    m
}

fn mem_text_fragment_data(
    proto: &chromium_proto::components::sync::protocol::send_tab_to_self_specifics::TextFragmentData,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.text_start {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.text_end {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.prefix {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.suffix {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_theme_android_specifics(
    proto: &chromium_proto::components::sync::protocol::theme_android_specifics::ThemeAndroidSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.ntp_background {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::theme_types::NtpCustomBackground,
            >())
            .saturating_add(mem_ntp_custom_background(v));
    }
    if let Some(v) = &proto.user_color_theme {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::theme_types::UserColorTheme,
            >())
            .saturating_add(mem_user_color_theme(v));
    }
    if let Some(v) = &proto.chrome_color_info {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::theme_android_specifics::ChromeColorInfo>()).saturating_add(mem_chrome_color_info(v));
    }
    m
}

fn mem_theme_ios_specifics(
    proto: &chromium_proto::components::sync::protocol::theme_ios_specifics::ThemeIosSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.user_color_theme {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::theme_types::UserColorTheme,
            >())
            .saturating_add(mem_user_color_theme(v));
    }
    if let Some(v) = &proto.ntp_background {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::theme_types::NtpCustomBackground,
            >())
            .saturating_add(mem_ntp_custom_background(v));
    }
    m
}

fn mem_theme_specifics(
    proto: &chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.custom_theme_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.custom_theme_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.custom_theme_update_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics_ColorOneof::AutogeneratedColorTheme(v)) = &proto.color { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics_AutogeneratedColorTheme>()).saturating_add(mem_theme_specifics_autogenerated_color_theme(v)); }
    if let Some(chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics_ColorOneof::UserColorTheme(v)) = &proto.color { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::theme_types::UserColorTheme>()).saturating_add(mem_user_color_theme(v)); }
    if let Some(chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics_ColorOneof::GrayscaleThemeEnabled(v)) = &proto.color { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics_Empty>()).saturating_add(mem_theme_specifics_empty(v)); }
    if let Some(v) = &proto.ntp_background {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::theme_types::NtpCustomBackground,
            >())
            .saturating_add(mem_ntp_custom_background(v));
    }
    m
}

fn mem_theme_specifics_autogenerated_color_theme(
    _proto: &chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics_AutogeneratedColorTheme,
) -> usize {
    0
}

fn mem_theme_specifics_empty(
    _proto: &chromium_proto::components::sync::protocol::theme_specifics::ThemeSpecifics_Empty,
) -> usize {
    0
}

fn mem_time_range_directive(
    proto: &chromium_proto::components::sync::protocol::history_delete_directive_specifics::TimeRangeDirective,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.app_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_transit_pass(
    proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::TransitPass,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.agency_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.passenger_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.transit_pass_number {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.agency_logo_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.agency_domains.capacity()));
    for e in &proto.agency_domains {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m
}

fn mem_trusted_vault_auto_upgrade_experiment_group(
    _proto: &chromium_proto::components::sync::protocol::nigori_specifics::TrustedVaultAutoUpgradeExperimentGroup,
) -> usize {
    0
}

fn mem_typed_url_specifics(
    proto: &chromium_proto::components::sync::protocol::typed_url_specifics::TypedUrlSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(proto.visits.capacity().saturating_mul(size_of::<i64>()));
    m = m.saturating_add(
        proto
            .visit_transitions
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    m
}

fn mem_unencrypted_sharing_message(
    proto: &chromium_proto::components::sync::protocol::unencrypted_sharing_message::UnencryptedSharingMessage,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.sender_guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.sender_device_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_unique_position(
    proto: &chromium_proto::components::sync::protocol::unique_position::UniquePosition,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.value {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.compressed_value {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.custom_compressed_v1 {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_url_directive(
    proto: &chromium_proto::components::sync::protocol::history_delete_directive_specifics::UrlDirective,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.app_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_url_resource(
    proto: &chromium_proto::components::sync::protocol::contextual_task_specifics::UrlResource,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.task_guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_user_color_theme(
    _proto: &chromium_proto::components::sync::protocol::theme_types::UserColorTheme,
) -> usize {
    0
}

fn mem_user_consent_specifics(
    proto: &chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.locale {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.session_id {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_SessionId>()).saturating_add(mem_user_consent_specifics_session_id(v));
    }
    if let Some(v) = &proto.obfuscated_gaia_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_ConsentOneof::SyncConsent(v)) = &proto.consent { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_SyncConsent>()).saturating_add(mem_user_consent_types_sync_consent(v)); }
    if let Some(chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_ConsentOneof::ArcBackupAndRestoreConsent(v)) = &proto.consent { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_ArcBackupAndRestoreConsent>()).saturating_add(mem_user_consent_types_arc_backup_and_restore_consent(v)); }
    if let Some(chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_ConsentOneof::ArcLocationServiceConsent(v)) = &proto.consent { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_ArcGoogleLocationServiceConsent>()).saturating_add(mem_user_consent_types_arc_google_location_service_consent(v)); }
    if let Some(chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_ConsentOneof::ArcPlayTermsOfServiceConsent(v)) = &proto.consent { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_ArcPlayTermsOfServiceConsent>()).saturating_add(mem_user_consent_types_arc_play_terms_of_service_consent(v)); }
    if let Some(chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_ConsentOneof::AssistantActivityControlConsent(v)) = &proto.consent { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_AssistantActivityControlConsent>()).saturating_add(mem_user_consent_types_assistant_activity_control_consent(v)); }
    if let Some(chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_ConsentOneof::AccountPasswordsConsent(v)) = &proto.consent { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_AccountPasswordsConsent>()).saturating_add(mem_user_consent_types_account_passwords_consent(v)); }
    if let Some(chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_ConsentOneof::RecorderSpeakerLabelConsent(v)) = &proto.consent { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_RecorderSpeakerLabelConsent>()).saturating_add(mem_user_consent_types_recorder_speaker_label_consent(v)); }
    if let Some(chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_ConsentOneof::WalletPrivatePassConsent(v)) = &proto.consent { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_WalletPrivatePassConsent>()).saturating_add(mem_user_consent_types_wallet_private_pass_consent(v)); }
    m
}

fn mem_user_consent_specifics_session_id(
    _proto: &chromium_proto::components::sync::protocol::user_consent_specifics::UserConsentSpecifics_SessionId,
) -> usize {
    0
}

fn mem_user_consent_types_account_passwords_consent(
    proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_AccountPasswordsConsent,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(
        proto
            .description_grd_ids
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    m
}

fn mem_user_consent_types_arc_backup_and_restore_consent(
    proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_ArcBackupAndRestoreConsent,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(
        proto
            .description_grd_ids
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    m
}

fn mem_user_consent_types_arc_google_location_service_consent(
    proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_ArcGoogleLocationServiceConsent,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(
        proto
            .description_grd_ids
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    m
}

fn mem_user_consent_types_arc_play_terms_of_service_consent(
    proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_ArcPlayTermsOfServiceConsent,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.play_terms_of_service_hash {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_user_consent_types_assistant_activity_control_consent(
    proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_AssistantActivityControlConsent,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.ui_audit_key {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_user_consent_types_recorder_speaker_label_consent(
    proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_RecorderSpeakerLabelConsent,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(
        proto
            .description_grd_ids
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    m
}

fn mem_user_consent_types_sync_consent(
    proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_SyncConsent,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(
        proto
            .description_grd_ids
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    m
}

fn mem_user_consent_types_wallet_private_pass_consent(
    proto: &chromium_proto::components::sync::protocol::user_consent_types::UserConsentTypes_WalletPrivatePassConsent,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(
        proto
            .description_grd_ids
            .capacity()
            .saturating_mul(size_of::<i32>()),
    );
    m
}

fn mem_user_display_info(
    proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::UserDisplayInfo,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.email {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.display_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.profile_image_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_user_event_specifics(
    proto: &chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_EventOneof::TestEvent(v)) = &proto.event { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_Test>()).saturating_add(mem_user_event_specifics_test(v)); }
    if let Some(chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_EventOneof::GaiaPasswordReuseEvent(v)) = &proto.event { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::gaia_password_reuse::GaiaPasswordReuse>()).saturating_add(mem_gaia_password_reuse(v)); }
    if let Some(chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_EventOneof::GaiaPasswordCapturedEvent(v)) = &proto.event { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_GaiaPasswordCaptured>()).saturating_add(mem_user_event_specifics_gaia_password_captured(v)); }
    if let Some(chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_EventOneof::FlocIdComputedEvent(v)) = &proto.event { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_FlocIdComputed>()).saturating_add(mem_user_event_specifics_floc_id_computed(v)); }
    m
}

fn mem_user_event_specifics_floc_id_computed(
    _proto: &chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_FlocIdComputed,
) -> usize {
    0
}

fn mem_user_event_specifics_gaia_password_captured(
    _proto: &chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_GaiaPasswordCaptured,
) -> usize {
    0
}

fn mem_user_event_specifics_test(
    _proto: &chromium_proto::components::sync::protocol::user_event_specifics::UserEventSpecifics_Test,
) -> usize {
    0
}

fn mem_user_info(
    proto: &chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::UserInfo,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.user_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.user_display_info {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::password_sharing_invitation_specifics::UserDisplayInfo>()).saturating_add(mem_user_display_info(v));
    }
    if let Some(v) = &proto.cross_user_sharing_public_key {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::nigori_specifics::CrossUserSharingPublicKey>()).saturating_add(mem_cross_user_sharing_public_key(v));
    }
    m
}

fn mem_vehicle_registration(
    proto: &chromium_proto::components::sync::protocol::autofill_valuable_specifics::VehicleRegistration,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.vehicle_make {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.vehicle_model {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.vehicle_year {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.vehicle_identification_number {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.vehicle_license_plate {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.license_plate_region {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.license_plate_country {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.owner_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.issuer_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.logo_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.owner_address {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_wallet_credit_card_cloud_token_data(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::WalletCreditCardCloudTokenData,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.masked_card_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.suffix {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.art_fife_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.instrument_token {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_wallet_masked_credit_card(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::WalletMaskedCreditCard,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.name_on_card {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.last_four {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.billing_address_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.bank_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.nickname {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.card_issuer {
        m = m
            .saturating_add(size_of::<
                chromium_proto::components::sync::protocol::autofill_specifics::CardIssuer,
            >())
            .saturating_add(mem_card_issuer(v));
    }
    if let Some(v) = &proto.card_art_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.product_description {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.card_benefit.capacity()));
    for e in &proto.card_benefit {
        m = m.saturating_add(
            size_of::<chromium_proto::components::sync::protocol::autofill_specifics::CardBenefit>(
            ) + mem_card_benefit(e),
        );
    }
    if let Some(v) = &proto.product_terms_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_wallet_masked_iban(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::WalletMaskedIban,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.instrument_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.prefix {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.suffix {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.nickname {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_wallet_metadata_specifics(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::WalletMetadataSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.card_billing_address_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_wallet_postal_address(
    proto: &chromium_proto::components::sync::protocol::autofill_specifics::WalletPostalAddress,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.recipient_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.company_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.street_address.capacity()));
    for e in &proto.street_address {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    if let Some(v) = &proto.address_1 {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_2 {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_3 {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.address_4 {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.postal_code {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.sorting_code {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.country_code {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.phone_number {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.language_code {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_web_app_icon_info(
    proto: &chromium_proto::components::sync::protocol::web_app_specifics::WebAppIconInfo,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_web_app_specifics(
    proto: &chromium_proto::components::sync::protocol::web_app_specifics::WebAppSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.start_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.scope {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.icon_infos.capacity()));
    for e in &proto.icon_infos {
        m =
            m.saturating_add(
                size_of::<
                    chromium_proto::components::sync::protocol::web_app_specifics::WebAppIconInfo,
                >() + mem_web_app_icon_info(e),
            );
    }
    if let Some(v) = &proto.user_page_ordinal {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.user_launch_ordinal {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.relative_manifest_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.trusted_icons.capacity()));
    for e in &proto.trusted_icons {
        m =
            m.saturating_add(
                size_of::<
                    chromium_proto::components::sync::protocol::web_app_specifics::WebAppIconInfo,
                >() + mem_web_app_icon_info(e),
            );
    }
    if let Some(v) = &proto.migrated_from_manifest_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_webauthn_credential_specifics(
    proto: &chromium_proto::components::sync::protocol::webauthn_credential_specifics::WebauthnCredentialSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.sync_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.credential_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.rp_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.user_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(
        proto.newly_shadowed_credential_ids.capacity(),
    ));
    for e in &proto.newly_shadowed_credential_ids {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    if let Some(v) = &proto.user_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.user_display_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(chromium_proto::components::sync::protocol::webauthn_credential_specifics::WebauthnCredentialSpecifics_EncryptedDataOneof::PrivateKey(v)) = &proto.encrypted_data { m = m.saturating_add(size_of::<String>()).saturating_add(string_usage(v.capacity())); }
    if let Some(chromium_proto::components::sync::protocol::webauthn_credential_specifics::WebauthnCredentialSpecifics_EncryptedDataOneof::Encrypted(v)) = &proto.encrypted_data { m = m.saturating_add(size_of::<String>()).saturating_add(string_usage(v.capacity())); }
    if let Some(chromium_proto::components::sync::protocol::webauthn_credential_specifics::WebauthnCredentialSpecifics_EncryptedDataOneof::SecurityDomainEncrypted(v)) = &proto.encrypted_data { m = m.saturating_add(size_of::<String>()).saturating_add(string_usage(v.capacity())); }
    m
}

fn mem_wifi_configuration_specifics(
    proto: &chromium_proto::components::sync::protocol::wifi_configuration_specifics::WifiConfigurationSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.hex_ssid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.passphrase {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.proxy_configuration {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::wifi_configuration_specifics::WifiConfigurationSpecifics_ProxyConfiguration>()).saturating_add(mem_wifi_configuration_specifics_proxy_configuration(v));
    }
    m = m.saturating_add(repeated_header_usage(proto.custom_dns.capacity()));
    for e in &proto.custom_dns {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m
}

fn mem_wifi_configuration_specifics_proxy_configuration(
    proto: &chromium_proto::components::sync::protocol::wifi_configuration_specifics::WifiConfigurationSpecifics_ProxyConfiguration,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.autoconfiguration_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.manual_proxy_configuration {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::wifi_configuration_specifics::WifiConfigurationSpecifics_ProxyConfiguration_ManualProxyConfiguration>()).saturating_add(mem_wifi_configuration_specifics_proxy_configuration_manual_proxy_configuration(v));
    }
    m
}

fn mem_wifi_configuration_specifics_proxy_configuration_manual_proxy_configuration(
    proto: &chromium_proto::components::sync::protocol::wifi_configuration_specifics::WifiConfigurationSpecifics_ProxyConfiguration_ManualProxyConfiguration,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.http_proxy_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.secure_http_proxy_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.socks_host_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m = m.saturating_add(repeated_header_usage(proto.excluded_domains.capacity()));
    for e in &proto.excluded_domains {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(e.capacity()));
    }
    m
}

fn mem_workspace_desk_specifics(
    proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.uuid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.desk {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_Desk>()).saturating_add(mem_workspace_desk_specifics_desk(v));
    }
    if let Some(v) = &proto.client_cache_guid {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_workspace_desk_specifics_app(
    proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_App,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.window_bound {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_WindowBound>()).saturating_add(mem_workspace_desk_specifics_window_bound(v));
    }
    if let Some(v) = &proto.app {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_AppOneOf>()).saturating_add(mem_workspace_desk_specifics_app_one_of(v));
    }
    if let Some(v) = &proto.app_name {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.override_url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_workspace_desk_specifics_app_one_of(
    proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_AppOneOf,
) -> usize {
    let mut m: usize = 0;
    if let Some(chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_AppOneOf_AppOneof::BrowserAppWindow(v)) = &proto.app { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_BrowserAppWindow>()).saturating_add(mem_workspace_desk_specifics_browser_app_window(v)); }
    if let Some(chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_AppOneOf_AppOneof::ChromeApp(v)) = &proto.app { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ChromeApp>()).saturating_add(mem_workspace_desk_specifics_chrome_app(v)); }
    if let Some(chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_AppOneOf_AppOneof::ProgressWebApp(v)) = &proto.app { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ProgressiveWebApp>()).saturating_add(mem_workspace_desk_specifics_progressive_web_app(v)); }
    if let Some(chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_AppOneOf_AppOneof::ArcApp(v)) = &proto.app { m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ArcApp>()).saturating_add(mem_workspace_desk_specifics_arc_app(v)); }
    m
}

fn mem_workspace_desk_specifics_arc_app(
    proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ArcApp,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.app_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.minimum_size {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ArcApp_WindowSize>()).saturating_add(mem_workspace_desk_specifics_arc_app_window_size(v));
    }
    if let Some(v) = &proto.maximum_size {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ArcApp_WindowSize>()).saturating_add(mem_workspace_desk_specifics_arc_app_window_size(v));
    }
    if let Some(v) = &proto.bounds_in_root {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_WindowBound>()).saturating_add(mem_workspace_desk_specifics_window_bound(v));
    }
    m
}

fn mem_workspace_desk_specifics_arc_app_window_size(
    _proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ArcApp_WindowSize,
) -> usize {
    0
}

fn mem_workspace_desk_specifics_browser_app_window(
    proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_BrowserAppWindow,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(repeated_header_usage(proto.tabs.capacity()));
    for e in &proto.tabs {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_BrowserAppWindow_BrowserAppTab>() + mem_workspace_desk_specifics_browser_app_window_browser_app_tab(e));
    }
    m = m.saturating_add(repeated_header_usage(proto.tab_groups.capacity()));
    for e in &proto.tab_groups {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_BrowserAppWindow_TabGroup>() + mem_workspace_desk_specifics_browser_app_window_tab_group(e));
    }
    m
}

fn mem_workspace_desk_specifics_browser_app_window_browser_app_tab(
    proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_BrowserAppWindow_BrowserAppTab,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.url {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_workspace_desk_specifics_browser_app_window_tab_group(
    proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_BrowserAppWindow_TabGroup,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.title {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_workspace_desk_specifics_chrome_app(
    proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ChromeApp,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.app_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_workspace_desk_specifics_desk(
    proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_Desk,
) -> usize {
    let mut m: usize = 0;
    m = m.saturating_add(repeated_header_usage(proto.apps.capacity()));
    for e in &proto.apps {
        m = m.saturating_add(size_of::<chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_App>() + mem_workspace_desk_specifics_app(e));
    }
    m
}

fn mem_workspace_desk_specifics_progressive_web_app(
    proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_ProgressiveWebApp,
) -> usize {
    let mut m: usize = 0;
    if let Some(v) = &proto.app_id {
        m = m
            .saturating_add(size_of::<String>())
            .saturating_add(string_usage(v.capacity()));
    }
    m
}

fn mem_workspace_desk_specifics_window_bound(
    _proto: &chromium_proto::components::sync::protocol::workspace_desk_specifics::WorkspaceDeskSpecifics_WindowBound,
) -> usize {
    0
}

impl EstimateMemoryUsage
    for chromium_proto::components::sync::protocol::nigori_specifics::CrossUserSharingPublicKey
{
    fn estimate_memory_usage(&self) -> usize {
        mem_cross_user_sharing_public_key(self)
    }
}

impl EstimateMemoryUsage
    for chromium_proto::components::sync::protocol::data_type_progress_marker::DataTypeContext
{
    fn estimate_memory_usage(&self) -> usize {
        mem_data_type_context(self)
    }
}

impl EstimateMemoryUsage for chromium_proto::components::sync::protocol::data_type_progress_marker::DataTypeProgressMarker {
    fn estimate_memory_usage(&self) -> usize {
        mem_data_type_progress_marker(self)
    }
}

impl EstimateMemoryUsage
    for chromium_proto::components::sync::protocol::data_type_state::DataTypeState
{
    fn estimate_memory_usage(&self) -> usize {
        mem_data_type_state(self)
    }
}

impl EstimateMemoryUsage
    for chromium_proto::components::sync::protocol::deletion_origin::DeletionOrigin
{
    fn estimate_memory_usage(&self) -> usize {
        mem_deletion_origin(self)
    }
}

impl EstimateMemoryUsage
    for chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata
{
    fn estimate_memory_usage(&self) -> usize {
        mem_entity_metadata(self)
    }
}

impl EstimateMemoryUsage
    for chromium_proto::components::sync::protocol::entity_specifics::EntitySpecifics
{
    fn estimate_memory_usage(&self) -> usize {
        mem_entity_specifics(self)
    }
}

impl EstimateMemoryUsage
    for chromium_proto::components::sync::protocol::persisted_entity_data::PersistedEntityData
{
    fn estimate_memory_usage(&self) -> usize {
        mem_persisted_entity_data(self)
    }
}

impl EstimateMemoryUsage for chromium_proto::components::sync::protocol::sync_entity::SyncEntity {
    fn estimate_memory_usage(&self) -> usize {
        mem_sync_entity(self)
    }
}

impl EstimateMemoryUsage
    for chromium_proto::components::sync::protocol::unique_position::UniquePosition
{
    fn estimate_memory_usage(&self) -> usize {
        mem_unique_position(self)
    }
}
