// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/internal_headers.h`.
//!
//! The C++ header picks the internal API when `REMOTING_INTERNAL` is set, and
//! the stubs otherwise. This port is the build without `REMOTING_INTERNAL`, so
//! it has the stubs only. The stubs are the functions of
//! `remoting/base/api_key_stubs.cc` and `remoting/proto/internal_stubs.cc`,
//! which are in no slice. They are written here for the calls that this crate
//! makes, and they return what those stubs return: empty strings for the paths
//! and the verbs, and empty messages and structs for the conversions.

use chromium_proto::remoting::proto::do_nothing::DoNothing;
use remoting_base_s3::session_authz_service::{
    GenerateHostTokenRequestStruct, GenerateHostTokenResponseStruct, ReauthorizeHostRequestStruct,
    ReauthorizeHostResponseStruct, VerifySessionTokenRequestStruct,
    VerifySessionTokenResponseStruct,
};

/// `internal::GetRemotingCorpApiKey()` of `api_key_stubs.cc`.
pub fn get_remoting_corp_api_key() -> String {
    "UNKNOWN API KEY".to_string()
}

/// `internal::GetRemoteAccessSessionAuthzPath()`: empty in the stubs.
pub fn get_remote_access_session_authz_path() -> &'static str {
    ""
}

/// `internal::GetRemoteSupportSessionAuthzPath()`: empty in the stubs.
pub fn get_remote_support_session_authz_path() -> &'static str {
    ""
}

/// `internal::GetGenerateHostTokenRequestVerb()`: empty in the stubs.
pub fn get_generate_host_token_request_verb() -> &'static str {
    ""
}

/// `internal::GetGenerateHostTokenRequest()`: an empty request in the stubs.
pub fn get_generate_host_token_request(
    _request: &GenerateHostTokenRequestStruct,
) -> Box<DoNothing> {
    Box::new(DoNothing::default())
}

/// `internal::GetGenerateHostTokenResponseStruct()`: an empty struct in the
/// stubs.
pub fn get_generate_host_token_response_struct(
    _response: &DoNothing,
) -> GenerateHostTokenResponseStruct {
    GenerateHostTokenResponseStruct::default()
}

/// `internal::GetVerifySessionTokenRequestVerb()`: empty in the stubs.
pub fn get_verify_session_token_request_verb() -> &'static str {
    ""
}

/// `internal::GetVerifySessionTokenRequest()`: an empty request in the stubs.
pub fn get_verify_session_token_request(
    _request: &VerifySessionTokenRequestStruct,
) -> Box<DoNothing> {
    Box::new(DoNothing::default())
}

/// `internal::GetVerifySessionTokenResponseStruct()`: an empty struct in the
/// stubs.
pub fn get_verify_session_token_response_struct(
    _response: &DoNothing,
) -> VerifySessionTokenResponseStruct {
    VerifySessionTokenResponseStruct::default()
}

/// `internal::GetReauthorizeHostRequestVerb()`: empty in the stubs.
pub fn get_reauthorize_host_request_verb() -> &'static str {
    ""
}

/// `internal::GetReauthorizeHostRequest()`: an empty request in the stubs.
pub fn get_reauthorize_host_request(_request: &ReauthorizeHostRequestStruct) -> Box<DoNothing> {
    Box::new(DoNothing::default())
}

/// `internal::GetReauthorizeHostResponseStruct()`: an empty struct in the
/// stubs.
pub fn get_reauthorize_host_response_struct(
    _response: &DoNothing,
) -> ReauthorizeHostResponseStruct {
    ReauthorizeHostResponseStruct::default()
}
