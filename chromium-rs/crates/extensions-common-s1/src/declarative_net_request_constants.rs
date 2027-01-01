// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/common/api/declarative_net_request/constants.{h,cc}`:
//! the permission names, the keys of rule JSON, the ruleset ids and the paths
//! of the manifest and API errors.

/// `base::IdType<RulesetIDTag, int, -2>`: the id of a ruleset. The default
/// value, and `RulesetId::INVALID`, is the invalid id -2.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RulesetId(i32);

impl RulesetId {
    /// The invalid value of the C++ id type.
    pub const INVALID: RulesetId = RulesetId(-2);

    /// An id with the given value, as the C++ explicit constructor.
    pub const fn new(value: i32) -> Self {
        RulesetId(value)
    }

    /// The value of the id.
    pub const fn value(self) -> i32 {
        self.0
    }

    /// `IdType::is_valid()`: whether the value is not the invalid value.
    pub const fn is_valid(self) -> bool {
        self.0 != Self::INVALID.0
    }
}

impl Default for RulesetId {
    /// A default-constructed id is invalid, as in the C++ id type.
    fn default() -> Self {
        Self::INVALID
    }
}

/// `kMinValidID`.
pub const MIN_VALID_ID: i32 = 1;
/// `kMinValidPriority`.
pub const MIN_VALID_PRIORITY: i32 = 1;
/// `kMinValidStaticRulesetID`.
pub const MIN_VALID_STATIC_RULESET_ID: RulesetId = RulesetId::new(1);
/// `kDynamicRulesetID`.
pub const DYNAMIC_RULESET_ID: RulesetId = RulesetId::new(0);
/// `kSessionRulesetID`.
pub const SESSION_RULESET_ID: RulesetId = RulesetId::new(-1);
/// `kReservedRulesetIDPrefix`.
pub const RESERVED_RULESET_ID_PREFIX: char = '_';
/// `kDefaultPriority`.
pub const DEFAULT_PRIORITY: i32 = 1;

