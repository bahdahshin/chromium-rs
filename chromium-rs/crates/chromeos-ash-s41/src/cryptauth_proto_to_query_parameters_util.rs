// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/proto/cryptauth_proto_to_query_parameters_util.h`
//! and `.cc`.
//!
//! The messages `cryptauth.ClientMetadata`, `RequestContext`,
//! `BatchNotifyGroupDevicesRequest`, `BatchGetFeatureStatusesRequest` and
//! `GetDevicesActivityStatusRequest` come from `cryptauth_common.proto` and
//! `cryptauth_devicesync.proto`, which `chromium-proto` does not have as Rust
//! types. The functions read them through the traits below, which the caller
//! implements for its types. The strings of the C++ are bytes, so the values
//! are `&[u8]`, and the pairs are `Vec<u8>`.

/// A query parameter: the name and the value, as in the C++ pair of strings.
pub type QueryParameter = (Vec<u8>, Vec<u8>);

/// The fields of `cryptauthv2::ClientMetadata` that are read.
pub trait ClientMetadataFields {
    /// `has_crypto_hardware()`.
    fn has_crypto_hardware(&self) -> bool;
    /// `retry_count()`.
    fn retry_count(&self) -> i32;
    /// `invocation_reason()`.
    fn invocation_reason(&self) -> i32;
    /// `session_id()`.
    fn session_id(&self) -> &[u8];
}

/// The fields of `cryptauthv2::RequestContext` that are read.
pub trait RequestContextFields {
    /// The type of `client_metadata()`.
    type ClientMetadata: ClientMetadataFields;
    /// `client_metadata()`.
    fn client_metadata(&self) -> &Self::ClientMetadata;
    /// `group()`.
    fn group(&self) -> &[u8];
    /// `device_id()`.
    fn device_id(&self) -> &[u8];
    /// `device_id_token()`.
    fn device_id_token(&self) -> &[u8];
}

/// The fields of `cryptauthv2::BatchNotifyGroupDevicesRequest` that are read.
pub trait BatchNotifyGroupDevicesRequestFields {
    /// The type of `context()`.
    type Context: RequestContextFields;
    /// `context()`.
    fn context(&self) -> &Self::Context;
    /// `notify_device_ids()`.
    fn notify_device_ids(&self) -> &[Vec<u8>];
    /// `target_service()`, as its enum number.
    fn target_service(&self) -> i32;
    /// `feature_type()`.
    fn feature_type(&self) -> &[u8];
}

/// The fields of `cryptauthv2::BatchGetFeatureStatusesRequest` that are read.
pub trait BatchGetFeatureStatusesRequestFields {
    /// The type of `context()`.
    type Context: RequestContextFields;
    /// `context()`.
    fn context(&self) -> &Self::Context;
    /// `device_ids()`.
    fn device_ids(&self) -> &[Vec<u8>];
    /// `feature_types()`.
    fn feature_types(&self) -> &[Vec<u8>];
}

/// The fields of `cryptauthv2::GetDevicesActivityStatusRequest` that are read.
pub trait GetDevicesActivityStatusRequestFields {
    /// The type of `context()`.
    type Context: RequestContextFields;
    /// `context()`.
    fn context(&self) -> &Self::Context;
}

const SUB_FIELD_DELIMITER: &[u8] = b".";
const CLIENT_METADATA_RETRY_COUNT: &[u8] = b"retry_count";
const CLIENT_METADATA_INVOCATION_REASON: &[u8] = b"invocation_reason";
const CLIENT_METADATA_SESSION_ID: &[u8] = b"session_id";
const REQUEST_CONTEXT_GROUP: &[u8] = b"group";
const REQUEST_CONTEXT_CLIENT_METADATA: &[u8] = b"client_metadata";
const REQUEST_CONTEXT_DEVICE_ID: &[u8] = b"device_id";
const REQUEST_CONTEXT_DEVICE_ID_TOKEN: &[u8] = b"device_id_token";
const BATCH_NOTIFY_GROUP_DEVICES_REQUEST_CONTEXT: &[u8] = b"context";
const BATCH_NOTIFY_GROUP_DEVICES_REQUEST_NOTIFY_DEVICE_IDS: &[u8] = b"notify_device_ids";
const BATCH_NOTIFY_GROUP_DEVICES_REQUEST_TARGET_SERVICE: &[u8] = b"target_service";
const BATCH_NOTIFY_GROUP_DEVICES_REQUEST_FEATURE_TYPE: &[u8] = b"feature_type";
const BATCH_GET_FEATURE_STATUSES_REQUEST_CONTEXT: &[u8] = b"context";
const BATCH_GET_FEATURE_STATUSES_REQUEST_DEVICE_IDS: &[u8] = b"device_ids";
const BATCH_GET_FEATURE_STATUSES_REQUEST_FEATURE_TYPES: &[u8] = b"feature_types";
const GET_DEVICES_ACTIVITY_STATUS_REQUEST_CONTEXT: &[u8] = b"context";

