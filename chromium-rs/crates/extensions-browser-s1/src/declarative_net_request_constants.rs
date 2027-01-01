// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `extensions/browser/api/declarative_net_request/constants.{h,cc}`:
//! the enums of the declarativeNetRequest API, its error and warning messages,
//! its histogram names and its limits.
//!
//! The C++ `kFoo` names are `FOO` here. Enumerators keep their C++ values, and
//! the `kMaxValue` aliases are associated constants.

use chromium_base::time::TimeDelta;
use extensions_common_s1::constants::EXTENSION_SCHEME;
use url_4::url_constants::{FTP_SCHEME, HTTPS_SCHEME, HTTP_SCHEME};

/// The result of parsing JSON rules provided by an extension. Corresponds to a
/// single rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ParseResult {
    None,
    Success,
    ErrorRequestMethodDuplicated,
    ErrorResourceTypeDuplicated,
    ErrorInvalidRuleId,
    ErrorInvalidRulePriority,
    ErrorNoApplicableResourceTypes,
    ErrorEmptyDomainsList,
    ErrorEmptyInitiatorDomainsList,
    ErrorEmptyRequestDomainsList,
    ErrorEmptyTopDomainsList,
    ErrorDomainsAndInitiatorDomainsBothSpecified,
    ErrorExcludedDomainsAndExcludedInitiatorDomainsBothSpecified,
    ErrorEmptyResourceTypesList,
    ErrorEmptyRequestMethodsList,
    ErrorEmptyUrlFilter,
    ErrorInvalidRedirectUrl,
    ErrorDuplicateIds,
    ErrorNonAsciiUrlFilter,
    ErrorNonAsciiDomain,
    ErrorNonAsciiExcludedDomain,
    ErrorNonAsciiInitiatorDomain,
    ErrorNonAsciiExcludedInitiatorDomain,
    ErrorNonAsciiRequestDomain,
    ErrorNonAsciiExcludedRequestDomain,
    ErrorNonAsciiTopDomain,
    ErrorNonAsciiExcludedTopDomain,
    ErrorInvalidUrlFilter,
    ErrorInvalidRedirect,
    ErrorInvalidExtensionPath,
    ErrorInvalidTransformScheme,
    ErrorInvalidTransformPort,
    ErrorInvalidTransformQuery,
    ErrorInvalidTransformFragment,
    ErrorQueryAndTransformBothSpecified,
    ErrorJavascriptRedirect,
    ErrorEmptyRegexFilter,
    ErrorNonAsciiRegexFilter,
    ErrorInvalidRegexFilter,
    ErrorRegexTooLarge,
    ErrorMultipleFiltersSpecified,
    ErrorRegexSubstitutionWithoutFilter,
    ErrorInvalidRegexSubstitution,
    ErrorInvalidAllowAllRequestsResourceType,
    ErrorNoHeadersToModifySpecified,
    ErrorEmptyModifyRequestHeadersList,
    ErrorEmptyModifyResponseHeadersList,
    ErrorInvalidHeaderToModifyName,
    ErrorInvalidHeaderToModifyValue,
    ErrorHeaderValueNotSpecified,
    ErrorHeaderValuePresent,
    ErrorAppendInvalidRequestHeader,
    ErrorEmptyTabIdsList,
    ErrorTabIdsOnNonSessionRule,
    ErrorTabIdDuplicated,
    ErrorEmptyResponseHeaderMatchingList,
    ErrorEmptyExcludedResponseHeaderMatchingList,
    ErrorInvalidMatchingResponseHeaderName,
    ErrorInvalidMatchingExcludedResponseHeaderName,
    ErrorInvalidMatchingResponseHeaderValue,
    ErrorMatchingResponseHeaderDuplicated,
    ErrorResponseHeaderRuleCannotModifyRequestHeaders,
}

/// Describes the ways in which updating dynamic rules can fail. These values are
/// persisted to logs: entries are never renumbered and numeric values are never reused.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum UpdateDynamicRulesStatus {
    Success = 0,
    ErrorReadJSONRules = 1,
    ErrorRuleCountExceeded = 2,
    ErrorInvalidRules = 6,
    ErrorCreateDynamicRulesDirectory = 7,
    ErrorCreateMatcherInvalidPath = 10,
    ErrorCreateMatcherFileReadError = 11,
    ErrorCreateMatcherChecksumMismatch = 12,
    ErrorCreateMatcherVersionMismatch = 13,
    ErrorRegexTooLarge = 14,
    ErrorRegexRuleCountExceeded = 15,
    ErrorSerializeToJson = 16,
    ErrorWriteJson = 17,
    ErrorWriteFlatbuffer = 18,
    ErrorUnsafeRuleCountExceeded = 19,
    ErrorCreateMatcherRulesetFileSizeLimitExceeded = 20,
}

