// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use super::fixture::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::task::RunLoop;
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s2::network_isolation_partition::NetworkIsolationPartition;
use net_base_s4::isolation_info::{IsolationInfo, RequestType};
use net_cookies_s2::site_for_cookies::SiteForCookies;
use services_network_s5::public::cpp::http_request_headers_update_params::HttpRequestHeadersUpdateParams;
use services_network_s6::resource_request::{ResourceRequest, TrustedParams};
use url_parse_s1::{gurl, Url as UrlDeps};
use url_s3::origin::Origin;

use crate::url_loader_throttle::RestartWithURLReset;

#[test]
fn cross_origin_redirect_before_start_with_isolation_info() {
    let mut fx = Fixture::new();
    let modified_url = gurl("https://example.org");
    fx.throttle()
        .set_modify_url_in_will_start(modified_url.clone());

    let deps = UrlDeps::default();
    let graph = RuleList::default();
    let request_origin = Origin::create(&deps, &request_url());
    let isolation_info = IsolationInfo::create(
        &deps,
        &graph,
        RequestType::MainFrame,
        request_origin.clone(),
        request_origin,
        SiteForCookies::default(),
        None,
        NetworkIsolationPartition::General,
        /*frame_ancestor_relation=*/ None,
    );
    let expected_redirected_isolation_info = isolation_info.create_for_redirect(
        &deps,
        &graph,
        &Origin::create(&deps, &modified_url),
        /*update_first_party_url_on_redirect=*/ false,
    );
    assert!(!isolation_info.is_equal_for_testing(&expected_redirected_isolation_info));

    let trusted_params = TrustedParams {
        isolation_info,
        ..TrustedParams::default()
    };
    fx.create_loader_and_start(Some(trusted_params));

    assert_eq!(1, fx.throttle().will_start_request_called());
    assert_eq!(1, fx.throttle().will_redirect_request_called());
    assert_eq!(0, fx.factory.state.create_loader_and_start_called());

    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    let expected = expected_redirected_isolation_info.clone();
    fx.factory
        .state
        .set_on_create_loader_and_start(move |url_request| {
            quit();
            let trusted = url_request
                .trusted_params
                .as_ref()
                .expect("the restarted request has trusted params");
            assert!(trusted.isolation_info.is_equal_for_testing(&expected));
        });

    fx.loader()
        .follow_redirect(HttpRequestHeadersUpdateParams::default(), None);

    run(&fx.queue, &run_loop);
}

// Regression test for crbug.com/933538
#[test]
fn modify_url_and_defer_redirect() {
    let mut fx = Fixture::new();
    fx.throttle()
        .set_modify_url_in_will_start(gurl("http://example.org/foo"));
    fx.throttle()
        .set_will_start_request_callback(|_delegate, defer| {
            *defer = true;
        });
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    fx.throttle()
        .set_will_redirect_request_callback(move |_delegate, defer, _headers| {
            *defer = true;
            quit();
        });

    fx.create_loader_and_start(None);

    assert_eq!(1, fx.throttle().will_start_request_called());
    assert_eq!(0, fx.throttle().will_redirect_request_called());

    fx.throttle().delegate().resume();
    run(&fx.queue, &run_loop);

    assert_eq!(1, fx.throttle().will_start_request_called());
    assert_eq!(1, fx.throttle().will_redirect_request_called());
    assert_eq!(0, fx.client.on_received_redirect_called());

    fx.throttle().delegate().resume();

    let throttle = fx.throttle();
    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(1, throttle.will_redirect_request_called());
    assert_eq!(0, throttle.before_will_process_response_called());
    assert_eq!(0, throttle.will_process_response_called());
    assert_eq!(0, fx.factory.state.create_loader_and_start_called());
    assert_eq!(0, fx.client.on_received_response_called());
    assert_eq!(1, fx.client.on_received_redirect_called());
    assert_eq!(0, fx.client.on_complete_called());
}

// Regression test for crbug.com/1053700.
#[test]
fn redirect_callback_should_not_be_called_after_destruction() {
    let mut fx = Fixture::new();
    fx.throttle()
        .set_modify_url_in_will_start(gurl("http://example.org/foo"));
    let called = Rc::new(Cell::new(false));
    let called_in_callback = Rc::clone(&called);
    fx.throttle()
        .set_will_redirect_request_callback(move |_delegate, defer, _headers| {
            *defer = true;
            called_in_callback.set(true);
        });

    // The C++ test does not flush the factory here.
    let mut request = ResourceRequest {
        url: request_url(),
        ..ResourceRequest::default()
    };
    fx.create_loader_and_start_request(&mut request);
    destroy_loader(&fx.shared);
    fx.queue.run_until_idle();
    assert!(!called.get());
}

