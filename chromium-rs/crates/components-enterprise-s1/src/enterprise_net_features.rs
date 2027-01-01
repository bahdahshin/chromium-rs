// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/net/core/features.{h,cc}`, for the
//! `ENTERPRISE_PROXY` build.
//!
//! The C++ reads the feature state and the parameters from the global feature
//! list. Here every reader takes the [`FeatureList`] it should read.
//!
//! The defaults are the ones of the Linux and ChromeOS branch. The Android and
//! iOS branches enable the first three features by default, and are not
//! ported. The `ENTERPRISE_PROXY` buildflag is generated and not in the source
//! tree, so this module assumes it is on.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};
use chromium_base::time::TimeDelta;

/// `enterprise_net::kEnableDynamicRouteFetching`.
pub static ENABLE_DYNAMIC_ROUTE_FETCHING: Feature = Feature {
    name: "EnableDynamicRouteFetching",
    enabled_by_default: false,
};

/// `enterprise_net::kEnterpriseProxyErrorHandling`.
pub static ENTERPRISE_PROXY_ERROR_HANDLING: Feature = Feature {
    name: "EnterpriseProxyErrorHandling",
    enabled_by_default: false,
};

/// `enterprise_net::kEnforceProxyAffiliationOnPlatformManagedDevices`.
pub static ENFORCE_PROXY_AFFILIATION_ON_PLATFORM_MANAGED_DEVICES: Feature = Feature {
    name: "EnforceProxyAffiliationOnPlatformManagedDevices",
    enabled_by_default: false,
};

/// Default of `kPvdConfigMaxSizeBytesParam`: 3 MiB.
pub const DEFAULT_PVD_CONFIG_MAX_SIZE_BYTES: usize = 3 * 1024 * 1024;

/// `enterprise_net::kPvdConfigMaxSizeBytesParam`.
pub static PVD_CONFIG_MAX_SIZE_BYTES_PARAM: FeatureParam<i32> = FeatureParam {
    feature: &ENABLE_DYNAMIC_ROUTE_FETCHING,
    name: "pvd_config_max_size_bytes",
    default: 3 * 1024 * 1024,
};

/// Default of `kPvdFetchTimeout`.
pub const DEFAULT_PVD_FETCH_TIMEOUT: TimeDelta = TimeDelta::from_secs(15);
/// Default of `kAccountManagedStatusTimeout`.
pub const DEFAULT_ACCOUNT_MANAGED_STATUS_TIMEOUT: TimeDelta = TimeDelta::from_secs(10);
/// Default of `kAccessTokenFetchTimeout`.
pub const DEFAULT_ACCESS_TOKEN_FETCH_TIMEOUT: TimeDelta = TimeDelta::from_secs(15);

/// `enterprise_net::kPvdFetchTimeout`.
pub static PVD_FETCH_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ENABLE_DYNAMIC_ROUTE_FETCHING,
    name: "pvd_fetch_timeout",
    default: DEFAULT_PVD_FETCH_TIMEOUT,
};

/// `enterprise_net::kAccountManagedStatusTimeout`.
pub static ACCOUNT_MANAGED_STATUS_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ENABLE_DYNAMIC_ROUTE_FETCHING,
    name: "account_managed_status_timeout",
    default: DEFAULT_ACCOUNT_MANAGED_STATUS_TIMEOUT,
};

/// `enterprise_net::kAccessTokenFetchTimeout`.
pub static ACCESS_TOKEN_FETCH_TIMEOUT: FeatureParam<TimeDelta> = FeatureParam {
    feature: &ENABLE_DYNAMIC_ROUTE_FETCHING,
    name: "access_token_fetch_timeout",
    default: DEFAULT_ACCESS_TOKEN_FETCH_TIMEOUT,
};

