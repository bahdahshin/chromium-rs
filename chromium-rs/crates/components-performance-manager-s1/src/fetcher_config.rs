// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/supervised_user/core/browser/fetcher_config.h` and
//! `.cc`.
//!
//! The traffic annotation functions are ported in the `annotations` module.

/// The annotation text of `annotations::ClassifyUrlTag`.
const CLASSIFY_URL_ANNOTATION_TEXT: &str = r##"
semantics {
  sender: "Supervised Users"
  description:
    "Checks whether a given URL (or set of URLs) is considered safe by "
    "a Google Family Link web restrictions API."
  trigger:
    "If the parent enabled this feature for the child account, this is "
    "sent for every navigation."
  data:
    "An OAuth2 access token identifying and authenticating the "
    "Google account, and the URL to be checked."
  destination: GOOGLE_OWNED_SERVICE
  api_service_name: "kidsmanagement-pa.googleapis.com"
  internal {
    contacts {
      email: "chrome-kids-eng@google.com"
    }
  }
  user_data {
    type: NONE
  }
  last_reviewed: "2023-05-15"
}
policy {
  cookies_allowed: NO
  setting:
    "This feature is only used in child accounts and cannot be "
    "disabled by settings. Parent accounts can disable it in the "
    "family dashboard."
  policy_exception_justification:
    "Enterprise admins don't have control over this feature "
    "because it can't be enabled on enterprise environments."
  }"##;

/// The annotation text of `annotations::ListFamilyMembersTag`.
const LIST_FAMILY_MEMBERS_ANNOTATION_TEXT: &str = r##"
semantics {
  sender: "Supervised Users"
  description:
    "Fetches information about the user's family group from the Google "
    "Family API."
  trigger:
    "Triggered in regular intervals to update profile information."
  data:
    "The request is authenticated with an OAuth2 access token "
    "identifying the Google account. No other information is sent."
  destination: GOOGLE_OWNED_SERVICE
  api_service_name: "kidsmanagement-pa.googleapis.com"
  user_data {
    type: NONE
  }
  internal {
    contacts {
      email: "chrome-kids-eng@google.com"
    }
  }
  last_reviewed: "2023-05-02"
}
policy {
  cookies_allowed: NO
  setting:
    "This feature cannot be disabled in settings and is only enabled "
    "for child accounts. If sign-in is restricted to accounts from a "
    "managed domain, those accounts are not going to be child accounts."
  chrome_policy {
    RestrictSigninToPattern {
      policy_options {mode: MANDATORY}
      RestrictSigninToPattern: "*@manageddomain.com"
    }
  }
}"##;

/// The annotation text of `annotations::CreatePermissionRequestTag`.
const CREATE_PERMISSION_REQUEST_ANNOTATION_TEXT: &str = r##"
semantics {
  sender: "Supervised Users"
  description:
    "Requests permission for the user to access a blocked site."
  trigger:
    "Initiated by the user, through the Remote Approval option "
    " from the supervised user intersitial page."
  data:
    "The request is authenticated with an OAuth2 access token "
    "that identifies the Google account and contains the URL that "
    "the user requests access to."
  destination: GOOGLE_OWNED_SERVICE
  api_service_name: "kidsmanagement-pa.googleapis.com"
  user_data {
    type: NONE
  }
  internal {
    contacts {
      email: "chrome-kids-eng@google.com"
    }
  }
  last_reviewed: "2023-06-06"
}
policy {
  cookies_allowed: NO
  setting:
    "This feature cannot be disabled in settings and is only enabled "
    "for child accounts. If sign-in is restricted to accounts from a "
    "managed domain, those accounts are not going to be child accounts."
  chrome_policy {
    RestrictSigninToPattern {
      policy_options {mode: MANDATORY}
      RestrictSigninToPattern: "*@manageddomain.com"
    }
  }
}"##;

/// Traffic annotation tags (`supervised_user::annotations`). The C++
/// `DefineNetworkTrafficAnnotation` is `define_network_traffic_annotation`,
/// with the name hashed at compile time. The annotation texts are kept for
/// reference; the tag does not read them.
pub mod annotations {
    use super::{
        CLASSIFY_URL_ANNOTATION_TEXT, CREATE_PERMISSION_REQUEST_ANNOTATION_TEXT,
        LIST_FAMILY_MEMBERS_ANNOTATION_TEXT,
    };
    use net_log_s1::network_traffic_annotation::{
        define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
    };

    /// `annotations::ClassifyUrlTag`.
    pub fn classify_url_tag() -> NetworkTrafficAnnotationTag {
        define_network_traffic_annotation(
            StringLiteralToHash::new("supervised_user_classify_url"),
            CLASSIFY_URL_ANNOTATION_TEXT,
        )
    }

