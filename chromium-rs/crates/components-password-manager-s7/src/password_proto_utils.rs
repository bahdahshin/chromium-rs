// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/browser/sync/password_proto_utils.{h,cc}`:
//! `password_manager::password_proto_utils`.
//!
//! The C++ reads `features::kActorLoginSyncsPasswordPermissions` from the
//! global feature list. Here the list is an argument: each function that reads
//! it has a `_with_features` variant. The plain variant uses the default list,
//! where the feature is enabled.
//!
//! Enum values that come from the proto are stored as `i32`. C++ casts them to
//! the enum without a check. A Rust enum cannot hold an unknown value, so an
//! unknown `Scheme` becomes `Scheme::Html`, and an unknown `Type` becomes
//! `Type::FormSubmission`.

use std::collections::BTreeMap;

use chromium_base::escape::escape_path;
use chromium_base::feature::FeatureList;
use chromium_base::time::{Time, TimeDelta};
use chromium_proto::components::sync::protocol::password_specifics::{
    PasswordIssues, PasswordIssues_PasswordIssue, PasswordSpecifics, PasswordSpecificsData,
    PasswordSpecificsData_Notes, PasswordSpecificsData_Notes_Note, PasswordSpecificsMetadata,
};
use chromium_proto::wire::Message;
use components_password_manager_s1::browser::features::password_features::ACTOR_LOGIN_SYNCS_PASSWORD_PERMISSIONS;
use components_password_manager_s1::browser::password_string::PasswordString;
use components_password_manager_s4::browser::password_form::{
    InsecureType, InsecurityMetadata, IsMuted, PasswordNote, Scheme, TriggerBackendNotification,
    Type as FormType,
};
use components_password_manager_s4::browser::password_store::stored_credential::StoredCredential;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;
use url_s3::scheme_host_port::SchemeHostPort;

/// `ConvertToBaseTime(uint64_t)`: `base::Time::FromDeltaSinceWindowsEpoch`,
/// because `create_time_us` has always used the Windows epoch.
fn convert_to_base_time(micros: i64) -> Time {
    Time::from_origin(TimeDelta::from_micros(micros))
}

/// `Time::ToDeltaSinceWindowsEpoch().InMicroseconds()`.
fn windows_epoch_micros(time: Time) -> i64 {
    time.since_origin().in_micros()
}

/// `base::UTF8ToUTF16`. The proto strings are already UTF-8 `String`s.
fn utf8_to_utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// `base::UTF16ToUTF8`: each unpaired surrogate becomes U+FFFD.
fn utf16_to_utf8(text: &[u16]) -> String {
    String::from_utf16_lossy(text)
}

/// The text of a `GURL`, or "" when it is not valid (`spec()` otherwise).
fn spec_or_empty(url: &GURL) -> String {
    if url.is_valid() {
        String::from_utf8_lossy(url.spec()).into_owned()
    } else {
        String::new()
    }
}

/// `static_cast<PasswordForm::Scheme>(int)`. Unknown values become `Html`.
fn scheme_from_i32(value: i32) -> Scheme {
    match value {
        0 => Scheme::Html,
        1 => Scheme::Basic,
        2 => Scheme::Digest,
        3 => Scheme::Other,
        4 => Scheme::UsernameOnly,
        _ => Scheme::default(),
    }
}

/// `static_cast<PasswordForm::Type>(int)`. Unknown values become
/// `FormSubmission`.
fn form_type_from_i32(value: i32) -> FormType {
    match value {
        0 => FormType::FormSubmission,
        1 => FormType::Generated,
        2 => FormType::Api,
        3 => FormType::ManuallyAdded,
        4 => FormType::Imported,
        5 => FormType::ReceivedViaSharing,
        6 => FormType::ImportedViaCredentialExchange,
        7 => FormType::ChangeSubmission,
        _ => FormType::default(),
    }
}

/// `TrimPasswordSpecificsDataNotesForCaching` (the `LINT` block of the C++).
///
/// Clears every note field except the `unique_display_name` of notes that
/// still have something left (unknown fields). Then clears the whole `notes`
/// field when no note keeps anything and the notes have no unknown fields.
fn trim_password_specifics_data_notes_for_caching(
    trimmed_password_data: &mut PasswordSpecificsData,
) {
    // `notes` is created by `mutable_notes()` in the C++, then maybe cleared.
    let notes = trimmed_password_data
        .notes
        .get_or_insert_with(PasswordSpecificsData_Notes::default);
    // `notes` field should be cleared if all notes are empty.
    let mut non_empty_note_exists = false;
    // Iterate over all notes and clear all supported fields.
    for note in notes.note.iter_mut() {
        // Remember the `unique_display_name` such that if this note needs to be
        // cached, the `unique_display_name` is required to be able reconcile
        // cached notes during commit.
        let unique_display_name = note.unique_display_name.clone();
        note.unique_display_name = None;
        note.value = None;
        note.date_created_windows_epoch_micros = None;
        note.hide_by_default = None;
        if !note.encode().is_empty() {
            non_empty_note_exists = true;
            // Set the `unique_display_name` since it's required during the
            // reconciliation step in PasswordNotesToProto().
            note.unique_display_name = unique_display_name;
        }
    }
    if non_empty_note_exists {
        // Since some of the notes contain populated fields, no more trimming is
        // possible.
        return;
    }
    notes.note.clear();
    // None of the individual notes contains populated fields. If the high level
    // Notes proto doesn't contain unknown fields either, we should clear the
    // notes field when trimming.
    if notes.unknown_fields.is_empty() {
        trimmed_password_data.notes = None;
    }
}

