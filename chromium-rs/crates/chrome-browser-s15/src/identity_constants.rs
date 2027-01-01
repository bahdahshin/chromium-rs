// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/extensions/api/identity/identity_constants.h`.

// 21 entries generated from the C++ header by a script.
pub const INVALID_CLIENT_ID: &str = "Invalid OAuth2 Client ID.";
pub const INVALID_SCOPES: &str = "Invalid OAuth2 scopes.";
pub const AUTH_FAILURE: &str = "OAuth2 request failed: ";
pub const NO_GRANT: &str = "OAuth2 not granted or revoked.";
pub const USER_REJECTED: &str = "The user did not approve access.";
pub const USER_NOT_SIGNED_IN: &str = "The user is not signed in.";
pub const USER_NON_PRIMARY: &str = "Only the primary user account is allowed";
pub const BROWSER_SIGNIN_NOT_ALLOWED: &str = "The user turned off browser signin";
pub const INTERACTION_REQUIRED: &str = "User interaction required. Try setting `abortOnLoadForNonInteractive` and `timeoutMsForNonInteractive` if multiple navigations are required, or if code is used for redirects in the authorization page after it's loaded.";
pub const GET_AUTH_TOKEN_INTERACTIVITY_DENIED_ERROR: &str =
    "User interaction blocked due to user inactivity.";
pub const INVALID_REDIRECT: &str = "Did not redirect to the right URL.";
pub const OFF_THE_RECORD: &str = "Identity API is disabled in incognito windows.";
pub const PAGE_LOAD_FAILURE: &str = "Authorization page could not be loaded.";
pub const PAGE_LOAD_TIMED_OUT: &str = "Authorization page load timed out.";
pub const INVALID_CONSENT_RESULT: &str = "Returned an invalid consent result.";
pub const CANNOT_SET_REMOTE_CONSENT_RESOLUTION_COOKIES: &str =
    "Couldn't set up remote consent resolution cookies to display an authorization page";
pub const CANNOT_CREATE_WINDOW: &str =
    "Couldn't create a browser window to display an authorization page.";
pub const INVALID_URL_SCHEME: &str =
    "The auth url has an invalid scheme. Only http:// and https:// schemes are allowed.";
pub const BROWSER_CONTEXT_SHUT_DOWN: &str = "The browser context has been shut down";
pub const WEB_AUTH_FLOW_IN_PROGRESS: &str = "Only one web auth flow is allowed at a time.";
pub const CACHED_REMOTE_CONSENT_TTL_SECONDS: i32 = 1;