impl UpdateDynamicRulesStatus {
    /// `kMaxValue` of the C++ enum: the same value as `ErrorCreateMatcherRulesetFileSizeLimitExceeded`.
    pub const MAX_VALUE: Self = Self::ErrorCreateMatcherRulesetFileSizeLimitExceeded;
}

/// Describes the result of loading a single JSON Ruleset. Logged as part of UMA, so
/// existing values are never re-numbered or deleted.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LoadRulesetResult {
    Success = 0,
    ErrorInvalidPath = 1,
    ErrorCannotReadFile = 2,
    ErrorChecksumMismatch = 3,
    ErrorVersionMismatch = 4,
    ErrorChecksumNotFound = 5,
    ErrorRulesetFileSizeLimitExceeded = 6,
}

impl LoadRulesetResult {
    /// `kMaxValue` of the C++ enum: the same value as `ErrorRulesetFileSizeLimitExceeded`.
    pub const MAX_VALUE: Self = Self::ErrorRulesetFileSizeLimitExceeded;
}

/// Specifies whether and how extensions require host permissions to modify the
/// request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum HostPermissionsAlwaysRequired {
    True = 0,
    False = 1,
}

/// Specifies the request stage for which rulesets are to be matched.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RulesetMatchingStage {
    OnBeforeRequest = 0,
    OnHeadersReceived = 1,
}

/// Specifies what triggered a ruleset load for an extension.
#[repr(i32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LoadRulesetRequestSource {
    OnExtensionLoad = 0,
    UpdateEnabledStaticRulesets = 1,
    UpdateDynamicRules = 2,
}

/// Schemes which can be used as part of url transforms.
pub const ALLOWED_TRANSFORM_SCHEMES: [&str; 4] =
    [HTTP_SCHEME, HTTPS_SCHEME, FTP_SCHEME, EXTENSION_SCHEME];

/// The C++ `kMaxStaticRulesPerProfile`: the maximum amount of static rules in the
/// global rule pool for a single profile.
pub const MAX_STATIC_RULES_PER_PROFILE: i32 = 300000;
/// The per-extension maximum amount of disabled static rules.
pub const MAX_DISABLED_STATIC_RULES: i32 = 5000;
/// Maximum size of a compiled RegEx rule in KB. Limited to 2 KB which means
/// that given 1024 rules, the total usage would be 2 MB.
pub const REGEX_MAX_MEM_KB: i32 = 2;
/// Target execution slice budget for static ruleset indexing.
pub const MAX_TIME_SLICE: TimeDelta = TimeDelta::from_millis(50);

/// An allowlist of request headers that can be appended onto, in the form of
/// (header name, header delimiter). Currently, this list contains all standard
/// HTTP request headers that support multiple values in a single entry. This
/// list may be extended in the future to support custom headers.
pub const DNR_REQUEST_HEADER_APPEND_ALLOW_LIST: &[(&str, &str)] = &[
    ("accept", ", "),
    ("accept-encoding", ", "),
    ("accept-language", ", "),
    ("access-control-request-headers", ", "),
    ("cache-control", ", "),
    ("connection", ", "),
    ("content-language", ", "),
    ("cookie", "; "),
    ("forwarded", ", "),
    ("if-match", ", "),
    ("if-none-match", ", "),
    ("keep-alive", ", "),
    ("range", ", "),
    ("te", ", "),
    ("trailer", ""),
    ("transfer-encoding", ", "),
    ("upgrade", ", "),
    ("user-agent", " "),
    ("via", ", "),
    ("want-digest", ", "),
    ("x-forwarded-for", ", "),
];

/// Returns the delimiter for appending to the request header `name`, if the
/// header is on [`DNR_REQUEST_HEADER_APPEND_ALLOW_LIST`]. The C++ map is
/// `base::MakeFixedFlatMap`, and its keys are compared exactly.
pub fn request_header_append_delimiter(name: &str) -> Option<&'static str> {
    DNR_REQUEST_HEADER_APPEND_ALLOW_LIST
        .iter()
        .find(|(header, _)| *header == name)
        .map(|(_, delimiter)| *delimiter)
}