/// `PasswordIssuesMapToProto`.
pub fn password_issues_map_to_proto(
    form_password_issues: &BTreeMap<InsecureType, InsecurityMetadata>,
) -> PasswordIssues {
    let mut password_issues = PasswordIssues::default();
    for (insecure_type, insecure_metadata) in form_password_issues {
        let issue = PasswordIssues_PasswordIssue {
            date_first_detection_windows_epoch_micros: Some(windows_epoch_micros(
                insecure_metadata.create_time,
            ) as u64),
            is_muted: Some(insecure_metadata.is_muted.0),
            trigger_notification_from_backend_on_detection: Some(
                insecure_metadata.trigger_notification_from_backend.0,
            ),
            unknown_fields: Vec::new(),
        };
        let slot = match insecure_type {
            InsecureType::Leaked => &mut password_issues.leaked_password_issue,
            InsecureType::Phished => &mut password_issues.phished_password_issue,
            InsecureType::Weak => &mut password_issues.weak_password_issue,
            InsecureType::Reused => &mut password_issues.reused_password_issue,
        };
        debug_assert!(slot.is_none());
        *slot = Some(issue);
    }
    password_issues
}

/// `InsecurityMetadataFromProto`.
fn insecurity_metadata_from_proto(issue: &PasswordIssues_PasswordIssue) -> InsecurityMetadata {
    InsecurityMetadata::new(
        convert_to_base_time(issue.date_first_detection_windows_epoch_micros() as i64),
        IsMuted(issue.is_muted()),
        TriggerBackendNotification(issue.trigger_notification_from_backend_on_detection()),
    )
}

/// `PasswordIssuesMapFromProto`.
pub fn password_issues_map_from_proto(
    password_data: &PasswordSpecificsData,
) -> BTreeMap<InsecureType, InsecurityMetadata> {
    let mut form_issues = BTreeMap::new();
    let Some(specifics_issues) = password_data.password_issues.as_ref() else {
        return form_issues;
    };
    if let Some(issue) = specifics_issues.leaked_password_issue.as_ref() {
        form_issues.insert(InsecureType::Leaked, insecurity_metadata_from_proto(issue));
    }
    if let Some(issue) = specifics_issues.reused_password_issue.as_ref() {
        form_issues.insert(InsecureType::Reused, insecurity_metadata_from_proto(issue));
    }
    if let Some(issue) = specifics_issues.weak_password_issue.as_ref() {
        form_issues.insert(InsecureType::Weak, insecurity_metadata_from_proto(issue));
    }
    if let Some(issue) = specifics_issues.phished_password_issue.as_ref() {
        form_issues.insert(InsecureType::Phished, insecurity_metadata_from_proto(issue));
    }
    form_issues
}

/// `PasswordNotesFromProto`.
pub fn password_notes_from_proto(notes_proto: &PasswordSpecificsData_Notes) -> Vec<PasswordNote> {
    notes_proto
        .note
        .iter()
        .map(|note| {
            PasswordNote::new(
                utf8_to_utf16(note.unique_display_name()),
                utf8_to_utf16(note.value()),
                convert_to_base_time(note.date_created_windows_epoch_micros()),
                note.hide_by_default(),
            )
        })
        .collect()
}

/// `PasswordNotesToProto`. A note is reconciled with a cached note of the same
/// `unique_display_name`, so the order of `base_notes` is kept. Unknown fields
/// of the cached notes are kept.
pub fn password_notes_to_proto(
    notes: &[PasswordNote],
    base_notes: &PasswordSpecificsData_Notes,
) -> PasswordSpecificsData_Notes {
    let mut notes_proto = base_notes.clone();
    for note in notes {
        let key = utf16_to_utf8(&note.unique_display_name);
        // Try to find a corresponding cached note. `unique_display_name` is
        // unique per password, and immutable, so it reconciles notes.
        let position = notes_proto
            .note
            .iter()
            .position(|cached| cached.unique_display_name() == key);
        // If no corresponding cached note is found, add a new one.
        let target = match position {
            Some(index) => notes_proto.note.get_mut(index),
            None => {
                notes_proto.note.push(PasswordSpecificsData_Notes_Note {
                    unique_display_name: Some(key.clone()),
                    ..Default::default()
                });
                notes_proto.note.last_mut()
            }
        };
        if let Some(note_proto) = target {
            note_proto.value = Some(utf16_to_utf8(&note.value));
            note_proto.date_created_windows_epoch_micros =
                Some(windows_epoch_micros(note.date_created));
            note_proto.hide_by_default = Some(note.hide_by_default);
        }
    }
    notes_proto
}

