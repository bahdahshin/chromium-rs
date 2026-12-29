// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/password_manager/core/common/remote_actor/remote_actor_features.{h,cc}`.
//!
//! The C++ functions read the process-wide `base::FeatureList`. Here each
//! thread has its own `FeatureList`, set with [`set_feature_list`] or changed
//! with [`with_feature_list`]. A new thread starts with the defaults.

use std::cell::RefCell;

use chromium_base::feature::{Feature, FeatureList, FeatureParam};

thread_local! {
    static FEATURE_LIST: RefCell<FeatureList> = RefCell::new(FeatureList::default());
}

/// Replaces the `FeatureList` of this thread.
pub fn set_feature_list(list: FeatureList) {
    FEATURE_LIST.with(|current| *current.borrow_mut() = list);
}

/// Runs `f` with the `FeatureList` of this thread.
pub fn with_feature_list<T>(f: impl FnOnce(&mut FeatureList) -> T) -> T {
    FEATURE_LIST.with(|current| f(&mut current.borrow_mut()))
}

fn is_enabled(feature: &Feature) -> bool {
    FEATURE_LIST.with(|current| current.borrow().is_enabled(feature))
}

// The features are declared on every platform except Android. The C++
// declarations under `#if !BUILDFLAG(IS_IOS)` are included here, since the
// port targets Linux and ChromeOS.

/// `kRemoteActorCredentialSharing`.
pub const REMOTE_ACTOR_CREDENTIAL_SHARING: Feature = Feature {
    name: "RemoteActorCredentialSharing",
    enabled_by_default: true,
};
/// `kRemoteActorCredentialSharingSearch`.
pub const REMOTE_ACTOR_CREDENTIAL_SHARING_SEARCH: Feature = Feature {
    name: "RemoteActorCredentialSharingSearch",
    enabled_by_default: true,
};
/// `kRemoteActorCredentialSharingAlreadyConsented`.
pub const REMOTE_ACTOR_CREDENTIAL_SHARING_ALREADY_CONSENTED: Feature = Feature {
    name: "RemoteActorCredentialSharingAlreadyConsented",
    enabled_by_default: false,
};
/// `kRemoteActorCredentialSharingSaveNewCredential`.
pub const REMOTE_ACTOR_CREDENTIAL_SHARING_SAVE_NEW_CREDENTIAL: Feature = Feature {
    name: "RemoteActorCredentialSharingSaveNewCredential",
    enabled_by_default: false,
};
/// `kRemoteActorCredentialSharingUploadNewCredential`.
pub const REMOTE_ACTOR_CREDENTIAL_SHARING_UPLOAD_NEW_CREDENTIAL: Feature = Feature {
    name: "RemoteActorCredentialSharingUploadNewCredential",
    enabled_by_default: false,
};
/// `kRemoteActorCredentialSharingRequireUserActivation`.
pub const REMOTE_ACTOR_CREDENTIAL_SHARING_REQUIRE_USER_ACTIVATION: Feature = Feature {
    name: "RemoteActorCredentialSharingRequireUserActivation",
    enabled_by_default: false,
};
/// `kRemoteActorCredentialSharingOriginIsolation`.
pub const REMOTE_ACTOR_CREDENTIAL_SHARING_ORIGIN_ISOLATION: Feature = Feature {
    name: "RemoteActorCredentialSharingOriginIsolation",
    enabled_by_default: true,
};
/// `kRemoteActorCredentialSharingSearchIframe`.
pub const REMOTE_ACTOR_CREDENTIAL_SHARING_SEARCH_IFRAME: Feature = Feature {
    name: "RemoteActorCredentialSharingSearchIframe",
    enabled_by_default: true,
};
/// `kRemoteActorCredentialSharingSkipReauthAlreadyConsented`.
pub const REMOTE_ACTOR_CREDENTIAL_SHARING_SKIP_REAUTH_ALREADY_CONSENTED: Feature = Feature {
    name: "RemoteActorCredentialSharingSkipReauthAlreadyConsented",
    enabled_by_default: false,
};
/// `kRemoteActorManualAuthentication`.
pub const REMOTE_ACTOR_MANUAL_AUTHENTICATION: Feature = Feature {
    name: "RemoteActorManualAuthentication",
    enabled_by_default: false,
};
/// `kRemoteActorManualAuthenticationSearch`.
pub const REMOTE_ACTOR_MANUAL_AUTHENTICATION_SEARCH: Feature = Feature {
    name: "RemoteActorManualAuthenticationSearch",
    enabled_by_default: false,
};
/// `kRemoteActorManualAuthenticationRequireUserActivation`.
pub const REMOTE_ACTOR_MANUAL_AUTHENTICATION_REQUIRE_USER_ACTIVATION: Feature = Feature {
    name: "RemoteActorManualAuthenticationRequireUserActivation",
    enabled_by_default: true,
};

