// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/cookies/cookie_monster_netlog_params.{h,cc}`: the NetLog
//! parameters that the cookie monster logs.

use chromium_base::value::{Dict, Value};
use net_cookies_s1::canonical_cookie::CanonicalCookie;
use net_cookies_s2::cookie_constants::{cookie_priority_to_string, cookie_same_site_to_string};
use net_disk_cache_s3::cookies::cookie_change_dispatcher::{
    cookie_change_cause_to_string, CookieChangeCause,
};
use net_log_s1::net_log_capture_mode::{net_log_capture_includes_sensitive, NetLogCaptureMode};

/// `NetLogCookieMonsterConstructorParams`: the parameters for constructing a
/// CookieMonster.
pub fn net_log_cookie_monster_constructor_params(persistent_store: bool) -> Dict {
    let mut dict = Dict::new();
    dict.insert("persistent_store".to_owned(), Value::Bool(persistent_store));
    dict
}

/// `NetLogCookieMonsterCookieAdded`: the parameters for adding a cookie. The
/// cookie is sensitive, so the dictionary is empty unless the capture mode
/// includes sensitive data.
pub fn net_log_cookie_monster_cookie_added(
    cookie: &CanonicalCookie,
    sync_requested: bool,
    capture_mode: NetLogCaptureMode,
) -> Dict {
    if !net_log_capture_includes_sensitive(capture_mode) {
        return Dict::new();
    }

    let mut dict = Dict::new();
    insert_str(&mut dict, "name", cookie.name());
    insert_str(&mut dict, "value", cookie.value());
    insert_str(&mut dict, "domain", cookie.domain());
    insert_str(&mut dict, "path", cookie.path());
    insert_bool(&mut dict, "httponly", cookie.is_http_only());
    insert_bool(&mut dict, "secure", cookie.secure_attribute());
    insert_str(
        &mut dict,
        "priority",
        cookie_priority_to_string(cookie.priority()),
    );
    insert_str(
        &mut dict,
        "same_site",
        cookie_same_site_to_string(cookie.same_site()),
    );
    insert_bool(&mut dict, "is_persistent", cookie.is_persistent());
    insert_bool(&mut dict, "sync_requested", sync_requested);
    dict
}

/// `NetLogCookieMonsterCookieDeleted`: the parameters for deleting a cookie. Empty
/// unless the capture mode includes sensitive data.
pub fn net_log_cookie_monster_cookie_deleted(
    cookie: &CanonicalCookie,
    cause: CookieChangeCause,
    sync_requested: bool,
    capture_mode: NetLogCaptureMode,
) -> Dict {
    if !net_log_capture_includes_sensitive(capture_mode) {
        return Dict::new();
    }

    let mut dict = Dict::new();
    insert_str(&mut dict, "name", cookie.name());
    insert_str(&mut dict, "value", cookie.value());
    insert_str(&mut dict, "domain", cookie.domain());
    insert_str(&mut dict, "path", cookie.path());
    insert_bool(&mut dict, "is_persistent", cookie.is_persistent());
    insert_str(
        &mut dict,
        "deletion_cause",
        cookie_change_cause_to_string(cause),
    );
    insert_bool(&mut dict, "sync_requested", sync_requested);
    dict
}

/// `NetLogCookieMonsterCookieRejectedSecure`: the parameters for an addition that
/// is rejected because of a conflict with a secure cookie. Empty unless the
/// capture mode includes sensitive data.
pub fn net_log_cookie_monster_cookie_rejected_secure(
    old_cookie: &CanonicalCookie,
    new_cookie: &CanonicalCookie,
    capture_mode: NetLogCaptureMode,
) -> Dict {
    if !net_log_capture_includes_sensitive(capture_mode) {
        return Dict::new();
    }
    let mut dict = Dict::new();
    insert_str(&mut dict, "name", old_cookie.name());
    insert_str(&mut dict, "domain", old_cookie.domain());
    insert_str(&mut dict, "oldpath", old_cookie.path());
    insert_str(&mut dict, "newpath", new_cookie.path());
    insert_str(&mut dict, "oldvalue", old_cookie.value());
    insert_str(&mut dict, "newvalue", new_cookie.value());
    dict
}

/// `NetLogCookieMonsterCookieRejectedHttponly`: the parameters for an addition that
/// is rejected because of a conflict with an HttpOnly cookie. Empty unless the
/// capture mode includes sensitive data.
pub fn net_log_cookie_monster_cookie_rejected_httponly(
    old_cookie: &CanonicalCookie,
    new_cookie: &CanonicalCookie,
    capture_mode: NetLogCaptureMode,
) -> Dict {
    if !net_log_capture_includes_sensitive(capture_mode) {
        return Dict::new();
    }
    let mut dict = Dict::new();
    insert_str(&mut dict, "name", old_cookie.name());
    insert_str(&mut dict, "domain", old_cookie.domain());
    insert_str(&mut dict, "path", old_cookie.path());
    insert_str(&mut dict, "oldvalue", old_cookie.value());
    insert_str(&mut dict, "newvalue", new_cookie.value());
    dict
}

/// `NetLogCookieMonsterCookiePreservedSkippedSecure`: the parameters for a
/// pre-existing cookie that would have been deleted by an addition, but is kept
/// because the addition failed. Empty unless the capture mode includes sensitive
/// data.
pub fn net_log_cookie_monster_cookie_preserved_skipped_secure(
    skipped_secure: &CanonicalCookie,
    preserved: &CanonicalCookie,
    new_cookie: &CanonicalCookie,
    capture_mode: NetLogCaptureMode,
) -> Dict {
    if !net_log_capture_includes_sensitive(capture_mode) {
        return Dict::new();
    }
    let mut dict = Dict::new();
    insert_str(&mut dict, "name", preserved.name());
    insert_str(&mut dict, "domain", preserved.domain());
    insert_str(&mut dict, "path", preserved.path());
    insert_str(&mut dict, "securecookiedomain", skipped_secure.domain());
    insert_str(&mut dict, "securecookiepath", skipped_secure.path());
    insert_str(&mut dict, "preservedvalue", preserved.value());
    insert_str(&mut dict, "discardedvalue", new_cookie.value());
    dict
}

/// `base::DictValue::Set` with a string value.
fn insert_str(dict: &mut Dict, key: &str, value: &str) {
    dict.insert(key.to_owned(), Value::String(value.to_owned()));
}

/// `base::DictValue::Set` with a boolean value.
fn insert_bool(dict: &mut Dict, key: &str, value: bool) {
    dict.insert(key.to_owned(), Value::Bool(value));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructor_params_hold_the_store_flag() {
        let dict = net_log_cookie_monster_constructor_params(true);
        assert_eq!(dict.get("persistent_store"), Some(&Value::Bool(true)));
        assert_eq!(dict.len(), 1);
    }
}