/// `TrimPasswordSpecificsDataForCaching` with the default feature list.
pub fn trim_password_specifics_data_for_caching(
    password_specifics_data: &PasswordSpecificsData,
) -> PasswordSpecificsData {
    trim_password_specifics_data_for_caching_with_features(
        password_specifics_data,
        &FeatureList::default(),
    )
}

/// `TrimPasswordSpecificsDataForCaching`. Keeps only the fields that may be
/// cached: the notes' `unique_display_name`s, and the unknown fields.
pub fn trim_password_specifics_data_for_caching_with_features(
    password_specifics_data: &PasswordSpecificsData,
    features: &FeatureList,
) -> PasswordSpecificsData {
    let mut trimmed_password_data = password_specifics_data.clone();
    trimmed_password_data.scheme = None;
    trimmed_password_data.signon_realm = None;
    trimmed_password_data.origin = None;
    trimmed_password_data.action = None;
    trimmed_password_data.username_element = None;
    trimmed_password_data.username_value = None;
    trimmed_password_data.password_element = None;
    trimmed_password_data.password_value = None;
    trimmed_password_data.date_created = None;
    trimmed_password_data.blacklisted = None;
    trimmed_password_data.r#type = None;
    trimmed_password_data.times_used = None;
    trimmed_password_data.display_name = None;
    trimmed_password_data.avatar_url = None;
    trimmed_password_data.federation_url = None;
    trimmed_password_data.date_last_used = None;
    trimmed_password_data.date_last_filled_windows_epoch_micros = None;
    trimmed_password_data.password_issues = None;
    trimmed_password_data.date_password_modified_windows_epoch_micros = None;
    trimmed_password_data.sender_email = None;
    trimmed_password_data.sender_name = None;
    trimmed_password_data.date_received_windows_epoch_micros = None;
    trimmed_password_data.sharing_notification_displayed = None;
    trimmed_password_data.sender_profile_image_url = None;
    if features.is_enabled(&ACTOR_LOGIN_SYNCS_PASSWORD_PERMISSIONS) {
        trimmed_password_data.actor_login_approved = None;
    }
    trim_password_specifics_data_notes_for_caching(&mut trimmed_password_data);
    trimmed_password_data
}

/// `SpecificsDataFromStoredCredential(credential)`, with the default feature
/// list and no base data.
pub fn specifics_data_from_stored_credential(
    credential: &StoredCredential,
) -> PasswordSpecificsData {
    specifics_data_from_stored_credential_with_features(
        credential,
        &PasswordSpecificsData::default(),
        &FeatureList::default(),
    )
}

/// `SpecificsDataFromStoredCredential(credential, base_password_data)`, with the
/// default feature list.
pub fn specifics_data_from_stored_credential_with_base(
    credential: &StoredCredential,
    base_password_data: &PasswordSpecificsData,
) -> PasswordSpecificsData {
    specifics_data_from_stored_credential_with_features(
        credential,
        base_password_data,
        &FeatureList::default(),
    )
}