/// `enterprise_net::kAllowedAuthDomainsParamName`.
pub const ALLOWED_AUTH_DOMAINS_PARAM_NAME: &str = "allowed_auth_domains";
/// `enterprise_net::kForcedDisguisedErrorCodeParamName`.
pub const FORCED_DISGUISED_ERROR_CODE_PARAM_NAME: &str = "forced_disguised_error_code";
/// `enterprise_net::kForceSignInRequiredParamName`.
pub const FORCE_SIGN_IN_REQUIRED_PARAM_NAME: &str = "force_sign_in_required";
/// `enterprise_net::kEnableStaticErrorPageRedirectParamName`.
pub const ENABLE_STATIC_ERROR_PAGE_REDIRECT_PARAM_NAME: &str = "enable_static_error_page_redirect";

/// `enterprise_net::kForcedDisguisedErrorCodeParam`.
pub static FORCED_DISGUISED_ERROR_CODE_PARAM: FeatureParam<i32> = FeatureParam {
    feature: &ENTERPRISE_PROXY_ERROR_HANDLING,
    name: FORCED_DISGUISED_ERROR_CODE_PARAM_NAME,
    default: 0,
};

/// `enterprise_net::kForceSignInRequiredParam`.
pub static FORCE_SIGN_IN_REQUIRED_PARAM: FeatureParam<bool> = FeatureParam {
    feature: &ENTERPRISE_PROXY_ERROR_HANDLING,
    name: FORCE_SIGN_IN_REQUIRED_PARAM_NAME,
    default: false,
};

/// `enterprise_net::kEnableStaticErrorPageRedirectParam`. The default is true
/// except on iOS.
pub static ENABLE_STATIC_ERROR_PAGE_REDIRECT_PARAM: FeatureParam<bool> = FeatureParam {
    feature: &ENTERPRISE_PROXY_ERROR_HANDLING,
    name: ENABLE_STATIC_ERROR_PAGE_REDIRECT_PARAM_NAME,
    default: true,
};

/// `enterprise_net::IsDynamicRouteFetchingEnabled`.
pub fn is_dynamic_route_fetching_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ENABLE_DYNAMIC_ROUTE_FETCHING)
}

/// `enterprise_net::IsEnterpriseProxyErrorHandlingEnabled`.
pub fn is_enterprise_proxy_error_handling_enabled(features: &FeatureList) -> bool {
    features.is_enabled(&ENTERPRISE_PROXY_ERROR_HANDLING)
}

/// `enterprise_net::IsStaticErrorPageRedirectEnabled`.
pub fn is_static_error_page_redirect_enabled(features: &FeatureList) -> bool {
    is_enterprise_proxy_error_handling_enabled(features)
        && ENABLE_STATIC_ERROR_PAGE_REDIRECT_PARAM.get(features)
}

/// `enterprise_net::GetForcedDisguisedErrorCode`: the code only when it is
/// positive and the error handling is on.
pub fn get_forced_disguised_error_code(features: &FeatureList) -> Option<i32> {
    if !is_enterprise_proxy_error_handling_enabled(features) {
        return None;
    }
    let code = FORCED_DISGUISED_ERROR_CODE_PARAM.get(features);
    if code > 0 {
        Some(code)
    } else {
        None
    }
}

/// `enterprise_net::ShouldForceSignInRequired`.
pub fn should_force_sign_in_required(features: &FeatureList) -> bool {
    if !is_enterprise_proxy_error_handling_enabled(features) {
        return false;
    }
    FORCE_SIGN_IN_REQUIRED_PARAM.get(features)
}

/// `enterprise_net::GetPvdConfigMaxSizeBytes`. A parameter that is not
/// positive gives the default.
pub fn get_pvd_config_max_size_bytes(features: &FeatureList) -> usize {
    let size = PVD_CONFIG_MAX_SIZE_BYTES_PARAM.get(features);
    if size > 0 {
        // `size` is positive, so the conversion cannot lose a sign.
        usize::try_from(size).unwrap_or(DEFAULT_PVD_CONFIG_MAX_SIZE_BYTES)
    } else {
        DEFAULT_PVD_CONFIG_MAX_SIZE_BYTES
    }
}

/// `enterprise_net::GetPvdFetchTimeout`.
pub fn get_pvd_fetch_timeout(features: &FeatureList) -> TimeDelta {
    let timeout = PVD_FETCH_TIMEOUT.get(features);
    if timeout.in_micros() > 0 {
        timeout
    } else {
        DEFAULT_PVD_FETCH_TIMEOUT
    }
}

