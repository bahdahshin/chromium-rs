// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `web_request_activity_log_constants`: key names of web request activity log
//! entries.

pub const CANCEL_KEY: &str = "cancel";
pub const NEW_URL_KEY: &str = "new_url";
pub const MODIFIED_REQUEST_HEADERS_KEY: &str = "modified_request_headers";
pub const DELETED_REQUEST_HEADERS_KEY: &str = "deleted_request_headers";
pub const ADDED_REQUEST_HEADERS_KEY: &str = "added_request_headers";
pub const DELETED_RESPONSE_HEADERS_KEY: &str = "deleted_response_headers";
pub const AUTH_CREDENTIALS_KEY: &str = "auth_credentials";
pub const RESPONSE_COOKIE_MODIFICATIONS_KEY: &str = "response_cookie_modifications";

pub const COOKIE_MODIFICATION_TYPE_KEY: &str = "type";
pub const COOKIE_MODIFICATION_ADD: &str = "ADD";
pub const COOKIE_MODIFICATION_EDIT: &str = "EDIT";
pub const COOKIE_MODIFICATION_REMOVE: &str = "REMOVE";
pub const COOKIE_FILTER_NAME_KEY: &str = "filter_name";
pub const COOKIE_FILTER_DOMAIN_KEY: &str = "filter_domain";
pub const COOKIE_MOD_NAME_KEY: &str = "mod_name";
pub const COOKIE_MOD_DOMAIN_KEY: &str = "mod_domain";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_match_cpp() {
        assert_eq!(CANCEL_KEY, "cancel");
        assert_eq!(
            RESPONSE_COOKIE_MODIFICATIONS_KEY,
            "response_cookie_modifications"
        );
        assert_eq!(COOKIE_MODIFICATION_TYPE_KEY, "type");
        assert_eq!(COOKIE_MODIFICATION_ADD, "ADD");
        assert_eq!(COOKIE_MODIFICATION_EDIT, "EDIT");
        assert_eq!(COOKIE_MODIFICATION_REMOVE, "REMOVE");
        assert_eq!(COOKIE_MOD_DOMAIN_KEY, "mod_domain");
    }
}