pub const DECLARATIVE_NET_REQUEST_PERMISSION: &str = "declarativeNetRequest";
pub const FEEDBACK_API_PERMISSION: &str = "declarativeNetRequestFeedback";
pub const ID_KEY: &str = "id";
pub const PRIORITY_KEY: &str = "priority";
pub const RULE_CONDITION_KEY: &str = "condition";
pub const RULE_ACTION_KEY: &str = "action";
pub const URL_FILTER_KEY: &str = "urlFilter";
pub const REGEX_FILTER_KEY: &str = "regexFilter";
pub const IS_URL_FILTER_CASE_SENSITIVE_KEY: &str = "isUrlFilterCaseSensitive";
pub const DOMAINS_KEY: &str = "domains";
pub const EXCLUDED_DOMAINS_KEY: &str = "excludedDomains";
pub const INITIATOR_DOMAINS_KEY: &str = "initiatorDomains";
pub const EXCLUDED_INITIATOR_DOMAINS_KEY: &str = "excludedInitiatorDomains";
pub const REQUEST_DOMAINS_KEY: &str = "requestDomains";
pub const EXCLUDED_REQUEST_DOMAINS_KEY: &str = "excludedRequestDomains";
pub const TOP_DOMAINS_KEY: &str = "topDomains";
pub const EXCLUDED_TOP_DOMAINS_KEY: &str = "excludedTopDomains";
pub const RESOURCE_TYPES_KEY: &str = "resourceTypes";
pub const REQUEST_METHODS_KEY: &str = "requestMethods";
pub const EXCLUDED_REQUEST_METHODS_KEY: &str = "excludedRequestMethods";
pub const EXCLUDED_RESOURCE_TYPES_KEY: &str = "excludedResourceTypes";
pub const DOMAIN_TYPE_KEY: &str = "domainType";
pub const RULE_ACTION_TYPE_KEY: &str = "type";
pub const REDIRECT_PATH: &str = "action.redirect";
pub const EXTENSION_PATH_PATH: &str = "action.redirect.extensionPath";
pub const TRANSFORM_SCHEME_PATH: &str = "action.redirect.transform.scheme";
pub const TRANSFORM_PORT_PATH: &str = "action.redirect.transform.port";
pub const TRANSFORM_QUERY_PATH: &str = "action.redirect.transform.query";
pub const TRANSFORM_FRAGMENT_PATH: &str = "action.redirect.transform.fragment";
pub const TRANSFORM_QUERY_TRANSFORM_PATH: &str = "action.redirect.transform.queryTransform";
pub const REDIRECT_KEY: &str = "redirect";
pub const EXTENSION_PATH_KEY: &str = "extensionPath";
pub const REDIRECT_URL_KEY: &str = "url";
pub const REDIRECT_URL_PATH: &str = "action.redirect.url";
pub const TRANSFORM_KEY: &str = "transform";
pub const TRANSFORM_SCHEME_KEY: &str = "scheme";
pub const TRANSFORM_HOST_KEY: &str = "host";
pub const TRANSFORM_PORT_KEY: &str = "port";
pub const TRANSFORM_PATH_KEY: &str = "path";
pub const TRANSFORM_QUERY_KEY: &str = "query";
pub const TRANSFORM_QUERY_TRANSFORM_KEY: &str = "queryTransform";
pub const TRANSFORM_FRAGMENT_KEY: &str = "fragment";
pub const TRANSFORM_USERNAME_KEY: &str = "username";
pub const TRANSFORM_PASSWORD_KEY: &str = "password";
pub const QUERY_TRANSFORM_REMOVE_PARAMS_KEY: &str = "removeParams";
pub const QUERY_TRANSFORM_ADD_REPLACE_PARAMS_KEY: &str = "addOrReplaceParams";
pub const QUERY_KEY_KEY: &str = "key";
pub const QUERY_VALUE_KEY: &str = "value";
pub const QUERY_REPLACE_ONLY_KEY: &str = "replaceOnly";
pub const REGEX_SUBSTITUTION_KEY: &str = "regexSubstitution";
pub const REGEX_SUBSTITUTION_PATH: &str = "action.redirect.regexSubstitution";
pub const REQUEST_HEADERS_KEY: &str = "requestHeaders";
pub const RESPONSE_HEADERS_KEY: &str = "responseHeaders";
pub const MODIFY_REQUEST_HEADERS_PATH: &str = "action.requestHeaders";
pub const MODIFY_RESPONSE_HEADERS_PATH: &str = "action.responseHeaders";
pub const HEADER_NAME_KEY: &str = "header";
pub const HEADER_OPERATION_KEY: &str = "operation";
pub const HEADER_VALUE_KEY: &str = "value";
pub const TAB_IDS_KEY: &str = "tabIds";
pub const EXCLUDED_TAB_IDS_KEY: &str = "excludedTabIds";
pub const MATCH_RESPONSE_HEADERS_PATH: &str = "condition.responseHeaders";
pub const MATCH_EXCLUDED_RESPONSE_HEADERS_PATH: &str = "condition.excludedResponseHeaders";
pub const HEADER_VALUES_KEY: &str = "values";
pub const HEADER_EXCLUDED_VALUES_KEY: &str = "excludedValues";
pub const EXCLUDED_RESPONSE_HEADERS_KEY: &str = "excludedResponseHeaders";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ruleset_ids() {
        assert_eq!(RulesetId::default(), RulesetId::INVALID);
        assert!(!RulesetId::default().is_valid());
        assert_eq!(RulesetId::INVALID.value(), -2);
        assert!(DYNAMIC_RULESET_ID.is_valid());
        assert_eq!(DYNAMIC_RULESET_ID.value(), 0);
        assert_eq!(SESSION_RULESET_ID.value(), -1);
        assert_eq!(MIN_VALID_STATIC_RULESET_ID.value(), MIN_VALID_ID);
        assert!(SESSION_RULESET_ID < DYNAMIC_RULESET_ID);
    }

    #[test]
    fn keys_and_permissions() {
        assert_eq!(DECLARATIVE_NET_REQUEST_PERMISSION, "declarativeNetRequest");
        assert_eq!(FEEDBACK_API_PERMISSION, "declarativeNetRequestFeedback");
        assert_eq!(ID_KEY, "id");
        assert_eq!(RULE_ACTION_TYPE_KEY, "type");
        assert_eq!(REDIRECT_PATH, "action.redirect");
        assert_eq!(REDIRECT_URL_PATH, "action.redirect.url");
        assert_eq!(
            MATCH_EXCLUDED_RESPONSE_HEADERS_PATH,
            "condition.excludedResponseHeaders"
        );
        assert_eq!(RESERVED_RULESET_ID_PREFIX, '_');
        assert_eq!(DEFAULT_PRIORITY, 1);
    }
}