/// `SpecificsDataFromStoredCredential(credential, base_password_data)`. The
/// fields of `base_password_data` that are not set here, such as unknown fields,
/// are kept.
pub fn specifics_data_from_stored_credential_with_features(
    credential: &StoredCredential,
    base_password_data: &PasswordSpecificsData,
    features: &FeatureList,
) -> PasswordSpecificsData {
    let mut password_data = base_password_data.clone();
    password_data.scheme = Some(credential.scheme as i32);
    password_data.signon_realm = Some(credential.signon_realm.clone());
    password_data.origin = Some(spec_or_empty(&credential.url));
    password_data.action = Some(spec_or_empty(&credential.action));
    password_data.username_element = Some(utf16_to_utf8(&credential.username_element));
    password_data.password_element = Some(utf16_to_utf8(&credential.password_element));
    password_data.username_value = Some(utf16_to_utf8(&credential.username_value));
    password_data.password_value = Some(utf16_to_utf8(&credential.password_value.value()));
    password_data.date_last_used = Some(windows_epoch_micros(credential.date_last_used));
    password_data.date_last_filled_windows_epoch_micros =
        Some(windows_epoch_micros(credential.date_last_filled));
    password_data.date_password_modified_windows_epoch_micros =
        Some(windows_epoch_micros(credential.date_password_modified));
    password_data.date_created = Some(windows_epoch_micros(credential.date_created));
    password_data.blacklisted = Some(credential.blocked_by_user);
    password_data.r#type = Some(credential.r#type as i32);
    password_data.times_used = Some(credential.times_used_in_html_form);
    password_data.display_name = Some(utf16_to_utf8(&credential.display_name));
    password_data.avatar_url = Some(spec_or_empty(&credential.icon_url));
    password_data.federation_url = Some(if credential.federation_origin.is_valid() {
        String::from_utf8_lossy(&credential.federation_origin.serialize()).into_owned()
    } else {
        String::new()
    });
    password_data.password_issues = Some(password_issues_map_to_proto(&credential.password_issues));
    password_data.notes = Some(password_notes_to_proto(
        &credential.notes,
        &base_password_data.notes.clone().unwrap_or_default(),
    ));
    password_data.sender_email = Some(utf16_to_utf8(&credential.sender_email));
    password_data.sender_name = Some(utf16_to_utf8(&credential.sender_name));
    password_data.date_received_windows_epoch_micros =
        Some(windows_epoch_micros(credential.date_received));
    password_data.sharing_notification_displayed = Some(credential.sharing_notification_displayed);
    password_data.sender_profile_image_url =
        Some(spec_or_empty(&credential.sender_profile_image_url));
    if features.is_enabled(&ACTOR_LOGIN_SYNCS_PASSWORD_PERMISSIONS) {
        password_data.actor_login_approved = Some(credential.actor_login_approved);
    }
    password_data
}

/// `SpecificsFromStoredCredential(credential)`, with the default feature list and
/// no base data.
pub fn specifics_from_stored_credential(credential: &StoredCredential) -> PasswordSpecifics {
    specifics_from_stored_credential_with_features(
        credential,
        &PasswordSpecificsData::default(),
        &FeatureList::default(),
    )
}

/// `SpecificsFromStoredCredential(credential, base_password_data)`, with the
/// default feature list.
pub fn specifics_from_stored_credential_with_base(
    credential: &StoredCredential,
    base_password_data: &PasswordSpecificsData,
) -> PasswordSpecifics {
    specifics_from_stored_credential_with_features(
        credential,
        base_password_data,
        &FeatureList::default(),
    )
}

/// `SpecificsFromStoredCredential(credential, base_password_data)`.
///
/// # Panics
///
/// Panics when the caching trim of a credential without base data leaves any
/// field, as the `CHECK_EQ` in the C++ does.
pub fn specifics_from_stored_credential_with_features(
    credential: &StoredCredential,
    base_password_data: &PasswordSpecificsData,
    features: &FeatureList,
) -> PasswordSpecifics {
    // WARNING: if you are adding support for new `PasswordSpecificsData` fields,
    // update `trim_password_specifics_data_for_caching` as well.
    let untrimmed = specifics_data_from_stored_credential_with_features(
        credential,
        &PasswordSpecificsData::default(),
        features,
    );
    assert_eq!(
        trim_password_specifics_data_for_caching_with_features(&untrimmed, features)
            .encode()
            .len(),
        0,
        "every field of a credential must be trimmed for caching"
    );

    PasswordSpecifics {
        client_only_encrypted_data: Some(specifics_data_from_stored_credential_with_features(
            credential,
            base_password_data,
            features,
        )),
        unencrypted_metadata: Some(PasswordSpecificsMetadata {
            url: Some(credential.signon_realm.clone()),
            blacklisted: Some(credential.blocked_by_user),
            date_last_used_windows_epoch_micros: Some(windows_epoch_micros(
                credential.date_last_used,
            )),
            password_issues: Some(password_issues_map_to_proto(&credential.password_issues)),
            r#type: Some(credential.r#type as i32),
            unknown_fields: Vec::new(),
        }),
        unknown_fields: Vec::new(),
        ..Default::default()
    }
}

/// `StoredCredentialFromSpecifics(password_data)`, with the default feature list.
pub fn stored_credential_from_specifics(password_data: &PasswordSpecificsData) -> StoredCredential {
    stored_credential_from_specifics_with_features(password_data, &FeatureList::default())
}

