// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/api/declarative_webrequest/webrequest_constants.{h,cc}`:
//! the names of the declarativeWebRequest events, keys and instance types.
//! The C++ `kFoo` names are `FOO` here.

pub const ON_REQUEST: &str = "declarativeWebRequest.onRequest";
pub const ON_MESSAGE: &str = "declarativeWebRequest.onMessage";
pub const AGE_LOWER_BOUND_KEY: &str = "ageLowerBound";
pub const AGE_UPPER_BOUND_KEY: &str = "ageUpperBound";
pub const COOKIE_KEY: &str = "cookie";
pub const CONTENT_TYPE_KEY: &str = "contentType";
pub const DEPRECATED_FIRST_PARTY_FOR_COOKIES_URL_KEY: &str = "firstPartyForCookiesUrl";
pub const DEPRECATED_THIRD_PARTY_KEY: &str = "thirdPartyForCookies";
pub const DOMAIN_KEY: &str = "domain";
pub const EXCLUDE_CONTENT_TYPE_KEY: &str = "excludeContentType";
pub const EXCLUDE_REQUEST_HEADERS_KEY: &str = "excludeRequestHeaders";
pub const EXCLUDE_RESPONSE_HEADERS_KEY: &str = "excludeResponseHeaders";
pub const EXPIRES_KEY: &str = "expires";
pub const FILTER_KEY: &str = "filter";
pub const FROM_KEY: &str = "from";
pub const HTTP_ONLY_KEY: &str = "httpOnly";
pub const HAS_TAG_KEY: &str = "hasTag";
pub const INSTANCE_TYPE_KEY: &str = "instanceType";
pub const LOWER_PRIORITY_THAN_KEY: &str = "lowerPriorityThan";
pub const MAX_AGE_KEY: &str = "maxAge";
pub const MESSAGE_KEY: &str = "message";
pub const MODIFICATION_KEY: &str = "modification";
pub const NAME_CONTAINS_KEY: &str = "nameContains";
pub const NAME_EQUALS_KEY: &str = "nameEquals";
pub const NAME_KEY: &str = "name";
pub const NAME_PREFIX_KEY: &str = "namePrefix";
pub const NAME_SUFFIX_KEY: &str = "nameSuffix";
pub const PATH_KEY: &str = "path";
pub const REDIRECT_URL_KEY: &str = "redirectUrl";
pub const REQUEST_HEADERS_KEY: &str = "requestHeaders";
pub const RESOURCE_TYPE_KEY: &str = "resourceType";
pub const RESPONSE_HEADERS_KEY: &str = "responseHeaders";
pub const SECURE_KEY: &str = "secure";
pub const SESSION_COOKIE_KEY: &str = "sessionCookie";
pub const STAGES_KEY: &str = "stages";
pub const TO_KEY: &str = "to";
pub const URL_KEY: &str = "url";
pub const VALUE_CONTAINS_KEY: &str = "valueContains";
pub const VALUE_EQUALS_KEY: &str = "valueEquals";
pub const VALUE_KEY: &str = "value";
pub const VALUE_PREFIX_KEY: &str = "valuePrefix";
pub const VALUE_SUFFIX_KEY: &str = "valueSuffix";
pub const ON_BEFORE_REQUEST_ENUM: &str = "onBeforeRequest";
pub const ON_BEFORE_SEND_HEADERS_ENUM: &str = "onBeforeSendHeaders";
pub const ON_HEADERS_RECEIVED_ENUM: &str = "onHeadersReceived";
pub const ON_AUTH_REQUIRED_ENUM: &str = "onAuthRequired";
pub const ADD_REQUEST_COOKIE_TYPE: &str = "declarativeWebRequest.AddRequestCookie";
pub const ADD_RESPONSE_COOKIE_TYPE: &str = "declarativeWebRequest.AddResponseCookie";
pub const ADD_RESPONSE_HEADER_TYPE: &str = "declarativeWebRequest.AddResponseHeader";
pub const CANCEL_REQUEST_TYPE: &str = "declarativeWebRequest.CancelRequest";
pub const EDIT_REQUEST_COOKIE_TYPE: &str = "declarativeWebRequest.EditRequestCookie";
pub const EDIT_RESPONSE_COOKIE_TYPE: &str = "declarativeWebRequest.EditResponseCookie";
pub const IGNORE_RULES_TYPE: &str = "declarativeWebRequest.IgnoreRules";
pub const REDIRECT_REQUEST_TYPE: &str = "declarativeWebRequest.RedirectRequest";
pub const REDIRECT_BY_REG_EX_TYPE: &str = "declarativeWebRequest.RedirectByRegEx";
pub const REDIRECT_TO_EMPTY_DOCUMENT_TYPE: &str = "declarativeWebRequest.RedirectToEmptyDocument";
pub const REDIRECT_TO_TRANSPARENT_IMAGE_TYPE: &str =
    "declarativeWebRequest.RedirectToTransparentImage";
pub const REMOVE_REQUEST_COOKIE_TYPE: &str = "declarativeWebRequest.RemoveRequestCookie";
pub const REMOVE_REQUEST_HEADER_TYPE: &str = "declarativeWebRequest.RemoveRequestHeader";
pub const REMOVE_RESPONSE_COOKIE_TYPE: &str = "declarativeWebRequest.RemoveResponseCookie";
pub const REMOVE_RESPONSE_HEADER_TYPE: &str = "declarativeWebRequest.RemoveResponseHeader";
pub const REQUEST_MATCHER_TYPE: &str = "declarativeWebRequest.RequestMatcher";
pub const SEND_MESSAGE_TO_EXTENSION_TYPE: &str = "declarativeWebRequest.SendMessageToExtension";
pub const SET_REQUEST_HEADER_TYPE: &str = "declarativeWebRequest.SetRequestHeader";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_the_cc_file() {
        assert_eq!("declarativeWebRequest.onRequest", ON_REQUEST);
        assert_eq!("declarativeWebRequest.RequestMatcher", REQUEST_MATCHER_TYPE);
        assert_eq!("domain", DOMAIN_KEY);
        assert_eq!("onBeforeSendHeaders", ON_BEFORE_SEND_HEADERS_ENUM);
    }
}