/// `kRemoteActorGeminiConfigJson`: parameter `gemini_config_json` of
/// `kRemoteActorCredentialSharing`. Use `get_string`.
pub const REMOTE_ACTOR_GEMINI_CONFIG_JSON: FeatureParam<&'static str> = FeatureParam {
    feature: &REMOTE_ACTOR_CREDENTIAL_SHARING,
    name: "gemini_config_json",
    default: "",
};

/// `kRemoteActorSearchConfigJson`: parameter `search_config_json` of
/// `kRemoteActorCredentialSharingSearch`. Use `get_string`.
pub const REMOTE_ACTOR_SEARCH_CONFIG_JSON: FeatureParam<&'static str> = FeatureParam {
    feature: &REMOTE_ACTOR_CREDENTIAL_SHARING_SEARCH,
    name: "search_config_json",
    default: "",
};

/// `RemoteActorCredentialSharingEnabled`.
pub fn remote_actor_credential_sharing_enabled() -> bool {
    remote_actor_credential_sharing_gemini_enabled()
        || remote_actor_credential_sharing_search_enabled()
}

/// `RemoteActorCredentialSharingGeminiEnabled`.
pub fn remote_actor_credential_sharing_gemini_enabled() -> bool {
    is_enabled(&REMOTE_ACTOR_CREDENTIAL_SHARING)
}

/// `RemoteActorCredentialSharingSearchEnabled`.
pub fn remote_actor_credential_sharing_search_enabled() -> bool {
    is_enabled(&REMOTE_ACTOR_CREDENTIAL_SHARING_SEARCH)
}

/// `RemoteActorCredentialSharingAlreadyConsentedEnabled`.
pub fn remote_actor_credential_sharing_already_consented_enabled() -> bool {
    is_enabled(&REMOTE_ACTOR_CREDENTIAL_SHARING_ALREADY_CONSENTED)
}

/// `RemoteActorCredentialSharingSaveNewCredentialEnabled`.
pub fn remote_actor_credential_sharing_save_new_credential_enabled() -> bool {
    is_enabled(&REMOTE_ACTOR_CREDENTIAL_SHARING_SAVE_NEW_CREDENTIAL)
}

/// `RemoteActorCredentialSharingUploadNewCredentialEnabled`.
pub fn remote_actor_credential_sharing_upload_new_credential_enabled() -> bool {
    is_enabled(&REMOTE_ACTOR_CREDENTIAL_SHARING_UPLOAD_NEW_CREDENTIAL)
}

/// `RemoteActorCredentialSharingRequireUserActivationEnabled`.
pub fn remote_actor_credential_sharing_require_user_activation_enabled() -> bool {
    is_enabled(&REMOTE_ACTOR_CREDENTIAL_SHARING_REQUIRE_USER_ACTIVATION)
}

/// `RemoteActorCredentialSharingOriginIsolationEnabled`.
pub fn remote_actor_credential_sharing_origin_isolation_enabled() -> bool {
    is_enabled(&REMOTE_ACTOR_CREDENTIAL_SHARING_ORIGIN_ISOLATION)
}

/// `RemoteActorCredentialSharingSearchIframeEnabled`.
pub fn remote_actor_credential_sharing_search_iframe_enabled() -> bool {
    remote_actor_credential_sharing_search_enabled()
        && remote_actor_credential_sharing_origin_isolation_enabled()
        && is_enabled(&REMOTE_ACTOR_CREDENTIAL_SHARING_SEARCH_IFRAME)
}

/// `RemoteActorCredentialSharingSkipReauthAlreadyConsentedEnabled`.
pub fn remote_actor_credential_sharing_skip_reauth_already_consented_enabled() -> bool {
    is_enabled(&REMOTE_ACTOR_CREDENTIAL_SHARING_SKIP_REAUTH_ALREADY_CONSENTED)
}

/// `RemoteActorManualAuthenticationGeminiEnabled`.
pub fn remote_actor_manual_authentication_gemini_enabled() -> bool {
    is_enabled(&REMOTE_ACTOR_MANUAL_AUTHENTICATION)
}

/// `RemoteActorManualAuthenticationSearchEnabled`.
pub fn remote_actor_manual_authentication_search_enabled() -> bool {
    is_enabled(&REMOTE_ACTOR_MANUAL_AUTHENTICATION_SEARCH)
}

/// `RemoteActorManualAuthenticationRequireUserActivationEnabled`.
pub fn remote_actor_manual_authentication_require_user_activation_enabled() -> bool {
    is_enabled(&REMOTE_ACTOR_MANUAL_AUTHENTICATION_REQUIRE_USER_ACTIVATION)
}

/// `kRemoteActorGeminiConfigJson.Get()`, with this thread's `FeatureList`.
pub fn remote_actor_gemini_config_json() -> String {
    with_feature_list(|list| REMOTE_ACTOR_GEMINI_CONFIG_JSON.get_string(list))
}

/// `kRemoteActorSearchConfigJson.Get()`, with this thread's `FeatureList`.
pub fn remote_actor_search_config_json() -> String {
    with_feature_list(|list| REMOTE_ACTOR_SEARCH_CONFIG_JSON.get_string(list))
}