/// `StoredCredentialFromSpecifics(password_data)`.
pub fn stored_credential_from_specifics_with_features(
    password_data: &PasswordSpecificsData,
    features: &FeatureList,
) -> StoredCredential {
    let mut cred = StoredCredential {
        scheme: scheme_from_i32(password_data.scheme()),
        signon_realm: password_data.signon_realm().to_owned(),
        url: gurl(password_data.origin()),
        action: gurl(password_data.action()),
        username_element: utf8_to_utf16(password_data.username_element()),
        password_element: utf8_to_utf16(password_data.password_element()),
        username_value: utf8_to_utf16(password_data.username_value()),
        password_value: PasswordString::with_features(
            utf8_to_utf16(password_data.password_value()),
            features,
        ),
        ..Default::default()
    };
    if password_data.has_date_last_used() {
        cred.date_last_used = convert_to_base_time(password_data.date_last_used());
    } else if password_data.preferred() {
        // For legacy passwords that don't have the |date_last_used| field set, we
        // should set it similar to the logic in login database migration.
        cred.date_last_used = Time::from_origin(TimeDelta::from_days(1));
    }
    cred.date_last_filled =
        convert_to_base_time(password_data.date_last_filled_windows_epoch_micros());
    cred.date_password_modified = convert_to_base_time(
        if password_data.has_date_password_modified_windows_epoch_micros() {
            password_data.date_password_modified_windows_epoch_micros()
        } else {
            password_data.date_created()
        },
    );
    cred.date_created = convert_to_base_time(password_data.date_created());
    cred.blocked_by_user = password_data.blacklisted();
    cred.r#type = form_type_from_i32(password_data.r#type());
    cred.times_used_in_html_form = password_data.times_used();
    cred.display_name = utf8_to_utf16(password_data.display_name());
    cred.icon_url = gurl(password_data.avatar_url());
    cred.federation_origin =
        SchemeHostPort::from_gurl(&Url::default(), &gurl(password_data.federation_url()));
    cred.password_issues = password_issues_map_from_proto(password_data);
    cred.notes = password_notes_from_proto(password_data.notes());
    cred.sender_email = utf8_to_utf16(password_data.sender_email());
    cred.sender_name = utf8_to_utf16(password_data.sender_name());
    cred.date_received = convert_to_base_time(password_data.date_received_windows_epoch_micros());
    cred.sharing_notification_displayed = password_data.sharing_notification_displayed();
    // Enforce auto-signin mitigation for shared credentials on secondary devices.
    if cred.r#type == FormType::ReceivedViaSharing {
        cred.skip_zero_click = true;
    }
    cred.sender_profile_image_url = gurl(password_data.sender_profile_image_url());
    if features.is_enabled(&ACTOR_LOGIN_SYNCS_PASSWORD_PERMISSIONS) {
        cred.actor_login_approved = password_data.actor_login_approved();
    }
    cred
}

/// `MergeLocalSkipZeroClick`.
pub fn merge_local_skip_zero_click(
    credential: &StoredCredential,
    local_skip_zero_click: bool,
) -> bool {
    if credential.r#type == FormType::ReceivedViaSharing
        && !credential.sharing_notification_displayed
    {
        return true;
    }
    local_skip_zero_click
}

/// `GetClientTag`: the escaped origin, username element and value, password
/// element and signon realm, joined with `|`.
pub fn get_client_tag(password_data: &PasswordSpecificsData) -> String {
    let origin = gurl(password_data.origin());
    let origin_spec: &[u8] = if origin.is_valid() {
        origin.spec()
    } else {
        b""
    };
    format!(
        "{}|{}|{}|{}|{}",
        escape_path(origin_spec),
        escape_path(password_data.username_element().as_bytes()),
        escape_path(password_data.username_value().as_bytes()),
        escape_path(password_data.password_element().as_bytes()),
        escape_path(password_data.signon_realm().as_bytes()),
    )
}

#[cfg(test)]
mod tests {
    use chromium_base::time::{Time, TimeDelta};
    use chromium_proto::components::sync::protocol::password_specifics::PasswordIssues_PasswordIssue;
    use components_password_manager_s4::browser::password_form::{PasswordNote, Scheme};

    use super::*;

    /// `kIssuesCreationTime`, `base::Time::FromTimeT(1337)`.
    const ISSUES_CREATION_TIME: i64 = 1337;

    fn issues_creation_time() -> Time {
        Time::from_time_t(ISSUES_CREATION_TIME)
    }

    fn feature_list(enabled: bool) -> FeatureList {
        let mut features = FeatureList::default();
        features.set_enabled(&ACTOR_LOGIN_SYNCS_PASSWORD_PERMISSIONS, enabled);
        features
    }

    fn create_password_issues(issue_types: &[InsecureType]) -> PasswordIssues {
        let mut remote_issues = PasswordIssues::default();
        for insecure_type in issue_types {
            let remote_issue = PasswordIssues_PasswordIssue {
                date_first_detection_windows_epoch_micros: Some(windows_epoch_micros(
                    issues_creation_time(),
                ) as u64),
                is_muted: Some(false),
                trigger_notification_from_backend_on_detection: Some(true),
                unknown_fields: Vec::new(),
            };
            let slot = match insecure_type {
                InsecureType::Leaked => &mut remote_issues.leaked_password_issue,
                InsecureType::Phished => &mut remote_issues.phished_password_issue,
                InsecureType::Weak => &mut remote_issues.weak_password_issue,
                InsecureType::Reused => &mut remote_issues.reused_password_issue,
            };
            *slot = Some(remote_issue);
        }
        remote_issues
    }

