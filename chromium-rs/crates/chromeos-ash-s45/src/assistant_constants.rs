// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/services/assistant/public/shared/constants.{h,cc}`.
//!
//! The HTTP request constants of the Assistant. The `.cc` file of the tree
//! defines every one of them as the empty string, and the port has the same
//! values.

/// `kPayloadParamName`.
pub const PAYLOAD_PARAM_NAME: &str = "";
/// `kKnowledgeApiEndpoint`.
pub const KNOWLEDGE_API_ENDPOINT: &str = "";
/// `kSampleKnowledgeApiRequest`.
pub const SAMPLE_KNOWLEDGE_API_REQUEST: &str = "";
/// `kServiceIdEndpoint`.
pub const SERVICE_ID_ENDPOINT: &str = "";
/// `kSampleServiceIdRequest`.
pub const SAMPLE_SERVICE_ID_REQUEST: &str = "";
/// `kServiceIdRequestPayload`.
pub const SERVICE_ID_REQUEST_PAYLOAD: &str = "";
/// `kEntryPointId`.
pub const ENTRY_POINT_ID: &str = "";