/// `base::StrCat` of byte strings.
fn concat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

/// `ClientMetadataToQueryParameters`.
pub fn client_metadata_to_query_parameters(
    client_metadata: &impl ClientMetadataFields,
    key_prefix: &[u8],
) -> Vec<QueryParameter> {
    debug_assert!(!client_metadata.has_crypto_hardware());
    vec![
        (
            concat(&[key_prefix, CLIENT_METADATA_RETRY_COUNT]),
            client_metadata.retry_count().to_string().into_bytes(),
        ),
        (
            concat(&[key_prefix, CLIENT_METADATA_INVOCATION_REASON]),
            client_metadata.invocation_reason().to_string().into_bytes(),
        ),
        (
            concat(&[key_prefix, CLIENT_METADATA_SESSION_ID]),
            client_metadata.session_id().to_vec(),
        ),
    ]
}

/// `RequestContextToQueryParameters`.
pub fn request_context_to_query_parameters(
    context: &impl RequestContextFields,
    key_prefix: &[u8],
) -> Vec<QueryParameter> {
    let client_metadata_prefix = concat(&[
        key_prefix,
        REQUEST_CONTEXT_CLIENT_METADATA,
        SUB_FIELD_DELIMITER,
    ]);
    let mut pairs =
        client_metadata_to_query_parameters(context.client_metadata(), &client_metadata_prefix);
    pairs.extend([
        (
            concat(&[key_prefix, REQUEST_CONTEXT_GROUP]),
            context.group().to_vec(),
        ),
        (
            concat(&[key_prefix, REQUEST_CONTEXT_DEVICE_ID]),
            context.device_id().to_vec(),
        ),
        (
            concat(&[key_prefix, REQUEST_CONTEXT_DEVICE_ID_TOKEN]),
            context.device_id_token().to_vec(),
        ),
    ]);
    pairs
}

/// `BatchNotifyGroupDevicesRequestToQueryParameters`.
pub fn batch_notify_group_devices_request_to_query_parameters(
    request: &impl BatchNotifyGroupDevicesRequestFields,
) -> Vec<QueryParameter> {
    let mut pairs = request_context_to_query_parameters(
        request.context(),
        &concat(&[
            BATCH_NOTIFY_GROUP_DEVICES_REQUEST_CONTEXT,
            SUB_FIELD_DELIMITER,
        ]),
    );
    for notify_device_id in request.notify_device_ids() {
        pairs.push((
            BATCH_NOTIFY_GROUP_DEVICES_REQUEST_NOTIFY_DEVICE_IDS.to_vec(),
            notify_device_id.clone(),
        ));
    }
    pairs.push((
        BATCH_NOTIFY_GROUP_DEVICES_REQUEST_TARGET_SERVICE.to_vec(),
        request.target_service().to_string().into_bytes(),
    ));
    pairs.push((
        BATCH_NOTIFY_GROUP_DEVICES_REQUEST_FEATURE_TYPE.to_vec(),
        request.feature_type().to_vec(),
    ));
    pairs
}

/// `BatchGetFeatureStatusesRequestToQueryParameters`.
pub fn batch_get_feature_statuses_request_to_query_parameters(
    request: &impl BatchGetFeatureStatusesRequestFields,
) -> Vec<QueryParameter> {
    let mut pairs = request_context_to_query_parameters(
        request.context(),
        &concat(&[
            BATCH_GET_FEATURE_STATUSES_REQUEST_CONTEXT,
            SUB_FIELD_DELIMITER,
        ]),
    );
    for device_id in request.device_ids() {
        pairs.push((
            BATCH_GET_FEATURE_STATUSES_REQUEST_DEVICE_IDS.to_vec(),
            device_id.clone(),
        ));
    }
    for feature_type in request.feature_types() {
        pairs.push((
            BATCH_GET_FEATURE_STATUSES_REQUEST_FEATURE_TYPES.to_vec(),
            feature_type.clone(),
        ));
    }
    pairs
}

/// `GetDevicesActivityStatusRequestToQueryParameters`.
pub fn get_devices_activity_status_request_to_query_parameters(
    request: &impl GetDevicesActivityStatusRequestFields,
) -> Vec<QueryParameter> {
    request_context_to_query_parameters(
        request.context(),
        &concat(&[
            GET_DEVICES_ACTIVITY_STATUS_REQUEST_CONTEXT,
            SUB_FIELD_DELIMITER,
        ]),
    )
}
