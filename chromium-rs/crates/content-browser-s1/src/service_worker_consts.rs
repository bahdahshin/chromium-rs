// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/service_worker/service_worker_consts.h`.
//!
//! The messages, prefixes and limits of the Service Worker code. The messages
//! that have `%s` or `%d` in them are kept as they are: the caller fills them
//! in, as `base::StringPrintf` does in C++.

use chromium_base::time::TimeDelta;

/// `content::ServiceWorkerConsts`.
pub struct ServiceWorkerConsts;

impl ServiceWorkerConsts {
    /// `ServiceWorkerConsts::kBadMessageFromSandboxedClient`.
    pub const BAD_MESSAGE_FROM_SANDBOXED_CLIENT: &'static str =
        "The request message should not come from a sandboxed client without allow-same-origin.";
    /// `ServiceWorkerConsts::kBadMessageFromUnsupportedClient`.
    pub const BAD_MESSAGE_FROM_UNSUPPORTED_CLIENT: &'static str =
        "The request message should not come from an unsupported client.";
    /// `ServiceWorkerConsts::kBadMessageGetRegistrationForReadyDuplicated`.
    pub const BAD_MESSAGE_GET_REGISTRATION_FOR_READY_DUPLICATED: &'static str =
        "There's already a completed or ongoing request to get the ready registration.";
    /// `ServiceWorkerConsts::kBadMessageImproperOrigins`.
    pub const BAD_MESSAGE_IMPROPER_ORIGINS: &'static str =
        "Origins are not matching, or some cannot access service worker.";
    /// `ServiceWorkerConsts::kBadMessageInvalidURL`.
    pub const BAD_MESSAGE_INVALID_URL: &'static str = "Some URLs are invalid.";
    /// `ServiceWorkerConsts::kBadNavigationPreloadHeaderValue`.
    pub const BAD_NAVIGATION_PRELOAD_HEADER_VALUE: &'static str =
        "The navigation preload header value is invalid.";
    /// `ServiceWorkerConsts::kDatabaseErrorMessage`.
    pub const DATABASE_ERROR_MESSAGE: &'static str = "Failed to access storage.";
    /// `ServiceWorkerConsts::kEnableNavigationPreloadErrorPrefix`.
    pub const ENABLE_NAVIGATION_PRELOAD_ERROR_PREFIX: &'static str =
        "Failed to enable or disable navigation preload: ";
    /// `ServiceWorkerConsts::kGetNavigationPreloadStateErrorPrefix`.
    pub const GET_NAVIGATION_PRELOAD_STATE_ERROR_PREFIX: &'static str =
        "Failed to get navigation preload state: ";
    /// `ServiceWorkerConsts::kInvalidStateErrorMessage`.
    pub const INVALID_STATE_ERROR_MESSAGE: &'static str = "The object is in an invalid state.";
    /// `ServiceWorkerConsts::kNoActiveWorkerErrorMessage`.
    pub const NO_ACTIVE_WORKER_ERROR_MESSAGE: &'static str =
        "The registration does not have an active worker.";
    /// `ServiceWorkerConsts::kNoDocumentURLErrorMessage`.
    pub const NO_DOCUMENT_URL_ERROR_MESSAGE: &'static str =
        "No URL is associated with the caller's document.";
    /// `ServiceWorkerConsts::kSetNavigationPreloadHeaderErrorPrefix`.
    pub const SET_NAVIGATION_PRELOAD_HEADER_ERROR_PREFIX: &'static str =
        "Failed to set navigation preload header: ";
    /// `ServiceWorkerConsts::kShutdownErrorMessage`.
    pub const SHUTDOWN_ERROR_MESSAGE: &'static str = "The Service Worker system has shutdown.";
    /// `ServiceWorkerConsts::kUpdateTimeoutErrorMesage`.
    pub const UPDATE_TIMEOUT_ERROR_MESAGE: &'static str =
        "Service worker self-update limit exceeded.";
    /// `ServiceWorkerConsts::kUserDeniedPermissionMessage`.
    pub const USER_DENIED_PERMISSION_MESSAGE: &'static str =
        "The user denied permission to use Service Worker.";
    /// `ServiceWorkerConsts::kServiceWorkerRegisterErrorPrefix`.
    pub const SERVICE_WORKER_REGISTER_ERROR_PREFIX: &'static str =
        "Failed to register a ServiceWorker for scope ('%s') with script ('%s'): ";
    /// `ServiceWorkerConsts::kServiceWorkerUpdateErrorPrefix`.
    pub const SERVICE_WORKER_UPDATE_ERROR_PREFIX: &'static str =
        "Failed to update a ServiceWorker for scope ('%s') with script ('%s'): ";
    /// `ServiceWorkerConsts::kServiceWorkerUnregisterErrorPrefix`.
    pub const SERVICE_WORKER_UNREGISTER_ERROR_PREFIX: &'static str =
        "Failed to unregister a ServiceWorkerRegistration: ";
    /// `ServiceWorkerConsts::kServiceWorkerGetRegistrationErrorPrefix`.
    pub const SERVICE_WORKER_GET_REGISTRATION_ERROR_PREFIX: &'static str =
        "Failed to get a ServiceWorkerRegistration: ";
    /// `ServiceWorkerConsts::kServiceWorkerGetRegistrationsErrorPrefix`.
    pub const SERVICE_WORKER_GET_REGISTRATIONS_ERROR_PREFIX: &'static str =
        "Failed to get ServiceWorkerRegistration objects: ";
    /// `ServiceWorkerConsts::kServiceWorkerFetchScriptError`.
    pub const SERVICE_WORKER_FETCH_SCRIPT_ERROR: &'static str =
        "An unknown error occurred when fetching the script.";
    /// `ServiceWorkerConsts::kServiceWorkerBadHTTPResponseError`.
    pub const SERVICE_WORKER_BAD_HTTP_RESPONSE_ERROR: &'static str =
        "A bad HTTP response code (%d) was received when fetching the script.";
    /// `ServiceWorkerConsts::kServiceWorkerSSLError`.
    pub const SERVICE_WORKER_SSL_ERROR: &'static str =
        "An SSL certificate error occurred when fetching the script.";
    /// `ServiceWorkerConsts::kServiceWorkerBadMIMEError`.
    pub const SERVICE_WORKER_BAD_MIME_ERROR: &'static str =
        "The script has an unsupported MIME type ('%s').";
    /// `ServiceWorkerConsts::kServiceWorkerNoMIMEError`.
    pub const SERVICE_WORKER_NO_MIME_ERROR: &'static str = "The script does not have a MIME type.";
    /// `ServiceWorkerConsts::kServiceWorkerRedirectError`.
    pub const SERVICE_WORKER_REDIRECT_ERROR: &'static str =
        "The script resource is behind a redirect, which is disallowed.";
    /// `ServiceWorkerConsts::kServiceWorkerAllowed`.
    pub const SERVICE_WORKER_ALLOWED: &'static str = "Service-Worker-Allowed";
    /// `ServiceWorkerConsts::kServiceWorkerCopyScriptError`.
    pub const SERVICE_WORKER_COPY_SCRIPT_ERROR: &'static str =
        "An unknown error occurred when copying the script.";
    /// `ServiceWorkerConsts::kServiceWorkerInvalidVersionError`.
    pub const SERVICE_WORKER_INVALID_VERSION_ERROR: &'static str =
        "Service worker went to a bad state unexpectedly.";
    /// `ServiceWorkerConsts::kInvalidEmbeddedWorkerThreadId`.
    pub const INVALID_EMBEDDED_WORKER_THREAD_ID: i32 = -1;
    /// `ServiceWorkerConsts::kServiceWorkerScriptMaxCacheAge`.
    pub const SERVICE_WORKER_SCRIPT_MAX_CACHE_AGE: TimeDelta = TimeDelta::from_hours(24);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_and_identifiers_match_the_cpp_values() {
        assert_eq!(
            ServiceWorkerConsts::BAD_MESSAGE_INVALID_URL,
            "Some URLs are invalid."
        );
        assert_eq!(
            ServiceWorkerConsts::SERVICE_WORKER_ALLOWED,
            "Service-Worker-Allowed"
        );
        assert_eq!(ServiceWorkerConsts::INVALID_EMBEDDED_WORKER_THREAD_ID, -1);
        assert_eq!(
            ServiceWorkerConsts::SERVICE_WORKER_SCRIPT_MAX_CACHE_AGE,
            TimeDelta::from_hours(24)
        );
    }
}