    fn create_specifics_data(
        origin: &str,
        username_element: &str,
        username_value: &str,
        password_element: &str,
        signon_realm: &str,
        issue_types: &[InsecureType],
        actor_login_approved: Option<bool>,
    ) -> PasswordSpecificsData {
        let origin_spec = String::from_utf8_lossy(gurl(origin).spec()).into_owned();
        PasswordSpecificsData {
            origin: Some(origin.to_owned()),
            username_element: Some(username_element.to_owned()),
            username_value: Some(username_value.to_owned()),
            password_element: Some(password_element.to_owned()),
            signon_realm: Some(signon_realm.to_owned()),
            scheme: Some(Scheme::Html as i32),
            action: Some(origin_spec.clone()),
            password_value: Some("D3f4ultP4$$w0rd".to_owned()),
            date_last_used: Some(ISSUES_CREATION_TIME),
            date_last_filled_windows_epoch_micros: Some(ISSUES_CREATION_TIME),
            date_created: Some(ISSUES_CREATION_TIME),
            date_password_modified_windows_epoch_micros: Some(ISSUES_CREATION_TIME),
            blacklisted: Some(false),
            r#type: Some(FormType::FormSubmission as i32),
            times_used: Some(1),
            display_name: Some("display_name".to_owned()),
            avatar_url: Some(origin_spec),
            federation_url: Some(String::new()),
            password_issues: Some(create_password_issues(issue_types)),
            // The current code always populates notes for outgoing protos even
            // when none exist.
            notes: Some(PasswordSpecificsData_Notes::default()),
            sender_email: Some("sender@example.com".to_owned()),
            sender_name: Some("Sender Name".to_owned()),
            date_received_windows_epoch_micros: Some(ISSUES_CREATION_TIME),
            sharing_notification_displayed: Some(true),
            sender_profile_image_url: Some("http://www.sender.com/profile_image".to_owned()),
            actor_login_approved,
            ..Default::default()
        }
    }

    fn create_specifics_metadata(
        password_data: &PasswordSpecificsData,
    ) -> PasswordSpecificsMetadata {
        PasswordSpecificsMetadata {
            url: Some(password_data.signon_realm().to_owned()),
            blacklisted: Some(password_data.blacklisted()),
            date_last_used_windows_epoch_micros: Some(password_data.date_last_used()),
            password_issues: password_data.password_issues.clone(),
            r#type: Some(password_data.r#type()),
            ..Default::default()
        }
    }

    /// The C++ test case with the feature override set to `enabled`.
    fn for_both_feature_states(test: impl Fn(bool)) {
        test(false);
        test(true);
    }

    fn approved(enabled: bool) -> Option<bool> {
        if enabled {
            Some(true)
        } else {
            None
        }
    }

    fn four_issues() -> [InsecureType; 4] {
        [
            InsecureType::Leaked,
            InsecureType::Phished,
            InsecureType::Reused,
            InsecureType::Weak,
        ]
    }

    #[test]
    fn convert_issue_proto_to_map_and_back() {
        for_both_feature_states(|enabled| {
            let specifics_data = create_specifics_data(
                "http://www.origin.com/",
                "username_element",
                "username_value",
                "password_element",
                "signon_realm",
                &four_issues(),
                approved(enabled),
            );
            let round_trip =
                password_issues_map_to_proto(&password_issues_map_from_proto(&specifics_data));
            assert_eq!(
                round_trip.encode(),
                specifics_data
                    .password_issues
                    .clone()
                    .unwrap_or_default()
                    .encode()
            );
        });
    }

    #[test]
    fn convert_password_note_to_notes_proto_and_back() {
        let notes = vec![
            PasswordNote::new(
                utf8_to_utf16("unique_display_name"),
                utf8_to_utf16("value"),
                Time::from_origin(TimeDelta::from_micros(1_000_000_000_000)),
                true,
            ),
            PasswordNote::new(
                utf8_to_utf16("unique_display_name2"),
                utf8_to_utf16("value2"),
                Time::from_origin(
                    TimeDelta::from_micros(1_000_000_000_000) - TimeDelta::from_hours(1),
                ),
                false,
            ),
        ];
        let base_notes = PasswordSpecificsData_Notes::default();
        assert_eq!(
            notes,
            password_notes_from_proto(&password_notes_to_proto(&notes, &base_notes))
        );
    }