    /// `annotations::ListFamilyMembersTag`.
    pub fn list_family_members_tag() -> NetworkTrafficAnnotationTag {
        define_network_traffic_annotation(
            StringLiteralToHash::new("supervised_user_list_family_members"),
            LIST_FAMILY_MEMBERS_ANNOTATION_TEXT,
        )
    }

    /// `annotations::CreatePermissionRequestTag`.
    pub fn create_permission_request_tag() -> NetworkTrafficAnnotationTag {
        define_network_traffic_annotation(
            StringLiteralToHash::new("supervised_user_request_blocked_site_permission"),
            CREATE_PERMISSION_REQUEST_ANNOTATION_TEXT,
        )
    }
}

use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s6::primary_account_access_token_fetcher::Mode;
use net_base_s2::request_priority::RequestPriority;
use net_base_s3::backoff_entry::{BackoffEntry, Policy};
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;

/// `AccessTokenConfig::CredentialsRequirement`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialsRequirement {
    /// User credentials are required. Without an access token the request is
    /// failed, and nothing is sent to the server.
    Strict,
    /// User credentials are preferred. Without an access token the request is
    /// sent with no credentials.
    BestEffort,
}

/// `AccessTokenConfig`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccessTokenConfig {
    pub credentials_requirement: CredentialsRequirement,
    /// Must be set in actual configs.
    pub mode: Option<Mode>,
    /// The OAuth 2.0 feature id to request the authorization token.
    pub oauth_consumer_id: OAuthConsumerId,
}

/// `FetcherConfig::Method`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Undefined,
    Get,
    Post,
}

/// `FetcherConfig::service_path`: a static path, or a template with `{}`
/// placeholders (`PathTemplate`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServicePath {
    Static(&'static str),
    Template(&'static str),
}

/// `FetcherConfig`.
#[derive(Clone, Debug)]
pub struct FetcherConfig {
    pub service_path: ServicePath,
    pub method: Method,
    /// Basename for histograms. When unset, metrics are not emitted.
    pub histogram_basename: Option<&'static str>,
    /// `traffic_annotation`: the tag of the requests. `None` in C++ means unset.
    pub traffic_annotation: Option<fn() -> NetworkTrafficAnnotationTag>,
    /// Policy for retrying, applied to transient errors.
    pub backoff_policy: Option<Policy>,
    /// When set, an access token is attached using this configuration.
    pub access_token_config: Option<AccessTokenConfig>,
    pub request_priority: RequestPriority,
}

impl FetcherConfig {
    /// `GetHttpMethod()`. Panics for `Method::Undefined`, which is NOTREACHED.
    pub fn get_http_method(&self) -> &'static str {
        match self.method {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Undefined => unreachable!("FetcherConfig method is not set"),
        }
    }

    /// `StaticServicePath()`. Panics if the service path is a template.
    pub fn static_service_path(&self) -> &'static str {
        match self.service_path {
            ServicePath::Static(path) => path,
            ServicePath::Template(_) => {
                panic!("StaticServicePath called on a templated service path")
            }
        }
    }

    /// `ServicePath(args)`. For a template, the `{}` placeholders are replaced by
    /// the arguments, in order. Placeholders are not substituted: the template
    /// is split at them, and the pieces and arguments are put one after
    /// another, with the remaining arguments appended at the end. Panics if a
    /// static path gets arguments, or if a template is empty.
    pub fn service_path(&self, args: &[String]) -> String {
        let template = match self.service_path {
            ServicePath::Static(path) => {
                assert!(
                    args.is_empty(),
                    "Args are not empty but service_path type variant is not PathTemplate."
                );
                return path.to_string();
            }
            ServicePath::Template(template) => template,
        };
        assert!(!template.is_empty(), "Service path is required");

        let mut pieces = template.split("{}");
        let mut arguments = args.iter();
        let mut target = String::new();
        loop {
            let piece = pieces.next();
            let argument = arguments.next();
            if piece.is_none() && argument.is_none() {
                break;
            }
            if let Some(piece) = piece {
                target.push_str(piece);
            }
            if let Some(argument) = argument {
                target.push_str(argument);
            }
        }
        target
    }

    /// `BackoffEntry()`: a back-off entry for this config's policy, or `None`.
    pub fn backoff_entry(&self) -> Option<BackoffEntry<'_>> {
        self.backoff_policy.as_ref().map(BackoffEntry::new)
    }
}

/// `kClassifyUrlConfig`.
pub const CLASSIFY_URL_CONFIG: FetcherConfig = FetcherConfig {
    service_path: ServicePath::Static("/kidsmanagement/v1/people/me:classifyUrl"),
    method: Method::Post,
    histogram_basename: Some("FamilyLinkUser.ClassifyUrlRequest"),
    traffic_annotation: Some(annotations::classify_url_tag),
    backoff_policy: None,
    access_token_config: Some(AccessTokenConfig {
        credentials_requirement: CredentialsRequirement::Strict,
        mode: Some(Mode::Immediate),
        oauth_consumer_id: OAuthConsumerId::SupervisedUserClassifyUrl,
    }),
    request_priority: RequestPriority::Idle,
};