#[test]
fn cancel_before_redirect() {
    let mut fx = Fixture::new();
    fx.throttle()
        .set_will_redirect_request_callback(|delegate, _defer, _headers| {
            delegate.cancel_with_error(ERR_ACCESS_DENIED, "");
        });
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    fx.client.set_on_complete_callback(move |error| {
        assert_eq!(ERR_ACCESS_DENIED, error);
        quit();
    });

    fx.create_loader_and_start(None);
    fx.factory.state.notify_client_on_receive_redirect();

    run(&fx.queue, &run_loop);

    let throttle = fx.throttle();
    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(1, throttle.will_redirect_request_called());
    assert_eq!(0, throttle.before_will_process_response_called());
    assert_eq!(0, throttle.will_process_response_called());

    assert_eq!(0, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(1, fx.client.on_complete_called());
}

#[test]
fn delete_before_redirect() {
    let mut fx = Fixture::new();
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    let shared = Rc::clone(&fx.shared);
    fx.throttle()
        .set_will_redirect_request_callback(move |_delegate, _defer, _headers| {
            reset_loader(&shared);
            quit();
        });

    fx.create_loader_and_start(None);
    fx.factory.state.notify_client_on_receive_redirect();

    run(&fx.queue, &run_loop);

    assert_eq!(0, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(0, fx.client.on_complete_called());
}

#[test]
fn cancel_before_will_redirect() {
    let mut fx = Fixture::new();
    fx.throttle()
        .set_before_will_redirect_request_callback(|delegate, _restart| {
            delegate.cancel_with_error(ERR_ACCESS_DENIED, "");
        });
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    fx.client.set_on_complete_callback(move |error| {
        assert_eq!(ERR_ACCESS_DENIED, error);
        quit();
    });

    fx.create_loader_and_start(None);
    fx.factory.state.notify_client_on_receive_redirect();

    run(&fx.queue, &run_loop);

    let throttle = fx.throttle();
    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(1, throttle.will_redirect_request_called());
    assert_eq!(0, throttle.before_will_process_response_called());
    assert_eq!(0, throttle.will_process_response_called());

    assert_eq!(0, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(1, fx.client.on_complete_called());
}

#[test]
fn delete_before_will_redirect() {
    let mut fx = Fixture::new();
    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    let shared = Rc::clone(&fx.shared);
    fx.throttle()
        .set_before_will_redirect_request_callback(move |_delegate, _restart| {
            reset_loader(&shared);
            quit();
        });

    fx.create_loader_and_start(None);
    fx.factory.state.notify_client_on_receive_redirect();

    run(&fx.queue, &run_loop);

    assert_eq!(0, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(0, fx.client.on_complete_called());
}

#[test]
fn defer_before_redirect() {
    let mut fx = Fixture::new();
    let run_loop1 = RunLoop::default();
    let quit1 = run_loop1.quit_closure();
    fx.throttle()
        .set_will_redirect_request_callback(move |_delegate, defer, _headers| {
            *defer = true;
            quit1();
        });

    let run_loop2 = RunLoop::default();
    let quit2 = run_loop2.quit_closure();
    fx.client.set_on_complete_callback(move |error| {
        assert_eq!(ERR_UNEXPECTED, error);
        quit2();
    });

    fx.create_loader_and_start(None);
    fx.factory.state.notify_client_on_receive_redirect();

    run(&fx.queue, &run_loop1);

    let throttle = fx.throttle();
    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(1, throttle.will_redirect_request_called());
    assert_eq!(0, throttle.before_will_process_response_called());
    assert_eq!(0, throttle.will_process_response_called());

    fx.factory.state.notify_client_on_complete(ERR_UNEXPECTED);
    fx.queue.run_until_idle();

    assert_eq!(0, fx.client.on_received_response_called());
    assert_eq!(0, fx.client.on_received_redirect_called());
    assert_eq!(0, fx.client.on_complete_called());

    throttle.delegate().resume();
    run(&fx.queue, &run_loop2);

    assert_eq!(1, throttle.will_start_request_called());
    assert_eq!(1, throttle.will_redirect_request_called());
    assert_eq!(0, throttle.before_will_process_response_called());
    assert_eq!(0, throttle.will_process_response_called());

    assert_eq!(0, fx.client.on_received_response_called());
    assert_eq!(1, fx.client.on_received_redirect_called());
    assert_eq!(1, fx.client.on_complete_called());
}

#[test]
fn modify_headers_before_redirect() {
    let mut fx = Fixture::new();
    fx.throttle()
        .set_will_redirect_request_callback(|_delegate, _defer, headers_update_params| {
            headers_update_params
                .removed_headers
                .push(b"X-Test-Header-1".to_vec());
            headers_update_params
                .modified_headers
                .set_header(b"X-Test-Header-2", b"Foo");
            headers_update_params
                .modified_headers
                .set_header(b"X-Test-Header-3", b"Throttle Value");
            headers_update_params
                .modified_cors_exempt_headers
                .set_header(b"X-Test-Cors-Exempt-Header-1", b"Bubble");
        });

    let shared = Rc::clone(&fx.shared);
    fx.client.set_on_received_redirect_callback(move || {
        let mut headers_update_params = HttpRequestHeadersUpdateParams::default();
        headers_update_params
            .modified_headers
            .set_header(b"X-Test-Header-3", b"Client Value");
        headers_update_params
            .modified_headers
            .set_header(b"X-Test-Header-4", b"Bar");
        headers_update_params
            .modified_cors_exempt_headers
            .set_header(b"X-Test-Cors-Exempt-Header-1", b"Bobble");
        let loader = shared.loader.borrow().clone().expect("the loader exists");
        loader.follow_redirect(headers_update_params, None);
    });

    fx.create_loader_and_start(None);
    fx.factory.state.notify_client_on_receive_redirect();
    fx.queue.run_until_idle();

    let removed = fx.factory.state.headers_removed_on_redirect();
    assert!(!removed.is_empty());
    assert_eq!(vec!["X-Test-Header-1".to_string()], removed);
    let modified = fx.factory.state.headers_modified_on_redirect();
    assert!(!modified.is_empty());
    assert_eq!(
        b"X-Test-Header-2: Foo\r\nX-Test-Header-3: Client Value\r\nX-Test-Header-4: Bar\r\n\r\n"
            .to_vec(),
        modified.to_bytes()
    );
    let cors = fx.factory.state.cors_exempt_headers_modified_on_redirect();
    assert!(!cors.is_empty());
    assert_eq!(
        b"X-Test-Cors-Exempt-Header-1: Bobble\r\n\r\n".to_vec(),
        cors.to_bytes()
    );
}

#[test]
fn multiple_throttles_modify_headers_before_redirect() {
    let mut fx = Fixture::new();
    let throttle2 = add_throttle(&mut fx);

    fx.throttle()
        .set_will_redirect_request_callback(|_delegate, _defer, headers_update_params| {
            headers_update_params
                .removed_headers
                .push(b"X-Test-Header-0".to_vec());
            headers_update_params
                .removed_headers
                .push(b"X-Test-Header-1".to_vec());
            headers_update_params
                .modified_headers
                .set_header(b"X-Test-Header-3", b"Foo");
            headers_update_params
                .modified_headers
                .set_header(b"X-Test-Header-4", b"Throttle1");
        });

    throttle2.set_will_redirect_request_callback(|_delegate, _defer, headers_update_params| {
        headers_update_params
            .removed_headers
            .push(b"X-Test-Header-1".to_vec());
        headers_update_params
            .removed_headers
            .push(b"X-Test-Header-2".to_vec());
        headers_update_params
            .modified_headers
            .set_header(b"X-Test-Header-4", b"Throttle2");
    });

    let shared = Rc::clone(&fx.shared);
    fx.client.set_on_received_redirect_callback(move || {
        let loader = shared.loader.borrow().clone().expect("the loader exists");
        loader.follow_redirect(HttpRequestHeadersUpdateParams::default(), None);
    });

    fx.create_loader_and_start(None);
    fx.factory.state.notify_client_on_receive_redirect();
    fx.queue.run_until_idle();

    let removed = fx.factory.state.headers_removed_on_redirect();
    assert!(!removed.is_empty());
    assert_eq!(
        vec![
            "X-Test-Header-0".to_string(),
            "X-Test-Header-1".to_string(),
            "X-Test-Header-2".to_string(),
        ],
        removed
    );
    let modified = fx.factory.state.headers_modified_on_redirect();
    assert!(!modified.is_empty());
    assert_eq!(
        b"X-Test-Header-3: Foo\r\nX-Test-Header-4: Throttle2\r\n\r\n".to_vec(),
        modified.to_bytes()
    );
}

// Tests that FollowRedirect() applies the header updates for the redirect,
// including the ones requested by throttles, to the request passed as
// `resource_request_to_update`.
#[test]
fn follow_redirect_updates_resource_request() {
    let mut fx = Fixture::new();
    fx.throttle()
        .set_will_redirect_request_callback(|_delegate, _defer, headers_update_params| {
            headers_update_params
                .removed_headers
                .push(b"X-Test-Header-1".to_vec());
            headers_update_params
                .modified_headers
                .set_header(b"X-Test-Header-2", b"Throttle Value");
            headers_update_params
                .modified_cors_exempt_headers
                .set_header(b"X-Test-Cors-Exempt-Header-1", b"Throttle Value");
        });

    let resource_request = Rc::new(RefCell::new(ResourceRequest::default()));
    {
        let mut request = resource_request.borrow_mut();
        request.url = request_url();
        request
            .headers
            .set_header(b"X-Test-Header-1", b"Initial Value");
        request
            .headers
            .set_header(b"X-Test-Header-4", b"Initial Value");
    }

    let shared = Rc::clone(&fx.shared);
    let request_for_callback = Rc::clone(&resource_request);
    fx.client.set_on_received_redirect_callback(move || {
        let mut headers_update_params = HttpRequestHeadersUpdateParams::default();
        headers_update_params
            .modified_headers
            .set_header(b"X-Test-Header-3", b"Client Value");
        let loader = shared.loader.borrow().clone().expect("the loader exists");
        let mut request = request_for_callback.borrow_mut();
        loader.follow_redirect(headers_update_params, Some(&mut request));
    });

    let follow_redirect_loop = RunLoop::default();
    let quit = follow_redirect_loop.quit_closure();
    fx.factory.state.set_on_follow_redirect(quit);
    fx.create_loader_and_start(None);
    fx.factory.state.notify_client_on_receive_redirect();
    run(&fx.queue, &follow_redirect_loop);

    assert_eq!(1, fx.client.on_received_redirect_called());
    assert_eq!(
        vec!["X-Test-Header-1".to_string()],
        fx.factory.state.headers_removed_on_redirect()
    );

    let request = resource_request.borrow();
    assert!(!request.headers.has_header(b"X-Test-Header-1"));
    assert_eq!(
        Some(b"Throttle Value".to_vec()),
        request.headers.get_header(b"X-Test-Header-2")
    );
    assert_eq!(
        Some(b"Client Value".to_vec()),
        request.headers.get_header(b"X-Test-Header-3")
    );
    assert_eq!(
        Some(b"Initial Value".to_vec()),
        request.headers.get_header(b"X-Test-Header-4")
    );
    assert_eq!(
        Some(b"Throttle Value".to_vec()),
        request
            .cors_exempt_headers
            .get_header(b"X-Test-Cors-Exempt-Header-1")
    );
}

// Tests that header updates applied to the embedder's request by
// FollowRedirect() don't affect the request used by RestartWithURLReset(),
// which restarts the request from the original URL with the original request
// headers.
#[test]
fn restart_with_url_reset_keeps_original_headers_after_follow_redirect() {
    let mut fx = Fixture::new();
    // The callback is a OnceCallback, so the header is removed only on the first
    // redirect.
    fx.throttle()
        .set_will_redirect_request_callback(|_delegate, _defer, headers_update_params| {
            headers_update_params
                .removed_headers
                .push(b"X-Test-Header-1".to_vec());
        });

    let resource_request = Rc::new(RefCell::new(ResourceRequest::default()));
    {
        let mut request = resource_request.borrow_mut();
        request.url = request_url();
        request
            .headers
            .set_header(b"X-Test-Header-1", b"Initial Value");
    }

    let redirect_count = Rc::new(Cell::new(0usize));
    let shared = Rc::clone(&fx.shared);
    let request_for_callback = Rc::clone(&resource_request);
    let count_for_callback = Rc::clone(&redirect_count);
    fx.client.set_on_received_redirect_callback(move || {
        count_for_callback.set(count_for_callback.get() + 1);
        let loader = shared.loader.borrow().clone().expect("the loader exists");
        let mut request = request_for_callback.borrow_mut();
        loader.follow_redirect(
            HttpRequestHeadersUpdateParams::default(),
            Some(&mut request),
        );
    });

    let mut request = resource_request.borrow_mut().copy_with(&fx.queue);
    fx.create_loader_and_start_request(&mut request);
    fx.factory_flush();
    assert_eq!(1, fx.factory.state.create_loader_and_start_called());

    // A redirect followed by the current loader removes the header from the
    // embedder's request.
    let follow_redirect_loop = RunLoop::default();
    let quit = follow_redirect_loop.quit_closure();
    fx.factory.state.set_on_follow_redirect(quit);
    fx.factory.state.notify_client_on_receive_redirect();
    run(&fx.queue, &follow_redirect_loop);
    assert_eq!(1, redirect_count.get());
    assert_eq!(
        vec!["X-Test-Header-1".to_string()],
        fx.factory.state.headers_removed_on_redirect()
    );
    assert!(!resource_request
        .borrow()
        .headers
        .has_header(b"X-Test-Header-1"));

    // Restart the request with URL reset when processing
    // BeforeWillProcessResponse(). The restarted request is for the original URL
    // and has the original header.
    fx.throttle()
        .set_before_will_process_response_callback(before_callback(
            |_delegate, restart_with_url_reset| {
                *restart_with_url_reset = RestartWithURLReset(true);
            },
        ));
    let restart_loop = RunLoop::default();
    let quit = restart_loop.quit_closure();
    fx.factory
        .state
        .set_on_create_loader_and_start(move |url_request| {
            assert_eq!(request_url(), url_request.url);
            assert_eq!(
                Some(b"Initial Value".to_vec()),
                url_request.headers.get_header(b"X-Test-Header-1")
            );
            quit();
        });
    fx.factory.state.notify_client_on_receive_response();
    run(&fx.queue, &restart_loop);
    assert_eq!(2, redirect_count.get());
    assert_eq!(2, fx.factory.state.create_loader_and_start_called());
}

// Tests that FollowRedirect() for a redirect synthesized by a throttle in
// WillStartRequest() applies the header updates for the redirect to the
// request passed as `resource_request_to_update` and to the request that is
// actually started, and that the updates are not sent again on a later
// redirect.
#[test]
fn follow_redirect_for_throttle_redirect_updates_resource_request() {
    let mut fx = Fixture::new();
    let modified_url = gurl("http://example.org/foo");
    fx.throttle()
        .set_modify_url_in_will_start(modified_url.clone());
    // The callback is a OnceCallback, so the header is removed only on the first
    // (synthesized) redirect.
    fx.throttle()
        .set_will_redirect_request_callback(|_delegate, _defer, headers_update_params| {
            headers_update_params
                .removed_headers
                .push(b"X-Test-Header-1".to_vec());
        });

    let synthesized_redirect_loop = RunLoop::default();
    let quit_synthesized = synthesized_redirect_loop.quit_closure();
    fx.client
        .set_on_received_redirect_callback(quit_synthesized);

    let mut request = ResourceRequest {
        url: request_url(),
        ..ResourceRequest::default()
    };
    request
        .headers
        .set_header(b"X-Test-Header-1", b"Initial Value");
    fx.create_loader_and_start_request(&mut request);
    run(&fx.queue, &synthesized_redirect_loop);
    assert_eq!(1, fx.client.on_received_redirect_called());
    assert_eq!(1, fx.throttle().will_redirect_request_called());
    assert_eq!(0, fx.factory.state.create_loader_and_start_called());

    let run_loop = RunLoop::default();
    let quit = run_loop.quit_closure();
    let expected_url = modified_url.clone();
    fx.factory
        .state
        .set_on_create_loader_and_start(move |url_request| {
            assert_eq!(expected_url, url_request.url);
            assert!(!url_request.headers.has_header(b"X-Test-Header-1"));
            quit();
        });

    let resource_request_to_update = Rc::new(RefCell::new(ResourceRequest::default()));
    {
        let mut update = resource_request_to_update.borrow_mut();
        update.url = modified_url.clone();
        update
            .headers
            .set_header(b"X-Test-Header-1", b"Initial Value");
    }
    let loader = fx.loader();
    {
        let mut update = resource_request_to_update.borrow_mut();
        loader.follow_redirect(HttpRequestHeadersUpdateParams::default(), Some(&mut update));
        assert!(!update.headers.has_header(b"X-Test-Header-1"));
    }

    run(&fx.queue, &run_loop);
    assert_eq!(1, fx.factory.state.create_loader_and_start_called());

    // A later redirect from the network must not resend the header updates of
    // the synthesized redirect.
    let follow_redirect_loop = RunLoop::default();
    let quit_follow = follow_redirect_loop.quit_closure();
    fx.factory.state.set_on_follow_redirect(quit_follow);
    let shared = Rc::clone(&fx.shared);
    fx.client.set_on_received_redirect_callback(move || {
        let loader = shared.loader.borrow().clone().expect("the loader exists");
        loader.follow_redirect(HttpRequestHeadersUpdateParams::default(), None);
    });
    fx.factory.state.notify_client_on_receive_redirect();
    run(&fx.queue, &follow_redirect_loop);
    assert_eq!(2, fx.client.on_received_redirect_called());
    assert_eq!(2, fx.throttle().will_redirect_request_called());
    assert!(fx.factory.state.headers_removed_on_redirect().is_empty());
}