// Rule parsing errors, rule indexing install warnings, dynamic and session
// rules API errors, and histogram names.
pub const ERROR_REQUEST_METHOD_DUPLICATED: &str =
    "Rule with id * includes and excludes the same request method.";
pub const ERROR_RESOURCE_TYPE_DUPLICATED: &str =
    "Rule with id * includes and excludes the same resource.";
pub const ERROR_INVALID_RULE_KEY: &str =
    "Rule with id * has an invalid value for * key. This should be greater than or equal to *.";
pub const ERROR_NO_APPLICABLE_RESOURCE_TYPES: &str =
    "Rule with id * is not applicable to any resource type.";
pub const ERROR_EMPTY_LIST: &str =
    "Rule with id * cannot have an empty list as the value for * key.";
pub const ERROR_EMPTY_KEY: &str = "Rule with id * cannot have an empty value for * key.";
pub const ERROR_INVALID_REDIRECT_URL: &str =
    "Rule with id * does not provide a valid URL for * key.";
pub const ERROR_DUPLICATE_IDS: &str = "Rule with id * does not have a unique ID.";
pub const ERROR_PERSISTING: &str = "Internal error while parsing rules.";
pub const ERROR_NON_ASCII: &str =
    "Rule with id * cannot have non-ascii characters as part of \"*\" key.";
pub const ERROR_INVALID_KEY: &str =
    "Rule with id * specifies an incorrect value for the \"*\" key.";
pub const ERROR_INVALID_TRANSFORM_SCHEME: &str =
    "Rule with id * specifies an incorrect value for the \"*\" key. Allowed values are: [*].";
pub const ERROR_QUERY_AND_TRANSFORM_BOTH_SPECIFIED: &str =
    "Rule with id * cannot specify both \"*\" and \"*\" keys.";
pub const ERROR_DOMAINS_AND_INITIATOR_DOMAINS_BOTH_SPECIFIED: &str =
    "Rule with id * cannot use deprecated field \"*\". Use \"*\" instead.";
pub const ERROR_JAVASCRIPT_REDIRECT: &str = "Rule with id * specifies an incorrect value for the \"*\" key. Redirects to javascript urls are not supported.";
pub const ERROR_MULTIPLE_FILTERS: &str =
    "Rule with id * can only specify one of \"*\" or \"*\" keys.";
pub const ERROR_REGEX_SUBSTITUTION_WITHOUT_FILTER: &str =
    "Rule with id * can't specify the \"*\" key without specifying the \"*\" key.";
pub const ERROR_INVALID_ALLOW_ALL_REQUESTS_RESOURCE_TYPE: &str = "Rule with id * is an \"allowAllRequests\" rule and must specify the \"resourceTypes\" key. It may only include the \"main_frame\" and \"sub_frame\" resource types.";
pub const ERROR_REGEX_TOO_LARGE: &str = "Rule with id * was skipped as the \"*\" value exceeded the 2KB memory limit when compiled. Learn more: https://developer.chrome.com/docs/extensions/reference/api/declarativeNetRequest#regex-rules";
pub const ERROR_NO_HEADER_LISTS_SPECIFIED: &str = "Rule with id * does not specify a value for \"*\" or \"*\" key. At least one of these keys must be specified with a non-empty list.";
pub const ERROR_INVALID_MODIFY_HEADER_NAME: &str =
    "Rule with id * must specify a valid header name to be modified.";
pub const ERROR_INVALID_MODIFY_HEADER_VALUE: &str =
    "Rule with id * must provide a valid header value to be appended/set.";
pub const ERROR_NO_HEADER_VALUE_SPECIFIED: &str =
    "Rule with id * must provide a value for a header to be appended/set.";
pub const ERROR_HEADER_VALUE_PRESENT: &str =
    "Rule with id * must not provide a header value for a header to be removed.";
pub const ERROR_APPEND_INVALID_REQUEST_HEADER: &str = "Rule with id * specifies an invalid request header to be appended. Only standard HTTP request headers that can specify multiple values for a single entry are supported.";
pub const ERROR_TAB_IDS_ON_NON_SESSION_RULE: &str = "Rule with id * specifies a value for \"*\" or \"*\" key. These are only supported for session-scoped rules.";
pub const ERROR_TAB_ID_DUPLICATED: &str = "Rule with id * includes and excludes the same tab ID.";
pub const ERROR_INVALID_MATCHING_HEADER_NAME: &str =
    "Rule with id * must specify a valid header name for \"*\" key";