/// `kClassifyUrlConfigWaitUntilAccessTokenAvailable`.
pub const CLASSIFY_URL_CONFIG_WAIT_UNTIL_ACCESS_TOKEN_AVAILABLE: FetcherConfig = FetcherConfig {
    service_path: ServicePath::Static("/kidsmanagement/v1/people/me:classifyUrl"),
    method: Method::Post,
    histogram_basename: Some("FamilyLinkUser.ClassifyUrlRequest"),
    traffic_annotation: Some(annotations::classify_url_tag),
    backoff_policy: None,
    access_token_config: Some(AccessTokenConfig {
        credentials_requirement: CredentialsRequirement::Strict,
        mode: Some(Mode::WaitUntilAvailable),
        oauth_consumer_id: OAuthConsumerId::SupervisedUserClassifyUrl,
    }),
    request_priority: RequestPriority::Idle,
};

/// `kClassifyUrlConfigBestEffort`.
pub const CLASSIFY_URL_CONFIG_BEST_EFFORT: FetcherConfig = FetcherConfig {
    service_path: ServicePath::Static("/kidsmanagement/v1/people/me:classifyUrl"),
    method: Method::Post,
    histogram_basename: Some("FamilyLinkUser.ClassifyUrlRequest"),
    traffic_annotation: Some(annotations::classify_url_tag),
    backoff_policy: None,
    access_token_config: Some(AccessTokenConfig {
        credentials_requirement: CredentialsRequirement::BestEffort,
        mode: Some(Mode::Immediate),
        oauth_consumer_id: OAuthConsumerId::SupervisedUserClassifyUrl,
    }),
    request_priority: RequestPriority::Idle,
};

/// `kClassifyUrlConfigWithoutCredentials`.
pub const CLASSIFY_URL_CONFIG_WITHOUT_CREDENTIALS: FetcherConfig = FetcherConfig {
    service_path: ServicePath::Static("/kidsmanagement/v1/people/me:classifyUrl"),
    method: Method::Post,
    histogram_basename: Some("NonFamilyLinkUser.ClassifyUrlRequest"),
    traffic_annotation: Some(annotations::classify_url_tag),
    backoff_policy: None,
    access_token_config: None,
    request_priority: RequestPriority::Idle,
};

/// `kListFamilyMembersConfig`.
pub const LIST_FAMILY_MEMBERS_CONFIG: FetcherConfig = FetcherConfig {
    service_path: ServicePath::Static("/kidsmanagement/v1/families/mine/members"),
    method: Method::Get,
    histogram_basename: Some("Signin.ListFamilyMembersRequest"),
    traffic_annotation: Some(annotations::list_family_members_tag),
    backoff_policy: Some(Policy {
        // Number of initial errors (in sequence) to ignore before applying
        // exponential back-off rules.
        num_errors_to_ignore: 0,
        // Initial delay for exponential backoff in ms.
        initial_delay_ms: 2000,
        // Factor by which the waiting time will be multiplied.
        multiply_factor: 2.0,
        // Fuzzing percentage: 0.2 spreads requests between 80% and 100%.
        jitter_factor: 0.2,
        // Maximum delay in ms: 4 hours.
        maximum_backoff_ms: 1000 * 60 * 60 * 4,
        // -1 to never discard the entry.
        entry_lifetime_ms: -1,
        // Don't use initial delay unless the last request was an error.
        always_use_initial_delay: false,
    }),
    access_token_config: Some(AccessTokenConfig {
        credentials_requirement: CredentialsRequirement::Strict,
        // Wait for the token to be issued. This fetch is asynchronous and not
        // latency sensitive.
        mode: Some(Mode::WaitUntilAvailable),
        oauth_consumer_id: OAuthConsumerId::SupervisedUserListFamilyMembers,
    }),
    request_priority: RequestPriority::Idle,
};

