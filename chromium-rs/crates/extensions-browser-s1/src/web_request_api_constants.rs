// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/api/web_request/web_request_api_constants.{h,cc}`:
//! the keys, event names, stage names and error messages of the webRequest API.
//! The C++ `kFoo` names are `FOO` here.
//!
//! The header has a `static_assert(BUILDFLAG(ENABLE_EXTENSIONS_CORE))`. That is
//! a build check, and it has no Rust counterpart.
//!
//! Five names are declared in the header but have no definition in the source
//! tree, and no code uses them: `kOnBeforeRequestEvent`, `kOnErrorOccurredEvent`,
//! `kHeadersKey`, `kPostDataKey` and `kPostDataFormKey`. They have no value here.

pub const CHALLENGER_KEY: &str = "challenger";
pub const DOCUMENT_ID_KEY: &str = "documentId";
pub const DOCUMENT_LIFECYCLE_KEY: &str = "documentLifecycle";
pub const ERROR_KEY: &str = "error";
pub const FRAME_ID_KEY: &str = "frameId";
pub const FRAME_TYPE_KEY: &str = "frameType";
pub const PARENT_DOCUMENT_ID_KEY: &str = "parentDocumentId";
pub const PARENT_FRAME_ID_KEY: &str = "parentFrameId";
pub const PROCESS_ID_KEY: &str = "processId";
pub const FROM_CACHE: &str = "fromCache";
pub const HOST_KEY: &str = "host";
pub const IP_KEY: &str = "ip";
pub const PORT_KEY: &str = "port";
pub const METHOD_KEY: &str = "method";
pub const REDIRECT_URL_KEY: &str = "redirectUrl";
pub const REQUEST_ID_KEY: &str = "requestId";
pub const STATUS_CODE_KEY: &str = "statusCode";
pub const STATUS_LINE_KEY: &str = "statusLine";
pub const TAB_ID_KEY: &str = "tabId";
pub const TIME_STAMP_KEY: &str = "timeStamp";
pub const TYPE_KEY: &str = "type";
pub const URL_KEY: &str = "url";
pub const REQUEST_BODY_KEY: &str = "requestBody";
pub const REQUEST_BODY_ERROR_KEY: &str = "error";
pub const REQUEST_BODY_FORM_DATA_KEY: &str = "formData";
pub const REQUEST_BODY_RAW_KEY: &str = "raw";
pub const REQUEST_BODY_RAW_BYTES_KEY: &str = "bytes";
pub const REQUEST_BODY_RAW_FILE_KEY: &str = "file";
pub const REQUEST_HEADERS_KEY: &str = "requestHeaders";
pub const RESPONSE_HEADERS_KEY: &str = "responseHeaders";
pub const HEADER_NAME_KEY: &str = "name";
pub const HEADER_VALUE_KEY: &str = "value";
pub const HEADER_BINARY_VALUE_KEY: &str = "binaryValue";
pub const IS_PROXY_KEY: &str = "isProxy";
pub const MESSAGE_KEY: &str = "message";
pub const SCHEME_KEY: &str = "scheme";
pub const STAGE_KEY: &str = "stage";
pub const REALM_KEY: &str = "realm";
pub const AUTH_CREDENTIALS_KEY: &str = "authCredentials";
pub const USERNAME_KEY: &str = "username";
pub const PASSWORD_KEY: &str = "password";
pub const INITIATOR_KEY: &str = "initiator";
pub const SECURITY_INFO_KEY: &str = "securityInfo";
pub const CERTIFICATES_KEY: &str = "certificates";
pub const CIPHER_SUITE_KEY: &str = "cipherSuite";
pub const FINGERPRINT_KEY: &str = "fingerprint";
pub const PROTOCOL_VERSION_KEY: &str = "protocolVersion";
pub const RAW_DER_KEY: &str = "rawDER";
pub const SHA256_KEY: &str = "sha256";
pub const STATE_KEY: &str = "state";
pub const ON_BEFORE_REDIRECT_EVENT: &str = "webRequest.onBeforeRedirect";
pub const ON_BEFORE_SEND_HEADERS_EVENT: &str = "webRequest.onBeforeSendHeaders";
pub const ON_COMPLETED_EVENT: &str = "webRequest.onCompleted";
pub const ON_HEADERS_RECEIVED_EVENT: &str = "webRequest.onHeadersReceived";
pub const ON_RESPONSE_STARTED_EVENT: &str = "webRequest.onResponseStarted";
pub const ON_SEND_HEADERS_EVENT: &str = "webRequest.onSendHeaders";
pub const ON_AUTH_REQUIRED_EVENT: &str = "webRequest.onAuthRequired";
pub const FILE_URL_REDIRECT_DISALLOWED: &str = "Cannot redirect to a file URL without file access.";
pub const INVALID_REDIRECT_URL: &str = "redirectUrl '*' is not a valid URL.";
pub const INVALID_BLOCKING_RESPONSE: &str = "cancel cannot be true in the presence of other keys.";
pub const BLOCKING_PERMISSION_REQUIRED: &str = "You do not have permission to use blocking webRequest listeners. Be sure to declare the webRequestBlocking permission in your manifest. Note that webRequestBlocking is only allowed for extensions that are installed using ExtensionInstallForcelist.";
pub const HOST_PERMISSIONS_REQUIRED: &str = "You need to request host permissions in the manifest file in order to be notified about requests from the webRequest API.";
pub const INVALID_HEADER_KEY_COMBINATION: &str =
    "requestHeaders and responseHeaders cannot both be present.";
pub const INVALID_HEADER: &str = "Invalid header specification '*'.";
pub const INVALID_HEADER_NAME: &str = "Invalid header name.";
pub const INVALID_HEADER_VALUE: &str = "Header '*' has an invalid value.";
pub const SECURITY_INFO_API_NOT_AVAILABLE: &str =
    "ExtraInfoSpec.securityInfo is only allowed in extensions or Controlled Frame";
pub const SECURITY_INFO_FLAG_ABSENT_IN_EXTENSIONS: &str =
    "ExtraInfoSpec.securityInfo is allowed only with WebRequestSecurityInfo developer flag";

// Stages.
pub const ON_AUTH_REQUIRED: &str = "onAuthRequired";
pub const ON_BEFORE_REDIRECT: &str = "onBeforeRedirect";
pub const ON_BEFORE_REQUEST: &str = "onBeforeRequest";
pub const ON_BEFORE_SEND_HEADERS: &str = "onBeforeSendHeaders";
pub const ON_COMPLETED: &str = "onCompleted";
pub const ON_ERROR_OCCURRED: &str = "onErrorOccurred";
pub const ON_HEADERS_RECEIVED: &str = "onHeadersReceived";
pub const ON_RESPONSE_STARTED: &str = "onResponseStarted";
pub const ON_SEND_HEADERS: &str = "onSendHeaders";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stages_match_the_header() {
        assert_eq!("onBeforeRedirect", ON_BEFORE_REDIRECT);
        assert_eq!("onHeadersReceived", ON_HEADERS_RECEIVED);
    }

    #[test]
    fn keys_and_events_match_the_cc_file() {
        assert_eq!("requestId", REQUEST_ID_KEY);
        assert_eq!("webRequest.onAuthRequired", ON_AUTH_REQUIRED_EVENT);
        assert_eq!("isProxy", IS_PROXY_KEY);
        assert_eq!("binaryValue", HEADER_BINARY_VALUE_KEY);
    }
}
