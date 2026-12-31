// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `RestrictedCookieManagerTest` for the change listeners: the
//! changes that are delivered, the settings changes, and the origin checks of
//! `AddChangeListener`.

use super::part_access::NOT_ALLOWED_REASON;
use super::*;

use chromium_mojom::services::network::public::mojom::cookie_manager::CookieAccessSemantics as CookieAccessSemantics_m;
use chromium_mojom::services::network::public::mojom::cookie_manager::CookieChangeCause as CookieChangeCause_m;

/// The changes that `listener` received, as (cause, cookie name, cookie value).
fn changes_of(listener: &RecordingListener) -> Vec<(CookieChangeCause_m, String, String)> {
    listener
        .changes
        .borrow()
        .iter()
        .map(|change| {
            (
                change.cause,
                change.cookie.name.clone(),
                change.cookie.value.clone(),
            )
        })
        .collect()
}

#[test]
fn change_dispatch() {
    // ChangeDispatch: a new cookie is reported to the listener as inserted.
    for_each_parameter_set(|f| {
        let listener = f.add_listener(
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
        );
        assert!(changes_of(&listener).is_empty());

        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");

        assert_eq!(
            changes_of(&listener),
            vec![(
                CookieChangeCause_m::INSERTED,
                "cookie-name".to_string(),
                "cookie-value".to_string(),
            )]
        );
    });
}

#[test]
fn change_settings() {
    // ChangeSettings: a cookie set while third-party cookies are blocked does
    // not reach the listener of a third-party context.
    for_each_parameter_set(|f| {
        f.override_isolation(other_isolation_info());
        let listener = f.add_listener(
            &default_url_with_path(),
            &SiteForCookies::default(),
            &default_origin(),
            StorageAccessApiStatus::kNone,
        );
        assert!(changes_of(&listener).is_empty());

        f.change_settings(|s| s.set_block_third_party_cookies(true));
        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");

        assert!(changes_of(&listener).is_empty());
    });
}

#[test]
fn add_change_listener_from_wrong_origin() {
    // AddChangeListenerFromWrongOrigin: a listener for another origin is a bad
    // message and is not registered; the listener of the bound origin is.
    for_each_parameter_set(|f| {
        f.expect_bad_message("Incorrect url origin");
        let bad_listener = Rc::new(RecordingListener::default());
        f.service.add_change_listener(
            &other_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            bad_listener.clone(),
            Box::new(|| {}),
        );
        assert!(f.received_bad_message());

        let good_listener = f.add_listener(
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
        );

        assert!(changes_of(&bad_listener).is_empty());
        assert!(changes_of(&good_listener).is_empty());

        f.set_session_cookie(
            "other-cookie-name",
            "other-cookie-value",
            "not-example.com",
            "/",
        );
        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");

        assert!(changes_of(&bad_listener).is_empty());
        assert_eq!(
            changes_of(&good_listener),
            vec![(
                CookieChangeCause_m::INSERTED,
                "cookie-name".to_string(),
                "cookie-value".to_string(),
            )]
        );
    });
}

#[test]
fn add_change_listener_from_opaque_origin() {
    // AddChangeListenerFromOpaqueOrigin: an opaque origin is a bad message.
    for_each_parameter_set(|f| {
        f.override_origin(Origin::default());
        let bad_listener = Rc::new(RecordingListener::default());
        f.expect_bad_message("Access is denied in this context");
        f.service.add_change_listener(
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
            bad_listener.clone(),
            Box::new(|| {}),
        );
        assert!(f.received_bad_message());
        assert!(changes_of(&bad_listener).is_empty());
    });
}

