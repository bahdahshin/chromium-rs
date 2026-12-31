// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `RestrictedCookieManagerInstallReceiverTest`: the calls that reach
//! a receiver installed with `InstallReceiver`, and its disconnect handler.
//!
//! The C++ `CookieMonster` is the fake store of the fixture. The mojo pipe is a
//! `chromium_mojom::bindings` pipe on a [`TaskQueue`]. The C++ tests that
//! bind the receiver to the highest-priority net task runner are not here: the
//! pipe of `chromium_mojom` keeps the queue it was created with (see the crate
//! documentation).

use super::part_set::internal_isolation;
use super::*;

use crate::restricted_cookie_manager::install_receiver;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::pipe;
use net_network_error_logging_s1::task_runner::{
    is_on_net_task_scheduler_thread, set_is_net_task_scheduler_thread,
};

/// The calls of the mojom interface that these tests make.
trait RestrictedCookieManagerCalls {
    /// `SetCookieFromString` for the URL of the target.
    fn set_cookie_from_string(&self, line: &str);

    /// `GetCookiesString` for the URL of the target. `reply` gets the cookies.
    fn get_cookies_string(&self, reply: Box<dyn FnOnce(String)>);
}

/// The manager that an installed receiver delivers the calls to.
struct ServiceTarget {
    service: RestrictedCookieManager,
    url: GURL,
    site_for_cookies: SiteForCookies,
    top_frame_origin: Origin,
}

impl RestrictedCookieManagerCalls for ServiceTarget {
    fn set_cookie_from_string(&self, line: &str) {
        self.service.set_cookie_from_string(
            &self.url,
            &self.site_for_cookies,
            &self.top_frame_origin,
            StorageAccessApiStatus::kNone,
            false,
            false,
            line,
        );
    }

    fn get_cookies_string(&self, reply: Box<dyn FnOnce(String)>) {
        self.service.get_cookies_string_with_region(
            &self.url,
            &self.site_for_cookies,
            &self.top_frame_origin,
            StorageAccessApiStatus::kNone,
            false,
            false,
            false,
            false,
            Box::new(move |_version, _region, cookies| reply(cookies)),
        );
    }
}

/// The standalone manager of the C++ tests: role SCRIPT, default settings and
/// overrides, and the isolation info of an internal request from `origin`.
fn standalone_target(origin: &Origin, url: &GURL) -> Rc<ServiceTarget> {
    let f = Fixture::new(
        RestrictedCookieManagerRole::SCRIPT,
        CookieSettingOverrides::default(),
    );
    let isolation = internal_isolation(&f.settings, origin);
    let service = f.create_service(&isolation, false, true);
    Rc::new(ServiceTarget {
        service,
        url: url.clone(),
        site_for_cookies: site_of(&f.settings, url),
        top_frame_origin: origin.clone(),
    })
}

#[test]
fn falls_back_to_default_without_net_task_scheduler() {
    // FallsBackToDefaultWithoutNetTaskScheduler: with the feature on and no net
    // task scheduler, the receiver runs on the default task runner. The calls
    // reach the manager, and the disconnect handler runs.
    set_is_net_task_scheduler_thread(false);
    assert!(!is_on_net_task_scheduler_thread());

    let url = gurl("https://example.com/");
    let origin = Origin::create(&Url::default(), &url);
    let target = standalone_target(&origin, &url);

    let queue = TaskQueue::default();
    let disconnected = Rc::new(Cell::new(false));
    let (remote, pending) = pipe::<dyn RestrictedCookieManagerCalls>(&queue);
    let flag = disconnected.clone();
    let _receiver = install_receiver(pending, target, move || flag.set(true));
    let remote = remote.bind();

    remote.call(|target| target.set_cookie_from_string("foo=bar; Path=/"));
    let cookies = Rc::new(RefCell::new(None::<String>));
    let sink = cookies.clone();
    remote.call(move |target| {
        target.get_cookies_string(Box::new(move |cookies| {
            *sink.borrow_mut() = Some(cookies);
        }))
    });
    queue.run_until_idle();
    assert_eq!(cookies.borrow().as_deref(), Some("foo=bar"));

    drop(remote);
    queue.run_until_idle();
    assert!(disconnected.get());
}