/// `enterprise_net::GetAccountManagedStatusTimeout`.
pub fn get_account_managed_status_timeout(features: &FeatureList) -> TimeDelta {
    let timeout = ACCOUNT_MANAGED_STATUS_TIMEOUT.get(features);
    if timeout.in_micros() > 0 {
        timeout
    } else {
        DEFAULT_ACCOUNT_MANAGED_STATUS_TIMEOUT
    }
}

/// `enterprise_net::GetAccessTokenFetchTimeout`.
pub fn get_access_token_fetch_timeout(features: &FeatureList) -> TimeDelta {
    let timeout = ACCESS_TOKEN_FETCH_TIMEOUT.get(features);
    if timeout.in_micros() > 0 {
        timeout
    } else {
        DEFAULT_ACCESS_TOKEN_FETCH_TIMEOUT
    }
}

/// The text of the `allowed_auth_domains` parameter, or "" when it is not set.
/// `kAllowedAuthDomainsParam` is a `FeatureParam<std::string>`, and
/// `chromium_base` has no string parameter type.
pub fn allowed_auth_domains(features: &FeatureList) -> String {
    features
        .param(
            &ENABLE_DYNAMIC_ROUTE_FETCHING,
            ALLOWED_AUTH_DOMAINS_PARAM_NAME,
        )
        .unwrap_or("")
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_when_nothing_is_set() {
        let features = FeatureList::default();
        assert!(!is_dynamic_route_fetching_enabled(&features));
        assert!(!is_enterprise_proxy_error_handling_enabled(&features));
        assert!(!is_static_error_page_redirect_enabled(&features));
        assert_eq!(get_forced_disguised_error_code(&features), None);
        assert!(!should_force_sign_in_required(&features));
        assert_eq!(
            get_pvd_config_max_size_bytes(&features),
            DEFAULT_PVD_CONFIG_MAX_SIZE_BYTES
        );
        assert_eq!(get_pvd_fetch_timeout(&features), TimeDelta::from_secs(15));
        assert_eq!(
            get_account_managed_status_timeout(&features),
            TimeDelta::from_secs(10)
        );
        assert_eq!(allowed_auth_domains(&features), "");
    }

    #[test]
    fn error_handling_gates_the_error_code_and_redirect() {
        let mut features = FeatureList::default();
        features.set_enabled(&ENTERPRISE_PROXY_ERROR_HANDLING, true);
        features.set_param(
            &ENTERPRISE_PROXY_ERROR_HANDLING,
            "forced_disguised_error_code",
            "403",
        );
        assert_eq!(get_forced_disguised_error_code(&features), Some(403));
        // The redirect parameter defaults to true on Linux.
        assert!(is_static_error_page_redirect_enabled(&features));

        features.set_param(
            &ENTERPRISE_PROXY_ERROR_HANDLING,
            "forced_disguised_error_code",
            "-5",
        );
        assert_eq!(get_forced_disguised_error_code(&features), None);
    }

    #[test]
    fn non_positive_timeouts_and_sizes_fall_back_to_defaults() {
        let mut features = FeatureList::default();
        features.set_enabled(&ENABLE_DYNAMIC_ROUTE_FETCHING, true);
        features.set_param(
            &ENABLE_DYNAMIC_ROUTE_FETCHING,
            "pvd_config_max_size_bytes",
            "0",
        );
        features.set_param(&ENABLE_DYNAMIC_ROUTE_FETCHING, "pvd_fetch_timeout", "0");
        assert_eq!(
            get_pvd_config_max_size_bytes(&features),
            DEFAULT_PVD_CONFIG_MAX_SIZE_BYTES
        );
        assert_eq!(get_pvd_fetch_timeout(&features), DEFAULT_PVD_FETCH_TIMEOUT);

        features.set_param(
            &ENABLE_DYNAMIC_ROUTE_FETCHING,
            "allowed_auth_domains",
            "a.example",
        );
        assert_eq!(allowed_auth_domains(&features), "a.example");
    }
}