#[test]
fn storage_access_not_potentially_allowed_rejects_add_change_listener() {
    // StorageAccessNotPotentiallyAllowed_RejectsAddChangeListener: a listener
    // with a storage access status other than kNone is a bad message, and is
    // not registered.
    for_each_parameter_set(|f| {
        f.change_settings(block_third_party_with_storage_access);
        let local = f.create_service(&third_party_isolation_info(), false, false);

        f.expect_bad_message(NOT_ALLOWED_REASON);
        let rejected = Rc::new(RecordingListener::default());
        local.add_change_listener(
            &default_url_with_path(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kAccessViaAPI,
            rejected.clone(),
            Box::new(|| {}),
        );
        assert!(f.received_bad_from(&local));

        let second = f.add_listener(
            &default_url_with_path(),
            &default_site_for_cookies(&f.settings),
            &default_origin(),
            StorageAccessApiStatus::kNone,
        );
        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");

        assert!(changes_of(&rejected).is_empty());
        assert_eq!(changes_of(&second).len(), 1);
    });
}

#[test]
fn prefer_bound_cookie_context_for_change_listener() {
    // PreferBoundCookieContextForChangeListener: a listener of the bound
    // context receives the change, although the reported context is cross-site.
    for_each_parameter_set(|f| {
        f.change_settings(|s| s.set_block_third_party_cookies(true));
        let local = f.create_service(&default_isolation_info(&f.settings), true, true);

        let listener = Rc::new(RecordingListener::default());
        local.add_change_listener(
            &default_url_with_path(),
            &SiteForCookies::default(),
            &other_origin(),
            StorageAccessApiStatus::kNone,
            listener.clone(),
            Box::new(|| {}),
        );
        assert!(changes_of(&listener).is_empty());

        f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");

        assert_eq!(
            changes_of(&listener),
            vec![(
                CookieChangeCause_m::INSERTED,
                "cookie-name".to_string(),
                "cookie-value".to_string(),
            )]
        );
    });
}

#[test]
fn change_notification_includes_access_semantics() {
    // ChangeNotificationIncludesAccessSemantics: the listener receives the
    // access semantics, and a legacy cookie is dispatched to a cross-site
    // listener.
    for_each_parameter_set(|f| {
        f.set_access_delegate(
            TestAccessDelegate::default()
                .expect_domain("example.com", CookieAccessSemantics::Legacy),
        );
        f.override_isolation(other_isolation_info());
        let listener = f.add_listener(
            &default_url_with_path(),
            &SiteForCookies::default(),
            &default_origin(),
            StorageAccessApiStatus::kNone,
        );
        assert!(listener.changes.borrow().is_empty());

        assert!(
            f.set_cookie_line_all_inclusive(&default_url(), "cookie_with_no_samesite=unspecified")
        );

        // The listener only receives the change because the cookie is legacy.
        let changes = listener.changes.borrow();
        assert_eq!(changes.len(), 1);
        assert_eq!(
            changes[0].access_result.access_semantics,
            CookieAccessSemantics_m::LEGACY
        );
    });
}

#[test]
fn no_change_notification_for_nonlegacy_cookie() {
    // NoChangeNotificationForNonlegacyCookie: an unspecified SameSite cookie is
    // not included for the cross-site listener, so only the SameSite=None
    // cookie is reported.
    for_each_parameter_set(|f| {
        f.set_access_delegate(
            TestAccessDelegate::default()
                .expect_domain("example.com", CookieAccessSemantics::Nonlegacy),
        );
        f.override_isolation(other_isolation_info());
        let listener = f.add_listener(
            &default_url_with_path(),
            &SiteForCookies::default(),
            &default_origin(),
            StorageAccessApiStatus::kNone,
        );
        assert!(listener.changes.borrow().is_empty());

        assert!(
            f.set_cookie_line_all_inclusive(&default_url(), "cookie_with_no_samesite=unspecified")
        );
        assert!(listener.changes.borrow().is_empty());

        assert!(f.set_cookie_line_all_inclusive(
            &default_url(),
            "samesite_none_cookie=none; SameSite=None; Secure"
        ));
        let changes = listener.changes.borrow();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].cookie.name, "samesite_none_cookie");
        assert_eq!(
            changes[0].access_result.access_semantics,
            CookieAccessSemantics_m::NONLEGACY
        );
    });
}