/// `kCreatePermissionRequestConfig`.
pub const CREATE_PERMISSION_REQUEST_CONFIG: FetcherConfig = FetcherConfig {
    service_path: ServicePath::Static("/kidsmanagement/v1/people/me/permissionRequests"),
    method: Method::Post,
    histogram_basename: Some("FamilyLinkUser.CreatePermissionRequest"),
    traffic_annotation: Some(annotations::create_permission_request_tag),
    backoff_policy: None,
    access_token_config: Some(AccessTokenConfig {
        credentials_requirement: CredentialsRequirement::Strict,
        // Fail the fetch right away when the access token is not available.
        mode: Some(Mode::Immediate),
        oauth_consumer_id: OAuthConsumerId::SupervisedUserCreatePermissionRequest,
    }),
    request_priority: RequestPriority::Idle,
};

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG_WITH_STATIC_PATH: FetcherConfig = FetcherConfig {
        service_path: ServicePath::Static("/path/without/template"),
        method: Method::Undefined,
        histogram_basename: None,
        traffic_annotation: None,
        backoff_policy: None,
        access_token_config: None,
        request_priority: RequestPriority::Throttled,
    };

    const CONFIG_WITH_TEMPLATE_PATH: FetcherConfig = FetcherConfig {
        service_path: ServicePath::Template("/path/{}{}/with/template/"),
        method: Method::Undefined,
        histogram_basename: None,
        traffic_annotation: None,
        backoff_policy: None,
        access_token_config: None,
        request_priority: RequestPriority::Throttled,
    };

    const CONFIG_WITH_TEMPLATE_AND_SEPARATORS: FetcherConfig = FetcherConfig {
        service_path: ServicePath::Template("/path/{}/{}/with/template/"),
        method: Method::Undefined,
        histogram_basename: None,
        traffic_annotation: None,
        backoff_policy: None,
        access_token_config: None,
        request_priority: RequestPriority::Throttled,
    };

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn static_path_is_returned() {
        assert_eq!(
            CONFIG_WITH_STATIC_PATH.service_path(&[]),
            "/path/without/template"
        );
        assert_eq!(
            CONFIG_WITH_STATIC_PATH.static_service_path(),
            "/path/without/template"
        );
    }

    #[test]
    #[should_panic]
    fn static_path_crashes_for_non_empty_args() {
        let _ = CONFIG_WITH_STATIC_PATH.service_path(&args(&["a"]));
    }

    #[test]
    #[should_panic]
    fn template_path_crashes_on_static_path_access() {
        let _ = CONFIG_WITH_TEMPLATE_PATH.static_service_path();
    }

    #[test]
    fn template_path_is_interpolated() {
        assert_eq!(
            CONFIG_WITH_TEMPLATE_PATH.service_path(&[]),
            "/path//with/template/"
        );
        assert_eq!(
            CONFIG_WITH_TEMPLATE_PATH.service_path(&args(&["a"])),
            "/path/a/with/template/"
        );
        assert_eq!(
            CONFIG_WITH_TEMPLATE_PATH.service_path(&args(&["a", "b"])),
            "/path/ab/with/template/"
        );
        assert_eq!(
            CONFIG_WITH_TEMPLATE_PATH.service_path(&args(&["a", "b", "c"])),
            "/path/ab/with/template/c"
        );
        assert_eq!(
            CONFIG_WITH_TEMPLATE_PATH.service_path(&args(&["a", "b", "c", "d"])),
            "/path/ab/with/template/cd"
        );
    }

    #[test]
    fn template_path_with_separators_is_interpolated() {
        assert_eq!(
            CONFIG_WITH_TEMPLATE_AND_SEPARATORS.service_path(&[]),
            "/path///with/template/"
        );
        assert_eq!(
            CONFIG_WITH_TEMPLATE_AND_SEPARATORS.service_path(&args(&["a"])),
            "/path/a//with/template/"
        );
        assert_eq!(
            CONFIG_WITH_TEMPLATE_AND_SEPARATORS.service_path(&args(&["a", "b"])),
            "/path/a/b/with/template/"
        );
        assert_eq!(
            CONFIG_WITH_TEMPLATE_AND_SEPARATORS.service_path(&args(&["a", "b", "c"])),
            "/path/a/b/with/template/c"
        );
        assert_eq!(
            CONFIG_WITH_TEMPLATE_AND_SEPARATORS.service_path(&args(&["a", "b", "c", "d"])),
            "/path/a/b/with/template/cd"
        );
    }

    #[test]
    fn traffic_annotations_hash_their_names() {
        use net_log_s1::network_traffic_annotation::internal::compute_annotation_hash;
        assert_eq!(
            annotations::classify_url_tag().unique_id_hash_code,
            compute_annotation_hash("supervised_user_classify_url")
        );
        assert_eq!(
            annotations::list_family_members_tag().unique_id_hash_code,
            compute_annotation_hash("supervised_user_list_family_members")
        );
        assert_eq!(
            annotations::create_permission_request_tag().unique_id_hash_code,
            compute_annotation_hash("supervised_user_request_blocked_site_permission")
        );
        assert_eq!(
            CLASSIFY_URL_CONFIG
                .traffic_annotation
                .map(|tag| tag().unique_id_hash_code),
            Some(compute_annotation_hash("supervised_user_classify_url"))
        );
    }
}