pub const ERROR_INVALID_MATCHING_HEADER_VALUE: &str =
    "Rule with id * must specify a valid header value for \"*\" key";
pub const ERROR_RESPONSE_HEADER_DUPLICATED: &str =
    "Rule with id * includes and excludes the same response header.";
pub const ERROR_RESPONSE_HEADER_RULE_CANNOT_MODIFY_REQUEST_HEADERS: &str =
    "Rule with id * which matches on response headers cannot modify request headers.";
pub const ERROR_LIST_NOT_PASSED: &str = "Rules file must contain a list.";
pub const RULE_COUNT_EXCEEDED: &str = "Rule count exceeded. Some rules were ignored.";
pub const REGEX_RULE_COUNT_EXCEEDED: &str =
    "Regular expression rule count exceeded. Some rules were ignored.";
pub const ENABLED_RULE_COUNT_EXCEEDED: &str =
    "The number of enabled rules exceeds the API limits. Some rulesets will be ignored.";
pub const ENABLED_REGEX_RULE_COUNT_EXCEEDED: &str = "The number of enabled regular expression rules exceeds the API limits. Some rulesets will be ignored.";
pub const RULE_NOT_PARSED_WARNING: &str = "Rule with * couldn't be parsed. Parse error: *.";
pub const TOO_MANY_PARSE_FAILURES_WARNING: &str =
    "Too many rule parse failures; Reporting the first *.";
pub const INDEXING_RULE_LIMIT_EXCEEDED: &str =
    "Ruleset with id * exceeds the indexing rule limit and will be ignored.";
pub const INTERNAL_ERROR_UPDATING_DYNAMIC_RULES: &str =
    "Internal error while updating dynamic rules.";
pub const INTERNAL_ERROR_GETTING_DYNAMIC_RULES: &str =
    "Internal error while getting dynamic rules.";
pub const DYNAMIC_RULE_COUNT_EXCEEDED: &str = "Dynamic rule count exceeded.";
pub const DYNAMIC_UNSAFE_RULE_COUNT_EXCEEDED: &str = "Dynamic unsafe rule count exceeded.";
pub const DYNAMIC_REGEX_RULE_COUNT_EXCEEDED: &str = "Dynamic rule count for regex rules exceeded.";
pub const SESSION_RULE_COUNT_EXCEEDED: &str = "Session rule count exceeded.";
pub const SESSION_UNSAFE_RULE_COUNT_EXCEEDED: &str = "Session unsafe rule count exceeded.";
pub const SESSION_REGEX_RULE_COUNT_EXCEEDED: &str = "Session rule count for regex rules exceeded.";
pub const INVALID_RULESET_ID_ERROR: &str = "Invalid ruleset id: *.";
pub const ENABLED_RULESETS_RULE_COUNT_EXCEEDED: &str =
    "The set of enabled rulesets exceeds the rule count limit.";
pub const ENABLED_RULESETS_REGEX_RULE_COUNT_EXCEEDED: &str =
    "The set of enabled rulesets exceeds the regular expression rule count limit.";
pub const INTERNAL_ERROR_UPDATING_ENABLED_RULESETS: &str = "Internal error.";
pub const ENABLED_RULESET_COUNT_EXCEEDED: &str =
    "The number of enabled static rulesets exceeds the enabled ruleset count limit.";
pub const DISABLED_STATIC_RULE_COUNT_EXCEEDED: &str =
    "The number of disabled static rules exceeds the disabled rule count limit.";
pub const INCREMENT_ACTION_COUNT_WITHOUT_USE_AS_BADGE_TEXT_ERROR: &str =
    "Cannot increment action count unless displaying action count as badge text.";
pub const INVALID_TEST_URL_ERROR: &str = "Invalid test request URL.";
pub const INVALID_TEST_INITIATOR_ERROR: &str = "Invalid test request initiator.";
pub const INVALID_TEST_TAB_ID_ERROR: &str = "Invalid test request tab ID.";
pub const INVALID_TEST_TOP_URL_ERROR: &str = "Invalid test request top URL.";
pub const INVALID_RESPONSE_HEADER_OBJECT_ERROR: &str =
    "Values for header \"*\" must be specified as a list.";