    #[test]
    fn cache_note_unique_display_name_when_note_contains_unknown_field() {
        let note_unique_display_name = "Note Unique Display Name";
        let password_specifics_data = PasswordSpecificsData {
            notes: Some(PasswordSpecificsData_Notes {
                note: vec![PasswordSpecificsData_Notes_Note {
                    unique_display_name: Some(note_unique_display_name.to_owned()),
                    unknown_fields: b"unknown_fields".to_vec(),
                    ..Default::default()
                }],
                unknown_fields: Vec::new(),
            }),
            ..Default::default()
        };
        let trimmed_specifics = trim_password_specifics_data_for_caching(&password_specifics_data);
        // The unique_display_name field should be cached since it's necessary for
        // reconciliation of notes with cached ones during commit.
        let trimmed_notes = trimmed_specifics.notes.unwrap_or_default();
        assert_eq!(
            note_unique_display_name,
            trimmed_notes
                .note
                .first()
                .map_or("", |note| note.unique_display_name())
        );
    }

    #[test]
    fn reconcile_cached_notes_using_unique_display_name() {
        let note_unique_display_name1 = "Note Unique Display Name 1";
        let note_value1 = "Note Value 1";
        let note_unknown_fields1 = "Note Unknown Fields 1";
        let note_unique_display_name2 = "Note Unique Display Name 2";
        let note_value2 = "Note Value 2";
        let note_unknown_fields2 = "Note Unknown Fields 2";

        // Create a base note proto that contains two notes with unknown fields.
        let base_notes = PasswordSpecificsData_Notes {
            note: vec![
                PasswordSpecificsData_Notes_Note {
                    unique_display_name: Some(note_unique_display_name1.to_owned()),
                    unknown_fields: note_unknown_fields1.as_bytes().to_vec(),
                    ..Default::default()
                },
                PasswordSpecificsData_Notes_Note {
                    unique_display_name: Some(note_unique_display_name2.to_owned()),
                    unknown_fields: note_unknown_fields2.as_bytes().to_vec(),
                    ..Default::default()
                },
            ],
            unknown_fields: Vec::new(),
        };
        // The notes to be committed have the same unique display names as the
        // base notes, in the opposite order. The order of the base is kept.
        let notes = vec![
            PasswordNote::new(
                utf8_to_utf16(note_unique_display_name2),
                utf8_to_utf16(note_value2),
                issues_creation_time(),
                true,
            ),
            PasswordNote::new(
                utf8_to_utf16(note_unique_display_name1),
                utf8_to_utf16(note_value1),
                issues_creation_time(),
                true,
            ),
        ];
        let reconciled_notes = password_notes_to_proto(&notes, &base_notes);
        let first = reconciled_notes.note.first().cloned().unwrap_or_default();
        let second = reconciled_notes.note.get(1).cloned().unwrap_or_default();
        assert_eq!(note_unique_display_name1, first.unique_display_name());
        assert_eq!(note_value1, first.value());
        assert_eq!(
            note_unknown_fields1.as_bytes(),
            first.unknown_fields.as_slice()
        );
        assert_eq!(note_unique_display_name2, second.unique_display_name());
        assert_eq!(note_value2, second.value());
        assert_eq!(
            note_unknown_fields2.as_bytes(),
            second.unknown_fields.as_slice()
        );
    }

    #[test]
    fn convert_specifics_to_form_and_back() {
        for_both_feature_states(|enabled| {
            let features = feature_list(enabled);
            let client_only = create_specifics_data(
                "http://www.origin.com/",
                "username_element",
                "username_value",
                "password_element",
                "signon_realm",
                &[],
                approved(enabled),
            );
            let specifics = PasswordSpecifics {
                client_only_encrypted_data: Some(client_only.clone()),
                unencrypted_metadata: Some(create_specifics_metadata(&client_only)),
                ..Default::default()
            };
            let credential =
                stored_credential_from_specifics_with_features(&client_only, &features);
            let round_trip = specifics_from_stored_credential_with_features(
                &credential,
                &PasswordSpecificsData::default(),
                &features,
            );
            assert_eq!(round_trip.encode(), specifics.encode());
        });
    }

    #[test]
    fn copies_password_issues_to_metadata() {
        for_both_feature_states(|enabled| {
            let features = feature_list(enabled);
            let specifics_data = create_specifics_data(
                "http://www.origin.com/",
                "username_element",
                "username_value",
                "password_element",
                "signon_realm",
                &four_issues(),
                approved(enabled),
            );
            let specifics = PasswordSpecifics {
                client_only_encrypted_data: Some(specifics_data.clone()),
                unencrypted_metadata: Some(create_specifics_metadata(&specifics_data)),
                ..Default::default()
            };
            let credential =
                stored_credential_from_specifics_with_features(&specifics_data, &features);
            let round_trip = specifics_from_stored_credential_with_features(
                &credential,
                &PasswordSpecificsData::default(),
                &features,
            );
            assert_eq!(round_trip.encode(), specifics.encode());
        });
    }

    #[test]
    fn specifics_data_from_stored_credential_preserves_unknown_fields_with_actor_permission() {
        let features = feature_list(true);
        let mut specifics = create_specifics_data(
            "http://www.origin.com/",
            "username_element",
            "username_value",
            "password_element",
            "signon_realm",
            &[],
            Some(true),
        );
        let credential = stored_credential_from_specifics_with_features(&specifics, &features);
        specifics.unknown_fields = b"unknown_fields".to_vec();
        let base = PasswordSpecificsData {
            unknown_fields: b"unknown_fields".to_vec(),
            ..Default::default()
        };
        assert_eq!(
            specifics_data_from_stored_credential_with_features(&credential, &base, &features)
                .encode(),
            specifics.encode()
        );
    }

    #[test]
    fn specifics_data_from_stored_credential_preserves_unknown_fields_no_actor_permission() {
        let features = feature_list(false);
        let mut specifics = create_specifics_data(
            "http://www.origin.com/",
            "username_element",
            "username_value",
            "password_element",
            "signon_realm",
            &[],
            Some(true),
        );
        let credential = stored_credential_from_specifics_with_features(&specifics, &features);
        specifics.unknown_fields = b"unknown_fields".to_vec();
        let base = PasswordSpecificsData {
            unknown_fields: b"unknown_fields".to_vec(),
            actor_login_approved: Some(true),
            ..Default::default()
        };
        assert_eq!(
            specifics_data_from_stored_credential_with_features(&credential, &base, &features)
                .encode(),
            specifics.encode()
        );
    }

    #[test]
    fn specifics_from_stored_credential_preserves_unknown_fields_with_actor_permission() {
        let features = feature_list(true);
        let mut specifics = create_specifics_data(
            "http://www.origin.com/",
            "username_element",
            "username_value",
            "password_element",
            "signon_realm",
            &[],
            Some(true),
        );
        let credential = stored_credential_from_specifics_with_features(&specifics, &features);
        specifics.unknown_fields = b"unknown_fields".to_vec();
        let base = PasswordSpecificsData {
            unknown_fields: b"unknown_fields".to_vec(),
            ..Default::default()
        };
        let round_trip =
            specifics_from_stored_credential_with_features(&credential, &base, &features);
        assert_eq!(
            round_trip
                .client_only_encrypted_data
                .unwrap_or_default()
                .encode(),
            specifics.encode()
        );
    }

    #[test]
    fn specifics_from_stored_credential_preserves_unknown_fields_no_actor_permission() {
        let features = feature_list(false);
        let mut specifics = create_specifics_data(
            "http://www.origin.com/",
            "username_element",
            "username_value",
            "password_element",
            "signon_realm",
            &[],
            Some(true),
        );
        let credential = stored_credential_from_specifics_with_features(&specifics, &features);
        specifics.unknown_fields = b"unknown_fields".to_vec();
        let base = PasswordSpecificsData {
            unknown_fields: b"unknown_fields".to_vec(),
            actor_login_approved: Some(true),
            ..Default::default()
        };
        let round_trip =
            specifics_from_stored_credential_with_features(&credential, &base, &features);
        assert_eq!(
            round_trip
                .client_only_encrypted_data
                .unwrap_or_default()
                .encode(),
            specifics.encode()
        );
    }

    #[test]
    fn stored_credential_from_specifics_enforces_skip_zero_click() {
        for sharing_notification_displayed in [false, true] {
            let mut specifics = create_specifics_data(
                "http://www.origin.com/",
                "username_element",
                "username_value",
                "password_element",
                "signon_realm",
                &[],
                None,
            );
            // Set type to kReceivedViaSharing and the notification displayed state.
            specifics.r#type = Some(FormType::ReceivedViaSharing as i32);
            specifics.sharing_notification_displayed = Some(sharing_notification_displayed);
            let credential = stored_credential_from_specifics(&specifics);
            assert!(credential.skip_zero_click);
        }
    }

    #[test]
    fn merge_local_skip_zero_click_cases() {
        let mut cred = StoredCredential {
            r#type: FormType::FormSubmission,
            ..Default::default()
        };
        assert!(merge_local_skip_zero_click(&cred, true));
        assert!(!merge_local_skip_zero_click(&cred, false));
        cred.r#type = FormType::ReceivedViaSharing;
        cred.sharing_notification_displayed = false;
        assert!(merge_local_skip_zero_click(&cred, false));
        cred.sharing_notification_displayed = true;
        assert!(merge_local_skip_zero_click(&cred, true));
        assert!(!merge_local_skip_zero_click(&cred, false));
    }

    #[test]
    fn client_tag_escapes_each_field() {
        let specifics = create_specifics_data(
            "http://www.origin.com/",
            "username element",
            "username_value",
            "password_element",
            "signon_realm",
            &[],
            None,
        );
        assert_eq!(
            get_client_tag(&specifics),
            "http%3A//www.origin.com/|username%20element|username_value|password_element|signon_realm"
        );
    }
}