pub const INVALID_RESPONSE_HEADER_NAME_ERROR: &str = "Invalid header name \"*\".";
pub const INVALID_RESPONSE_HEADER_VALUE_ERROR: &str = "Invalid header value for header \"*\".";
pub const INDEX_AND_PERSIST_RULES_TIME_HISTOGRAM: &str =
    "Extensions.DeclarativeNetRequest.IndexAndPersistRulesTime";
pub const MANIFEST_ENABLED_RULES_COUNT_HISTOGRAM: &str =
    "Extensions.DeclarativeNetRequest.ManifestEnabledRulesCount2";
pub const UPDATE_DYNAMIC_RULES_STATUS_HISTOGRAM: &str =
    "Extensions.DeclarativeNetRequest.UpdateDynamicRulesStatus";
pub const READ_DYNAMIC_RULES_JSON_STATUS_HISTOGRAM: &str =
    "Extensions.DeclarativeNetRequest.ReadDynamicRulesJSONStatus";
pub const IS_LARGE_REGEX_HISTOGRAM: &str = "Extensions.DeclarativeNetRequest.IsLargeRegexRule";
pub const REGEX_RULE_SIZE_HISTOGRAM: &str = "Extensions.DeclarativeNetRequest.RegexRuleSize";
pub const LOAD_RULESET_RESULT_HISTOGRAM: &str =
    "Extensions.DeclarativeNetRequest.LoadRulesetResult";
pub const ACTION_COUNT_PLACEHOLDER_BADGE_TEXT: &str = "<<declarativeNetRequestActionCount>>";
pub const ERROR_GET_MATCHED_RULES_MISSING_PERMISSIONS: &str = "The extension must have the declarativeNetRequestFeedback permission or have activeTab granted for the specified tab ID in order to call this function.";
pub const EMBEDDER_CONDITIONS_BUFFER_IDENTIFIER: &str = "EMBR";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowed_transform_schemes_match_the_cc_file() {
        assert_eq!(
            ["http", "https", "ftp", "chrome-extension"],
            ALLOWED_TRANSFORM_SCHEMES
        );
    }

    #[test]
    fn enum_values_match_the_header() {
        assert_eq!(0, ParseResult::None as i32);
        assert_eq!(1, ParseResult::Success as i32);
        assert_eq!(
            61,
            ParseResult::ErrorResponseHeaderRuleCannotModifyRequestHeaders as i32
        );
        assert_eq!(
            6,
            LoadRulesetResult::ErrorRulesetFileSizeLimitExceeded as i32
        );
        assert_eq!(
            UpdateDynamicRulesStatus::ErrorCreateMatcherRulesetFileSizeLimitExceeded,
            UpdateDynamicRulesStatus::MAX_VALUE
        );
        assert_eq!(20, UpdateDynamicRulesStatus::MAX_VALUE as i32);
        assert_eq!(2, LoadRulesetRequestSource::UpdateDynamicRules as i32);
    }

    #[test]
    fn limits_match_the_header() {
        assert_eq!(300000, MAX_STATIC_RULES_PER_PROFILE);
        assert_eq!(5000, MAX_DISABLED_STATIC_RULES);
        assert_eq!(2, REGEX_MAX_MEM_KB);
        assert_eq!(TimeDelta::from_millis(50), MAX_TIME_SLICE);
    }

    #[test]
    fn append_allow_list_finds_exact_names_only() {
        assert_eq!(Some("; "), request_header_append_delimiter("cookie"));
        assert_eq!(Some(""), request_header_append_delimiter("trailer"));
        assert_eq!(None, request_header_append_delimiter("host"));
        assert_eq!(None, request_header_append_delimiter("Cookie"));
        assert_eq!(DNR_REQUEST_HEADER_APPEND_ALLOW_LIST.len(), 21);
    }

    #[test]
    fn messages_match_the_cc_file() {
        assert_eq!("Internal error while parsing rules.", ERROR_PERSISTING);
        assert_eq!(
            "Rule with id * includes and excludes the same request method.",
            ERROR_REQUEST_METHOD_DUPLICATED
        );
        assert!(ERROR_REGEX_TOO_LARGE.contains("api/declarativeNetRequest#regex-rules"));
        assert_eq!(
            "Extensions.DeclarativeNetRequest.LoadRulesetResult",
            LOAD_RULESET_RESULT_HISTOGRAM
        );
    }
}
